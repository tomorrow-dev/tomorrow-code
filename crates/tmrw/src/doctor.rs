//! `tmrw doctor`, `/doctor` and `/checkup`: the profile of the machine, what the settings that
//! are `auto` come to on it, the logins found, the files of settings read, and what is wrong.
//! Nothing is written but the answer to the offer of the service. The exit code is 1 when something is wrong.

use std::collections::HashMap;
use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};

use serde_json::Value;
use tmrw_config::{Config, Dirs, Lang, Machine, Probe, Report, Schema, SettingsStore, Tuning};
use tmrw_web_types::{CompatItem, CompatReport, CompatState, CompatThing};

use crate::{accounts, settings};

/// Reads the machine, the logins and the settings, and tells them; returns the exit code.
pub fn run(cwd: &Path, dirs: &Dirs, out: &mut impl Write, err: &mut impl Write) -> i32 {
    let vars = tmrw_config::Env::from_process().into_vars();
    let (text, problems) = Checkup::new(cwd, dirs.clone(), &vars).report();
    if let Err(error) = write!(out, "{text}") {
        let _ = writeln!(err, "Error: cannot write: {error}");
        return 1;
    }
    let offer = crate::daemon::ServiceOffer::new(dirs);
    if std::io::stdin().is_terminal()
        && offer.pending()
        && let Err(error) = offer.ask(&mut std::io::stdin().lock(), out)
    {
        let _ = writeln!(err, "Error: {error}");
    }
    if std::io::stdin().is_terminal() {
        let root = tmrw_config::project_root(
            cwd,
            vars.get("HOME")
                .filter(|home| !home.is_empty())
                .map(Path::new),
        );
        let lang = SettingsStore::open(Schema::builtin(), cwd, dirs.config())
            .lang(|name| vars.get(name).cloned());
        let hub = crate::hub_offer::HubOffer::detect(
            &vars,
            &root,
            lang,
            Some(&crate::hub_offer::GitTags),
        );
        if hub.pending()
            && let Err(error) = hub.ask(&mut std::io::stdin().lock(), out)
        {
            let _ = writeln!(err, "Error: {error}");
        }
    }
    i32::from(problems)
}

/// `tmrw alias`: how to type `claude` for tmrw. It only tells; the shell and the files of Claude
/// Code and Codex are never touched.
pub fn alias_page(lang: Lang) -> String {
    match lang {
        Lang::Fr => "Taper `claude` pour lancer tmrw\n\n\
             tmrw lit déjà vos réglages et vos conversations de Claude Code : il n'y a rien à configurer.\n\
             Pour lancer tmrw en tapant `claude`, copiez cette ligne dans le fichier de démarrage de \
             votre shell (`~/.bashrc` ou `~/.zshrc`) :\n\n  alias claude=tmrw\n\n\
             tmrw ne modifie jamais votre shell ni les fichiers de Claude Code ou de Codex.\n\
             Pour vérifier que tout est en place : tmrw doctor\n"
            .to_owned(),
        Lang::En => "Type `claude` to start tmrw\n\n\
             tmrw already reads your Claude Code settings and conversations: there is nothing to set up.\n\
             To start tmrw by typing `claude`, copy this line into the startup file of your shell \
             (`~/.bashrc` or `~/.zshrc`):\n\n  alias claude=tmrw\n\n\
             tmrw never changes your shell or the files of Claude Code or Codex.\n\
             To check that everything is in place: tmrw doctor\n"
            .to_owned(),
    }
}

/// What a checkup reads: the folder it is run from and the directories of tmrw and Claude Code.
#[derive(Debug, Clone)]
pub struct Checkup {
    cwd: PathBuf,
    dirs: Dirs,
    home: Option<PathBuf>,
    /// `~/.claude`, or `CLAUDE_CONFIG_DIR`.
    claude_dir: Option<PathBuf>,
    /// `~/.claude.json`, or the one in `CLAUDE_CONFIG_DIR`.
    claude_json: Option<PathBuf>,
    api_key: bool,
    lang: Lang,
    /// The variables set that change what tmrw does, as `NAME=value`.
    variables: Vec<String>,
    /// The environment, to find the plugins the user has enabled.
    vars: HashMap<String, String>,
}

