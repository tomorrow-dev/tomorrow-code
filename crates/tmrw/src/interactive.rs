//! `tmrw` with no `-p`: the full-screen terminal client.
//!
//! The session is wired by the same [`Harness`] as `tmrw -p`; this module only gives the screen
//! its header and its first lines (the resumed past, the warnings) and
//! hands the channels to `tmrw-tui`. A permission that would ask is put to the user in a dialog;
//! what the user allows for good goes to the project's `.tmrw/tmrw.local.jsonc`. A call that asks
//! to leave the sandbox is put to the user alone, with no rule to save.
//!
//! The screen does not wait for what is slow. The MCP servers connect in the background
//! ([`Startup::Immediate`]) and the status line says which ones are still connecting; a server
//! that fails, and what the provider's preflight finds, come as notices when they are known.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use std::time::Duration;

use tmrw_config::{FirstRun, Probe, Report, Schema, SettingsStore};
use tmrw_provider::{AuthStore, Message, Provider};
use tmrw_tui::{
    App, CodeModeAnswer, Cycle, FileIndex, Header, Level, PermissionControl, TrustAnswer, Update,
};
use tokio::sync::{mpsc, watch};

use crate::login::{LoginSettings, ScreenLogin};
use crate::options::RunOptions;
use crate::session::code_mode;
use crate::session::{
    Audience, Connection, Cycled, Ending, Env, Harness, Interface, Permissions, Preflight,
    Progress, SessionInfo, SessionPlan, Started, Startup,
};
use crate::settings;
use crate::trust::{Folder, Opening};

/// How long the screen waits, once the session is up, for the machine to be read; a slow
/// `nvidia-smi` makes it go on without the profile.
const MACHINE_WAIT: Duration = Duration::from_millis(300);

/// What a worker waits for while the trust screen is up.
const ASKS_TRUST: &str = "the trust of this folder (tmrw attach to answer)";
/// What a worker waits for while the Code Mode caveats are up.
const ASKS_CODE_MODE: &str = "the Code Mode caveats (tmrw attach to answer)";
/// The steps a worker shows while it starts.
const PREPARES_FOLDER: &str = "folder";
const PREPARES_SESSION: &str = "session (settings, MCP, hooks)";

/// The control channel of session `id` to the daemon, when tmrw has a place for its files.
fn start_control(id: String, cwd: PathBuf) -> Option<crate::daemon::control::Control> {
    let dirs = tmrw_config::Dirs::from_env().ok()?;
    let paths = crate::daemon::DaemonPaths::from_dirs(&dirs, None);
    Some(crate::daemon::control::Control::start(
        paths.socket().to_owned(),
        id,
        cwd,
    ))
}

/// The control channel of a worker of the daemon run with `-p`, which works as soon as it runs;
/// `None` outside a worker. Kept for the run: dropping it tells the daemon the run ended.
pub fn headless_worker_control(cwd: PathBuf) -> Option<crate::daemon::control::Control> {
    let control = start_control(std::env::var("TMRW_JOB_ID").ok()?, cwd)?;
    control.works();
    Some(control)
}

/// What the dialog and Shift+Tab do to the permissions of the running session.
struct Controls(Permissions);

impl PermissionControl for Controls {
    fn remember(&self, rule: &str, scope: tmrw_core::RuleScope) -> Result<(), String> {
        self.0.remember(rule, scope)
    }

    fn cycle_mode(&self) -> Cycle {
        match self.0.cycle_mode() {
            Cycled::To(mode) => Cycle::To(mode.name().to_owned()),
            Cycled::Skipped { mode, why } => Cycle::Skipped {
                mode: mode.name().to_owned(),
                why,
            },
            Cycled::Consent => Cycle::Consent,
        }
    }

    fn accept_auto(&self) -> Result<String, String> {
        let saved = self.0.accept_auto();
        saved.map(|()| self.mode())
    }

    fn set_fast(&self, on: bool) {
        self.0.set_fast(on);
    }

    fn mode(&self) -> String {
        self.0.mode().name().to_owned()
    }

    fn restore_mode(&self, name: &str) -> String {
        use clap::ValueEnum;
        if let Ok(mode) = crate::cli::PermissionMode::from_str(name, false) {
            self.0.restore(mode);
        }
        self.mode()
    }

    fn may_attach(&self, path: &std::path::Path) -> bool {
        self.0.may_attach(path)
    }
}

/// A model switch between a client and the screen.
enum Remote {
    /// A client asked for this model.
    Model(String),
    /// The screen kept its model, and says why.
    Refused {
        model: String,
        reason: tmrw_core::ModelRefusal,
    },
}

/// Tells the screen and the daemon the permission mode and the sandbox mode at the start and at
/// each change, whoever made it (Shift+Tab, a plan, `/sandbox`, a web client), and applies the
/// `Command::Mode`, `Command::Sandbox` and `Command::Remember` of a client, which the core does
/// not own; a `Command::Model` goes to the screen as [`tmrw_core::Event::RemoteModel`], which
/// switches, or answers with `Command::ModelRefused`, which goes to the clients as
/// `Event::ModelRefused`.
fn sync_modes(
    permissions: Permissions,
    hook_status: Arc<tmrw_hooks::HookStatus>,
    session: tmrw_core::SessionId,
    mut events: mpsc::Receiver<tmrw_core::Event>,
    commands: mpsc::Sender<tmrw_core::Command>,
) -> (
    mpsc::Receiver<tmrw_core::Event>,
    mpsc::Sender<tmrw_core::Command>,
) {
    use clap::ValueEnum;
    use tmrw_core::{Command, Event};
    let (sender, relayed) = mpsc::channel(events.max_capacity());
    let (typed, mut heard) = mpsc::channel(commands.max_capacity());
    let (asked, mut models) = mpsc::unbounded_channel::<Remote>();
    let applying = permissions.clone();
    tokio::spawn(async move {
        while let Some(command) = heard.recv().await {
            match command {
                // The screen switches, as `/model <name>` does there, or refuses and says why.
                Command::Model { model } => {
                    let _ = asked.send(Remote::Model(model));
                }
                Command::ModelRefused { model, reason } => {
                    let _ = asked.send(Remote::Refused { model, reason });
                }
                Command::Mode { mode } => {
                    match crate::cli::PermissionMode::from_str(&mode, false) {
                        Ok(mode) => {
                            // The daemon relays only its authenticated clients.
                            if let Err(error) = applying.choose_as_owner(mode) {
                                tracing::warn!("permission mode {mode:?}: {error}");
                            }
                        }
                        Err(error) => tracing::warn!("permission mode {mode}: {error}"),
                    }
                }
                Command::Sandbox { mode } => {
                    applying.sandbox_command(&format!("mode {mode}"));
                }
                Command::Remember { rule, scope } => {
                    if let Err(error) = applying.remember(&rule, scope) {
                        tracing::warn!("permission rule {rule}: {error}");
                    }
                }
                command => {
                    if commands.send(command).await.is_err() {
                        return;
                    }
                }
            }
        }
    });
    tokio::spawn(async move {
        let mut changes = permissions.changes();
        changes.mark_changed();
        let mut hooks = hook_status.changes();
        let (mut mode, mut sandbox) = (String::new(), "");
        loop {
            let mut out = Vec::new();
            tokio::select! {
                event = events.recv() => match event {
                    Some(event) => out.push(event),
                    None => return,
                },
                Some(remote) = models.recv() => out.push(match remote {
                    Remote::Model(model) => Event::RemoteModel {
                        session_id: session.clone(),
                        model,
                    },
                    Remote::Refused { model, reason } => Event::ModelRefused {
                        session_id: session.clone(),
                        model,
                        reason,
                    },
                }),
                Ok(()) = hooks.changed() => {
                    let message = hooks.borrow_and_update().clone();
                    out.push(Event::HookStatus {
                        session_id: session.clone(),
                        message,
                    });
                }
                Ok(()) = changes.changed() => {
                    let now = permissions.mode().name();
                    if now != mode {
                        mode = now.to_owned();
                        out.push(Event::ModeChanged {
                            session_id: session.clone(),
                            mode: mode.clone(),
                        });
                    }
                    let now = permissions.sandbox_mode();
                    if now != sandbox {
                        sandbox = now;
                        out.push(Event::SandboxChanged {
                            session_id: session.clone(),
                            mode: sandbox.to_owned(),
                        });
                    }
                }
            }
            for event in out {
                if sender.send(event).await.is_err() {
                    return;
                }
            }
        }
    });
    (relayed, typed)
}