impl Checkup {
    pub fn new(cwd: &Path, dirs: Dirs, vars: &HashMap<String, String>) -> Self {
        let var = |name: &str| vars.get(name).filter(|value| !value.is_empty());
        let home = var("HOME").map(PathBuf::from);
        let config_dir = var("CLAUDE_CONFIG_DIR").map(PathBuf::from);
        let lang = SettingsStore::open(Schema::builtin(), cwd, dirs.config())
            .lang(|name| vars.get(name).cloned());
        Self {
            cwd: cwd.to_path_buf(),
            claude_dir: config_dir
                .clone()
                .or_else(|| home.as_ref().map(|home| home.join(".claude"))),
            claude_json: config_dir
                .map(|dir| dir.join(".claude.json"))
                .or_else(|| home.as_ref().map(|home| home.join(".claude.json"))),
            home,
            dirs,
            api_key: var("ANTHROPIC_API_KEY").is_some(),
            lang,
            variables: tmrw_config::Env::new(vars.clone())
                .active()
                .into_iter()
                .map(|(name, value)| format!("{name}={value}"))
                .collect(),
            vars: vars.clone(),
        }
    }

    /// The audit of the instruction files that `/doctor prompt-audit [target]` gives the model.
    pub fn prompt_audit(&self, target: &str) -> crate::prompt_audit::PromptAudit {
        crate::prompt_audit::PromptAudit::new(
            &self.cwd,
            self.home.clone(),
            self.claude_dir.clone(),
            Some(target),
        )
    }

    /// The report, and whether it shows a problem.
    pub fn report(&self) -> (String, bool) {
        let lang = self.lang;
        let machine = Probe::new(self.dirs.data()).full();
        let tuning = settings::tuning_for(&self.cwd, self.dirs.config(), &machine);
        let report = Report::new(&machine, &tuning, lang);
        let mut text = String::new();
        for section in report
            .sections()
            .iter()
            .filter(|section| !section.is_alert())
        {
            push(&mut text, section.title(), section.lines());
        }
        let mut problems = report.problems();
        let endpoints = Config::load(&self.cwd, self.dirs.config())
            .endpoints()
            .is_ok_and(|endpoints| !endpoints.is_empty());
        let (auth, auth_problems) = accounts::checkup(
            &accounts::Paths::from_env(&self.dirs),
            self.api_key,
            endpoints,
        );
        push(&mut text, lang.pick("Authentification", "Auth"), &auth);
        problems.extend(auth_problems);
        let (files, file_problems) = self.files();
        push(&mut text, "Configuration", &files);
        if !self.variables.is_empty() {
            push(
                &mut text,
                lang.pick("Variables d'environnement", "Environment variables"),
                &self.variables,
            );
        }
        problems.extend(file_problems);
        let (daemon, daemon_problems) = crate::daemon::health(
            &crate::daemon::Service::new(&self.dirs),
            &crate::daemon::DaemonPaths::from_dirs(&self.dirs, None),
        );
        push(&mut text, "Daemon", &daemon);
        problems.extend(daemon_problems);
        push(
            &mut text,
            "Incidents",
            &crate::daemon::Incidents::at(self.dirs.journal()).lines(lang),
        );
        problems.extend(self.dirs.runtime_note().map(str::to_owned));
        let (web, web_problems) =
            crate::daemon::web_health(&self.dirs, crate::web_pair::port(&self.cwd), lang);
        if !web.is_empty() {
            push(&mut text, "Web", &web);
        }
        problems.extend(web_problems);
        let automatic = crate::update::automatic(&self.dirs);
        push(
            &mut text,
            lang.pick("Mises à jour", "Updates"),
            &[
                if automatic {
                    lang.pick(
                        "automatiques, par le daemon installé",
                        "automatic, by the installed daemon",
                    )
                } else {
                    lang.pick(
                        "figées (autoUpdates ou DISABLE_AUTOUPDATER)",
                        "frozen (autoUpdates or DISABLE_AUTOUPDATER)",
                    )
                }
                .to_owned(),
                crate::daemon::UpdateStatus::read(self.dirs.data()).detail(),
            ],
        );
        let (capture, capture_problems) = crate::capture::health(self.dirs.data(), lang);
        push(&mut text, "Captures", &capture);
        problems.extend(capture_problems);
        push(&mut text, "Worktrees", &self.worktrees());
        push(&mut text, "Skills", &self.skills());
        push(
            &mut text,
            lang.pick("Compatibilité Claude Code", "Claude Code compatibility"),
            &self.compatibility(),
        );
        if !problems.is_empty() {
            push(&mut text, lang.pick("Problèmes", "Problems"), &problems);
        }
        (text, !problems.is_empty())
    }