/// Runs the terminal client until the user quits and returns the exit code. `preflight` is what
/// the provider can tell about the model once it has been asked: it is awaited beside the screen.
pub async fn run(
    options: &RunOptions,
    mut env: Env,
    provider: Arc<dyn Provider>,
    preflight: Preflight,
) -> i32 {
    // A worker of the daemon tells it at once when it waits for the person before starting: a
    // screen nobody watches shows in the sessions that wait, not as a session starting for ever.
    let early_control = std::env::var("TMRW_JOB_ID")
        .ok()
        .and_then(|id| start_control(id, env.cwd.clone()));
    let prepares = |step: &str| {
        if let Some(control) = &early_control {
            control.prepares(step);
        }
    };
    prepares(PREPARES_FOLDER);
    let asks = |what: Option<&str>| {
        if let Some(control) = &early_control {
            control.asks(what);
        }
    };
    // Before anything of the folder runs, the person trusts it, or what it changed (#71).
    let trust_warning = match Folder::new(&env.cwd, &env.vars).open() {
        Opening::Trusted(trust) => {
            env.trust = trust;
            None
        }
        Opening::Ask(question) => {
            asks(Some(ASKS_TRUST));
            let answer = tmrw_tui::ask_trust(&question.prompt(), tmrw_tui::Theme::default()).await;
            asks(None);
            match answer {
                Ok(TrustAnswer::Quit) => return 1,
                Ok(answer) => {
                    let (trust, warning) = question.answer(answer == TrustAnswer::Yes);
                    env.trust = trust;
                    warning
                }
                Err(error) => {
                    eprintln!("Error: the terminal failed: {error}");
                    return 1;
                }
            }
        }
    };
    // Code Mode asked for and its caveats never accepted: the person is asked once, as in Claude
    // Code; a No starts the session without it.
    if code_mode::requested(&env.vars) {
        let caveats = tmrw_config::Dirs::from_env()
            .ok()
            .map(|dirs| code_mode::Caveats::new(dirs.data()));
        if !caveats.as_ref().is_some_and(code_mode::Caveats::accepted) {
            asks(Some(ASKS_CODE_MODE));
            let answer = tmrw_tui::ask_code_mode(tmrw_tui::Theme::default()).await;
            asks(None);
            match answer {
                Ok(CodeModeAnswer::Quit) => return 1,
                Ok(CodeModeAnswer::TurnOn) => {
                    if let Some(Err(error)) = caveats.as_ref().map(code_mode::Caveats::accept) {
                        eprintln!("Warning: Code Mode: the choice was not saved: {error}");
                    }
                }
                Ok(CodeModeAnswer::StartWithout) => {
                    env.vars.remove(code_mode::VAR);
                }
                Err(error) => {
                    eprintln!("Error: the terminal failed: {error}");
                    return 1;
                }
            }
        }
    }
    // A repository with no backlog yet: its first launch, in three steps, each of them skipped
    // with Tab; leaving halfway resumes at the same step the next time. A worker has nobody to ask.
    if early_control.is_none()
        && let Some(root) = crate::projects::Checkout::root_of(&env.cwd)
        && let Err(error) = crate::first_run::Terminal::new(&root).run().await
    {
        eprintln!("Error: the terminal failed: {error}");
        return 1;
    }
    // `-r` without a session of the journal opens the list to pick one from.
    let (plan, search) = match SessionPlan::resolve_or_pick(options, &env) {
        Ok(planned) => planned,
        Err(message) => {
            eprintln!("Error: {message}");
            return 1;
        }
    };
    let past = plan.past();
    // Without a place for the user's files, there are no settings, no welcome and no machine
    // profile: `/config` says it is not available.
    let dirs = tmrw_config::Dirs::from_env().ok();
    let cwd = env.cwd.clone();
    let home = env.vars.get("HOME").map(PathBuf::from);
    // The machine is read while the session starts, so that the screen does not wait for it.
    let machine = dirs.as_ref().map(|dirs| {
        let probe = Probe::new(dirs.data());
        tokio::task::spawn_blocking(move || probe.full())
    });
    // The repository tmrw is launched in joins the projects, off the way of the screen.
    let launched = dirs.as_ref().map(|dirs| {
        let registry = crate::projects::RegistryFile::of_machine(dirs.data());
        let launched = cwd.clone();
        tokio::task::spawn_blocking(move || {
            let added = registry.add_launched(&launched);
            // A project opened for the first time gets its backlog, unless GitHub holds its tickets.
            if let Ok(true) = added
                && let Some(root) = crate::projects::Checkout::root_of(&launched)
                && crate::daemon::tickets_source(&root).github().is_none()
            {
                let _ = crate::daemon::ensure_backlog(&root);
            }
            added
        })
    });
    // The look of the screen (theme, keys, status line) is read from the same files as `/config`.
    let own = dirs
        .as_ref()
        .map(|dirs| SettingsStore::open(Schema::builtin(), &cwd, dirs.config()));
    let interface = match options.discovery(&env.vars).customizes() {
        true => Interface::load(&env.vars, &cwd, own.as_ref(), &env.trust),
        false => Interface::plain(&env.vars),
    };
    let login_settings = LoginSettings::load(&env.vars);
    prepares(PREPARES_SESSION);
    let started = Harness::start(
        options,
        env,
        plan,
        provider,
        Audience::Terminal,
        Startup::Immediate,
    )
    .await;
    let Started {
        harness,
        connection: Connection { commands, events },
        info,
        warnings,
        progress,
    } = match started {
        Ok(started) => {
            asks(None);
            started
        }
        Err(failure) => {
            failure
                .warnings
                .iter()
                .for_each(|warning| eprintln!("Warning: {warning}"));
            eprintln!("Error: {}", failure.message);
            return 1;
        }
    };
    let (events, inbound) = crate::peers::publish_session(
        tmrw_core::SessionId(info.id.clone()),
        PathBuf::from(&info.cwd),
        harness.journal().to_owned(),
        info.permission_mode.name(),
        &commands,
        events,
    );
    // The modes reach the screen and the daemon as events; the conversations `/model`, `/clear`
    // and `/resume` open later go through the same relays.
    let control =
        early_control.or_else(|| start_control(info.id.clone(), PathBuf::from(&info.cwd)));
    let presence = interface
        .presence_command
        .as_deref()
        .and_then(|command| crate::presence::Presence::start(command, Path::new(&info.cwd)))
        .map(|presence| Arc::new(std::sync::Mutex::new(presence)));
    let otel = crate::otel::Otel::from_env(&info.id, &info.model)
        .map(|otel| Arc::new(std::sync::Mutex::new(otel)));
    let permissions = harness.permissions();
    let hook_status = harness.hook_status();
    let wire = move |session: tmrw_core::SessionId,
                     events: mpsc::Receiver<tmrw_core::Event>,
                     commands: mpsc::Sender<tmrw_core::Command>| {
        let (events, commands) = sync_modes(
            permissions.clone(),
            hook_status.clone(),
            session.clone(),
            events,
            commands,
        );
        let (events, commands) = match &control {
            Some(control) => control.relay(session.clone(), events, commands),
            None => (events, commands),
        };
        let events = match &presence {
            Some(presence) => crate::presence::Presence::relay(presence, events),
            None => events,
        };
        match &otel {
            Some(otel) => crate::otel::Otel::relay(otel, &session, events, commands),
            None => (events, commands),
        }
    };
    let (events, commands) = wire(tmrw_core::SessionId(info.id.clone()), events, commands);
    harness.rewire(Arc::new(wire));
    let _schedule = crate::schedule_host::ScheduleHost::start(
        harness.schedule(),
        commands.clone(),
        PathBuf::from(&info.cwd),
        std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".claude")),
    );
    harness.tell_background_hooks(options.verbose() || interface.verbose);
    let notices = crate::session::notices::Notices::new(interface.lang);
    let mut app = opening_screen(&info, &past, warnings, &notices)
        .with_control(Arc::new(Controls(harness.permissions())))
        .with_inbound(inbound)
        .with_host(harness.host())
        .with_wakeups(Arc::new(crate::schedule_host::NextWakeup(
            harness.schedule(),
        )))
        .with_accounting(Arc::new(crate::daemon::quota::Footing::new(
            options.account().map(str::to_owned),
            Some(info.id.clone()),
        )))
        .with_files(FileIndex::start(PathBuf::from(&info.cwd)))
        .with_lang(interface.lang)
        .with_theme(interface.theme)
        .with_theme_choice(&interface.theme_name, interface.theme_dirs.clone())
        .with_verbose(options.verbose() || interface.verbose)
        .with_notif_channel(interface.notif_channel)
        .with_vim(interface.vim, interface.hide_vim_indicator)
        .with_thinking_summaries(interface.thinking_summaries)
        .with_spinner(interface.spinner.clone())
        .with_scroll_speed(interface.scroll_speed)
        .with_voice(interface.voice.clone())
        .with_keymap(interface.keymap)
        .with_away_recap(interface.away_recap)
        .with_prompt_suggestion(interface.prompt_suggestion)
        .with_waiting_on({
            let status = harness.hook_status();
            Arc::new(move || status.current())
        })
        .with_shell(harness.shell())
        .with_commands(harness.commands())
        .with_agent_colors(&info.agent_colors);
    // What the host learns after the start: the servers, the preflight, the outcome of `/login`.
    let (updates, news) = mpsc::unbounded_channel();
    let store = AuthStore::new(AuthStore::default_path());
    app = app
        .with_login(Arc::new(
            ScreenLogin::new(login_settings, store, updates.clone())
                .with_success(harness.auth_success()),
        ))
        .with_mcp(harness.mcp(updates.clone()));
    if let Some(search) = &search {
        app = app.with_session_picker(search);
    }
    for warning in notices.warnings(
        interface
            .warnings
            .into_iter()
            .chain(trust_warning)
            .collect(),
    ) {
        app.notice(Level::Warning, warning);
    }
    if let Some(added) = launched
        && let Ok(Ok(Ok(true))) = tokio::time::timeout(MACHINE_WAIT, added).await
    {
        app.notice(Level::Info, notices.project_added());
    }
    if let Some(command) = interface.status_command {
        app = app.with_status_command(command);
    }
    if let Some(dirs) = &dirs
        && let Some(notes) =
            crate::release_notes::ReleaseNotes::embedded(env!("TMRW_VERSION"), dirs.data())
    {
        app = app.with_release_notes(Arc::new(notes));
    }
    if let Some(dirs) = &dirs
        && let Some(block) = crate::daemon::productivity::Productivity::new(dirs.data())
            .tui_block(jiff::Timestamp::now().as_second())
    {
        app.notice(Level::Info, block);
    }
    if let Some(dirs) = &dirs {
        app = app.with_pilot_watch(Arc::new(crate::daemon::autopilot::PilotWatch::new(
            dirs.data().to_path_buf(),
            cwd.clone(),
        )));
    }
    if let Some(dirs) = &dirs {
        // A transient daemon without the service: a line over the input offers it.
        let offer = crate::daemon::ServiceOffer::new(dirs);
        if offer.pending() {
            app = app.with_service_offer(Arc::new(offer));
        }
        let lang = interface.lang;
        let machine = match machine {
            Some(read) => tokio::time::timeout(MACHINE_WAIT, read).await.ok(),
            None => None,
        }
        .and_then(Result::ok);
        let store = SettingsStore::open(Schema::builtin(), &cwd, dirs.config());
        let store = match &machine {
            Some(machine) => store.with_machine(machine.clone()),
            None => store,
        };
        app = app.with_settings(Arc::new(store), lang);
        app = app.with_discovery(Arc::new(crate::daemon::discovery::Discovery::new(
            dirs.data(),
            dirs.config(),
        )));
        if let Some(offer) = project_offer(&cwd, dirs.data(), home.as_deref()) {
            app = app.with_project_offer(offer);
        }
        if let Some(machine) = &machine {
            let tuning = settings::tuning_for(&cwd, dirs.config(), machine);
            let first = FirstRun::new(dirs.data());
            let due = first.is_due();
            app = welcome(app, &Report::new(machine, &tuning, lang), &first);
            // The first launch also offers the setups of the other agents and the login.
            let vars = tmrw_config::Env::from_process().into_vars();
            if due && let Some(importer) = crate::import::Importer::new(&cwd, &vars) {
                let login =
                    !crate::accounts::anthropic_found(&crate::accounts::Paths::from_env(dirs))
                        && std::env::var_os("ANTHROPIC_API_KEY").is_none();
                app =
                    app.with_onboarding(Arc::new(crate::import::FirstLaunch::new(importer, login)));
            }
        }
    }
    let reporter = tokio::spawn(report(progress, preflight, updates, notices));
    let result = tmrw_tui::run(
        app,
        commands,
        events,
        news,
        info.first_prompt(options.prompt()),
    )
    .await;
    reporter.abort();
    if let Some(error) = harness.journal_error() {
        eprintln!("Warning: the journal stopped recording: {error}");
    }
    harness.shutdown(Ending::PromptInputExit).await;
    match result {
        Ok(leaving) => {
            hand_over(&leaving, options.prompt()).await;
            0
        }
        Err(error) => {
            eprintln!("Error: the terminal failed: {error}");
            1
        }
    }
}