    /// What tmrw reads of Claude Code for the project (`GET /api/compat`): each thing found, the
    /// files it comes from and how tmrw takes it, then what is never read.
    pub fn compat(&self, project: &str) -> CompatReport {
        let root = tmrw_config::project_root(&self.cwd, self.home.as_deref());
        let user = |name: &str| self.claude_dir.as_ref().map(|dir| dir.join(name));
        let settings: Vec<(PathBuf, Value)> = [
            Some(root.join(".claude").join("settings.local.json")),
            Some(root.join(".claude").join("settings.json")),
            user("settings.json"),
        ]
        .into_iter()
        .flatten()
        .filter_map(|path| {
            let json = serde_json::from_str(&std::fs::read_to_string(&path).ok()?).ok()?;
            Some((path, json))
        })
        .collect();
        let with = |key: &str| -> Vec<PathBuf> {
            settings
                .iter()
                .filter(|(_, json)| match json.get(key) {
                    None | Some(Value::Null) => false,
                    Some(Value::Object(map)) => !map.is_empty(),
                    Some(Value::Array(list)) => !list.is_empty(),
                    Some(_) => true,
                })
                .map(|(path, _)| path.clone())
                .collect()
        };
        let existing = |paths: Vec<Option<PathBuf>>| -> Vec<PathBuf> {
            paths
                .into_iter()
                .flatten()
                .filter(|path| {
                    std::fs::read_dir(path).map_or(path.is_file(), |mut dir| dir.next().is_some())
                })
                .collect()
        };
        let folder = |name: &str| existing(vec![Some(root.join(".claude").join(name)), user(name)]);
        let global: Option<Value> = self
            .claude_json
            .as_ref()
            .and_then(|path| serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok());
        let mut mcp = existing(vec![Some(root.join(".mcp.json"))]);
        let servers = |json: &Value| {
            json.get("mcpServers")
                .and_then(Value::as_object)
                .is_some_and(|map| !map.is_empty())
        };
        if global.as_ref().is_some_and(|json| {
            servers(json) || servers(&json["projects"][root.to_string_lossy().as_ref()])
        }) {
            mcp.extend(self.claude_json.clone());
        }
        let user_dirs: Vec<&Path> = self.claude_dir.iter().map(PathBuf::as_path).collect();
        let managed = tmrw_context::managed_dir();
        let instructions = tmrw_context::Instructions::load(&tmrw_context::Sources {
            managed: managed.is_dir().then_some(managed),
            user_dirs: &user_dirs,
            home: self.home.as_deref(),
            cwd: &self.cwd,
            additional: &[],
            excludes: &[],
            memory: None,
            group: None,
        });
        let memory = self
            .claude_dir
            .as_ref()
            .map(|dir| tmrw_context::AutoMemory::project_dir(dir, &self.cwd));
        let sessions = memory
            .as_ref()
            .and_then(|memory| memory.parent())
            .and_then(|dir| std::fs::read_dir(dir).ok())
            .and_then(|mut dir| {
                dir.find_map(|entry| {
                    let path = entry.ok()?.path();
                    path.extension()
                        .is_some_and(|ext| ext == "jsonl")
                        .then_some(path)
                })
            })
            .and_then(|path| path.parent().map(Path::to_path_buf));
        let found = [
            (
                CompatThing::Instructions,
                CompatState::Applied,
                instructions.paths().map(Path::to_path_buf).collect(),
            ),
            (
                CompatThing::Settings,
                CompatState::Applied,
                settings.iter().map(|(path, _)| path.clone()).collect(),
            ),
            (CompatThing::Hooks, CompatState::Applied, with("hooks")),
            (
                CompatThing::Permissions,
                CompatState::Different,
                with("permissions"),
            ),
            (CompatThing::Mcp, CompatState::Applied, mcp),
            (CompatThing::Skills, CompatState::Applied, folder("skills")),
            (CompatThing::Agents, CompatState::Applied, folder("agents")),
            (
                CompatThing::Commands,
                CompatState::Applied,
                folder("commands"),
            ),
            (
                CompatThing::OutputStyles,
                CompatState::Applied,
                folder("output-styles"),
            ),
            (
                CompatThing::Plugins,
                CompatState::Applied,
                existing(vec![user("plugins/installed_plugins.json")]),
            ),
            (
                CompatThing::Login,
                CompatState::Applied,
                existing(vec![user(".credentials.json")]),
            ),
            (
                CompatThing::Global,
                CompatState::Applied,
                existing(vec![self.claude_json.clone()]),
            ),
            (
                CompatThing::Language,
                CompatState::Applied,
                with("language"),
            ),
            (
                CompatThing::StatusLine,
                CompatState::Applied,
                with("statusLine"),
            ),
            (
                CompatThing::Keybindings,
                CompatState::Applied,
                existing(vec![user("keybindings.json")]),
            ),
            (
                CompatThing::Memory,
                CompatState::Equivalent,
                existing(vec![memory.map(|dir| dir.join(tmrw_context::INDEX))]),
            ),
            (
                CompatThing::Sessions,
                CompatState::Applied,
                sessions.into_iter().collect(),
            ),
        ];
        let mut items: Vec<CompatItem> = found
            .into_iter()
            .filter(|(_, _, files)| !files.is_empty())
            .map(|(thing, state, files)| CompatItem {
                thing,
                state,
                files: files.iter().map(|path| self.tilde(path)).collect(),
            })
            .collect();
        items.push(CompatItem {
            thing: CompatThing::Cloud,
            state: CompatState::Unsupported,
            files: Vec::new(),
        });
        CompatReport {
            project: project.to_owned(),
            items,
        }
    }