/// What becomes of the session when the screen closes: `/background`, and leaving with work in
/// flight when the daemon runs, hand it to a worker that resumes it from the journal; `/stop`
/// ends the worker that runs it.
async fn hand_over(leaving: &tmrw_tui::Leaving, prompt: Option<&str>) {
    use tmrw_tui::Exit;
    let in_worker = std::env::var_os("TMRW_JOB_ID").is_some();
    let paths = tmrw_config::Dirs::from_env()
        .ok()
        .map(|dirs| crate::daemon::DaemonPaths::from_dirs(&dirs, None));
    let mut attached = false;
    match (leaving.exit, &paths) {
        (Exit::Stop, Some(paths)) => {
            crate::daemon::sessions::stop_own(paths, &leaving.session).await;
        }
        (Exit::Teleport, Some(_)) => {
            if let (Some(host), Ok(dirs)) = (&leaving.teleport, tmrw_config::Dirs::from_env()) {
                crate::teleport::run(
                    &dirs,
                    crate::teleport::Way::Send,
                    Some(host),
                    Some(&leaving.session),
                    &mut std::io::stderr(),
                    &mut std::io::stderr(),
                )
                .await;
            }
        }
        (Exit::Background, Some(paths)) => {
            match crate::daemon::sessions::hand_off(
                paths,
                &leaving.session,
                prompt,
                true,
                leaving.turn,
            )
            .await
            {
                Ok(done) => attached = done,
                Err(message) => {
                    eprintln!("Error: ended instead of moving to the background: {message}")
                }
            }
            if attached {
                eprintln!(
                    "Bash commands that were running were killed and marked interrupted; wakeups were not re-armed."
                );
            }
        }
        (Exit::SwitchAccount, Some(paths)) if in_worker => {
            if let Some(account) = &leaving.account
                && let Err(message) =
                    crate::daemon::sessions::switch_own(paths, &leaving.session, account).await
            {
                eprintln!("Error: the session could not go on with {account}: {message}");
            }
        }
        (Exit::SwitchAccount, _) => {
            if let Some(account) = &leaving.account {
                let error = switch_account(&leaving.session, account, prompt);
                eprintln!("Error: the session could not go on with {account}: {error}");
            }
        }
        (Exit::OpenProject, _) => {
            if let Some(project) = &leaving.project {
                let error = open_project(project, prompt);
                eprintln!("Error: tmrw could not start in {project}: {error}");
            }
        }
        (Exit::Closed, Some(paths)) if leaving.working && !in_worker => {
            attached = crate::daemon::sessions::hand_off(
                paths,
                &leaving.session,
                prompt,
                false,
                leaving.turn,
            )
            .await
            .unwrap_or(false);
        }
        _ => {}
    }
    if attached && let Ok(dirs) = tmrw_config::Dirs::from_env() {
        crate::daemon::discovery::Discovery::new(dirs.data(), dirs.config())
            .note(crate::daemon::discovery::BACKGROUND);
    }
    if let Some(line) = leaving.closing(attached) {
        println!("\n{line}");
    }
}

/// The project to offer when tmrw starts in the home folder: the one of the registry whose
/// session was active last, its folder still there.
fn project_offer(
    cwd: &Path,
    data: &Path,
    home: Option<&Path>,
) -> Option<tmrw_tui::ProjectOffer> {
    let home = home?;
    if cwd != home {
        return None;
    }
    let projects = crate::projects::RegistryFile::of_machine(data)
        .load()
        .ok()?
        .local_paths();
    let journal = tmrw_store::Journal::open(data.join("journal.db")).ok()?;
    let last = journal
        .history_sessions(&projects, None, 16)
        .ok()?
        .into_iter()
        .map(|session| session.cwd)
        .find(|path| Path::new(path) != home && Path::new(path).is_dir())?;
    let shown = match Path::new(&last).strip_prefix(home) {
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => last.clone(),
    };
    Some(tmrw_tui::ProjectOffer::new(last, shown))
}

/// Starts tmrw again in this terminal in `project`, with the options it was launched with;
/// returns only when the new process cannot start.
fn open_project(project: &str, prompt: Option<&str>) -> std::io::Error {
    use std::os::unix::process::CommandExt;
    let exe = match std::env::current_exe() {
        Ok(exe) => exe,
        Err(error) => return error,
    };
    std::process::Command::new(exe)
        .args(crate::daemon::sessions::worker_args(
            crate::daemon::guard::args().into_iter(),
            prompt,
        ))
        .current_dir(project)
        .exec()
}