    /// `path` with `~` for the home directory.
    fn tilde(&self, path: &Path) -> String {
        match self
            .home
            .as_deref()
            .and_then(|home| path.strip_prefix(home).ok())
        {
            Some(rest) => format!("~/{}", rest.display()),
            None => path.display().to_string(),
        }
    }

    /// What tmrw reads of Claude Code, as the report tells it.
    fn compatibility(&self) -> Vec<String> {
        let lang = self.lang;
        let report = self.compat(&self.cwd.display().to_string());
        let mut lines: Vec<String> = report
            .items
            .iter()
            .map(|item| {
                let state = match item.state {
                    CompatState::Applied => lang.pick("lu et appliqué", "read and applied"),
                    CompatState::Equivalent => lang.pick("équivalent", "equivalent"),
                    CompatState::Different => lang.pick("différent", "different"),
                    CompatState::Unsupported => lang.pick("non supporté", "not supported"),
                };
                format!(
                    "{}: {state}, {}",
                    thing_name(item.thing, lang),
                    item.files.join(", ")
                )
                .trim_end_matches([',', ' '])
                .to_owned()
            })
            .collect();
        lines.push(
            lang.pick(
                "rien n'est jamais modifié chez Claude Code : ce que tmrw écrit va dans .tmrw/ du projet ou dans son propre dossier (détail technique : dans le bac à sable, un .claude absent est bouché par un fichier vide le temps d'une commande, puis retiré)",
                "nothing is ever changed in Claude Code's files: what tmrw writes goes to the project's .tmrw/ or to its own folder (technical detail: in the sandbox, a missing .claude is held by an empty file while a command runs, then removed)",
            )
            .to_owned(),
        );
        lines
    }