/// Starts the session `session` again in this terminal on `account` (Meta+S on the offer of the
/// status line); returns only when the new process cannot start.
fn switch_account(session: &str, account: &str, prompt: Option<&str>) -> std::io::Error {
    use std::os::unix::process::CommandExt;
    let exe = match std::env::current_exe() {
        Ok(exe) => exe,
        Err(error) => return error,
    };
    std::process::Command::new(exe)
        .args(switch_args(
            session,
            account,
            crate::daemon::guard::args().into_iter(),
            prompt,
        ))
        .exec()
}

/// The arguments of the session `session` resumed on `account`, with every option it was
/// launched with (`options`, its first `prompt` left out): model, permission mode, added
/// folders, settings, MCP servers.
fn switch_args(
    session: &str,
    account: &str,
    options: impl Iterator<Item = String>,
    prompt: Option<&str>,
) -> Vec<String> {
    let mut kept = crate::daemon::sessions::worker_args(options, prompt);
    crate::daemon::jobs::set_flag(&mut kept, "account", account);
    let mut args = vec!["--resume".to_owned(), session.to_owned()];
    args.extend(kept);
    args
}

/// Warns of a disk that is low for the journal, and on the first launch puts the welcome screen
/// up: the machine and the configuration it gets. The welcome is noted as seen when it is shown.
fn welcome(mut app: App, report: &Report<'_>, first: &FirstRun) -> App {
    if let Some(alert) = report.disk_alert() {
        app.notice(Level::Warning, alert);
    }
    if first.is_due() {
        app = app.with_welcome(report);
        if let Err(error) = first.done() {
            app.notice(
                Level::Warning,
                format!("Cannot note that the welcome was shown: {error}"),
            );
        }
    }
    app
}

fn opening_screen(
    info: &SessionInfo,
    past: &[Message],
    warnings: Vec<String>,
    notices: &crate::session::notices::Notices,
) -> App {
    let mut app = App::new(Header {
        model: info.model.clone(),
        session_id: info.id.clone(),
        permission_mode: info.permission_mode.name().to_owned(),
        cwd: info.cwd.clone(),
        effort: info.effort,
    });
    // The footer says the level in force with the words of the web: Careful, Balanced, Hands-off.
    app.set_level(
        crate::daemon::level::in_force(Path::new(&info.cwd))
            .permission()
            .to_owned(),
    );
    if !past.is_empty() {
        app.replay(past);
    }
    for warning in notices.warnings(warnings) {
        app.notice(Level::Warning, warning);
    }
    app
}

/// Tells the screen what the background work finds, until the screen goes away.
async fn report(
    mut progress: watch::Receiver<Progress>,
    preflight: Preflight,
    updates: mpsc::UnboundedSender<Update>,
    notices: crate::session::notices::Notices,
) {
    let warn = async {
        for warning in preflight.await {
            let _ = updates.send(Update::Notice(Level::Warning, warning));
        }
    };
    let follow = async {
        let mut told = HashSet::new();
        loop {
            let now = progress.borrow_and_update().clone();
            let _ = updates.send(Update::Status(status(&now)));
            for (name, why) in &now.failed {
                if told.insert(name.clone()) {
                    let text = notices.server_failed(name, why);
                    let _ = updates.send(Update::Notice(Level::Warning, text));
                }
            }
            for clash in &now.clashes {
                if told.insert(clash.clone()) {
                    let _ = updates.send(Update::Notice(Level::Warning, clash.clone()));
                }
            }
            if progress.changed().await.is_err() {
                return;
            }
        }
    };
    tokio::join!(warn, follow);
}