    /// The hub of interfaces the items of a web project follow: which one is installed, or how
    /// to add one when the project is a web one and none is.
    fn skills(&self) -> Vec<String> {
        let lang = self.lang;
        let root = tmrw_config::project_root(&self.cwd, self.home.as_deref());
        let hub = crate::session::ui_hub_of(&self.vars, &root, &mut Vec::new());
        let mut lines = vec![match hub {
            Some(hub) => format!(
                "{}: {}",
                lang.pick("hub d'interfaces", "interface hub"),
                hub.name()
            ),
            None if is_web(&root) => lang
                .pick(
                    "hub d'interfaces absent pour ce projet web : les tickets d'interface n'ont que les règles de base, sans captures notées ; installez-le avec `/plugin install tomorrow-ui@tomorrow-skills`",
                    "no interface hub for this web project: interface items get the base rules only, without scored captures; install it with `/plugin install tomorrow-ui@tomorrow-skills`",
                )
                .to_owned(),
            None => lang
                .pick("hub d'interfaces : aucun", "interface hub: none")
                .to_owned(),
        }];
        let latest = crate::hub_offer::GitTags;
        lines.extend(
            crate::hub_offer::HubOffer::detect(&self.vars, &root, lang, Some(&latest)).lines(),
        );
        lines
    }

    /// The warm pool of worktrees of the repository: size, places taken and what they weigh.
    fn worktrees(&self) -> Vec<String> {
        let root = tmrw_config::project_root(&self.cwd, self.home.as_deref());
        let settings = tmrw_worktree::WorktreeSettings::load(&root, self.home.as_deref());
        let service = tmrw_worktree::Worktrees::new(tmrw_hooks::Hooks::default(), settings.clone());
        if settings.pool.is_none() {
            service.auto_pool(std::thread::available_parallelism().map_or(1, usize::from));
        }
        // On a thread of its own: the report is also made from within a runtime (`tmrw doctor`, `/doctor`).
        let slots = std::thread::scope(|scope| {
            scope
                .spawn(|| {
                    let runtime = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                        .ok()?;
                    Some(runtime.block_on(service.slots(&root)))
                })
                .join()
                .ok()
                .flatten()
        });
        let Some(slots) = slots else {
            return vec!["Pool: unknown".to_owned()];
        };
        if slots.is_empty() {
            return vec!["Pool: none".to_owned()];
        }
        let taken = slots.iter().filter(|slot| slot.taken).count();
        let bytes: u64 = slots.iter().map(|slot| slot.bytes).sum();
        vec![format!(
            "Pool: {} places, {taken} taken, {:.1} GiB (limit {} GiB)",
            slots.len(),
            bytes as f64 / f64::from(1_u32 << 30),
            settings.pool_disk_gb
        )]
    }