/// What the status line says while servers connect or are brought back.
fn status(progress: &Progress) -> Option<String> {
    let mut parts = Vec::new();
    if !progress.connecting.is_empty() {
        parts.push(format!("connecting {}", progress.connecting.join(", ")));
    }
    parts.extend(
        progress
            .restarting
            .iter()
            .map(|(name, attempt)| format!("restarting {name} (attempt {attempt})")),
    );
    (!parts.is_empty()).then(|| format!("MCP: {}", parts.join(", ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meta_s_resumes_the_session_on_the_account_with_every_option_it_was_launched_with() {
        let options = [
            "--model",
            "opus",
            "--permission-mode=plan",
            "--add-dir",
            "/q",
            "--mcp-config",
            "m.json",
            "--account=perso",
            "--resume",
            "old",
            "fix the router",
        ]
        .map(str::to_owned);
        assert_eq!(
            switch_args("s1", "pro", options.into_iter(), Some("fix the router")),
            [
                "--resume",
                "s1",
                "--model",
                "opus",
                "--permission-mode=plan",
                "--add-dir",
                "/q",
                "--mcp-config",
                "m.json",
                "--account=pro"
            ]
        );
    }

    #[test]
    fn the_status_names_the_servers_that_connect_and_goes_when_none_does() {
        let mut progress = Progress::default();
        assert_eq!(status(&progress), None);

        progress.connecting = vec!["docs".into(), "git".into()];
        assert_eq!(
            status(&progress).as_deref(),
            Some("MCP: connecting docs, git")
        );

        progress.connecting = vec!["docs".into()];
        progress.restarting = vec![("git".into(), 3)];
        assert_eq!(
            status(&progress).as_deref(),
            Some("MCP: connecting docs, restarting git (attempt 3)")
        );

        progress.connecting.clear();
        progress.restarting.clear();
        progress.failed = vec![("docs".into(), "timeout".into())];
        assert_eq!(
            status(&progress),
            None,
            "a failure is a notice, not a status"
        );
    }

    #[tokio::test]
    async fn a_failed_server_is_told_once_and_the_preflight_is_awaited() {
        let (sender, progress) = watch::channel(Progress {
            connecting: vec!["docs".into()],
            ..Progress::default()
        });
        let (updates, mut news) = mpsc::unbounded_channel();
        let preflight: Preflight = Box::pin(async { vec!["no num_ctx".to_owned()] });
        let reporter = tokio::spawn(report(
            progress,
            preflight,
            updates,
            crate::session::notices::Notices::new(tmrw_config::Lang::En),
        ));

        let failed = Progress {
            failed: vec![("docs".into(), "timeout".into())],
            ..Progress::default()
        };
        sender.send(failed.clone()).unwrap();
        // Same failure again, with the list changed in another way: it is not told twice.
        sender.send_modify(|progress| progress.failed.push(("git".into(), "exit 1".into())));
        drop(sender);
        reporter.await.unwrap();

        let mut notices = Vec::new();
        while let Ok(update) = news.try_recv() {
            if let Update::Notice(_, text) = update {
                notices.push(text);
            }
        }
        assert_eq!(notices.iter().filter(|n| n.contains("docs")).count(), 1);
        assert!(notices.iter().any(|n| n == "no num_ctx"), "{notices:?}");
    }
}