    /// The files of settings, of MCP servers and of plugins found, each told valid or not, and
    /// what the settings of tmrw say is wrong.
    fn files(&self) -> (Vec<String>, Vec<String>) {
        let root = tmrw_config::project_root(&self.cwd, self.home.as_deref());
        let mut candidates = Vec::new();
        if let Some(dir) = &self.claude_dir {
            candidates.extend([
                dir.join("settings.json"),
                dir.join("plugins").join("installed_plugins.json"),
                dir.join("plugins").join("known_marketplaces.json"),
            ]);
        }
        candidates.extend(self.claude_json.clone());
        candidates.extend([
            self.dirs.config().join("tmrw.jsonc"),
            root.join(".claude").join("settings.json"),
            root.join(".claude").join("settings.local.json"),
            root.join(".tmrw").join("tmrw.jsonc"),
            root.join(".tmrw").join("tmrw.local.jsonc"),
            root.join(".mcp.json"),
        ]);
        let mut lines = Vec::new();
        let mut problems = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for path in candidates {
            if !seen.insert(path.clone()) {
                continue;
            }
            let text = match std::fs::read_to_string(&path) {
                Ok(text) => text,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                Err(error) => {
                    lines.push(format!("{}: unreadable", path.display()));
                    problems.push(format!("{} cannot be read: {error}", path.display()));
                    continue;
                }
            };
            let json = match path.extension().is_some_and(|ext| ext == "jsonc") {
                true => tmrw_config::jsonc_to_json(&text),
                false => text,
            };
            let why = match serde_json::from_str::<Value>(&json) {
                Ok(Value::Object(_)) => None,
                Ok(_) => Some("is not a JSON object".to_owned()),
                Err(error) => Some(format!("is not valid JSON: {error}")),
            };
            match why {
                None => lines.push(format!("{}: ok", path.display())),
                Some(why) => {
                    lines.push(format!("{}: invalid", path.display()));
                    problems.push(format!("{} {why}", path.display()));
                }
            }
        }
        if lines.is_empty() {
            lines.push(
                self.lang
                    .pick("Aucun fichier de réglages", "No settings file found")
                    .to_owned(),
            );
        }
        let config = Config::load(&self.cwd, self.dirs.config());
        problems.extend(config.warnings().iter().cloned());
        let errors = [
            config.account().err().map(ToString::to_string),
            config.endpoints().err().map(ToString::to_string),
            config.tool_output().err().map(ToString::to_string),
            config.context().err().map(ToString::to_string),
        ];
        for error in errors.into_iter().flatten() {
            if !problems.contains(&error) {
                problems.push(error);
            }
        }
        (lines, problems)
    }
}

/// The name a checkup gives a thing of Claude Code.
/// Whether the project at `root` is a web one: its `package.json` depends on a framework of
/// interfaces.
pub(crate) fn is_web(root: &Path) -> bool {
    const FRAMEWORKS: [&str; 8] = [
        "react",
        "next",
        "vue",
        "svelte",
        "@sveltejs/kit",
        "solid-js",
        "astro",
        "@angular/core",
    ];
    let Some(manifest) = std::fs::read_to_string(root.join("package.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
    else {
        return false;
    };
    ["dependencies", "devDependencies"].iter().any(|field| {
        manifest[field]
            .as_object()
            .is_some_and(|deps| FRAMEWORKS.iter().any(|name| deps.contains_key(*name)))
    })
}

fn thing_name(thing: CompatThing, lang: Lang) -> &'static str {
    match thing {
        CompatThing::Instructions => lang.pick(
            "Instructions (CLAUDE.md, règles, imports)",
            "Instructions (CLAUDE.md, rules, imports)",
        ),
        CompatThing::Settings => lang.pick("Réglages (settings.json)", "Settings (settings.json)"),
        CompatThing::Hooks => "Hooks",
        CompatThing::Permissions => "Permissions",
        CompatThing::Mcp => "MCP",
        CompatThing::Skills => "Skills",
        CompatThing::Agents => "Agents",
        CompatThing::Commands => lang.pick("Commandes", "Commands"),
        CompatThing::OutputStyles => lang.pick("Styles de réponse", "Output styles"),
        CompatThing::Plugins => "Plugins",
        CompatThing::Login => lang.pick("Connexion (lecture seule)", "Login (read-only)"),
        CompatThing::Global => "~/.claude.json",
        CompatThing::Language => lang.pick("Langue", "Language"),
        CompatThing::StatusLine => lang.pick("Ligne de statut", "Status line"),
        CompatThing::Keybindings => lang.pick("Raccourcis", "Keybindings"),
        CompatThing::Memory => lang.pick("Mémoire auto", "Auto memory"),
        CompatThing::Sessions => lang.pick("Conversations", "Conversations"),
        CompatThing::Cloud => lang.pick(
            "Connecteurs et skills de claude.ai",
            "claude.ai connectors and skills",
        ),
    }
}

/// Appends a section: its title, then its lines indented.
fn push(text: &mut String, title: &str, lines: &[String]) {
    text.push_str(title);
    text.push('\n');
    for line in lines {
        text.push_str("  ");
        text.push_str(line);
        text.push('\n');
    }
}

/// Writes the report of `machine`; returns 1 when it shows problems.
pub fn tell(
    machine: &Machine,
    tuning: &Tuning,
    lang: Lang,
    out: &mut impl Write,
    err: &mut impl Write,
) -> i32 {
    let report = Report::new(machine, tuning, lang);
    if let Err(error) = write!(out, "{}", report.render()) {
        let _ = writeln!(err, "Error: cannot write: {error}");
        return 1;
    }
    i32::from(!report.problems().is_empty())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use tmrw_config::{Disk, Gpu, Memory, Role, Tool};

    use super::*;

    fn fake() -> Machine {
        Machine::new(
            12,
            Some(Memory::new(32_100, 20_000)),
            Some(Gpu::new("RTX 4070", Some(12_288))),
            Some(Disk::new(PathBuf::from("/srv/tmrw"), 1_000_000, 80_000)),
            vec![
                Tool::found("git", Role::Required, Some("2.45.1".into())),
                Tool::found("bwrap", Role::Required, Some("0.9.0".into())),
                Tool::missing("rg", Role::Optional),
                Tool::found("ollama", Role::Optional, Some("0.3.12".into())),
            ],
        )
    }

    #[test]
    fn a_healthy_machine_is_told_in_full_and_exits_zero() {
        let machine = fake();
        let tuning = Tuning::automatic(&machine);
        let (mut out, mut err) = (Vec::new(), Vec::new());

        let code = tell(&machine, &tuning, Lang::En, &mut out, &mut err);

        let text = String::from_utf8(out).unwrap();
        assert_eq!(code, 0, "{text}");
        assert!(err.is_empty());
        let expected = "\
Detected machine
  CPU: 12 cores
  Memory: 31.3 GiB of which 19.5 GiB available
  GPU: RTX 4070, 12.0 GiB VRAM
  Data disk (/srv/tmrw): 78.1 GiB free of 976.6 GiB
  git: 2.45.1
  bwrap: 0.9.0
  rg: missing
  ollama: 0.3.12
Resolved values
  Concurrent subagents: 16
  Worker threads: 4
  Memory reserve: 3.1 GiB
  Recommended local model: qwen2.5-coder:7b
  Disk alert: 5.0 GiB
";
        assert_eq!(text, expected);
    }

    #[test]
    fn a_missing_sandbox_and_a_full_disk_are_problems_and_exit_one() {
        let machine = Machine::new(
            4,
            Some(Memory::new(8_000, 6_000)),
            None,
            Some(Disk::new(PathBuf::from("/srv/tmrw"), 100_000, 200)),
            vec![
                Tool::found("git", Role::Required, None),
                Tool::missing("bwrap", Role::Required),
            ],
        );
        let tuning = Tuning::automatic(&machine);
        let (mut out, mut err) = (Vec::new(), Vec::new());

        let code = tell(&machine, &tuning, Lang::Fr, &mut out, &mut err);

        let text = String::from_utf8(out).unwrap();
        assert_eq!(code, 1);
        let problems = text.split("Problèmes\n").nth(1).expect("a section");
        assert!(problems.contains("bwrap est introuvable"), "{problems}");
        assert!(problems.contains("Disque presque plein : 200 Mo libres"));
        assert!(text.contains("git: présent"), "{text}");
    }

    #[test]
    fn a_project_is_a_web_one_when_it_depends_on_a_framework_of_interfaces() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!is_web(dir.path()));
        std::fs::write(
            dir.path().join("package.json"),
            r#"{"devDependencies":{"typescript":"5"}}"#,
        )
        .unwrap();
        assert!(!is_web(dir.path()));
        std::fs::write(
            dir.path().join("package.json"),
            r#"{"dependencies":{"next":"15"}}"#,
        )
        .unwrap();
        assert!(is_web(dir.path()));
    }
}
