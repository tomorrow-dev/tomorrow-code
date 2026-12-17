//! The web server of the daemon (spec 2-web § 1): `tmrw-web` bound on 127.0.0.1, on the port of
//! `web.port`, with a backend on the daemon's sessions. The Vue lists the sessions of [`Jobs`] and
//! follows their cards; a session page projects the events its worker sends over the control
//! channel, from the moment the daemon hears them.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use tmrw_core::SessionId;
use tmrw_web::{
    Backend, DEFAULT_PORT, Devices, Follow, Rejected, SessionIdentity, SessionProjection,
    Terminals, WebServer, WebSettings,
};
use tmrw_web_types::{
    Autonomy, Change, Command, Decision, DecisionKind, Delta, Detail, DetailChange, DetailDelta,
    Host, PeriodId, PeriodSummary, PermissionMode, Phrase, Project, Question, QuietHours, Reply,
    Routine, Session, SessionDetail, SessionState, Settings, Signal, Snapshot, TicketSource,
};
use tokio::sync::broadcast;
use tokio::task::JoinHandle;

use super::jobs::{Card, JobState, Jobs, Launch};
use super::protocol::RpcError;
use super::routines::Routines;
use super::terminals::TerminalHost;
use super::work::Work;

/// Deltas of the Vue kept for a client that comes back with its `seq`.
const KEPT: usize = 512;
/// How long a decision put aside stays out of the page.
const SNOOZE: std::time::Duration = std::time::Duration::from_secs(3600);
/// Room of the live feeds; a client further behind starts over from a snapshot.
const LIVE: usize = 1024;
/// How long the pieces of a streaming block gather before they go to the pages: the beat of the
/// terminal (about 30 frames a second), now that a beat sends only what was added.
const HOLD: std::time::Duration = std::time::Duration::from_millis(33);
/// A client with more than this waiting on its connection cannot keep up: the pieces go out one
/// beat in [`SLOW_STRIDE`] until the backlogs are gone.
const SLOW_BACKLOG: usize = 8 * 1024;
const SLOW_STRIDE: u32 = 4;
/// The name of the web in the daemon's visits, and the length of a day in seconds.
const WEB_CLIENT: &str = "web";
const DAY: i64 = 86_400;
/// The most items of each list of the evening summary.
const EVENING_LISTED: usize = 8;
/// The most settled decisions the bell lists, grouped by ticket.
const DECIDED_LISTED: usize = 30;
/// The settled decisions read for the summary before they are narrowed to a project.
const EVENING_READ: usize = 200;
/// How often the Vue reads again the sessions this machine started on hosts.
const AWAY_BEAT: std::time::Duration = std::time::Duration::from_secs(10);
/// How often the index of the other tools' sessions may be read again, when their files moved.
const EXTERNAL_BEAT: std::time::Duration = std::time::Duration::from_secs(10);
/// Items of the feed a period shows.
const FEED: u32 = 7;

/// The port, open and answering 503 "starting" while the daemon loads the rest.
pub struct Opened {
    settings: WebSettings,
    dirs: tmrw_config::Dirs,
    cwd: PathBuf,
    door: tmrw_web::Door,
    /// Ends the server when dropped: the task of [`start`] owns it.
    stop: tokio::sync::oneshot::Sender<()>,
    serve: JoinHandle<std::io::Result<()>>,
}

/// Binds the port and serves at once, before anything is loaded; the reason when the port is
/// taken or the user file is invalid, which the log also says.
pub async fn open(log: &(dyn Fn(&str) + Sync)) -> Result<Opened, String> {
    let dirs = tmrw_config::Dirs::from_env().map_err(|error| error.to_string())?;
    let cwd = std::env::current_dir().unwrap_or_default();
    let settings = match tmrw_config::Config::load(&cwd, dirs.config()).web() {
        Ok(web) => WebSettings::new(web.port.unwrap_or(DEFAULT_PORT), web.allowed_hosts),
        Err(error) => {
            log(&format!("[web] not started: {error}"));
            return Err(error.to_string());
        }
    };
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let (door, serve) = match WebServer::open(&settings, async move {
        let _ = stopped.await;
    })
    .await
    {
        Ok(opened) => opened,
        Err(error) => {
            log(&format!("[web] not started: {error}"));
            return Err(error.to_string());
        }
    };
    log(&format!(
        "[web] listening on http://{} (starting)",
        door.local_addr()
    ));
    Ok(Opened {
        settings,
        dirs,
        cwd,
        door,
        stop,
        serve,
    })
}

/// Puts the routes on the open port and starts the tasks that follow the cards; the reason
/// `opened` carries when the port could not be opened.
pub async fn start(
    opened: Result<Opened, String>,
    jobs: Arc<Jobs>,
    routines: Arc<Routines>,
    work: Arc<Work>,
    journal: Option<PathBuf>,
    log: impl Fn(&str) + Send + Sync + 'static,
) -> Result<Vec<JoinHandle<()>>, String> {
    let Opened {
        settings,
        dirs,
        cwd,
        door,
        stop,
        serve,
    } = opened?;
    let backend = Arc::new(DaemonBackend::new(
        jobs,
        routines,
        work,
        dirs.data(),
        journal,
        DaemonWorkspace::start(cwd, dirs.clone(), std::env::vars().collect()),
    ));
    door.finish(&settings, backend.clone(), Devices::new(dirs.data()))
        .await;
    log(&format!("[web] ready on http://{}", door.local_addr()));
    let port = settings.port();
    let follow = tokio::spawn(backend.clone().follow_cards());
    let news = tokio::spawn(backend.clone().follow_news());
    let _inbox = tokio::spawn(backend.clone().follow_inbox());
    let _external = tokio::spawn(backend.clone().follow_external());
    let log = Arc::new(log);
    let retry_log = Arc::clone(&log);
    let _tailnet = tokio::spawn(super::tailnet::retry(dirs.clone(), port, move |line| {
        retry_log(line);
    }));
    let serve = tokio::spawn(async move {
        let _stop = stop;
        if let Ok(Err(error)) = serve.await {
            log(&format!("[web] stopped: {error}"));
        }
    });
    Ok(vec![follow, news, serve])
}

/// The backend of the server on the daemon's sessions.
struct DaemonBackend {
    jobs: Arc<Jobs>,
    routines: Arc<Routines>,
    /// The tickets journaled by the projects, for the summaries of the periods.
    work: Arc<Work>,
    terminals: Arc<TerminalHost>,
    data: PathBuf,
    /// Where `Artifact` keeps its pages; `None` without a journal.
    shelf: Option<Arc<dyn tmrw_tools::ArtifactShelf>>,
    vue: Mutex<Vue>,
    live: broadcast::Sender<Delta>,
    /// The feed of a page read once (finished, away, a teammate's): nothing is ever sent on it.
    quiet: broadcast::Sender<DetailDelta>,
    /// The pages of the sessions heard since the daemon started.
    pages: Mutex<HashMap<String, Page>>,
    /// The sessions waiting for a place of agent.
    queue: super::queue::SessionQueue,
    /// The inbox of the journal: what the sessions parked (budgets, escalations, notices), shown
    /// as decisions of the Vue and settled from the page.
    inbox: Option<tmrw_core::Inbox>,
    /// The sessions of the other tools (Claude Code, opencode), read-only.
    external: Mutex<crate::external::ExternalIndex>,
    /// What `/api/v1` reads of the daemon's directory, its MCP servers watched and restarted.
    workspace: Option<DaemonWorkspace>,
    /// The home folders the person trusted from the web for their next session only.
    trusted_once: Mutex<std::collections::BTreeSet<PathBuf>>,
    /// The reviews of the Journal computed lately.
    reviews: super::journal_page::Reviews,
}

/// The workspace of the daemon with the MCP servers it keeps, which live as long as it.
struct DaemonWorkspace {
    read: Arc<tmrw_web::Workspace>,
    /// `None` when the MCP configuration cannot be read: the rest of the workspace still answers.
    _mcp: Option<tmrw_mcp::Manager>,
}

impl DaemonWorkspace {
    /// The user's servers and those of `cwd`, connected in the background. Needs a Tokio runtime.
    fn start(cwd: PathBuf, dirs: tmrw_config::Dirs, env: HashMap<String, String>) -> Option<Self> {
        let mcp = tmrw_mcp::Manager::launch(tmrw_mcp::Settings::new(cwd.clone(), env)).ok();
        let user_roots = std::iter::once(dirs.config().to_path_buf())
            .chain(
                std::env::home_dir()
                    .into_iter()
                    .flat_map(|home| [home.join(".agents"), home.join(".claude")]),
            )
            .collect();
        let mut read = tmrw_web::Workspace::new(cwd, dirs, user_roots);
        if let Some(mcp) = &mcp {
            read = read.with_mcp(mcp.control());
        }
        Some(Self {
            read: Arc::new(read),
            _mcp: mcp,
        })
    }
}

/// A session page: its projection, the deltas kept for a client that comes back, the live feed.
struct Page {
    projection: SessionProjection,
    kept: VecDeque<DetailDelta>,
    live: broadcast::Sender<DetailDelta>,
    /// The session of a workflow (an item of the pilot), whose phases the page follows, and when
    /// it last looked.
    workflow: Option<(String, std::time::Instant)>,
}

impl Page {
    /// How often the page of a workflow looks for the phase that runs.
    const PHASE_EVERY: std::time::Duration = std::time::Duration::from_secs(3);

    /// A live page numbers its deltas from the clock (µs): built again after lost news, its
    /// numbers stay above those of the page it replaces, so a client that comes back is told to
    /// take a snapshot instead of resuming on deltas of another history.
    fn new(card: &Card, journal: &Path) -> Self {
        let mut projection = page(card, journal);
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_micros() as u64);
        projection.number_from(now);
        let mut page = Self::new_from(projection);
        if card.args.iter().any(|arg| arg == "workflow") {
            page.workflow = Some((
                card.id.clone(),
                std::time::Instant::now() - Self::PHASE_EVERY,
            ));
        }
        page
    }

    fn new_from(projection: SessionProjection) -> Self {
        Self {
            projection,
            kept: VecDeque::new(),
            live: broadcast::channel(LIVE).0,
            workflow: None,
        }
    }

    /// The phase its workflow runs, read from the journal at most every few seconds: the last
    /// session it launched, titled after its phase.
    fn follow_phase(&mut self, journal: &Path) {
        let Some((id, checked)) = &mut self.workflow else {
            return;
        };
        if checked.elapsed() < Self::PHASE_EVERY {
            return;
        }
        *checked = std::time::Instant::now();
        let Ok(store) = tmrw_store::Journal::open(journal) else {
            return;
        };
        let Some((child, started)) = store.last_child(id).ok().flatten() else {
            return;
        };
        let Some(name) = store
            .title(&child, tmrw_store::TitleKind::Custom)
            .ok()
            .flatten()
        else {
            return;
        };
        let phase = tmrw_web_types::PulsePhase {
            name,
            session: child,
        };
        let deltas = self.projection.phase(phase, (started / 1000) as u64);
        self.take(deltas);
    }

    fn take(&mut self, deltas: Vec<DetailDelta>) {
        for delta in deltas {
            if self.kept.len() == KEPT {
                self.kept.pop_front();
            }
            self.kept.push_back(delta.clone());
            let _ = self.live.send(delta);
        }
    }

    /// The deltas after `since`, then the live feed; `Lost` when some left the window.
    fn follow(&self, since: Option<u64>) -> Follow<DetailDelta> {
        let live = self.live.subscribe();
        let seq = self.projection.seq();
        let Some(since) = since.filter(|since| *since != seq) else {
            return Follow::From {
                missed: Vec::new(),
                live,
            };
        };
        let oldest = self.kept.front().map_or(seq + 1, |delta| delta.seq);
        if since > seq || oldest > since + 1 {
            return Follow::Lost;
        }
        Follow::From {
            missed: self
                .kept
                .iter()
                .filter(|delta| delta.seq > since)
                .cloned()
                .collect(),
            live,
        }
    }
}

impl DaemonBackend {
    fn new(
        jobs: Arc<Jobs>,
        routines: Arc<Routines>,
        work: Arc<Work>,
        data: &Path,
        journal: Option<PathBuf>,
        workspace: Option<DaemonWorkspace>,
    ) -> Self {
        let inbox = journal
            .as_ref()
            .and_then(|journal| tmrw_store::Writer::start(journal).ok())
            .map(|writer| tmrw_core::Inbox::new(Arc::new(writer)));
        Self {
            jobs,
            routines,
            work,
            terminals: Arc::new(TerminalHost::new()),
            data: data.to_owned(),
            shelf: journal.map(|journal| {
                Arc::new(crate::artifacts::JournalShelf::new(journal, String::new()))
                    as Arc<dyn tmrw_tools::ArtifactShelf>
            }),
            inbox,
            vue: Mutex::new(Vue::default()),
            live: broadcast::channel(LIVE).0,
            quiet: broadcast::channel(1).0,
            pages: Mutex::default(),
            queue: super::queue::SessionQueue::default(),
            external: Mutex::new(crate::external::ExternalIndex::from_env(
                &std::env::current_dir().unwrap_or_default(),
            )),
            workspace,
            trusted_once: Mutex::default(),
            reviews: super::journal_page::Reviews::default(),
        }
    }

    /// The sessions that take a place of agent: those that start, work or wait for an answer.
    fn running(&self) -> usize {
        self.jobs
            .list()
            .iter()
            .filter(|card| {
                matches!(
                    card.state,
                    JobState::Starting | JobState::Working | JobState::Waiting
                )
            })
            .count()
    }

    /// The folders the sessions running are in.
    fn running_cwds(&self) -> Vec<PathBuf> {
        self.jobs
            .list()
            .into_iter()
            .filter(|card| {
                matches!(
                    card.state,
                    JobState::Starting | JobState::Working | JobState::Waiting
                )
            })
            .map(|card| card.cwd)
            .collect()
    }

    /// Whether the project or the group of `project` has a place left for one more session.
    fn share_has_room(&self, project: &Path) -> bool {
        share_of(&self.data, project)
            .is_none_or(|share| share.has_room(self.running_cwds().iter().map(PathBuf::as_path)))
    }

    /// Starts the sessions of the queue while places are free.
    fn drain(&self) {
        // The places are counted once for the whole pass: the sessions it starts do not show in
        // the load yet.
        let cap = session_cap(self.running());
        while let Some(queued) = self.queue.next(self.running(), cap, |queued| {
            self.share_has_room(Path::new(&queued.project))
        }) {
            if let Err(error) = self.launch(queued) {
                tracing::warn!("a queued session did not start: {error}");
            }
        }
    }

    /// The person takes the third rung of an escalation: the ticket's next session runs on the
    /// strong model and reads the brief with what the person added; without a ticket, the
    /// session itself starts again on that model and is told.
    async fn hand_off(
        &self,
        entry: &tmrw_core::InboxEntry,
        note: Option<&str>,
    ) -> Result<(), Rejected> {
        let question = &entry.question;
        let model = question["model"].as_str().map(str::to_owned);
        let mut text = question["brief"].as_str().unwrap_or_default().to_owned();
        if let Some(note) = note.filter(|note| !note.trim().is_empty()) {
            text.push_str(&format!("\nThe person adds: {note}\n"));
        }
        if let Some(ticket) = question["ticket"].as_str() {
            return super::consignes::Consignes::new(&self.data)
                .put(ticket, super::consignes::Consigne { model, text })
                .map_err(Rejected::new);
        }
        let session = &entry.session.0;
        if let Some(model) = model {
            self.jobs
                .relaunch_with(
                    session,
                    std::env::current_exe().unwrap_or_default(),
                    "model",
                    &model,
                )
                .await
                .map_err(refused)?;
        }
        self.jobs.reply(session, &text).await.map_err(refused)
    }

    /// Settles the plan B decision `entry` and every other one still pending with the option the
    /// person picked, then moves each parked session where the answer says: the API key account,
    /// or the model of another provider, which takes the conversation over compacted.
    async fn plan_b(
        &self,
        inbox: &tmrw_core::Inbox,
        entry: &tmrw_core::InboxEntry,
        picked: Option<&str>,
    ) -> Result<(), Rejected> {
        let answer = super::plan_b::answer(&entry.question, entry.recommendation.as_ref(), picked);
        let journal = self.data.join("journal.db");
        let pending = tokio::task::spawn_blocking(move || {
            tmrw_store::Journal::open(journal)
                .and_then(|journal| journal.inbox_pending(0, INBOX_SHOWN))
                .map(|page| page.entries)
                .unwrap_or_default()
        })
        .await
        .unwrap_or_default();
        let mut parked: Vec<tmrw_core::InboxEntry> = pending
            .into_iter()
            .filter(|other| other.kind == tmrw_core::InboxKind::PlanB && other.id != entry.id)
            .collect();
        parked.insert(0, entry.clone());
        let key = super::plan_b::api_key_account();
        for decision in parked {
            let notice = tmrw_core::plan_b_notice(&decision.id, Some(&answer));
            let session = decision.session.0.clone();
            match super::plan_b::switch(&answer, key.as_deref(), &notice) {
                Some(switch) => {
                    inbox
                        .settle(&decision.id, answer.clone(), tmrw_core::SettledBy::Person)
                        .await
                        .map_err(Rejected::new)?;
                    if self
                        .jobs
                        .relaunch_with(
                            &session,
                            std::env::current_exe().unwrap_or_default(),
                            switch.flag,
                            &switch.value,
                        )
                        .await
                        .is_ok()
                    {
                        for text in &switch.typed {
                            let _ = self.jobs.reply(&session, text).await;
                        }
                    }
                }
                None => {
                    let decide = tmrw_core::Command::Decide {
                        id: decision.id.clone(),
                        answer: answer.clone(),
                    };
                    if !self.jobs.command(&session, &decide) {
                        inbox
                            .settle(&decision.id, answer.clone(), tmrw_core::SettledBy::Person)
                            .await
                            .map_err(Rejected::new)?;
                    }
                }
            }
            let deltas = self
                .vue()
                .decide_one_less(&format!("{INBOX}/{}", decision.id));
            for delta in deltas {
                let _ = self.live.send(delta);
            }
        }
        Ok(())
    }

    /// Puts the entries the inbox holds in the Vue, until the daemon ends.
    async fn follow_inbox(self: Arc<Self>) {
        let mut moved = self.clone().watch_pilot();
        loop {
            let journal = self.data.join("journal.db");
            let read = tokio::task::spawn_blocking(move || {
                tmrw_store::Journal::open(journal)
                    .and_then(|journal| all_pending(&journal))
                    .map_err(|error| error.to_string())
            })
            .await
            .map_err(|error| error.to_string())
            .and_then(|read| read);
            // A journal busy with the sessions' writes reads as nothing: the queue keeps what it
            // shows until the next read, instead of emptying and filling again (the queue blinked).
            match read {
                Ok(entries) => {
                    let decisions = group_framing(
                        entries
                            .iter()
                            .filter(|entry| blocks(entry))
                            .filter_map(|entry| {
                                inbox_decision(entry).map(|decision| (entry, decision))
                            })
                            .collect(),
                    );
                    let deltas = self.vue().decide(INBOX, decisions);
                    for delta in deltas {
                        let _ = self.live.send(delta);
                    }
                }
                Err(error) => tracing::warn!("inbox not read, kept as it was: {error}"),
            }
            // A move of the pilot's state reads it again at once and tells the pages that show
            // tickets; without one, the read comes back every few seconds all the same.
            match tokio::time::timeout(INBOX_EVERY, moved.changed()).await {
                Ok(Ok(())) => {
                    let deltas = self.vue().backlog_changed();
                    for delta in deltas {
                        let _ = self.live.send(delta);
                    }
                }
                Ok(Err(_)) => tokio::time::sleep(INBOX_EVERY).await,
                Err(_) => {}
            }
        }
    }

    /// Looks at the pilot's state in the journal and at the backlog files of the projects every
    /// [`WATCH_EVERY`], on a thread of its own that keeps the journal open: the receiver changes
    /// on each move (plan B7: a change shows in the page in less than a second).
    fn watch_pilot(self: Arc<Self>) -> tokio::sync::watch::Receiver<()> {
        let (moved, receiver) = tokio::sync::watch::channel(());
        let path = self.data.join("journal.db");
        let spawned = std::thread::Builder::new()
            .name("tmrw-web-watch".into())
            .spawn(move || {
                let (mut journal, mut last) = (None, None);
                while !moved.is_closed() {
                    if journal.is_none() {
                        journal = tmrw_store::Journal::open(&path).ok();
                    }
                    let pilot = journal.as_ref().and_then(|j| j.pilot_stamp().ok());
                    if pilot.is_none() {
                        journal = None;
                    }
                    // The projects of the daemon too: one with no session yet shows tickets.
                    let mut roots: Vec<String> = self.vue().projects.keys().cloned().collect();
                    roots.extend(self.piloted_roots());
                    roots.sort();
                    roots.dedup();
                    let now = (pilot, backlog_stamp(&roots));
                    if last.as_ref().is_some_and(|last| *last != now) {
                        moved.send_replace(());
                    }
                    last = Some(now);
                    std::thread::sleep(WATCH_EVERY);
                }
            });
        if let Err(error) = spawned {
            tracing::warn!("the pilot's state is not watched, read every few seconds: {error}");
        }
        receiver
    }

    /// Settles the entry `id` of the inbox with the choice and the note of the person.
    async fn settle(
        &self,
        id: &str,
        choice: Option<String>,
        note: Option<String>,
    ) -> Result<(), Rejected> {
        let inbox = self
            .inbox
            .as_ref()
            .ok_or_else(|| Rejected::new("the daemon has no journal for its inbox"))?;
        let journal = self.data.join("journal.db");
        let wanted = id.to_owned();
        let entry = tokio::task::spawn_blocking(move || {
            tmrw_store::Journal::open(journal).and_then(|journal| journal.inbox_entry(&wanted))
        })
        .await
        .ok()
        .and_then(Result::ok)
        .flatten()
        .ok_or_else(|| Rejected::new("no such decision"))?;
        if entry.state != tmrw_core::InboxState::Pending {
            if !settled_alike(&entry, choice.as_deref(), note.as_deref()) {
                return Err(Rejected::new("the decision was already settled"));
            }
            let deltas = self.vue().decide_one_less(&format!("{INBOX}/{id}"));
            for delta in deltas {
                let _ = self.live.send(delta);
            }
            return Ok(());
        }
        if entry.kind == tmrw_core::InboxKind::Escalation && choice.as_deref() != Some(LEAVE) {
            self.hand_off(&entry, note.as_deref()).await?;
        }
        if entry.kind == tmrw_core::InboxKind::PlanB {
            return self.plan_b(inbox, &entry, choice.as_deref()).await;
        }
        // A task that failed: Retry starts its session again where it stopped.
        if entry.kind == tmrw_core::InboxKind::Notice
            && choice.as_deref()
                == Some(String::from(tmrw_web_types::Phrase::new("daemon.retry")).as_str())
            && let Some(session) = entry.question["retry"].as_str()
        {
            let _ = self
                .jobs
                .respawn(session, std::env::current_exe().unwrap_or_default())
                .await;
        }
        // A skill kept by itself: Undo deletes it.
        if entry.kind == tmrw_core::InboxKind::Notice
            && choice.as_deref()
                == Some(String::from(tmrw_web_types::Phrase::new("daemon.undo")).as_str())
            && let Some(name) = entry.question["undo_skill"].as_str()
        {
            let _ = crate::skills_proposed::forget(Path::new(&entry.project), name);
        }
        // A failed pull request of a set: once answered, the set reads it again and merges.
        if let Some(ticket) = entry.question["pr_set"].as_str() {
            let sets = super::pr_set::PrSets::new(&self.data);
            if let Some(mut set) = sets.get(ticket) {
                set.retry();
                sets.put(&set);
            }
        }
        let answer = inbox_answer(&entry, choice, note.clone());
        // A session that runs here settles it itself and gets the answer back.
        let decide = tmrw_core::Command::Decide {
            id: id.to_owned(),
            answer: answer.clone(),
        };
        if session_settles(&entry) && self.jobs.command(&entry.session.0, &decide) {
            let deltas = self.vue().decide_one_less(&format!("{INBOX}/{id}"));
            for delta in deltas {
                let _ = self.live.send(delta);
            }
            return Ok(());
        }
        match inbox.settle(id, answer, tmrw_core::SettledBy::Person).await {
            Ok(Some(_)) => {
                if is_pilot_framing(&entry) && self.heads_group(&entry).await {
                    self.settle_siblings(inbox, &entry, note.as_deref()).await;
                }
                if super::work::asks_a_write(&entry) {
                    self.work.sync(Some(Path::new(&entry.project)));
                }
                let deltas = self.vue().decide_one_less(&format!("{INBOX}/{id}"));
                for delta in deltas {
                    let _ = self.live.send(delta);
                }
                Ok(())
            }
            Ok(None) => Err(Rejected::new("the decision was already settled")),
            Err(error) => Err(Rejected::new(error)),
        }
    }

    /// Whether `entry` is the first framing question that waits of its project, the one the
    /// decision of the queue carries: a question answered by itself, before it, settles no other.
    async fn heads_group(&self, entry: &tmrw_core::InboxEntry) -> bool {
        let journal = self.data.join("journal.db");
        let (id, project) = (entry.id.clone(), entry.project.clone());
        tokio::task::spawn_blocking(move || {
            tmrw_store::Journal::open(journal)
                .and_then(|journal| journal.inbox_pending(0, 200))
                .map(|page| page.entries)
                .unwrap_or_default()
                .iter()
                .all(|other| other.id == id || other.project != project || !is_pilot_framing(other))
        })
        .await
        .unwrap_or(true)
    }

    /// The other framing questions of the project, gathered with `entry` in one decision of the
    /// queue, answered with it: each takes its own recommendation, or the note written.
    async fn settle_siblings(
        &self,
        inbox: &tmrw_core::Inbox,
        entry: &tmrw_core::InboxEntry,
        note: Option<&str>,
    ) {
        let journal = self.data.join("journal.db");
        let pending = tokio::task::spawn_blocking(move || {
            tmrw_store::Journal::open(journal)
                .and_then(|journal| journal.inbox_pending(0, 200))
                .map(|page| page.entries)
                .unwrap_or_default()
        })
        .await
        .unwrap_or_default();
        for other in pending {
            if other.id == entry.id || other.project != entry.project || !is_pilot_framing(&other) {
                continue;
            }
            let answer = inbox_answer(&other, None, note.map(str::to_owned));
            if let Ok(Some(_)) = inbox
                .settle(&other.id, answer, tmrw_core::SettledBy::Person)
                .await
            {
                for delta in self.vue().decide_one_less(&format!("{INBOX}/{}", other.id)) {
                    let _ = self.live.send(delta);
                }
            }
        }
    }

    /// Today, since the previous visit of the web (after an absence), the week and the month:
    /// what the tickets delivered there, from the work's digest.
    fn periods(&self) -> Vec<PeriodSummary> {
        let now = jiff::Timestamp::now().to_zoned_datetime(jiff::tz::TimeZone::system());
        let to = now.timestamp().as_second();
        let midnight = now
            .start_of_day()
            .map_or(to - to % DAY, |day| day.timestamp().as_second());
        let visit = self.work.visit(WEB_CLIENT).map(|ms| ms / 1000);
        let journal = tmrw_store::Journal::open(self.data.join("journal.db")).ok();
        [
            Some((PeriodId::Today, midnight)),
            visit.map(|from| (PeriodId::SinceVisit, from)),
            Some((PeriodId::Week, to - 7 * DAY)),
            Some((PeriodId::Month, to - 30 * DAY)),
        ]
        .into_iter()
        .flatten()
        .map(|(id, from)| {
            let digest = self.work.digest(from * 1000);
            // The items of the tracked backlog leave no ticket transition: the pilot's own
            // journal of deliveries counts them.
            let piloted = super::productivity::Productivity::new(&self.data)
                .summary(from, to)
                .delivered as u64;
            let delivered = digest["delivered"].as_u64().unwrap_or(0).max(piloted);
            let cost = journal
                .as_ref()
                .and_then(|journal| journal.cost_since(from * 1000).ok())
                .unwrap_or_default();
            PeriodSummary {
                id,
                from,
                to,
                delivered: u32::try_from(delivered).unwrap_or(u32::MAX),
                repaired: 0,
                quota_pct: 0,
                agent_secs: 0,
                delivered_trend: Vec::new(),
                agents_trend: Vec::new(),
                quota_trend: Vec::new(),
                feed_len: FEED,
                cost_micro_usd: cost.cost_micro_usd,
                cache_hit_pct: cost
                    .cache_hit_rate()
                    .map(|rate| (rate * 100.0).round() as u32),
            }
        })
        .collect()
    }

    fn pages(&self) -> MutexGuard<'_, HashMap<String, Page>> {
        self.pages.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Projects what the sessions do on their pages, until the daemon ends. A feed that lagged
    /// goes on from the next news it holds: only the pages of the sessions whose news were lost
    /// start over (their clients take a snapshot), all of them when that is no longer known.
    async fn follow_news(self: Arc<Self>) {
        let mut news = self.jobs.follow_news();
        let mut beat = tokio::time::interval(HOLD);
        beat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut heard = None;
        let mut lagged = false;
        let mut beats = 0u32;
        let mut stride = 1;
        loop {
            let holding = self.pages().values().any(|page| page.projection.holding());
            tokio::select! {
                received = news.recv() => match received {
                    Ok(item) => {
                        if std::mem::take(&mut lagged) {
                            self.lost(heard, item.seq);
                        }
                        heard = Some(item.seq);
                        self.hear(&item.item);
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => lagged = true,
                    Err(broadcast::error::RecvError::Closed) => return,
                },
                _ = beat.tick(), if holding => {
                    beats += 1;
                    if beats >= stride {
                        beats = 0;
                        stride = if tmrw_web::take_backlog_peak() > SLOW_BACKLOG { SLOW_STRIDE } else { 1 };
                        self.flush();
                    }
                }
            }
        }
    }

    /// Starts over the pages that missed news between `heard` and `next`.
    fn lost(&self, heard: Option<u64>, next: u64) {
        match heard.and_then(|heard| self.jobs.lost_news(heard, next)) {
            Some(sessions) => self.pages().retain(|id, _| !sessions.contains(id.as_str())),
            None => self.pages().clear(),
        }
    }

    /// Sends the streaming blocks the pages held since the last beat.
    fn flush(&self) {
        let journal = self.data.join("journal.db");
        for page in self.pages().values_mut() {
            page.follow_phase(&journal);
            let deltas = page.projection.flush();
            for _ in &deltas {
                tmrw_provider::probe::mark(tmrw_provider::probe::Stage::Flush, 0);
            }
            page.take(deltas);
        }
    }

    fn hear(&self, item: &serde_json::Value) {
        let Some(id) = item["id"].as_str() else {
            return;
        };
        let mut pages = self.pages();
        let page = match pages.get_mut(id) {
            Some(page) => page,
            None => {
                let Some(card) = self.card(id) else {
                    return;
                };
                pages
                    .entry(id.to_owned())
                    .or_insert_with(|| Page::new(&card, &self.data.join("journal.db")))
            }
        };
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_secs());
        if let Some(text) = item["prompt"].as_str() {
            page.projection.submitted(text.to_owned(), now as i64);
        } else if let Ok(event) = serde_json::from_value::<tmrw_core::Event>(item["event"].clone())
        {
            self.work.heard(id, &event);
            if matches!(event, tmrw_core::Event::TurnStarted { .. }) {
                page.projection.whole_answers(complete_answers());
            }
            if let tmrw_core::Event::TextDelta { text, .. } = &event {
                tmrw_provider::probe::mark(tmrw_provider::probe::Stage::Heard, text.len());
            }
            let deltas = page.projection.apply(&event, now);
            if deltas.is_empty() {
                return;
            }
            let running = deltas.iter().rev().find_map(|delta| match &delta.change {
                DetailChange::TasksSet { tasks } => Some(
                    tasks
                        .iter()
                        .filter(|task| task.ended_at.is_none())
                        .cloned()
                        .collect::<Vec<_>>(),
                ),
                _ => None,
            });
            page.take(deltas);
            let decisions = decisions(id, &page.projection, now as i64);
            drop(pages);
            let mut deltas = self.vue().decide(id, decisions);
            if let Some(running) = running {
                deltas.extend(self.vue().ran(id, running));
            }
            if let Some(doing) = tmrw_web::doing_of(&event, now) {
                deltas.extend(self.vue().did(id, doing));
            }
            if let tmrw_core::Event::Progress { progress, .. } = &event {
                let root = self.card(id).map(|card| card.cwd).unwrap_or_default();
                let line =
                    tmrw_web_types::ProgressLine::of(progress).or_next(|| backlog_next(&root));
                deltas.extend(self.vue().progressed(id, line));
            }
            if let tmrw_core::Event::SkillsChanged { added, removed, .. } = &event {
                deltas.extend(self.vue().skills_changed(added, removed));
            }
            if let tmrw_core::Event::SandboxChanged { mode, .. } = &event {
                deltas.extend(self.vue().sandbox_changed(mode));
            }
            for delta in deltas {
                let _ = self.live.send(delta);
            }
        }
    }

    /// Answers the request a decision of the Vue stands for, in its session.
    fn resolve(
        &self,
        id: &str,
        choice: Option<String>,
        note: Option<String>,
        edited: Option<String>,
    ) -> Result<(), Rejected> {
        let (session, request) = id
            .split_once('/')
            .ok_or_else(|| Rejected::new("no such decision"))?;
        let answer = {
            let pages = self.pages();
            let page = pages
                .get(session)
                .ok_or_else(|| Rejected::new("no such decision"))?;
            if let Some(ask) = page.projection.asks().iter().find(|ask| ask.id == request) {
                let replies = ask
                    .questions
                    .iter()
                    .filter_map(|question| {
                        let picked = choice
                            .clone()
                            .or_else(|| question.options.first().map(|o| o.label.clone()))?;
                        Some((
                            question.question.clone(),
                            tmrw_tools::Reply::Picked(vec![picked]),
                        ))
                    })
                    .collect();
                tmrw_tools::Answer::Replied {
                    replies,
                    notes: std::collections::BTreeMap::new(),
                }
            } else if page
                .projection
                .permissions()
                .iter()
                .any(|p| p.id == request)
            {
                permission_answer(choice, note, edited, page.projection.proposal(request))
            } else {
                return Err(Rejected::new("the decision was already settled"));
            }
        };
        let command = tmrw_core::Command::Permission {
            id: request.to_owned(),
            answer,
        };
        if self.jobs.command(session, &command) {
            Ok(())
        } else {
            Err(self.unattached(session))
        }
    }

    /// When the prompt `back` of `session` was sent (1 is the last), from the journal.
    fn rewind_since(&self, session: &str, back: usize) -> Option<i64> {
        let times = tmrw_store::Journal::open(self.data.join("journal.db"))
            .and_then(|journal| journal.prompt_times(session))
            .ok()?;
        prompt_time(&times, back)
    }

    /// Why an action cannot reach the session `id`, which no worker runs: what to do instead.
    fn unattached(&self, id: &str) -> Rejected {
        Rejected::new(match self.card(id) {
            Some(_) => {
                "this session is not running: send it a message to start it again, then retry"
            }
            None => {
                "this session runs in a terminal the daemon does not reach: act on it from that \
                 terminal"
            }
        })
    }

    fn vue(&self) -> MutexGuard<'_, Vue> {
        self.vue.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn external_index(&self) -> MutexGuard<'_, crate::external::ExternalIndex> {
        self.external.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Reads the sessions of the other tools at the start, then again when their files move, at
    /// most once per [`EXTERNAL_BEAT`], until the daemon ends.
    async fn follow_external(self: Arc<Self>) {
        use notify::Watcher as _;
        let watched = self.external_index().watched();
        if watched.is_empty() {
            return;
        }
        let moved = Arc::new(std::sync::atomic::AtomicBool::new(true));
        let flag = moved.clone();
        let mut watcher = notify::recommended_watcher(move |_| {
            flag.store(true, std::sync::atomic::Ordering::Relaxed);
        })
        .ok();
        for (path, deep) in watched {
            let mode = match deep {
                true => notify::RecursiveMode::Recursive,
                false => notify::RecursiveMode::NonRecursive,
            };
            if let Some(watcher) = watcher.as_mut() {
                let _ = watcher.watch(&path, mode);
            }
        }
        loop {
            if moved.swap(false, std::sync::atomic::Ordering::Relaxed) {
                let backend = self.clone();
                let _ = tokio::task::spawn_blocking(move || backend.refresh_external()).await;
            }
            tokio::time::sleep(EXTERNAL_BEAT).await;
        }
    }

    /// One pass of the index of the other tools, with the projects of the registry and the Vue.
    fn refresh_external(&self) {
        let mut projects: Vec<String> = self.vue().projects.keys().cloned().collect();
        if let Ok(registry) = crate::projects::RegistryFile::of_machine(&self.data).load() {
            projects.extend(registry.local_paths());
        }
        projects.sort();
        projects.dedup();
        let mut index = self.external_index();
        index.set_projects(projects);
        index.refresh();
    }

    /// Turns each change of the cards into deltas of the Vue, until the daemon ends.
    async fn follow_cards(self: Arc<Self>) {
        let mut changes = self.jobs.changes();
        loop {
            self.drain();
            self.sync();
            // The sessions on hosts change without a card here: the desk looks at them on a beat.
            tokio::select! {
                changed = changes.changed() => if changed.is_err() {
                    break;
                },
                () = tokio::time::sleep(AWAY_BEAT) => {}
            }
        }
        self.terminals.shutdown();
    }

    /// Puts the Vue in line with the cards and the routines, and sends the deltas it took.
    fn sync(&self) {
        let cards = self.jobs.list();
        // A session that ended well delivers the backlog item it worked on, with its proofs.
        for card in &cards {
            if card.state == JobState::Exited && card.crashes == 0 {
                self.work.ended(&card.cwd, &card.id);
            }
        }
        self.pages()
            .retain(|id, _| cards.iter().any(|card| &card.id == id));
        let added = super::projects::ProjectList::new(&self.data).paths();
        let queued = self.queue.list();
        let away: Vec<Session> = super::routing::AwayFile::of(&self.data)
            .load()
            .iter()
            .map(away_row)
            .collect();
        let untitled = self.vue().untitled(&cards);
        let read = opening_titles(&self.data.join("journal.db"), untitled);
        self.vue().learn_openings(read, &cards);
        let steps = session_steps(&self.data.join("journal.db"), &cards);
        self.vue().learn_steps(steps);
        if let Ok(registry) = super::projects::ProjectList::new(&self.data)
            .registry()
            .load()
        {
            self.vue().learn_registry(&registry);
        }
        let resumes = tmrw_config::Dirs::from_env()
            .map(|dirs| {
                let (queue, default) = super::quota::waits(
                    &dirs.accounts_registry(),
                    &dirs.data().join(super::quota::FILE),
                );
                super::quota::resumes(&queue, default.as_deref(), &cards)
            })
            .unwrap_or_default();
        let deltas = self.vue().refresh(
            &cards,
            &queued,
            &away,
            self.routines.listing(),
            &added,
            &resumes,
        );
        let cap = session_cap(self.running());
        let placed = self.vue().placed(|path| {
            let places = share_of(&self.data, Path::new(path)).map_or(cap, |share| share.places());
            u32::try_from(places).unwrap_or(u32::MAX)
        });
        for delta in deltas.into_iter().chain(placed) {
            let _ = self.live.send(delta);
        }
    }

    /// Changes the registry of the projects, then the Vue.
    fn registry_change(
        &self,
        change: impl FnOnce(
            &mut crate::projects::Registry,
            &crate::projects::Folders,
        ) -> Result<(), String>,
    ) -> Result<Option<Reply>, Rejected> {
        super::projects::ProjectList::new(&self.data)
            .registry()
            .update(change)
            .map_err(Rejected::new)?;
        self.sync();
        Ok(None)
    }

    fn routine(&self, id: &str, op: &str) -> Result<Option<Reply>, Rejected> {
        self.routines.act(id, op).map_err(Rejected::new)?;
        self.sync();
        Ok(None)
    }

    /// The settings of the user and of the projects of the Vue; `None` without a home.
    fn settings_page(&self) -> Option<super::settings_page::SettingsPage> {
        let dirs = tmrw_config::Dirs::from_env().ok()?;
        let projects = self.vue().projects.keys().cloned().collect();
        Some(super::settings_page::SettingsPage::new(
            dirs.config().to_path_buf(),
            self.data.clone(),
            projects,
        ))
    }

    /// `project` when it is one of the projects; refused otherwise, never taken for the user's.
    fn known_project(&self, project: Option<String>) -> Result<Option<String>, Rejected> {
        match project {
            Some(id) if !self.vue().projects.contains_key(&id) => {
                Err(Rejected::new(format!("{id} is not a project")))
            }
            project => Ok(project),
        }
    }

    fn extensions_page(&self) -> Result<super::extensions::ExtensionsPage, Rejected> {
        let dirs = tmrw_config::Dirs::from_env()
            .map_err(|_| Rejected::new("there is no folder of tmrw for the extensions"))?;
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let claude = std::env::var_os("CLAUDE_CONFIG_DIR")
            .map(PathBuf::from)
            .or_else(|| home.as_ref().map(|home| home.join(".claude")))
            .ok_or_else(|| Rejected::new("neither HOME nor CLAUDE_CONFIG_DIR is set"))?;
        Ok(super::extensions::ExtensionsPage::new(
            dirs.config().to_path_buf(),
            claude,
            home,
        ))
    }

    /// The open pull request `number` of one of the projects.
    async fn open_pr(&self, number: u32) -> Result<tmrw_web_types::PullRequest, Rejected> {
        self.pull_requests(None)
            .await
            .map(|prs| prs.items)
            .unwrap_or_default()
            .into_iter()
            .find(|pr| pr.number == number)
            .ok_or_else(|| Rejected::new(format!("no open pull request #{number}")))
    }

    /// The folders the backlog pilots follow: the projects of the daemon.
    fn piloted_roots(&self) -> Vec<String> {
        super::projects::ProjectList::new(&self.data).paths()
    }

    /// `project` when the daemon pilots it.
    fn piloted_project(&self, project: &str) -> Result<(), Rejected> {
        if self.piloted_roots().iter().any(|root| root == project) {
            return Ok(());
        }
        Err(Rejected::new(format!(
            "{project} is not a project of the daemon: add it to pilot its backlog"
        )))
    }

    fn modes(&self) -> super::autopilot::ModesFile {
        super::autopilot::ModesFile::new(&self.data)
    }

    /// `project` as the clients see it: its source, its pilot and its level read now, the settings
    /// changing under the daemon.
    fn live_project(
        &self,
        mut project: Project,
        modes: &super::autopilot::Modes,
        config_dir: Option<&Path>,
    ) -> Project {
        (project.ticket_source, project.repo) = self.work.source(Path::new(&project.path));
        project.mode = Some(if modes.on(&project.path) {
            tmrw_web_types::Autopilot::Auto
        } else {
            tmrw_web_types::Autopilot::Manual
        });
        project.pilot = modes.pilot(&project.path);
        project.autonomy = autonomy(Path::new(&project.path));
        project.guard = guard_profile(Path::new(&project.path));
        project.level = super::level::wire(super::level::in_force_with(
            config_dir,
            Path::new(&project.path),
            project.autonomy,
            project.pilot,
        ));
        project
    }

    /// Sends again the projects whose level, permissions or pilot changed with a setting: every
    /// screen shows the level in force at once, not at the next snapshot.
    fn resend_projects(&self) {
        let modes = self.modes().load();
        let config_dir = tmrw_config::Dirs::from_env()
            .ok()
            .map(|dirs| dirs.config().to_path_buf());
        let projects: Vec<Project> = self.vue().projects.values().cloned().collect();
        let fresh = projects
            .into_iter()
            .map(|project| self.live_project(project, &modes, config_dir.as_deref()))
            .collect();
        for delta in self.vue().renewed(fresh) {
            let _ = self.live.send(delta);
        }
    }

    /// The objectives with the mode of the pilot: it follows those of the folder the daemon runs
    /// in only, the others are by hand.
    fn piloted(
        &self,
        mut objectives: Vec<tmrw_web_types::Objective>,
    ) -> Vec<tmrw_web_types::Objective> {
        let modes = self.modes().load();
        let roots = self.piloted_roots();
        for objective in &mut objectives {
            objective.autopilot = if roots.contains(&objective.project) {
                modes.mode(&objective.id)
            } else {
                tmrw_web_types::Autopilot::Manual
            };
        }
        objectives
            .into_iter()
            .map(|objective| {
                // The date the person set wins over the milestone's.
                let target = modes
                    .target(&objective.id)
                    .or_else(|| self.work.due(&objective.id));
                let piloted = roots.contains(&objective.project);
                let stop = modes.stop(&objective.project).map(str::to_owned);
                let mut objective = super::objectives::aimed(objective, target, piloted);
                let root = Path::new(&objective.project);
                let places = share_of(&self.data, root)
                    .map_or_else(|| session_cap(self.running()), |share| share.places());
                objective.envelope.max_agents = u32::try_from(places).unwrap_or(u32::MAX);
                objective.envelope.accounts = tmrw_config::Dirs::from_env()
                    .ok()
                    .and_then(|dirs| {
                        tmrw_config::Config::load(root, dirs.config())
                            .account()
                            .ok()
                            .flatten()
                            .map(str::to_owned)
                    })
                    .unwrap_or_default();
                if piloted && stop.is_some() {
                    objective.reason = stop;
                }
                objective
            })
            .collect()
    }

    /// The tickets of the projects, as the page shows them.
    fn web_tickets(&self) -> Vec<tmrw_web_types::Ticket> {
        let roots: Vec<PathBuf> = self.vue().projects.keys().map(PathBuf::from).collect();
        let mut tickets: Vec<tmrw_web_types::Ticket> = self
            .work
            .tickets(&roots)
            .into_iter()
            .filter_map(web_ticket)
            .map(|ticket| with_set(ticket, &self.data, &super::pr_set::PrSets::new(&self.data)))
            .collect();
        // In the order of priority: the backlog file's, else the one the person gave.
        let modes = self.modes().load();
        let ranks: HashMap<String, usize> = roots
            .iter()
            .flat_map(|root| {
                let mut order = self.work.order(root);
                order.extend(modes.order(&root.display().to_string()).iter().cloned());
                order.into_iter().enumerate().map(|(rank, id)| (id, rank))
            })
            .collect();
        tickets.sort_by_cached_key(|ticket| {
            (
                ticket.project.clone(),
                ranks.get(&ticket.id).copied().unwrap_or(usize::MAX),
            )
        });
        tickets
    }

    /// The project whose tracked backlog has the item `id`.
    fn backlog_owner(&self, id: &str) -> Result<PathBuf, Rejected> {
        let roots: Vec<PathBuf> = self.vue().projects.keys().map(PathBuf::from).collect();
        super::backlog::owner(&roots, id).ok_or_else(|| Rejected::new(format!("no item {id}")))
    }

    /// The project, source and reference of the ticket `id` (`<source> <reference>`).
    fn ticket_at(&self, id: &str) -> Result<(PathBuf, String, tmrw_work::TicketRef), Rejected> {
        let unknown = || Rejected::new(format!("no ticket {id}"));
        let (source, reference) = split_ticket(id).ok_or_else(unknown)?;
        let roots: Vec<PathBuf> = self.vue().projects.keys().map(PathBuf::from).collect();
        let watched = self
            .work
            .tickets(&roots)
            .into_iter()
            .find(|watched| {
                watched.row.ticket.source == source
                    && watched.row.ticket.reference == reference.as_str()
            })
            .ok_or_else(unknown)?;
        Ok((watched.root, source.to_owned(), reference))
    }

    /// `SetTicketRepos`: the repositories of the group the ticket touches, before its work starts.
    fn set_ticket_repos(&self, id: &str, repos: Vec<String>) -> Result<(), Rejected> {
        let ticket = self
            .web_tickets()
            .into_iter()
            .find(|ticket| ticket.id == id)
            .ok_or_else(|| Rejected::new(format!("no ticket {id}")))?;
        let group: Vec<PathBuf> = ticket.group_repos.iter().map(PathBuf::from).collect();
        let repos = repos.into_iter().map(PathBuf::from).collect();
        super::pr_set::PrSets::new(&self.data)
            .choose(id, &ticket.title, &group, repos)
            .map_err(Rejected::new)
    }

    /// `GiveToAgent`: a session starts on the ticket, in its project, linked to it in the journal.
    async fn give_to_agent(&self, id: &str) -> Result<Reply, Rejected> {
        let roots: Vec<PathBuf> = self.vue().projects.keys().map(PathBuf::from).collect();
        let watched = self
            .work
            .tickets(&roots)
            .into_iter()
            .find(|watched| {
                format!(
                    "{} {}",
                    watched.row.ticket.source, watched.row.ticket.reference
                ) == id
            })
            .ok_or_else(|| Rejected::new(format!("no ticket {id}")))?;
        let ticket = &watched.row.ticket;
        let mut text = format!("Work on ticket {}: {}", ticket.reference, ticket.title);
        if let Some(url) = &ticket.url {
            text.push_str(&format!("\n{url}"));
        }
        // A ticket of a group works in the group's folder, on one branch per repository it
        // touches; the delivery opens one pull request per repository, followed as a set.
        let id = format!("{} {}", ticket.source, ticket.reference);
        let mut set = crate::projects::SessionGroup::of(&self.data, &watched.root).map(|group| {
            let sets = super::pr_set::PrSets::new(&self.data);
            let set = sets.get(&id).unwrap_or_else(|| {
                let repos = super::pr_set::deduce(&ticket.title, &ticket.labels, group.paths());
                super::pr_set::PrSet::new(&id, &ticket.title, repos)
            });
            let folder = group
                .folder()
                .map_or_else(|| watched.root.clone(), Path::to_path_buf);
            (sets, set, folder)
        });
        let mut args = Vec::new();
        let cwd = match &mut set {
            Some((sets, set, folder)) => {
                set.start().await.map_err(Rejected::new)?;
                sets.put(set);
                let mut repos = Vec::new();
                for member in set.members() {
                    args.extend([
                        "--add-dir".to_owned(),
                        member.workdir().display().to_string(),
                    ]);
                    repos.push(format!(
                        "- {}, in the worktree {}",
                        member.repo().display(),
                        member.workdir().display()
                    ));
                }
                text.push_str(&format!(
                    "\n\nThis ticket spans these repositories of the group, each on the branch `{}` in a worktree of its own; work and commit only in the worktree of each one you change, never in the repository itself (the person works there). tmrw opens their pull requests:\n{}",
                    set.branch(),
                    repos.join("\n")
                ));
                folder.clone()
            }
            None => watched.root.clone(),
        };
        let reply = self.spawn(&cwd.display().to_string(), text, args)?;
        if let (Some((sets, mut set, _)), Reply::Started { session }) = (set, &reply) {
            set.worked_by(session);
            sets.put(&set);
        }
        // The tracker shows it taken; it moving elsewhere afterwards is a conflict in the inbox.
        // A backlog line has no such state: its box is checked by the delivering PR.
        if ticket.source.starts_with("github:") {
            self.work.write(
                &watched.root,
                &ticket.source,
                &ticket.reference,
                tmrw_work::TicketState::Working,
                Vec::new(),
            );
        }
        if let (Reply::Started { session }, Ok(journal)) = (
            &reply,
            tmrw_store::Journal::open(self.data.join("journal.db")),
        ) {
            let _ = journal.record_session_work(&tmrw_store::SessionWork {
                session_id: session.clone(),
                source: Some(ticket.source.clone()),
                reference: Some(ticket.reference.clone()),
                objective: ticket.objective.clone(),
            });
        }
        Ok(reply)
    }

    /// The projects and the sessions of the page, for the Journal page.
    fn journal_scope(&self) -> (Vec<String>, Vec<tmrw_web_types::Session>) {
        let vue = self.vue();
        (
            vue.projects.keys().cloned().collect(),
            vue.rows.values().cloned().collect(),
        )
    }

    /// The projects of the Vue that `scope` names: the project itself, or the folders of the
    /// projects of a group and the folder of the group.
    fn folders_of(&self, scope: &str) -> Vec<String> {
        let group = self.registry().and_then(|registry| {
            let group = registry
                .groups
                .into_iter()
                .find(|group| group.id == scope)?;
            Some(
                registry
                    .projects
                    .into_iter()
                    .filter(|project| group.projects.contains(&project.id))
                    .flat_map(|project| project.copies.into_iter().map(|copy| copy.path))
                    .chain(group.folder)
                    .collect(),
            )
        });
        group.unwrap_or_else(|| vec![scope.to_owned()])
    }

    /// The prompt, followed by the paths of the files the web attached, which the model reads.
    fn with_attachments(&self, text: String, ids: &[String]) -> String {
        let uploads = tmrw_web::Uploads::new(self.data.join("uploads"));
        let paths: Vec<String> = ids
            .iter()
            .filter_map(|id| uploads.path(id))
            .map(|path| format!("- {}", path.display()))
            .collect();
        if paths.is_empty() {
            return text;
        }
        format!("{text}\n\nAttached files:\n{}", paths.join("\n"))
    }

    /// The Code page of a project the daemon knows.
    fn code(&self, project: &str) -> Result<tmrw_web::Code, Rejected> {
        self.vue()
            .projects
            .contains_key(project)
            .then(|| tmrw_web::Code::new(PathBuf::from(project)))
            .ok_or_else(|| Rejected::new(format!("{project} is not a project of the daemon")))
    }

    /// The page of teammate `id` of a session of the daemon, read only, from the journal: a
    /// teammate is a subagent session of its lead, not a session of the daemon.
    /// A session the journal knows and no worker holds any more, stopped or ended: its page,
    /// read from the journal, in read mode.
    /// A session this machine started on a host.
    fn away(&self, id: &str) -> Option<SessionProjection> {
        super::routing::AwayFile::of(&self.data)
            .find(id)
            .map(|away| away_page(&away))
    }

    fn archived(&self, id: &str) -> Option<SessionProjection> {
        archived_page(&self.data.join("journal.db"), id)
    }

    fn teammate(&self, id: &str) -> Option<SessionProjection> {
        let (lead, task) = self.pages().iter().find_map(|(lead, page)| {
            let detail = page.projection.detail();
            let task = detail
                .tasks
                .into_iter()
                .find(|task| task.kind == "teammate" && task.id == id)?;
            Some((lead.clone(), task))
        })?;
        let card = self.card(&lead)?;
        let journal = tmrw_store::Journal::open(self.data.join("journal.db")).ok()?;
        let messages = journaled(&journal, id);
        let ended = task.ended_at.is_some() || journal.subagent_end(id).ok().flatten().is_some();
        let identity = SessionIdentity {
            id: SessionId(id.to_owned()),
            title: format!("{} · {}", task.name, card.name),
            project: card.cwd.display().to_string(),
            account: String::new(),
            model: String::new(),
            host: String::new(),
            worktree: String::new(),
            journal: String::new(),
            permission: PermissionMode::Ask,
            started_at: task.started_at,
            classifier: None,
            version: super::protocol::VERSION.to_owned(),
        };
        Some(SessionProjection::replay(identity, &messages, ended))
    }

    fn card(&self, id: &str) -> Option<Card> {
        self.jobs.list().into_iter().find(|card| card.id == id)
    }

    /// "Undo all" of the session `id`: the session puts its files back itself when it runs, so
    /// that it tells its model; the daemon does it over the session's snapshots otherwise, and
    /// tells the page. A published history, or nothing to undo, is refused first; local commits
    /// made since are asked about first, unless `confirmed`. The answer says how many files went
    /// back.
    async fn undo_session(&self, id: String, confirmed: bool) -> Result<Option<Reply>, Rejected> {
        let checkpoints = self.checkpoints(&id)?;
        let undo = |preview: bool| {
            let checkpoints = checkpoints.clone();
            async move {
                match tokio::task::spawn_blocking(move || checkpoints.undo_session(preview)).await {
                    Ok(Ok(tmrw_tools::SessionUndo::Files(paths))) => Ok(paths),
                    Ok(Ok(tmrw_tools::SessionUndo::Published(commits))) => Err(Rejected::new(
                        Phrase::new("daemon.undo_published").with(commits),
                    )),
                    Ok(Err(error)) => Err(Rejected::new(error.to_string())),
                    Err(error) => Err(Rejected::new(error.to_string())),
                }
            }
        };
        let paths = undo(true).await?;
        if paths.is_empty() {
            return Err(Rejected::new(Phrase::new("daemon.undo_nothing")));
        }
        if !confirmed {
            let local = {
                let checkpoints = checkpoints.clone();
                tokio::task::spawn_blocking(move || checkpoints.local_commits())
                    .await
                    .unwrap_or_default()
            };
            if local > 0 {
                return Ok(Some(Reply::Answer {
                    text: Phrase::new("daemon.undo_local_commits").with(local).into(),
                    actions: vec![tmrw_web_types::ReplyAction {
                        label: Phrase::new("daemon.undo_local_commits_do")
                            .with(paths.len())
                            .into(),
                        primary: true,
                        command: Some(Command::UndoSession {
                            id,
                            confirmed: true,
                        }),
                    }],
                }));
            }
        }
        let done = answer(Phrase::new("daemon.undone_all").with(paths.len()).into());
        if self
            .jobs
            .command(&id, &tmrw_core::Command::UndoSession { preview: false })
        {
            return Ok(Some(done));
        }
        let paths = undo(false).await?;
        self.told(
            &id,
            tmrw_core::Event::SessionUndone {
                session_id: SessionId(id.clone()),
                undo: Ok(tmrw_core::UndoAll::Restored { paths }),
            },
        );
        Ok(Some(done))
    }

    /// "Redo" after "Undo all" of the session `id`: by the session when it runs, over its
    /// snapshots otherwise.
    async fn redo_session(&self, id: String) -> Result<Option<Reply>, Rejected> {
        if self.jobs.command(&id, &tmrw_core::Command::Redo) {
            return Ok(None);
        }
        let checkpoints = self.checkpoints(&id)?;
        let paths = match tokio::task::spawn_blocking(move || checkpoints.redo()).await {
            Ok(Ok(Some(paths))) => paths,
            Ok(Ok(None)) => return Err(Rejected::new(Phrase::new("daemon.redo_nothing"))),
            Ok(Err(error)) => return Err(Rejected::new(error.to_string())),
            Err(error) => return Err(Rejected::new(error.to_string())),
        };
        self.told(
            &id,
            tmrw_core::Event::Undone {
                session_id: SessionId(id.clone()),
                undo: Ok(tmrw_core::Undo::Restored {
                    paths,
                    kept: Vec::new(),
                }),
            },
        );
        Ok(None)
    }

    /// The snapshots of the files of the session `id`.
    fn checkpoints(&self, id: &str) -> Result<Arc<tmrw_tools::Checkpoints>, Rejected> {
        let card = self
            .card(id)
            .ok_or_else(|| Rejected::new("no such session"))?;
        Ok(Arc::new(tmrw_tools::Checkpoints::new(
            tmrw_tools::ShadowRepo::for_project(&self.data.join("shadow"), &card.cwd)
                .with_user_global_ignore(),
            id.to_owned(),
        )))
    }

    /// Tells the page of the session `id` what the daemon did for it while it does not run, as
    /// the session would have.
    fn told(&self, id: &str, event: tmrw_core::Event) {
        if let Ok(event) = serde_json::to_value(event) {
            self.hear(&serde_json::json!({ "id": id, "event": event }));
        }
    }

    /// The folder of the session `id`, whose settings its sheets read and change.
    fn folder(&self, id: &str) -> Result<super::session_settings::SessionFolder, Rejected> {
        self.card(id)
            .map(|card| super::session_settings::SessionFolder::new(&card.cwd))
            .ok_or_else(|| Rejected::new("no such session"))
    }

    fn spawn(&self, project: &str, text: String, args: Vec<String>) -> Result<Reply, Rejected> {
        if !Path::new(project).is_dir() {
            return Err(Rejected::new(format!("{project} is not a folder")));
        }
        let queued = super::queue::Queued {
            id: crate::session::uuid(),
            project: project.to_owned(),
            text,
            args,
            at: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_secs()),
        };
        if self
            .queue
            .has_room(self.running(), session_cap(self.running()))
            && self.share_has_room(Path::new(project))
        {
            return self.launch(queued);
        }
        // Every place is taken: it starts as soon as one frees, in its turn.
        let id = queued.id.clone();
        self.queue.push(queued);
        self.sync();
        Ok(Reply::Started { session: id })
    }

    /// The trust screen a session of `project` waits on before it starts, as at the terminal;
    /// `None` when the folder is trusted with what it runs, or the home folder was for this once.
    fn untrusted(&self, project: &str) -> Option<Reply> {
        let folder = Path::new(project);
        if self
            .trusted_once
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&canonical(folder))
        {
            return None;
        }
        let home = std::env::var_os("HOME").map(PathBuf::from);
        crate::trust::Folder::new(folder, &std::env::vars().collect())
            .screen()
            .map(|mut screen| {
                screen.offer =
                    crate::projects::LastProject::instead_of(folder, &self.data, home.as_deref())
                        .map(|last| (last.path().to_owned(), last.shown().to_owned()));
                Reply::Trust { screen }
            })
    }

    /// Starts a session of `project` on `host`, in the copy of the project there.
    async fn place(
        &self,
        host: &str,
        project: &str,
        text: String,
        args: Vec<String>,
    ) -> Result<Reply, Rejected> {
        let id = crate::session::uuid();
        let launch = Launch {
            id: id.clone(),
            name: None,
            cwd: PathBuf::from(project),
            exe: PathBuf::new(),
            args,
            prompt: Some(text).filter(|text| !text.trim().is_empty()),
            env: Vec::new(),
            resume_from: None,
        };
        let dirs =
            tmrw_config::Dirs::from_env().map_err(|error| Rejected::new(error.to_string()))?;
        let registry = crate::projects::RegistryFile::of_machine(&self.data);
        let hosts = super::routing::SshHosts::of(&dirs);
        super::routing::Dispatch::new(&registry, &hosts)
            .place(host, launch)
            .await
            .map_err(Rejected::new)?;
        Ok(Reply::Started { session: id })
    }

    fn launch(&self, queued: super::queue::Queued) -> Result<Reply, Rejected> {
        let super::queue::Queued {
            id,
            project,
            text,
            args,
            ..
        } = queued;
        let launch = Launch {
            id: id.clone(),
            name: None,
            cwd: PathBuf::from(project),
            exe: std::env::current_exe().unwrap_or_default(),
            args,
            prompt: Some(text).filter(|text| !text.trim().is_empty()),
            env: std::env::vars()
                .filter(|(name, _)| name != "TMRW_JOB_ID")
                .collect(),
            resume_from: None,
        };
        self.jobs.spawn(launch).map_err(refused)?;
        Ok(Reply::Started { session: id })
    }
}

/// A ticket of the journal as the Tickets page shows it; `None` for a state it does not know.
fn web_ticket(watched: super::work::WatchedTicket) -> Option<tmrw_web_types::Ticket> {
    let observed = watched.row.ticket;
    let state = match tmrw_work::TicketState::parse(&observed.state)? {
        tmrw_work::TicketState::Waiting => SessionState::Waiting,
        tmrw_work::TicketState::Working => SessionState::Working,
        tmrw_work::TicketState::Paused => SessionState::Paused,
        tmrw_work::TicketState::Todo => SessionState::Queued,
        tmrw_work::TicketState::Delivered => SessionState::Done,
    };
    let source = match observed.source.strip_prefix("github:") {
        Some(_) => format!("issue {}", observed.reference),
        None => observed
            .source
            .strip_prefix("backlog:")
            .map(Path::new)
            .and_then(|file| file.strip_prefix(&watched.root).ok())
            .map_or_else(
                || observed.source.clone(),
                |file| file.display().to_string(),
            ),
    };
    Some(tmrw_web_types::Ticket {
        id: format!("{} {}", observed.source, observed.reference),
        title: observed.title,
        objective: observed
            .objective
            .map(|name| super::objectives::id(&watched.root.display().to_string(), &name)),
        project: watched.root.display().to_string(),
        state,
        session: watched.session,
        source,
        mine: false,
        assignee: observed.assignee,
        labels: observed.labels,
        repos: Vec::new(),
        group_repos: Vec::new(),
        prs: Vec::new(),
    })
}

/// Fills the repositories of a group ticket and the pull requests of its set.
fn with_set(
    mut ticket: tmrw_web_types::Ticket,
    data: &Path,
    sets: &super::pr_set::PrSets,
) -> tmrw_web_types::Ticket {
    use super::pr_set::PrState;
    use tmrw_web_types::{SetPr, SetPrState};
    let Some(group) = crate::projects::SessionGroup::of(data, Path::new(&ticket.project)) else {
        return ticket;
    };
    let shown = |path: &Path| path.display().to_string();
    ticket.group_repos = group.paths().iter().map(|path| shown(path)).collect();
    match sets.get(&ticket.id) {
        Some(set) => {
            ticket.repos = set.members().iter().map(|m| shown(m.repo())).collect();
            ticket.prs = set
                .members()
                .iter()
                .map(|member| {
                    let (state, reason) = match member.state() {
                        PrState::Branch => (SetPrState::Branch, None),
                        PrState::Pending => (SetPrState::Pending, None),
                        PrState::Ready => (SetPrState::Ready, None),
                        PrState::Failed(why) => (SetPrState::Failed, Some(why.clone())),
                        PrState::Merged => (SetPrState::Merged, None),
                    };
                    SetPr {
                        repo: shown(member.repo()),
                        number: member.number(),
                        url: member.url().map(str::to_owned),
                        state,
                        reason,
                    }
                })
                .collect();
        }
        None => {
            ticket.repos = super::pr_set::deduce(&ticket.title, &ticket.labels, group.paths())
                .iter()
                .map(|path| shown(path))
                .collect();
        }
    }
    ticket
}

/// What a page asks as it opens a session (its mission, the `/` menu, the title, the prompts typed before): a
/// session with no worker (finished, or not connected yet) has nothing to show, which is not a refusal.
fn asks_to_view(command: &tmrw_core::Command) -> bool {
    use tmrw_core::Command;
    matches!(
        command,
        Command::MissionView | Command::Commands | Command::Title | Command::History { .. }
    )
}

fn refused(error: RpcError) -> Rejected {
    Rejected::new(error.message)
}

/// The time of the prompt `back` from the last (1 is the last) among `times`, oldest first.
fn prompt_time(times: &[i64], back: usize) -> Option<i64> {
    let at = times.len().checked_sub(back).filter(|_| back > 0)?;
    times.get(at).copied()
}

#[async_trait]
impl Backend for DaemonBackend {
    fn snapshot(&self) -> Snapshot {
        let registry = tmrw_config::Dirs::from_env()
            .ok()
            .map(|dirs| dirs.accounts_registry());
        let journal = tmrw_store::Journal::open(self.data.join("journal.db")).ok();
        let accounts = registry
            .as_deref()
            .map(|path| super::accounts::listed(path, journal.as_ref()))
            .unwrap_or_default();
        let auto_switch = registry.as_deref().is_some_and(super::accounts::switches);
        // Everything that reads the page itself comes first: the guard below is not reentrant.
        let periods = self.periods();
        let delivered = super::backlog::delivered(
            super::productivity::Productivity::new(&self.data)
                .delivered_since(jiff::Timestamp::now().as_second() - 30 * DAY),
        );
        let objectives = self.piloted(super::objectives::list(
            &self.web_tickets(),
            journal.as_ref(),
            jiff::Timestamp::now().as_second(),
        ));
        let vue = self.vue();
        // The journal only grows: the decisions of a deleted or archived project are not shown.
        let live: Option<std::collections::HashSet<String>> =
            crate::projects::RegistryFile::of_machine(&self.data)
                .load()
                .ok()
                .map(|registry| registry.local_paths().into_iter().collect());
        let modes = self.modes().load();
        let config_dir = tmrw_config::Dirs::from_env()
            .ok()
            .map(|dirs| dirs.config().to_path_buf());
        Snapshot {
            seq: vue.seq,
            hosts: vec![Host {
                id: "local".to_owned(),
                name: super::system::hostname(),
                detail: "local".to_owned(),
                online: true,
                slots: u32::try_from(session_cap(self.running())).unwrap_or(u32::MAX),
                cpu_pct: 0,
            }],
            accounts,
            projects: vue
                .projects
                .values()
                .cloned()
                .map(|project| self.live_project(project, &modes, config_dir.as_deref()))
                .collect(),
            decisions: vue
                .decisions
                .values()
                .filter(|decision| {
                    decision.project.as_ref().is_none_or(|project| {
                        live.as_ref().is_none_or(|live| live.contains(project))
                    })
                })
                .cloned()
                .collect(),
            sessions: vue.rows.values().cloned().collect(),
            routines: vue.routines.values().cloned().collect(),
            delivered,
            periods,
            objectives,
            settings: Settings {
                auto_switch,
                autopilot: modes.global,
                quiet_hours: quiet_hours(),
                eur_per_100_usd: eur_per_100_usd(),
            },
            language: language(config_dir.as_deref()),
            offer: tmrw_config::Dirs::from_env()
                .is_ok_and(|dirs| super::ServiceOffer::new(&dirs).pending_here()),
            ..Snapshot::default()
        }
    }

    fn follow(&self, since: Option<u64>) -> Follow<Delta> {
        let vue = self.vue();
        let live = self.live.subscribe();
        match vue.after(since) {
            Some(missed) => Follow::From { missed, live },
            None => Follow::Lost,
        }
    }

    fn session(&self, id: &str) -> Option<SessionDetail> {
        let Some(card) = self.card(id) else {
            return self
                .teammate(id)
                .or_else(|| self.archived(id))
                .or_else(|| self.away(id))
                .map(|page| page.detail());
        };
        let standing = tmrw_config::Dirs::from_env().ok().and_then(|dirs| {
            super::quota::standing(
                &dirs.accounts_registry(),
                &dirs.data().join(super::quota::FILE),
                super::quota::account_flag(&card.args).as_deref(),
                Some(&card.id),
                super::quota::now(),
            )
        });
        let mut pages = self.pages();
        let page = pages
            .entry(card.id.clone())
            .or_insert_with(|| Page::new(&card, &self.data.join("journal.db")));
        page.projection.stand(standing);
        page.projection.ended(row(&card).state);
        let models = choices(&page.projection.head().model, &card.cwd);
        page.projection.offer(models);
        Some(page.projection.detail())
    }

    fn follow_session(&self, id: &str, since: Option<u64>) -> Option<Follow<DetailDelta>> {
        let Some(card) = self.card(id) else {
            // A teammate's page, or a session no worker holds any more, is read once: nothing
            // live follows it.
            let page = Page::new_from(
                self.teammate(id)
                    .or_else(|| self.archived(id))
                    .or_else(|| self.away(id))?,
            );
            // The page goes with this call: its feed would close at once and the client reconnect
            // in a loop. The stream stays open on a feed that never speaks.
            return Some(match page.follow(since) {
                Follow::From { missed, .. } => Follow::From {
                    missed,
                    live: self.quiet.subscribe(),
                },
                lost => lost,
            });
        };
        Some({
            let mut pages = self.pages();
            let page = pages
                .entry(card.id.clone())
                .or_insert_with(|| Page::new(&card, &self.data.join("journal.db")));
            page.projection.ended(row(&card).state);
            page.follow(since)
        })
    }

    fn artifacts(&self) -> Option<Arc<dyn tmrw_tools::ArtifactShelf>> {
        self.shelf.clone()
    }

    fn fire_trigger(
        &self,
        root: &str,
        id: &str,
        token: &str,
        payload: Option<&str>,
    ) -> Result<(), Rejected> {
        self.routines
            .webhook(Path::new(root), id, token, payload, false)
            .map_err(Rejected::new)
    }

    async fn execute(&self, command: Command) -> Result<Option<Reply>, Rejected> {
        let exe = || std::env::current_exe().unwrap_or_default();
        match command {
            Command::StartSession { session } => {
                if let Some(model) = &session.model {
                    known_model(Path::new(&session.project), model)?;
                }
                let args = start_args(&session);
                let host = session.host.clone();
                let text = self.with_attachments(session.text, &session.attachments);
                match host.filter(|host| host != crate::projects::LOCAL) {
                    Some(host) => self
                        .place(&host, &session.project, text, args)
                        .await
                        .map(Some),
                    None => match self.untrusted(&session.project) {
                        Some(trust) => Ok(Some(trust)),
                        None => self.spawn(&session.project, text, args).map(Some),
                    },
                }
            }
            // Direct by default, as in Claude Code: only an intention marked autonomous is filed in
            // the backlog of its project, for the pilot.
            Command::Intent {
                text,
                project: Some(project),
                autonomous: Some(true),
            } => {
                self.known_project(Some(project.clone()))?;
                let item =
                    super::intent::file(Path::new(&project), &text).map_err(Rejected::new)?;
                Ok(Some(Reply::Filed { project, item }))
            }
            Command::Intent {
                text,
                project: Some(project),
                ..
            } => match self.untrusted(&project) {
                Some(trust) => Ok(Some(trust)),
                None => self.spawn(&project, text, Vec::new()).map(Some),
            },
            Command::Intent { project: None, .. } => Ok(Some(Reply::AskProject)),
            Command::Session {
                session,
                command: command @ tmrw_core::Command::Prompt { .. },
            } => {
                // A session the daemon runs gets the text in its terminal; a terminal session of
                // the person (no worker) over its control channel, as a command.
                let typed = match &command {
                    tmrw_core::Command::Prompt { text, .. } => {
                        self.jobs.reply(&session, text).await.is_ok()
                    }
                    _ => false,
                };
                if typed || self.jobs.command(&session, &command) {
                    return Ok(None);
                }
                // A session the daemon knows but no worker runs starts again from its journal
                // and gets the text there.
                let tmrw_core::Command::Prompt { text, .. } = &command else {
                    return Err(self.unattached(&session));
                };
                if self.card(&session).is_none() {
                    return Err(self.unattached(&session));
                }
                self.jobs
                    .resume(&session, exe(), Some(text.clone()))
                    .await
                    .map_err(refused)?;
                Ok(None)
            }
            Command::ResolveDecision {
                id,
                choice,
                note,
                edited,
            } => match inbox_id(&id) {
                Some(entry) => self.settle(entry, choice, note).await.map(|()| None),
                None => self.resolve(&id, choice, note, edited).map(|()| None),
            },
            // At once, in the running session, as `/model` there: it answers with
            // `ModelChanged`, which every client applies.
            Command::SetModel { id, model } => {
                if let Some(card) = self.card(&id) {
                    known_model(&card.cwd, &model)?;
                }
                if self.jobs.command(
                    &id,
                    &tmrw_core::Command::Model {
                        model: model.clone(),
                    },
                ) {
                    Ok(None)
                } else if self.card(&id).is_some() {
                    // Not running: it starts again from its journal with the model.
                    self.jobs
                        .relaunch_with(&id, exe(), "model", &model)
                        .await
                        .map_err(refused)?;
                    Ok(None)
                } else {
                    Err(self.unattached(&id))
                }
            }
            Command::SetPermission { id, mode } => {
                let mode = mode.host_name();
                // At once, in the running session: it answers with `ModeChanged`, which every
                // client applies.
                let command = tmrw_core::Command::Mode { mode: mode.into() };
                if self.jobs.command(&id, &command) {
                    Ok(None)
                } else if self.card(&id).is_some() {
                    // Not running: it starts again from its journal in the mode.
                    self.jobs
                        .relaunch_with(&id, exe(), "permission-mode", mode)
                        .await
                        .map_err(refused)?;
                    Ok(None)
                } else {
                    Err(self.unattached(&id))
                }
            }
            Command::SetSessionAccount { id, account } => {
                let name = account
                    .rsplit_once('/')
                    .map_or(account.as_str(), |(_, name)| name);
                self.jobs
                    .relaunch_with(&id, exe(), "account", name)
                    .await
                    .map_err(refused)?;
                Ok(None)
            }
            Command::HoldDecision { id } => {
                hold_decision(&self.data.join("journal.db"), inbox_id(&id).unwrap_or(&id))
                    .map_err(|error| Rejected::new(error.to_string()))?;
                Ok(None)
            }
            Command::SnoozeDecision { id } => {
                let deltas = self
                    .vue()
                    .snooze(&id)
                    .ok_or_else(|| Rejected::new("no such decision"))?;
                for delta in deltas {
                    let _ = self.live.send(delta);
                }
                Ok(None)
            }
            Command::Session { session, command } => {
                if self.jobs.command(&session, &command) || asks_to_view(&command) {
                    Ok(None)
                } else {
                    Err(self.unattached(&session))
                }
            }
            Command::RewindSession {
                session,
                back,
                conversation,
                code,
            } => {
                let code_since = if code {
                    let since = self.rewind_since(&session, back as usize);
                    if since.is_none() && !conversation {
                        return Err(Rejected::new(
                            "the time of that prompt is not in the journal",
                        ));
                    }
                    since
                } else {
                    None
                };
                let command = tmrw_core::Command::Rewind {
                    back: back as usize,
                    conversation,
                    code_since,
                };
                if self.jobs.command(&session, &command) {
                    Ok(None)
                } else {
                    Err(self.unattached(&session))
                }
            }
            Command::BranchSession { id, name, turns } => {
                let card = self
                    .card(&id)
                    .ok_or_else(|| Rejected::new("no such session"))?;
                let branch = crate::session::uuid();
                // At an earlier turn, the branch is written in the journal first, then resumed.
                let from = match turns {
                    Some(turns) => {
                        tmrw_store::Journal::open(self.data.join("journal.db"))
                            .and_then(|journal| {
                                journal.open_fork(
                                    &branch,
                                    &id,
                                    &card.cwd.display().to_string(),
                                    None,
                                    Some(turns as usize),
                                )
                            })
                            .map_err(|error| Rejected::new(error.to_string()))?;
                        branch.clone()
                    }
                    None => id,
                };
                let launch = Launch {
                    id: branch.clone(),
                    name: name.filter(|name| !name.trim().is_empty()),
                    cwd: card.cwd,
                    exe: exe(),
                    args: card.args,
                    prompt: None,
                    env: std::env::vars()
                        .filter(|(name, _)| name != "TMRW_JOB_ID")
                        .collect(),
                    resume_from: Some(from),
                };
                self.jobs.spawn(launch).map_err(refused)?;
                Ok(Some(Reply::Started { session: branch }))
            }
            Command::AdoptExternal { key, full } => {
                let journal = tmrw_store::Journal::open(self.data.join("journal.db"))
                    .map_err(|error| Rejected::new(error.to_string()))?;
                let (id, cwd) =
                    crate::external::adopt(&self.external_index(), &journal, &key, full)
                        .map_err(Rejected::new)?;
                let launch = Launch {
                    id: id.clone(),
                    name: None,
                    cwd: PathBuf::from(cwd),
                    exe: exe(),
                    args: Vec::new(),
                    prompt: None,
                    env: std::env::vars()
                        .filter(|(name, _)| name != "TMRW_JOB_ID")
                        .collect(),
                    resume_from: Some(id.clone()),
                };
                self.jobs.spawn(launch).map_err(refused)?;
                Ok(Some(Reply::Started { session: id }))
            }
            Command::RenameSession { id, name } => {
                let name = name.trim();
                if name.is_empty() {
                    return Err(Rejected::new("the name is empty"));
                }
                let card = self
                    .card(&id)
                    .ok_or_else(|| Rejected::new("no such session"))?;
                let journal = tmrw_store::Journal::open(self.data.join("journal.db"))
                    .map_err(|error| Rejected::new(error.to_string()))?;
                journal
                    .open_session(&id, &card.cwd.display().to_string())
                    .and_then(|()| journal.record_title(&id, tmrw_store::TitleKind::Custom, name))
                    .map_err(|error| Rejected::new(error.to_string()))?;
                self.jobs.rename(&id, name).map_err(refused)?;
                Ok(None)
            }
            Command::DuplicateSession { id } => {
                let card = self
                    .card(&id)
                    .ok_or_else(|| Rejected::new("no such session"))?;
                // The same folder, settings and first prompt, in a conversation of its own.
                let prompt = tmrw_store::Journal::open(self.data.join("journal.db"))
                    .and_then(|journal| journal.first_prompt(&id))
                    .map_err(|error| Rejected::new(error.to_string()))?;
                let copy = crate::session::uuid();
                let launch = Launch {
                    id: copy.clone(),
                    name: None,
                    cwd: card.cwd,
                    exe: exe(),
                    args: card.args,
                    prompt,
                    env: std::env::vars()
                        .filter(|(name, _)| name != "TMRW_JOB_ID")
                        .collect(),
                    resume_from: None,
                };
                self.jobs.spawn(launch).map_err(refused)?;
                Ok(Some(Reply::Started { session: copy }))
            }
            Command::ArchiveSession { id, archived } => {
                let journal = tmrw_store::Journal::open(self.data.join("journal.db"))
                    .map_err(|error| Rejected::new(error.to_string()))?;
                if !journal
                    .archive_session(&id, archived)
                    .map_err(|error| Rejected::new(error.to_string()))?
                {
                    return Err(Rejected::new("no such session"));
                }
                self.sync();
                Ok(None)
            }
            Command::UndoSession { id, confirmed } => self.undo_session(id, confirmed).await,
            Command::RedoSession { id } => self.redo_session(id).await,
            Command::PauseSession { id } => {
                self.jobs.stop(&id).map_err(refused)?;
                Ok(None)
            }
            Command::ResumeSession { id } | Command::Retry { id } => {
                self.jobs.respawn(&id, exe()).await.map_err(refused)?;
                Ok(None)
            }
            Command::RunRoutine { id } => self.routine(&id, "run"),
            Command::PauseRoutine { id, paused } => {
                self.routine(&id, if paused { "pause" } else { "resume" })
            }
            Command::DeleteRoutine { id } => self.routine(&id, "rm"),
            Command::SetSetting { scope, key, value } => {
                let page = self
                    .settings_page()
                    .ok_or_else(|| Rejected::new("there is no folder of tmrw for the settings"))?;
                page.set(&scope, &key, &value).map_err(Rejected::new)?;
                self.resend_projects();
                Ok(None)
            }
            Command::ResetSetting { scope, key } => {
                let page = self
                    .settings_page()
                    .ok_or_else(|| Rejected::new("there is no folder of tmrw for the settings"))?;
                page.reset(&scope, &key).map_err(Rejected::new)?;
                self.resend_projects();
                Ok(None)
            }
            Command::SetSandboxMode { mode } => {
                super::system::change_sandbox(super::system::SandboxChange::Mode(mode))
                    .map_err(Rejected::new)?;
                // The sessions that run switch at once, as `/sandbox mode` does, and answer with
                // `SandboxChanged`.
                let mode = match mode {
                    tmrw_web_types::SandboxMode::AutoAllow => "auto-allow",
                    tmrw_web_types::SandboxMode::Regular => "regular",
                    tmrw_web_types::SandboxMode::Off => "off",
                };
                self.jobs
                    .command_all(&tmrw_core::Command::Sandbox { mode: mode.into() });
                Ok(None)
            }
            Command::SetSandboxStrict { strict } => {
                super::system::change_sandbox(super::system::SandboxChange::Strict(strict))
                    .map_err(Rejected::new)?;
                Ok(None)
            }
            Command::ExcludeSandboxCommand { pattern } => {
                super::system::change_sandbox(super::system::SandboxChange::Exclude(pattern))
                    .map_err(Rejected::new)?;
                Ok(None)
            }
            Command::AddPermissionRule {
                session,
                behavior,
                rule,
                place,
            } => {
                let folder = self.folder(&session)?;
                let text =
                    tokio::task::spawn_blocking(move || folder.add_rule(behavior, &rule, place))
                        .await
                        .map_err(|error| Rejected::new(error.to_string()))?;
                Ok(Some(answer(text)))
            }
            Command::RemovePermissionRule { session, rule } => {
                let folder = self.folder(&session)?;
                let text = tokio::task::spawn_blocking(move || folder.remove_rule(&rule))
                    .await
                    .map_err(|error| Rejected::new(error.to_string()))?;
                Ok(Some(answer(text)))
            }
            Command::SaveMemoryFile {
                session,
                path,
                text,
            } => {
                let folder = self.folder(&session)?;
                tokio::task::spawn_blocking(move || folder.save_memory(&path, &text))
                    .await
                    .map_err(|error| Rejected::new(error.to_string()))?
                    .map_err(Rejected::new)?;
                Ok(None)
            }
            Command::SetAutoMemory { session, on } => {
                let folder = self.folder(&session)?;
                tokio::task::spawn_blocking(move || folder.set_auto_memory(on))
                    .await
                    .map_err(|error| Rejected::new(error.to_string()))?
                    .map_err(Rejected::new)?;
                Ok(None)
            }
            Command::RunMaintenance { id } => {
                super::system::run_maintenance(&self.data, &id).map_err(Rejected::new)?;
                Ok(None)
            }
            Command::AnswerServiceOffer { install } => {
                let dirs = tmrw_config::Dirs::from_env()
                    .map_err(|error| Rejected::new(error.to_string()))?;
                super::ServiceOffer::new(&dirs)
                    .answer(install)
                    .map_err(Rejected::new)?;
                Ok(None)
            }
            Command::CleanWorktrees { .. } => {
                let projects: Vec<PathBuf> =
                    self.jobs.list().into_iter().map(|card| card.cwd).collect();
                super::system::clean(&projects).await;
                Ok(None)
            }
            Command::RevokeDevice { name } => {
                Devices::new(&self.data)
                    .revoke_named(&name)
                    .map_err(Rejected::new)?;
                Ok(None)
            }
            Command::SaveFile {
                project,
                path,
                text,
            } => {
                let code = self.code(&project)?;
                tokio::task::spawn_blocking(move || code.save(&path, &text))
                    .await
                    .map_err(|error| Rejected::new(error.to_string()))?
                    .map_err(Rejected::new)?;
                Ok(None)
            }
            Command::SetExtension {
                name,
                project,
                enabled,
            } => {
                let page = self.extensions_page()?;
                let project = project.filter(|id| self.vue().projects.contains_key(id));
                tokio::task::spawn_blocking(move || page.set(&name, project.as_deref(), enabled))
                    .await
                    .map_err(|error| Rejected::new(error.to_string()))?
                    .map_err(Rejected::new)?;
                Ok(None)
            }
            Command::SaveSkill {
                name,
                project,
                text,
            } => {
                let page = self.extensions_page()?;
                let project = self.known_project(project)?;
                tokio::task::spawn_blocking(move || page.save(project.as_deref(), &name, &text))
                    .await
                    .map_err(|error| Rejected::new(error.to_string()))?
                    .map_err(Rejected::new)?;
                Ok(None)
            }
            Command::InstallSkill { source, project } => {
                let page = self.extensions_page()?;
                let project = self.known_project(project)?;
                let text =
                    tokio::task::spawn_blocking(move || page.install(project.as_deref(), &source))
                        .await
                        .map_err(|error| Rejected::new(error.to_string()))?
                        .map_err(Rejected::new)?;
                Ok(Some(Reply::Answer {
                    text,
                    actions: Vec::new(),
                }))
            }
            Command::MoveSkill {
                name,
                project,
                to_project,
                keep,
            } => {
                let page = self.extensions_page()?;
                let project = self.known_project(Some(project))?.unwrap_or_default();
                tokio::task::spawn_blocking(move || {
                    page.relocate(&project, &name, to_project, keep)
                })
                .await
                .map_err(|error| Rejected::new(error.to_string()))?
                .map_err(Rejected::new)?;
                Ok(None)
            }
            Command::AddMcpServer {
                name,
                project,
                scope,
                server,
            } => {
                let page = self.extensions_page()?;
                let project = self.known_project(project)?;
                let text = page
                    .add_mcp(project.as_deref(), name, scope, server)
                    .await
                    .map_err(Rejected::new)?;
                Ok(Some(Reply::Answer {
                    text,
                    actions: Vec::new(),
                }))
            }
            Command::RemoveMcpServer { name, project } => {
                let page = self.extensions_page()?;
                let project = self.known_project(project)?;
                let text = page
                    .remove_mcp(project.as_deref(), name)
                    .await
                    .map_err(Rejected::new)?;
                Ok(Some(Reply::Answer {
                    text,
                    actions: Vec::new(),
                }))
            }
            Command::SetAutopilot { objective, mode } => {
                let project = objective.split_once('#').map_or("", |(project, _)| project);
                if !self.piloted_roots().iter().any(|root| root == project) {
                    return Err(Rejected::new(format!(
                        "{project} is not a project of the daemon: add it to pilot its backlog"
                    )));
                }
                self.modes().set(&objective, mode).map_err(Rejected::new)?;
                Ok(None)
            }
            Command::SetAutopilotGlobal { enabled } => {
                self.modes().set_global(enabled).map_err(Rejected::new)?;
                Ok(None)
            }
            Command::SetProjectPilot { project, enabled } => {
                self.piloted_project(&project)?;
                self.modes()
                    .set_project(&project, enabled)
                    .map_err(Rejected::new)?;
                if enabled && let Ok(dirs) = tmrw_config::Dirs::from_env() {
                    let pilot = super::autopilot::pilot_state(&self.data, &project).1;
                    super::level::follow_pilot(
                        dirs.config(),
                        &self.data,
                        Path::new(&project),
                        pilot,
                    )
                    .map_err(Rejected::new)?;
                }
                self.resend_projects();
                Ok(None)
            }
            Command::SetPilot { project, pilot } => {
                self.piloted_project(&project)?;
                self.modes()
                    .set_pilot(&project, pilot)
                    .map_err(Rejected::new)?;
                if let Ok(dirs) = tmrw_config::Dirs::from_env() {
                    super::level::follow_pilot(
                        dirs.config(),
                        &self.data,
                        Path::new(&project),
                        pilot,
                    )
                    .map_err(Rejected::new)?;
                }
                self.resend_projects();
                Ok(None)
            }
            Command::PilotNext { project } => {
                self.piloted_project(&project)?;
                self.modes().set_go(&project, true).map_err(Rejected::new)?;
                Ok(None)
            }
            Command::PilotNextGroup { group } => {
                let known = super::projects::ProjectList::new(&self.data)
                    .registry()
                    .load()
                    .is_ok_and(|registry| registry.groups().iter().any(|g| g.id() == group));
                if !known {
                    return Err(Rejected::new(format!(
                        "{group} is not a group of the daemon"
                    )));
                }
                self.modes()
                    .set_group_go(&group, true)
                    .map_err(Rejected::new)?;
                Ok(None)
            }
            Command::JoinHost { code } => {
                let dirs = tmrw_config::Dirs::from_env()
                    .map_err(|_| Rejected::new("there is no folder of tmrw for the hosts"))?;
                let host = crate::remote::join(&dirs, &code)
                    .await
                    .map_err(Rejected::new)?;
                Ok(Some(Reply::Answer {
                    text: host,
                    actions: Vec::new(),
                }))
            }
            Command::AddHost {
                host,
                accounts,
                dev,
            } => {
                let dirs = tmrw_config::Dirs::from_env()
                    .map_err(|_| Rejected::new("there is no folder of tmrw for the hosts"))?;
                let channel = crate::update::channel_name(&dirs);
                let mut log = Vec::new();
                let text = crate::remote::add(&dirs, &host, &channel, dev, &accounts, &mut log)
                    .await
                    .map_err(Rejected::new)?;
                Ok(Some(Reply::Answer {
                    text,
                    actions: Vec::new(),
                }))
            }
            Command::ForgetHost { host } => {
                let dirs = tmrw_config::Dirs::from_env()
                    .map_err(|_| Rejected::new("there is no folder of tmrw for the hosts"))?;
                match crate::remote::forget(&dirs.config().join("remotes.json"), &host) {
                    Ok(true) => Ok(None),
                    Ok(false) => Err(Rejected::new(format!("no remote named {host}"))),
                    Err(error) => Err(Rejected::new(error.to_string())),
                }
            }
            Command::SetAutoSwitch { enabled } => {
                let dirs = tmrw_config::Dirs::from_env()
                    .map_err(|_| Rejected::new("there is no folder of tmrw for the accounts"))?;
                super::accounts::set_auto_switch(&dirs.accounts_registry(), enabled)
                    .await
                    .map_err(Rejected::new)?;
                Ok(None)
            }
            Command::AnswerTrust { folder, trust } => {
                let folder = Path::new(&folder);
                let opened = crate::trust::Folder::new(folder, &std::env::vars().collect());
                let home = opened.home();
                if let crate::trust::Opening::Ask(question) = opened.open() {
                    // As at the terminal: yes notes what the folder runs, but for the home folder.
                    if let (_, Some(warning)) = question.answer(trust) {
                        return Err(Rejected::new(warning));
                    }
                    if trust && home {
                        self.trusted_once
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .insert(canonical(folder));
                    }
                }
                Ok(None)
            }
            Command::SwitchAccount { to, .. } => {
                let dirs = tmrw_config::Dirs::from_env()
                    .map_err(|_| Rejected::new("there is no folder of tmrw for the accounts"))?;
                super::accounts::switch(&dirs.accounts_registry(), &to)
                    .await
                    .map_err(Rejected::new)?;
                Ok(None)
            }
            Command::ConnectSource {
                project,
                source,
                target,
                token,
            } => {
                let root = PathBuf::from(&project);
                if !self.vue().projects.contains_key(&project) {
                    return Err(Rejected::new(format!("{project} is not a project")));
                }
                use tmrw_work::SourceSetting;
                let target = target
                    .map(|target| target.trim().to_owned())
                    .filter(|target| !target.is_empty());
                let named = |make: fn(String) -> SourceSetting, what: &str| {
                    target
                        .clone()
                        .map(make)
                        .ok_or_else(|| Rejected::new(format!("connecting {what} needs its name")))
                };
                let (remote, tracker) = match source {
                    TicketSource::None => (None, None),
                    TicketSource::BacklogFile => {
                        let file = root.join(tmrw_work::BacklogFile::DEFAULT);
                        if super::backlog_of(&root).is_none() {
                            if let Some(dir) = file.parent() {
                                std::fs::create_dir_all(dir)
                                    .map_err(|e| Rejected::new(e.to_string()))?;
                            }
                            std::fs::write(&file, "# Backlog\n")
                                .map_err(|e| Rejected::new(e.to_string()))?;
                        }
                        (Some(None), None)
                    }
                    TicketSource::GithubIssues => {
                        let repo = super::projects::github_remote(&root).ok_or_else(|| {
                            Rejected::new(format!("{project} has no GitHub remote"))
                        })?;
                        (Some(Some(SourceSetting::Github(repo))), Some("github"))
                    }
                    TicketSource::GithubProjects => (
                        Some(Some(named(SourceSetting::GithubProject, "a GitHub board")?)),
                        Some("github"),
                    ),
                    TicketSource::Linear => (
                        Some(Some(named(SourceSetting::Linear, "a Linear team")?)),
                        Some("linear"),
                    ),
                    TicketSource::Jira => (
                        Some(Some(named(SourceSetting::Jira, "a Jira project")?)),
                        Some("jira"),
                    ),
                    TicketSource::Command => (
                        Some(Some(named(SourceSetting::Command, "a program")?)),
                        None,
                    ),
                };
                if let (Some(tracker), Some(token)) = (
                    tracker,
                    token.as_deref().filter(|token| !token.trim().is_empty()),
                ) {
                    super::save_tracker_token(tracker, token).map_err(Rejected::new)?;
                }
                self.work.connect(root, remote).map_err(Rejected::new)?;
                Ok(None)
            }
            Command::SyncTickets { project } => {
                for root in self.vue().projects.keys() {
                    let _ = self.work.watch(PathBuf::from(root), None);
                }
                self.work.sync(project.as_deref().map(Path::new));
                Ok(None)
            }
            Command::ApplyLever { objective, lever } => {
                let detail = self
                    .objective(&objective)
                    .flatten()
                    .ok_or_else(|| Rejected::new(format!("no objective {objective}")))?;
                let piloted = self.piloted_roots().contains(&detail.objective.project);
                let (_, remedy) = super::objectives::levers(&detail.objective, piloted)
                    .into_iter()
                    .nth(lever as usize)
                    .ok_or_else(|| Rejected::new("this lever is no longer offered"))?;
                match remedy {
                    super::objectives::Remedy::Autopilot => self
                        .modes()
                        .set(&objective, tmrw_web_types::Autopilot::Auto),
                    super::objectives::Remedy::Target(at) => {
                        self.modes().set_target(&objective, at)
                    }
                }
                .map_err(Rejected::new)?;
                self.sync();
                Ok(None)
            }
            Command::MoveUp { id } => {
                if !self.queue.move_up(&id) {
                    return Err(Rejected::new(format!("{id} is not in the queue")));
                }
                self.sync();
                Ok(None)
            }
            // A queued session starts beyond the ceiling, once; a ticket to do goes to an agent.
            Command::StartNow { id } => match self.queue.take(&id) {
                Some(queued) => {
                    let reply = self.launch(queued);
                    self.sync();
                    reply.map(Some)
                }
                None => self.give_to_agent(&id).await.map(Some),
            },
            Command::CreateTicket {
                project,
                title,
                objective,
            } => {
                let title = title.trim();
                if title.is_empty() {
                    return Err(Rejected::new("the ticket has no title"));
                }
                self.known_project(Some(project.clone()))?;
                let ticket = tmrw_work::NewTicket {
                    title: title.to_owned(),
                    objective: objective
                        .map(|name| name.trim().to_owned())
                        .filter(|name| !name.is_empty()),
                    parent: None,
                };
                self.work
                    .ask(Path::new(&project), None, super::work::Ask::Create(ticket))
                    .await
                    .map_err(Rejected::new)?;
                Ok(None)
            }
            Command::UpdateTicket {
                ticket,
                title,
                done,
                objective,
            } => {
                let (root, source, reference) = self.ticket_at(&ticket)?;
                let edit = tmrw_work::TicketEdit {
                    title: title.filter(|title| !title.trim().is_empty()),
                    state: done.map(|done| match done {
                        true => tmrw_work::TicketState::Delivered,
                        false => tmrw_work::TicketState::Todo,
                    }),
                    objective: objective
                        .map(|name| Some(name.trim().to_owned()).filter(|name| !name.is_empty())),
                };
                self.work
                    .ask(
                        &root,
                        Some(&source),
                        super::work::Ask::Update(reference, edit),
                    )
                    .await
                    .map_err(Rejected::new)?;
                Ok(None)
            }
            Command::ReorderTickets { project, tickets } => {
                self.known_project(Some(project.clone()))?;
                let root = PathBuf::from(&project);
                let github = tickets.iter().any(|id| id.starts_with("github:"));
                if github {
                    self.modes()
                        .set_order(&project, tickets)
                        .map_err(Rejected::new)?;
                    self.sync();
                    return Ok(None);
                }
                let mut order = Vec::new();
                let mut source = None;
                for id in &tickets {
                    let (of, reference) =
                        split_ticket(id).ok_or_else(|| Rejected::new(format!("no ticket {id}")))?;
                    source.get_or_insert_with(|| of.to_owned());
                    order.push(reference);
                }
                self.work
                    .ask(&root, source.as_deref(), super::work::Ask::Reorder(order))
                    .await
                    .map_err(Rejected::new)?;
                Ok(None)
            }
            Command::BacklogCreate {
                project,
                title,
                milestone,
                description,
                priority,
                labels,
                parent,
                status,
            } => {
                let title = title.trim();
                if title.is_empty() {
                    return Err(Rejected::new("the item has no title"));
                }
                self.known_project(Some(project.clone()))?;
                let draft = super::backlog::Draft {
                    title,
                    milestone,
                    description,
                    priority,
                    labels,
                    parent,
                    status,
                };
                draft
                    .create(Path::new(&project))
                    .map_err(|e| Rejected::new(e.to_string()))?;
                Ok(None)
            }
            Command::ProposeRoadmap { project, goal } => {
                self.known_project(Some(project.clone()))?;
                super::backlog::propose(Path::new(&project), goal.as_deref())
                    .map_err(Rejected::new)?;
                Ok(None)
            }
            Command::FirstRun { project, answer } => {
                self.known_project(Some(project.clone()))?;
                crate::first_run::answer(Path::new(&project), &answer).map_err(Rejected::new)?;
                Ok(None)
            }
            Command::Setup { project, answers } => {
                self.known_project(Some(project.clone()))?;
                crate::setup::Setup::new(Path::new(&project))
                    .apply(&answers)
                    .map_err(Rejected::new)?;
                Ok(None)
            }
            Command::GitIdentity {
                project,
                name,
                email,
            } => {
                self.known_project(Some(project.clone()))?;
                let root = Path::new(&project);
                let runner = crate::projects::System;
                crate::projects::ready::set_identity(&runner, root, &name, &email)
                    .and_then(|()| crate::projects::ready::first_commit(&runner, root).map(drop))
                    .map_err(Rejected::new)?;
                Ok(None)
            }
            Command::GitPublish { project } => {
                self.known_project(Some(project.clone()))?;
                let root = Path::new(&project);
                if crate::projects::ready::has_origin(root) {
                    return Err(Rejected::new(
                        "this project already has a remote repository",
                    ));
                }
                let name = root
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .ok_or_else(|| Rejected::new("this folder has no name"))?;
                crate::projects::ready::publish(&crate::projects::System, root, &name)
                    .map_err(Rejected::new)?;
                Ok(None)
            }
            Command::BacklogSetStatus { id, status } => {
                let root = self.backlog_owner(&id)?;
                super::backlog::PersonMove::new(&self.data)
                    .set_status(&root, &id, super::backlog::status(status))
                    .map_err(|e| Rejected::new(e.to_string()))?;
                Ok(None)
            }
            Command::BacklogStart { id } => {
                let root = self.backlog_owner(&id)?;
                let project = root.display().to_string();
                self.piloted_project(&project)?;
                super::backlog::start(&root, &id).map_err(Rejected::new)?;
                self.modes().set_go(&project, true).map_err(Rejected::new)?;
                Ok(None)
            }
            Command::BacklogSetSheet { id, sheet } => {
                let root = self.backlog_owner(&id)?;
                super::backlog::set_sheet(&root, &id, sheet)
                    .map_err(|e| Rejected::new(e.to_string()))?;
                Ok(None)
            }
            Command::BacklogSplit { id } => {
                let root = self.backlog_owner(&id)?;
                super::backlog::split(&root, &id).map_err(|e| Rejected::new(e.to_string()))?;
                Ok(None)
            }
            Command::BacklogTriage { id, verdict } => {
                let root = self.backlog_owner(&id)?;
                super::backlog::triage(&root, &id, verdict)
                    .map_err(|e| Rejected::new(e.to_string()))?;
                Ok(None)
            }
            Command::BacklogMerge { from, into } => {
                let root = self.backlog_owner(&from)?;
                if self.backlog_owner(&into)? != root {
                    return Err(Rejected::new("the two items are not of the same project"));
                }
                super::backlog::merge(&root, &from, &into)
                    .map_err(|e| Rejected::new(e.to_string()))?;
                Ok(None)
            }
            Command::BacklogRemove { id } => {
                let root = self.backlog_owner(&id)?;
                super::backlog::remove(&root, &id).map_err(|e| Rejected::new(e.to_string()))?;
                Ok(None)
            }
            Command::BacklogRestore { project, id } => {
                self.known_project(Some(project.clone()))?;
                super::backlog::restore(Path::new(&project), &id)
                    .map_err(|e| Rejected::new(e.to_string()))?;
                Ok(None)
            }
            Command::ViewSave { project, view } => {
                self.known_project(Some(project.clone()))?;
                super::backlog::save_view(Path::new(&project), view)
                    .map_err(|e| Rejected::new(e.to_string()))?;
                Ok(None)
            }
            Command::ViewRemove { project, slug } => {
                self.known_project(Some(project.clone()))?;
                super::backlog::remove_view(Path::new(&project), &slug)
                    .map_err(|e| Rejected::new(e.to_string()))?;
                Ok(None)
            }
            Command::BacklogRename { id, title } => {
                let title = title.trim();
                if title.is_empty() {
                    return Err(Rejected::new("the item has no title"));
                }
                let root = self.backlog_owner(&id)?;
                super::backlog::rename(&root, &id, title)
                    .map_err(|e| Rejected::new(e.to_string()))?;
                Ok(None)
            }
            Command::KeepSkill { project, name } => {
                self.known_project(Some(project.clone()))?;
                super::backlog::keep_skill(Path::new(&project), &name).map_err(Rejected::new)?;
                Ok(None)
            }
            Command::DiscardSkill { project, name } => {
                self.known_project(Some(project.clone()))?;
                super::backlog::discard_skill(Path::new(&project), &name).map_err(Rejected::new)?;
                Ok(None)
            }
            Command::BacklogUndo { id } => {
                let root = self.backlog_owner(&id)?;
                super::delivery::revert(
                    &self.data.join("journal.db"),
                    &root,
                    &id,
                    super::transitions::Change::Undone("undone by the person".to_owned()),
                )
                .map_err(Rejected::new)?;
                Ok(None)
            }
            Command::BacklogMove { id, before, after } => {
                let root = self.backlog_owner(&id)?;
                super::backlog::place(&root, &id, before.as_deref(), after.as_deref())
                    .map_err(|e| Rejected::new(e.to_string()))?;
                Ok(None)
            }
            Command::BacklogSetFields {
                project,
                id,
                set,
                unset,
            } => {
                self.known_project(Some(project.clone()))?;
                super::backlog::set_fields(Path::new(&project), &id, &set, &unset)
                    .map_err(|e| Rejected::new(e.to_string()))?;
                Ok(None)
            }
            Command::BacklogSetAfter { project, id, after } => {
                self.known_project(Some(project.clone()))?;
                super::backlog::set_after(Path::new(&project), &id, &after)
                    .map_err(|e| Rejected::new(e.to_string()))?;
                Ok(None)
            }
            Command::MilestoneSet {
                project,
                id,
                start,
                due,
                after,
                goal,
            } => {
                self.known_project(Some(project.clone()))?;
                let patch = tmrw_work::MilestonePatch {
                    start,
                    due,
                    after,
                    goal,
                };
                super::backlog::set_milestone(Path::new(&project), &id, &patch)
                    .map_err(|e| Rejected::new(e.to_string()))?;
                Ok(None)
            }
            Command::BoardSet {
                project,
                wip,
                lanes,
            } => {
                self.known_project(Some(project.clone()))?;
                super::backlog::set_board(Path::new(&project), wip, lanes)
                    .map_err(|e| Rejected::new(e.to_string()))?;
                Ok(None)
            }
            Command::GiveToAgent { ticket } => self.give_to_agent(&ticket).await.map(Some),
            Command::SetTicketRepos { ticket, repos } => {
                self.set_ticket_repos(&ticket, repos).map(|()| None)
            }
            Command::RetryPr { number } => {
                let pr = self.open_pr(number).await?;
                super::prs::retry(Path::new(&pr.project), &pr.branch)
                    .await
                    .map_err(Rejected::new)?;
                Ok(None)
            }
            Command::MergePr { number } => {
                let pr = self.open_pr(number).await?;
                super::prs::merge(Path::new(&pr.project), number)
                    .await
                    .map_err(Rejected::new)?;
                Ok(None)
            }
            Command::AddProject { host, project } => {
                if !host.is_empty() && host != crate::projects::LOCAL {
                    return Err(Rejected::new(format!(
                        "a project is only made on this machine, not on {host}"
                    )));
                }
                let list = super::projects::ProjectList::new(&self.data);
                super::projects::add(&list, project)
                    .await
                    .map_err(Rejected::new)?;
                self.sync();
                Ok(None)
            }
            Command::AnswerProposal { key, accept } => {
                self.registry_change(|registry, folders| registry.answer(&key, accept, folders))
            }
            Command::RenameGroup { group, name } => {
                self.registry_change(|registry, _| registry.rename_group(&group, &name))
            }
            Command::MergeGroups { into, from } => {
                self.registry_change(|registry, _| registry.merge_groups(&into, &from))
            }
            Command::DetachProject { group, project } => {
                self.registry_change(|registry, _| registry.detach(&group, &project))
            }
            Command::SetProjectSandbox { project, off } => {
                super::system::change_sandbox(super::system::SandboxChange::ProjectOff(
                    project, off,
                ))
                .map_err(Rejected::new)?;
                Ok(None)
            }
            Command::ArchiveProject { project, archived } => {
                self.registry_change(|registry, _| registry.archive(&project, archived))
            }
            Command::RenameProject { project, name } => {
                self.registry_change(|registry, _| registry.rename_project(&project, &name))
            }
            Command::SetProjectColor { project, color } => {
                self.registry_change(|registry, _| registry.set_project_color(&project, color))
            }
            Command::SetGroup {
                group,
                color,
                budget_cents,
                slots,
            } => self.registry_change(|registry, _| {
                let settings = crate::projects::GroupSettings {
                    color,
                    budget_cents,
                    slots,
                };
                registry.set_settings(&group, settings)
            }),
            Command::Commit { project, message } => {
                let code = self.code(&project)?;
                tokio::task::spawn_blocking(move || code.commit(&message))
                    .await
                    .map_err(|error| Rejected::new(error.to_string()))?
                    .map_err(Rejected::new)?;
                Ok(None)
            }
        }
    }

    fn workspace(&self) -> Option<Arc<tmrw_web::Workspace>> {
        self.workspace
            .as_ref()
            .map(|workspace| workspace.read.clone())
    }

    fn skill(
        &self,
        project: Option<&str>,
        name: &str,
    ) -> Option<Option<tmrw_web_types::SkillText>> {
        let project = project.filter(|id| self.vue().projects.contains_key(*id));
        Some(self.extensions_page().ok()?.skill(project, name))
    }

    fn marketplace(&self) -> Option<Vec<tmrw_web_types::MarketPlugin>> {
        Some(self.extensions_page().ok()?.marketplace())
    }

    fn extensions(&self, project: Option<&str>) -> Option<tmrw_web_types::Extensions> {
        let project = project.filter(|id| self.vue().projects.contains_key(*id));
        let mut page = self.extensions_page().ok()?.list(project);
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| {
                i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX)
            });
        let week_ago = now.saturating_sub(7 * 24 * 3600 * 1000);
        let plugins = tmrw_store::Journal::open(self.data.join("journal.db"))
            .and_then(|journal| journal.plugin_tokens_since(week_ago))
            .unwrap_or_default();
        page.items.extend(
            plugins
                .into_iter()
                .map(|(name, tokens)| tmrw_web_types::Extension {
                    kind: tmrw_web_types::ExtensionKind::Plugin,
                    scope: format!("plugin:{name}"),
                    name,
                    model: None,
                    description: String::new(),
                    uses_7d: None,
                    tokens_7d: Some(tokens),
                    enabled: true,
                }),
        );
        Some(page)
    }

    fn history(
        &self,
        q: &str,
        state: Option<SessionState>,
        repo: Option<&str>,
        source: Option<&str>,
        hits_from: usize,
        after: Option<&str>,
    ) -> Option<tmrw_web_types::History> {
        let journal = tmrw_store::Journal::open(self.data.join("journal.db")).ok()?;
        let (projects, rows) = self.journal_scope();
        let filter = super::journal_page::Filter {
            q: q.to_owned(),
            state,
            repo: repo.map(str::to_owned),
            source: source.map(str::to_owned),
            hits_from,
            after: after.and_then(super::journal_page::Cursor::parse),
        };
        let external = self.external_index().sessions();
        Some(
            super::journal_page::JournalPage::new(&journal, &projects, &rows)
                .with_external(external)
                .history(&filter),
        )
    }

    fn external(&self, key: &str) -> Option<Result<tmrw_web_types::ExternalThread, Rejected>> {
        let index = self.external_index();
        let session = index.find(key)?;
        Some(
            index
                .thread(key)
                .map(|turns| tmrw_web_types::ExternalThread {
                    key: session.key(),
                    source: session.tool.label().to_owned(),
                    title: session.title,
                    cwd: session.cwd,
                    project: session.project,
                    turns: turns
                        .into_iter()
                        .map(|turn| tmrw_web_types::ExternalTurn {
                            assistant: turn.assistant,
                            text: turn.text,
                            files: turn.files,
                        })
                        .collect(),
                })
                .map_err(Rejected::new),
        )
    }

    fn capacity(&self, project: Option<&str>) -> Option<tmrw_web_types::CapacityReport> {
        let journal = tmrw_store::Journal::open(self.data.join("journal.db")).ok()?;
        let (projects, _) = self.journal_scope();
        let now = jiff::Timestamp::now().to_zoned_datetime(jiff::tz::TimeZone::system());
        let to = now.timestamp().as_second();
        let midnight = now
            .start_of_day()
            .map_or(to - to % DAY, |day| day.timestamp().as_second());
        let scoped: Vec<String> = projects
            .iter()
            .filter(|key| project.is_none_or(|only| only == key.as_str()))
            .cloned()
            .collect();
        let mut report = super::capacity::report(&journal, &projects, &scoped, to, midnight);
        report.week_pct = week_used();
        report.accounts = tmrw_config::Dirs::from_env()
            .ok()
            .map(|dirs| super::accounts::weeks(&dirs.accounts_registry(), Some(&journal), midnight))
            .unwrap_or_default();
        Some(report)
    }

    fn summary(&self, project: Option<&str>) -> Option<tmrw_web_types::EveningSummary> {
        let now = jiff::Timestamp::now().as_second();
        let notes = crate::release_notes::ReleaseNotes::embedded(env!("TMRW_VERSION"), &self.data);
        let productivity = super::productivity::Productivity::new(&self.data);
        let mut summary = productivity.evening(
            now,
            notes
                .and_then(|notes| notes.unseen(tmrw_config::Lang::Fr))
                .as_deref(),
            |ticket| project.is_none_or(|root| ticket_in(ticket, root)),
        );
        let roots: Vec<PathBuf> = self
            .vue()
            .projects
            .keys()
            .filter(|key| project.is_none_or(|only| only == key.as_str()))
            .map(PathBuf::from)
            .collect();
        summary.cost_cents = super::productivity::day_cost_cents(
            &self.data,
            now,
            project.is_some().then_some(roots.as_slice()),
        );
        summary.conflicts =
            super::backlog::conflicts(&roots, |ticket| productivity.taken_at(ticket), now);
        summary.milestones = super::backlog::health_of(&roots, &productivity.flow(), now);
        for watched in self.work.tickets(&roots) {
            let ticket = watched.row.ticket;
            let list = match tmrw_work::TicketState::parse(&ticket.state) {
                Some(tmrw_work::TicketState::Working) => &mut summary.in_progress,
                Some(
                    tmrw_work::TicketState::Waiting
                    | tmrw_work::TicketState::Todo
                    | tmrw_work::TicketState::Paused,
                ) => &mut summary.waiting,
                _ => continue,
            };
            if list.len() < EVENING_LISTED {
                list.push(ticket.title);
            }
        }
        if let Ok(journal) = tmrw_store::Journal::open(self.data.join("journal.db")) {
            summary.decided = journal
                .inbox_settled_lately((now - DAY) * 1000, EVENING_READ)
                .unwrap_or_default()
                .iter()
                .filter(|entry| project.is_none_or(|only| entry.project == only))
                .filter(|entry| !productivity.undone(&entry.id))
                // Of the person's answers, those to a question, a merge, and the notices read: the
                // bell keeps them for the day. A budget tells its outcome elsewhere.
                .filter(|entry| {
                    entry.settled_by != Some(tmrw_core::SettledBy::Person)
                        || matches!(
                            entry.kind,
                            tmrw_core::InboxKind::Question
                                | tmrw_core::InboxKind::Framing
                                | tmrw_core::InboxKind::Merge
                                | tmrw_core::InboxKind::Notice
                        )
                })
                .filter_map(|entry| {
                    let by_you = entry.settled_by == Some(tmrw_core::SettledBy::Person);
                    let decision = inbox_decision(entry)?;
                    Some(tmrw_web_types::DecidedForYou {
                        id: entry.id.clone(),
                        inverse: !by_you && inverse_of(entry).is_some(),
                        title: decision.title,
                        // A notice read chose nothing; an answer with no choice took the recommendation.
                        chosen: if entry.kind == tmrw_core::InboxKind::Notice {
                            None
                        } else if by_you {
                            person_choice(entry).or(decision.recommended)
                        } else {
                            decision.recommended
                        },
                        at: entry.updated_at / 1000,
                        by_you,
                        ticket: entry_ticket(entry).and_then(|ticket| {
                            let (root, id) = super::pilot::tracked_item(&ticket)?;
                            tmrw_work::TrackedStore::open(Path::new(root))
                                .items()
                                .ok()?
                                .into_iter()
                                .find(|item| item.id == id)
                                .map(|item| item.title)
                        }),
                    })
                })
                .take(DECIDED_LISTED)
                .collect();
        }
        Some(summary)
    }

    fn summary_at(&self, at: Option<String>) -> Result<(), Rejected> {
        super::productivity::Productivity::new(&self.data)
            .set_at(at.as_deref())
            .map_err(Rejected::new)
    }

    fn summary_undo(&self, id: &str) -> Result<(), Rejected> {
        let journal = tmrw_store::Journal::open(self.data.join("journal.db"))
            .map_err(|error| Rejected::new(error.to_string()))?;
        let entry = journal
            .inbox_entry(id)
            .ok()
            .flatten()
            .filter(|entry| entry.settled_by == Some(tmrw_core::SettledBy::Delay))
            .ok_or_else(|| Rejected::new("no such decision of the delay"))?;
        let productivity = super::productivity::Productivity::new(&self.data);
        if productivity.undone(id) {
            return Err(Rejected::new("the decision was put back already"));
        }
        // The inverse runs first: when it fails, the decision stays where it was.
        if let Some(commands) = inverse_of(&entry) {
            run_inverse(&commands, std::path::Path::new(&entry.project)).map_err(Rejected::new)?;
        }
        if !productivity.undo(id) {
            return Err(Rejected::new("the decision was put back already"));
        }
        // Asked again like a fresh question: its recommendation applies after the delay of the
        // project, and the answer of the person reaches the mission through the ledger.
        // Put back on autopilot, it waits for the person instead of applying again at once.
        let delay = super::planning::framing_delay(Path::new(&entry.project))
            .filter(|delay| !delay.is_zero());
        let path = self.data.join("journal.db");
        tmrw_store::TaskGraph::open(&path)
            .and_then(|mut graph| {
                super::planning::Planning::new(&mut graph, &path).reask(
                    entry,
                    delay,
                    jiff::Timestamp::now().as_millisecond(),
                )
            })
            .map(drop)
            .map_err(|error| Rejected::new(error.to_string()))
    }

    fn evening_due(&self) -> Option<String> {
        let now = jiff::Timestamp::now().to_zoned_datetime(jiff::tz::TimeZone::system());
        let minutes = u32::try_from(now.hour()).ok()? * 60 + u32::try_from(now.minute()).ok()?;
        let productivity = super::productivity::Productivity::new(&self.data);
        if !productivity.due(&now.date().to_string(), minutes) {
            return None;
        }
        let summary = self.summary(None)?;
        Some(format!(
            "{} livrés · {} en cours · {} en attente",
            summary.delivered,
            summary.in_progress.len(),
            summary.waiting.len()
        ))
    }

    fn whats_new(&self) -> Option<tmrw_web_types::WhatsNew> {
        let notes = crate::release_notes::ReleaseNotes::embedded(env!("TMRW_VERSION"), &self.data)?;
        let english = notes.versions(tmrw_config::Lang::En);
        let versions = notes
            .versions(tmrw_config::Lang::Fr)
            .into_iter()
            .map(|(version, fr)| tmrw_web_types::VersionNotes {
                version: version.to_string(),
                en: english
                    .iter()
                    .find(|(other, _)| *other == version)
                    .map(|(_, en)| en.clone())
                    .unwrap_or_default(),
                fr,
            })
            .collect();
        Some(tmrw_web_types::WhatsNew {
            version: notes.current().to_string(),
            versions,
        })
    }

    fn tip(&self, place: &str) -> Option<String> {
        let place = super::discovery::Place::named(place)?;
        let dirs = tmrw_config::Dirs::from_env().ok()?;
        super::discovery::Discovery::new(&self.data, dirs.config())
            .tip(place)
            .map(str::to_owned)
    }

    fn tip_closed(&self) {
        if let Ok(dirs) = tmrw_config::Dirs::from_env() {
            super::discovery::Discovery::new(&self.data, dirs.config()).close();
        }
    }

    fn summary_seen(&self) {
        if let Some(notes) =
            crate::release_notes::ReleaseNotes::embedded(env!("TMRW_VERSION"), &self.data)
        {
            notes.mark_seen();
        }
    }

    fn bilan(
        &self,
        period: tmrw_web_types::BilanPeriod,
        project: Option<&str>,
        agent_time: bool,
    ) -> Option<tmrw_web_types::Bilan> {
        let ends = super::journal_page::Ends::of(self.vue().rows.values());
        let mut bilan = self.reviews.get((period, project, agent_time), ends, || {
            let journal = tmrw_store::Journal::open(self.data.join("journal.db")).ok()?;
            let (projects, rows) = self.journal_scope();
            let now = jiff::Timestamp::now().as_second();
            let mut page = super::journal_page::JournalPage::new(&journal, &projects, &rows)
                .with_deliveries(super::backlog::done_since(
                    &super::productivity::Productivity::new(&self.data).flow(),
                    now - 60 * DAY,
                ));
            if let Some(project) = project {
                page = page.within(self.folders_of(project));
            }
            if !agent_time {
                page = page.without_agent_time();
            }
            Some(page.bilan(period, now))
        })?;
        bilan.capacity_pct = week_used();
        Some(bilan)
    }

    async fn discover(
        &self,
        _host: &str,
        group: Option<&str>,
    ) -> Option<tmrw_web_types::Discovery> {
        let known: Vec<String> = self.vue().projects.keys().cloned().collect();
        let list = super::projects::ProjectList::new(&self.data);
        let repos = match group {
            Some(group) => super::projects::org_repos(&list, group).await,
            None => super::projects::repos().await,
        };
        let workspace = list.registry().folders().workspace().to_path_buf();
        let mut places = vec![workspace.clone()];
        if let Ok(registry) = list.registry().load() {
            places.extend(
                registry
                    .groups()
                    .iter()
                    .filter_map(|group| group.folder().map(PathBuf::from)),
            );
        }
        Some(super::projects::discover(
            &workspace, &places, &known, repos,
        ))
    }

    fn registry(&self) -> Option<tmrw_web_types::ProjectRegistry> {
        let list = super::projects::ProjectList::new(&self.data);
        list.registry()
            .load()
            .ok()
            .map(|registry| super::projects::view(&registry))
    }

    async fn pull_requests(&self, project: Option<&str>) -> Option<tmrw_web_types::PullRequests> {
        let roots: Vec<PathBuf> = self
            .vue()
            .projects
            .keys()
            .filter(|key| project.is_none_or(|only| only == key.as_str()))
            .map(PathBuf::from)
            .collect();
        let lists =
            futures::future::join_all(roots.iter().map(|root| super::prs::list(root))).await;
        let mut items: Vec<tmrw_web_types::PullRequest> = lists.into_iter().flatten().collect();
        if let Ok(journal) = tmrw_store::Journal::open(self.data.join("journal.db")) {
            for pr in &mut items {
                pr.session = journal
                    .session_for_pr(&pr.number.to_string())
                    .ok()
                    .flatten();
            }
        }
        items.sort_by_key(|pr| std::cmp::Reverse(pr.created_at));
        Some(tmrw_web_types::PullRequests {
            items,
            auto_merge: Vec::new(),
        })
    }

    async fn attachment(&self, id: &str) -> Option<Option<(String, Vec<u8>)>> {
        self.inbox.as_ref()?;
        let journal = self.data.join("journal.db");
        let id = id.to_owned();
        let found = tokio::task::spawn_blocking(move || {
            let entry = tmrw_store::Journal::open(journal)
                .ok()?
                .inbox_entry(&id)
                .ok()??;
            let file = PathBuf::from(entry.question["file"].as_str()?);
            let size = std::fs::metadata(&file).ok()?.len();
            if entry.kind != tmrw_core::InboxKind::Notice || size > ATTACHMENT_MAX {
                return None;
            }
            let name = file.file_name()?.to_string_lossy().into_owned();
            Some((name, std::fs::read(&file).ok()?))
        })
        .await
        .ok()
        .flatten();
        Some(found)
    }

    async fn delivery(&self, number: u32) -> Option<Option<tmrw_web_types::Delivery>> {
        let roots: Vec<PathBuf> = self.vue().projects.keys().map(PathBuf::from).collect();
        let mut found = None;
        for root in &roots {
            if let Some(delivery) = super::prs::delivery(root, number).await {
                found = Some(delivery);
                break;
            }
        }
        let Some(mut delivery) = found else {
            return Some(None);
        };
        let root = PathBuf::from(&delivery.project);
        let link = format!("/pull/{number}");
        let journal = super::productivity::Productivity::new(&self.data).flow();
        if let Some(item) = super::backlog::read(
            std::slice::from_ref(&root),
            &journal,
            &self.data.join("journal.db"),
            |_| 1,
        )
        .items
        .into_iter()
        .find(|item| {
            item.links
                .iter()
                .any(|l| l.kind == "pr" && l.url.ends_with(&link))
        }) {
            delivery.proof = item.proof;
            delivery.item = Some(item.id);
        }
        let subject = delivery.title.lines().next().unwrap_or_default().to_owned();
        delivery.decision = self
            .vue()
            .decisions
            .values()
            .find(|d| {
                d.kind == DecisionKind::Delivery
                    && d.project.as_deref() == Some(delivery.project.as_str())
                    && d.title.contains(&subject)
            })
            .map(|d| d.id.clone());
        if let Ok(journal) = tmrw_store::Journal::open(self.data.join("journal.db"))
            && let Ok(Some(session)) = journal.session_for_pr(&number.to_string())
        {
            let ids = [session.clone()];
            if let Ok(cost) = journal.sessions_cost(&ids) {
                delivery.equiv_cents = cost.cost_micro_usd / 10_000;
                delivery.cache_pct = cost
                    .cache_hit_rate()
                    .map_or(0, |rate| (rate * 100.0).round() as u32);
            }
            delivery.account = journal
                .session_account(&session)
                .ok()
                .flatten()
                .unwrap_or_default();
            if let Ok(times) = journal.prompt_times(&session)
                && let (Some(first), Some(last)) = (times.first(), times.last())
            {
                delivery.secs = u32::try_from((last - first).max(0) / 1000).unwrap_or(u32::MAX);
            }
        }
        Some(Some(delivery))
    }

    fn tickets(&self) -> Option<Vec<tmrw_web_types::Ticket>> {
        Some(self.web_tickets())
    }

    fn backlog(&self, project: Option<&str>) -> Option<tmrw_web_types::Backlog> {
        let roots: Vec<PathBuf> = self
            .vue()
            .projects
            .keys()
            .filter(|key| project.is_none_or(|only| only == key.as_str()))
            .map(PathBuf::from)
            .collect();
        let journal = super::productivity::Productivity::new(&self.data).flow();
        Some(super::backlog::read(
            &roots,
            &journal,
            &self.data.join("journal.db"),
            |root| share_of(&self.data, root).map_or(1, |share| share.places()),
        ))
    }

    fn backlog_metrics(
        &self,
        project: &str,
        filter: &str,
    ) -> Option<tmrw_web_types::BacklogMetrics> {
        self.vue().projects.contains_key(project).then_some(())?;
        let journal = super::productivity::Productivity::new(&self.data).flow();
        super::backlog::metrics(
            Path::new(project),
            filter,
            &journal,
            jiff::Timestamp::now().as_second(),
        )
    }

    fn setup(&self, project: &str) -> Option<tmrw_web_types::SetupReport> {
        self.vue().projects.contains_key(project).then_some(())?;
        let root = Path::new(project);
        Some(crate::setup::Setup::new(root).report(crate::setup::git_state(root)))
    }

    fn compat(&self, project: &str) -> Option<tmrw_web_types::CompatReport> {
        self.vue().projects.contains_key(project).then_some(())?;
        let dirs = tmrw_config::Dirs::from_env().ok()?;
        let vars = tmrw_config::Env::from_process().into_vars();
        Some(crate::doctor::Checkup::new(Path::new(project), dirs, &vars).compat(project))
    }

    fn autonomy(&self, project: &str) -> Option<tmrw_web_types::AutonomyView> {
        let slots = self.vue().projects.get(project)?.slots;
        let dirs = tmrw_config::Dirs::from_env().ok();
        let screen = super::autonomy_view::AutonomyScreen::new(
            &self.data,
            dirs.as_ref().map(tmrw_config::Dirs::config),
            Path::new(project),
        );
        // The places the rows of the projects carry, as the sessions are started by.
        let screen = match usize::try_from(slots) {
            Ok(places) if places > 0 => screen.with_places(places),
            _ => screen,
        };
        Some(screen.view())
    }

    fn backlog_proof(&self, project: &str, id: &str, shot: &str) -> Option<Vec<u8>> {
        self.vue().projects.contains_key(project).then_some(())?;
        super::backlog::proof_shot(Path::new(project), id, shot)
    }

    fn record_client_error(&self, error: tmrw_web_types::ClientErrorReport) -> bool {
        let now = jiff::Timestamp::now().as_second();
        super::client_errors::ClientErrors::new(&self.data).record(
            error,
            env!("CARGO_PKG_VERSION"),
            now,
        )
    }

    fn client_errors(&self) -> Option<Vec<tmrw_web_types::ClientError>> {
        Some(super::client_errors::ClientErrors::new(&self.data).list())
    }

    fn objective(&self, id: &str) -> Option<Option<tmrw_web_types::ObjectiveDetail>> {
        let journal = tmrw_store::Journal::open(self.data.join("journal.db")).ok();
        let now = jiff::Timestamp::now().as_second();
        Some(
            super::objectives::detail(id, self.web_tickets(), journal.as_ref(), now).map(
                |mut detail| {
                    detail.objective = self.piloted(vec![detail.objective]).remove(0);
                    let piloted = self.piloted_roots().contains(&detail.objective.project);
                    detail.levers = super::objectives::levers(&detail.objective, piloted)
                        .into_iter()
                        .map(|(lever, _)| lever)
                        .collect();
                    detail
                },
            ),
        )
    }

    fn uploads(&self) -> Option<tmrw_web::Uploads> {
        Some(tmrw_web::Uploads::new(self.data.join("uploads")))
    }

    fn code_root(&self, project: Option<&str>) -> Option<(String, PathBuf)> {
        let id = project.filter(|id| self.vue().projects.contains_key(*id))?;
        Some((id.to_owned(), PathBuf::from(id)))
    }

    fn settings(&self, scope: &str) -> Option<Result<tmrw_web_types::SettingsDoc, Rejected>> {
        Some(self.settings_page()?.doc(scope).map_err(Rejected::new))
    }

    async fn route(&self, project: &str) -> Option<tmrw_web_types::HostRoute> {
        let dirs = tmrw_config::Dirs::from_env().ok()?;
        let registry = crate::projects::RegistryFile::of_machine(&self.data);
        let hosts = super::routing::SshHosts::of(&dirs);
        let running = self.running();
        let free = session_cap(running).saturating_sub(running);
        let routed = super::routing::Dispatch::new(&registry, &hosts)
            .route(Path::new(project), None, free)
            .await
            .ok()?;
        Some(routed.view())
    }

    async fn system(&self) -> Option<tmrw_web_types::SystemReport> {
        let cards = self.jobs.list();
        let projects: Vec<PathBuf> = cards.iter().map(|card| card.cwd.clone()).collect();
        let titles = |id: &str| {
            cards
                .iter()
                .find(|card| card.id == id)
                .map(|card| card.name.clone())
                .unwrap_or_else(|| id.chars().take(8).collect())
        };
        let remotes = tmrw_config::Dirs::from_env()
            .map(|dirs| crate::remote::hosts(&dirs.config().join("remotes.json")))
            .unwrap_or_default();
        Some(super::system::report(&self.data, &projects, remotes, &titles).await)
    }

    fn session_settings(&self, id: &str) -> Option<tmrw_web_types::SessionSettings> {
        self.folder(id).ok().map(|folder| folder.settings())
    }

    async fn delete_session(&self, id: &str) -> Result<(), Rejected> {
        self.jobs.remove(id).map(drop).map_err(refused)
    }

    fn terminals(&self) -> Option<Arc<dyn Terminals>> {
        Some(self.terminals.clone())
    }

    fn shared_page(&self, token: &str) -> Option<String> {
        tmrw_store::Journal::open(self.data.join("journal.db"))
            .and_then(|journal| journal.shared_page(token))
            .ok()
            .flatten()
    }
}

/// The rows of the sessions, numbered as they change.
#[derive(Default)]
struct Vue {
    /// The name and color the user gave each folder in the registry, by path.
    named: BTreeMap<String, (Option<String>, Option<u8>)>,
    seq: u64,
    rows: BTreeMap<String, Session>,
    routines: BTreeMap<String, Routine>,
    /// The folders the sessions work in.
    projects: BTreeMap<String, Project>,
    /// The requests the sessions wait on, by `session/request`.
    decisions: BTreeMap<String, Decision>,
    /// The decisions put aside (`SnoozeDecision`), until when.
    snoozed: BTreeMap<String, (std::time::Instant, Decision)>,
    /// The state each session last pushed, which its row carries.
    progress: BTreeMap<String, tmrw_web_types::ProgressLine>,
    /// The background tasks each session runs now, which its row carries.
    running: BTreeMap<String, Vec<tmrw_web_types::BackgroundTask>>,
    /// What each session did last, which its row carries.
    doing: BTreeMap<String, tmrw_web_types::Doing>,
    kept: VecDeque<Delta>,
    /// The last change of the skills told, and when: the sessions that saw the same one on disk
    /// tell it once.
    skills: Option<(Vec<String>, Vec<String>, std::time::Instant)>,
    /// The last sandbox mode a session told.
    sandbox: Option<String>,
    /// The title read in the journal of each session without a name, with the `updated` of its
    /// card then: read again only once the card moved.
    openings: BTreeMap<String, (u64, String)>,
    /// The step of its ticket each session of the pilot runs, read in the task graph.
    steps: BTreeMap<String, tmrw_web_types::SessionStep>,
}

impl Vue {
    /// The cards without a name whose title in the journal is to read (again), with their `updated`.
    fn untitled(&self, cards: &[Card]) -> Vec<(String, u64)> {
        cards
            .iter()
            .filter(|card| !named(card))
            .filter(|card| {
                self.openings
                    .get(&card.id)
                    .is_none_or(|(at, _)| *at != card.updated)
            })
            .map(|card| (card.id.clone(), card.updated))
            .collect()
    }

    /// Keeps the names and colors the user gave the projects of `registry`.
    fn learn_registry(&mut self, registry: &crate::projects::Registry) {
        self.named = registry
            .projects()
            .iter()
            .flat_map(|project| {
                project.copies().iter().map(move |copy| {
                    let path = copy.path().to_owned();
                    let folder = Path::new(&path)
                        .file_name()
                        .map(|name| name.to_string_lossy().into_owned());
                    let name = (folder.as_deref() != Some(project.name()))
                        .then(|| project.name().to_owned());
                    (path, (name, project.color()))
                })
            })
            .collect();
    }

    /// Keeps the titles read for `read`, and forgets those of the sessions no card shows.
    fn learn_openings(&mut self, read: Vec<(String, u64, String)>, cards: &[Card]) {
        for (id, at, title) in read {
            self.openings.insert(id, (at, title));
        }
        self.openings
            .retain(|id, _| cards.iter().any(|card| &card.id == id));
    }

    /// Keeps the step each session of `steps` runs, which its row carries.
    fn learn_steps(&mut self, steps: BTreeMap<String, tmrw_web_types::SessionStep>) {
        self.steps = steps;
    }

    /// The pilot's state or a backlog file moved: the pages that show tickets read them again.
    fn backlog_changed(&mut self) -> Vec<Delta> {
        self.number(vec![Change::BacklogChanged {}])
    }

    /// A session told its sandbox mode: a delta when it is not the one told last.
    fn sandbox_changed(&mut self, mode: &str) -> Vec<Delta> {
        if self.sandbox.as_deref() == Some(mode) {
            return Vec::new();
        }
        self.sandbox = Some(mode.to_owned());
        self.number(vec![Change::SandboxChanged {
            mode: mode.to_owned(),
        }])
    }

    /// The skills changed on disk: a delta, unless another session told the same change just before.
    fn skills_changed(&mut self, added: &[String], removed: &[String]) -> Vec<Delta> {
        let now = std::time::Instant::now();
        let told = self.skills.as_ref().is_some_and(|(a, r, at)| {
            a == added
                && r == removed
                && now.duration_since(*at) < std::time::Duration::from_secs(5)
        });
        if told {
            return Vec::new();
        }
        self.skills = Some((added.to_vec(), removed.to_vec(), now));
        self.number(vec![Change::SkillsChanged {
            added: added.to_vec(),
            removed: removed.to_vec(),
        }])
    }

    /// Puts the rows in line with the cards; the deltas it took.
    /// `added` are the projects added by hand, which have no session yet.
    fn refresh(
        &mut self,
        cards: &[Card],
        queued: &[super::queue::Queued],
        away: &[Session],
        routines: Vec<Routine>,
        added: &[String],
        resumes: &BTreeMap<String, i64>,
    ) -> Vec<Delta> {
        let mut rows: BTreeMap<String, Session> = cards
            .iter()
            .map(|card| {
                let mut row = row(card);
                if row.title.is_empty()
                    && let Some((_, title)) = self.openings.get(&card.id)
                {
                    row.title.clone_from(title);
                }
                (card.id.clone(), row)
            })
            .chain(
                queued
                    .iter()
                    .map(|queued| (queued.id.clone(), queued_row(queued))),
            )
            .chain(away.iter().map(|row| (row.id.clone(), row.clone())))
            .collect();
        self.progress.retain(|id, _| rows.contains_key(id));
        for (id, line) in &self.progress {
            if let Some(row) = rows.get_mut(id) {
                row.progress.get_or_insert_with(|| line.clone());
            }
        }
        self.doing.retain(|id, _| rows.contains_key(id));
        for (id, doing) in &self.doing {
            if let Some(row) = rows.get_mut(id) {
                row.doing = Some(doing.clone());
            }
        }
        self.running.retain(|id, _| rows.contains_key(id));
        for (id, tasks) in &self.running {
            if let Some(row) = rows.get_mut(id) {
                row.running.clone_from(tasks);
            }
        }
        for (id, at) in resumes {
            if let Some(row) = rows.get_mut(id) {
                row.resumes_at = Some(*at);
            }
        }
        for (id, step) in &self.steps {
            if let Some(row) = rows.get_mut(id) {
                row.step = Some(*step);
            }
        }
        let mut changes: Vec<Change> = self
            .rows
            .keys()
            .filter(|id| !rows.contains_key(*id))
            .map(|id| Change::SessionRemove { id: id.clone() })
            .collect();
        changes.extend(
            rows.iter()
                .filter(|(id, row)| self.rows.get(*id) != Some(row))
                .map(|(_, row)| Change::SessionUpsert { value: row.clone() }),
        );
        self.rows = rows;
        let routines: BTreeMap<String, Routine> = routines
            .into_iter()
            .map(|routine| (routine.id.clone(), routine))
            .collect();
        changes.extend(
            self.routines
                .keys()
                .filter(|id| !routines.contains_key(*id))
                .map(|id| Change::RoutineRemove { id: id.clone() }),
        );
        changes.extend(
            routines
                .iter()
                .filter(|(id, routine)| self.routines.get(*id) != Some(routine))
                .map(|(_, routine)| Change::RoutineUpsert {
                    value: routine.clone(),
                }),
        );
        self.routines = routines;
        let mut projects = BTreeMap::new();
        let worked: BTreeSet<String> = cards
            .iter()
            .map(|card| super::backlog::project_of(&card.cwd).display().to_string())
            .collect();
        let home = std::env::var("HOME").ok();
        // The home folder, or a folder out of git that holds other projects, is where a session
        // started, never a project; one added by hand stays.
        let holder = |path: &str| {
            home.as_deref() == Some(path)
                || (worked.iter().chain(added).any(|other| {
                    other
                        .strip_prefix(path)
                        .is_some_and(|rest| rest.starts_with('/'))
                }) && !Path::new(path).join(".git").exists())
        };
        let paths = worked
            .iter()
            .filter(|path| !holder(path))
            .cloned()
            .chain(added.iter().cloned());
        for path in paths {
            if projects.contains_key(&path) {
                continue;
            }
            let mut project = self
                .projects
                .get(&path)
                .cloned()
                .unwrap_or_else(|| project(&path));
            let (name, color) = self.named.get(&path).cloned().unwrap_or_default();
            project.name = name;
            project.color = color.unwrap_or_else(|| folder_color(&path));
            projects.insert(path, project);
        }
        changes.extend(
            self.projects
                .keys()
                .filter(|id| !projects.contains_key(*id))
                .map(|id| Change::ProjectRemove { id: id.clone() }),
        );
        changes.extend(
            projects
                .iter()
                .filter(|(id, project)| self.projects.get(*id) != Some(project))
                .map(|(_, project)| Change::ProjectUpsert {
                    value: project.clone(),
                }),
        );
        self.projects = projects;
        // A decision goes with its session; those of the inbox stay, `follow_inbox` keeps them
        // (removed here, they came back at its next read: the queue blinked every few seconds).
        let gone: Vec<String> = self
            .decisions
            .keys()
            .filter(|id| {
                id.split_once('/')
                    .is_none_or(|(session, _)| session != INBOX && !self.rows.contains_key(session))
            })
            .cloned()
            .collect();
        for id in gone {
            self.decisions.remove(&id);
            changes.push(Change::DecisionRemove { id });
        }
        changes.extend(self.wake());
        self.number(changes)
    }

    /// The session `id` pushed its state: its row carries it; the deltas it took.
    fn progressed(&mut self, id: &str, line: tmrw_web_types::ProgressLine) -> Vec<Delta> {
        let Some(row) = self.rows.get_mut(id) else {
            return Vec::new();
        };
        self.progress.insert(id.to_owned(), line.clone());
        if row.progress.as_ref() == Some(&line) {
            return Vec::new();
        }
        row.progress = Some(line);
        let change = Change::SessionUpsert { value: row.clone() };
        self.number(vec![change])
    }

    /// The session `id` did `doing`: its row carries it; the deltas it took. The same thing seen
    /// again keeps its first time, so the row does not change at every piece of text.
    fn did(&mut self, id: &str, doing: tmrw_web_types::Doing) -> Vec<Delta> {
        let Some(row) = self.rows.get_mut(id) else {
            return Vec::new();
        };
        if row
            .doing
            .as_ref()
            .is_some_and(|last| last.kind == doing.kind && last.target == doing.target)
        {
            return Vec::new();
        }
        self.doing.insert(id.to_owned(), doing.clone());
        row.doing = Some(doing);
        let change = Change::SessionUpsert { value: row.clone() };
        self.number(vec![change])
    }

    /// The session `id` runs `tasks` in the background now; the delta of its row when they
    /// changed.
    fn ran(&mut self, id: &str, tasks: Vec<tmrw_web_types::BackgroundTask>) -> Vec<Delta> {
        let Some(row) = self.rows.get_mut(id) else {
            return Vec::new();
        };
        if row.running == tasks {
            return Vec::new();
        }
        row.running.clone_from(&tasks);
        let change = Change::SessionUpsert { value: row.clone() };
        match tasks.is_empty() {
            true => self.running.remove(id),
            false => self.running.insert(id.to_owned(), tasks),
        };
        self.number(vec![change])
    }

    /// Puts the decisions of `session` in line with `list`; the deltas it took.
    fn decide(&mut self, session: &str, list: Vec<Decision>) -> Vec<Delta> {
        let prefix = format!("{session}/");
        let mut changes: Vec<Change> = self
            .decisions
            .keys()
            .filter(|id| id.starts_with(&prefix) && !list.iter().any(|d| &d.id == *id))
            .map(|id| Change::DecisionRemove { id: id.clone() })
            .collect();
        for change in &changes {
            if let Change::DecisionRemove { id } = change {
                self.decisions.remove(id);
            }
        }
        for decision in list {
            if self.snoozed.contains_key(&decision.id) {
                continue;
            }
            if !self.decisions.contains_key(&decision.id) {
                self.decisions.insert(decision.id.clone(), decision.clone());
                changes.push(Change::DecisionUpsert { value: decision });
            }
        }
        self.number(changes)
    }

    /// Takes the decision `id` out of the Vue once it is answered; the deltas it took.
    fn decide_one_less(&mut self, id: &str) -> Vec<Delta> {
        match self.decisions.remove(id) {
            Some(_) => self.number(vec![Change::DecisionRemove { id: id.to_owned() }]),
            None => Vec::new(),
        }
    }

    /// Puts the decision `id` aside for [`SNOOZE`]; the deltas it took.
    fn snooze(&mut self, id: &str) -> Option<Vec<Delta>> {
        let decision = self.decisions.remove(id)?;
        let until = std::time::Instant::now() + SNOOZE;
        self.snoozed.insert(id.to_owned(), (until, decision));
        Some(self.number(vec![Change::DecisionRemove { id: id.to_owned() }]))
    }

    /// Brings back the decisions whose snooze ran out and whose session still waits.
    fn wake(&mut self) -> Vec<Change> {
        let now = std::time::Instant::now();
        let due: Vec<String> = self
            .snoozed
            .iter()
            .filter(|(_, (until, _))| *until <= now)
            .map(|(id, _)| id.clone())
            .collect();
        let mut changes = Vec::new();
        for id in due {
            let Some((_, decision)) = self.snoozed.remove(&id) else {
                continue;
            };
            let waits = id
                .split_once('/')
                .is_some_and(|(session, _)| self.rows.contains_key(session));
            if waits {
                self.decisions.insert(id, decision.clone());
                changes.push(Change::DecisionUpsert { value: decision });
            }
        }
        changes
    }

    /// Gives each project the places its sessions share (`places`); the deltas of those whose
    /// places changed.
    fn placed(&mut self, places: impl Fn(&str) -> u32) -> Vec<Delta> {
        let changes = self
            .projects
            .values_mut()
            .filter_map(|project| {
                let slots = places(&project.path);
                (project.slots != slots).then(|| {
                    project.slots = slots;
                    Change::ProjectUpsert {
                        value: project.clone(),
                    }
                })
            })
            .collect();
        self.number(changes)
    }

    /// Keeps the projects `fresh` read again; the deltas of those that changed.
    fn renewed(&mut self, fresh: Vec<Project>) -> Vec<Delta> {
        let mut changes = Vec::new();
        for project in fresh {
            if self.projects.get(&project.id) != Some(&project) {
                self.projects.insert(project.id.clone(), project.clone());
                changes.push(Change::ProjectUpsert { value: project });
            }
        }
        self.number(changes)
    }

    fn number(&mut self, changes: Vec<Change>) -> Vec<Delta> {
        changes
            .into_iter()
            .map(|change| {
                self.seq += 1;
                let delta = Delta {
                    seq: self.seq,
                    change,
                };
                if self.kept.len() == KEPT {
                    self.kept.pop_front();
                }
                self.kept.push_back(delta.clone());
                delta
            })
            .collect()
    }

    /// The deltas after `since`; `None` when some left the window.
    fn after(&self, since: Option<u64>) -> Option<Vec<Delta>> {
        let Some(since) = since.filter(|since| *since != self.seq) else {
            return Some(Vec::new());
        };
        if since > self.seq {
            return None;
        }
        let oldest = self.kept.front().map_or(self.seq + 1, |delta| delta.seq);
        (oldest <= since + 1).then(|| {
            self.kept
                .iter()
                .filter(|delta| delta.seq > since)
                .cloned()
                .collect()
        })
    }
}

/// The ticket `--ticket` names in the options a worker started with.
fn ticket_of(args: &[String]) -> Option<String> {
    args.iter()
        .enumerate()
        .find_map(|(at, arg)| match arg.strip_prefix("--ticket=") {
            Some(ticket) => Some(ticket.to_owned()),
            None => (arg == "--ticket")
                .then(|| args.get(at + 1).cloned())
                .flatten(),
        })
}

/// The model a session was started with: `--model`, else the `model` of the arguments of its
/// workflow (`--args {"model": …}`).
fn model_of(args: &[String]) -> Option<String> {
    let after = |flag: &str| {
        args.iter()
            .position(|arg| arg == flag)
            .and_then(|at| args.get(at + 1))
    };
    after("--model").cloned().or_else(|| {
        let json: serde_json::Value = serde_json::from_str(after("--args")?).ok()?;
        json["model"].as_str().map(str::to_owned)
    })
}

/// The title of a session: its name, else the title of the item of its ticket (a session of the
/// background has no name of its own).
fn title_of(card: &Card) -> String {
    if named(card) {
        return card.name.clone();
    }
    let ticket = ticket_of(&card.args).unwrap_or_default();
    let Some((root, id)) = super::pilot::tracked_item(&ticket) else {
        return workflow_title(&card.args).unwrap_or_default();
    };
    tmrw_work::TrackedStore::open(Path::new(root))
        .items()
        .ok()
        .and_then(|items| items.into_iter().find(|item| item.id == id))
        .map(|item| item.title)
        .unwrap_or_default()
}

/// The title of a workflow session: its script without extension, or the registered workflow's name.
fn workflow_title(args: &[String]) -> Option<String> {
    if args.first().map(String::as_str) != Some("workflow") {
        return None;
    }
    let target = args.get(1).filter(|arg| !arg.starts_with('-'))?;
    let name = if target.contains('/') || target.contains('.') {
        Path::new(target).file_stem()?.to_str()?
    } else {
        target
    };
    Some(name.to_owned())
}

/// Whether the session was given a name: not none, nor its id (`c9bf5cfe`), which a session of
/// the background carries by default.
fn named(card: &Card) -> bool {
    let name = card.name.trim();
    !name.is_empty() && !card.id.starts_with(name)
}

/// The longest title read from the journal, in characters.
const OPENING_CHARS: usize = 60;

/// The title of each session of `sessions` in the journal at `journal`: the name it was given, the
/// small model's, else its first prompt; its first line, cut at 60 characters, empty when none.
fn opening_titles(journal: &Path, sessions: Vec<(String, u64)>) -> Vec<(String, u64, String)> {
    if sessions.is_empty() {
        return Vec::new();
    }
    let Ok(journal) = tmrw_store::Journal::open(journal) else {
        return Vec::new();
    };
    sessions
        .into_iter()
        .map(|(id, at)| {
            let named = |kind| journal.title(&id, kind).ok().flatten();
            let text = named(tmrw_store::TitleKind::Custom)
                .or_else(|| named(tmrw_store::TitleKind::Ai))
                .or_else(|| journal.first_prompt(&id).ok().flatten())
                .unwrap_or_default();
            let line = text
                .lines()
                .map(str::trim)
                .find(|line| !line.is_empty())
                .unwrap_or_default();
            let title = if line.chars().count() > OPENING_CHARS {
                let cut: String = line.chars().take(OPENING_CHARS - 1).collect();
                format!("{}…", cut.trim_end())
            } else {
                line.to_owned()
            };
            (id, at, title)
        })
        .collect()
}

/// The branch checked out in `cwd`, read from its `HEAD` (a worktree holds a `.git` file that
/// names its folder); empty on a detached head or off a repository.
fn branch_of(cwd: &Path) -> String {
    let dot = cwd.join(".git");
    let dir = match std::fs::read_to_string(&dot) {
        Ok(text) => match text.trim().strip_prefix("gitdir:") {
            Some(path) => cwd.join(path.trim()),
            None => return String::new(),
        },
        Err(_) => dot,
    };
    std::fs::read_to_string(dir.join("HEAD"))
        .ok()
        .and_then(|head| {
            head.trim()
                .strip_prefix("ref: refs/heads/")
                .map(str::to_owned)
        })
        .unwrap_or_default()
}

fn row(card: &Card) -> Session {
    let (state, status) = match card.state {
        JobState::Starting => (
            SessionState::Working,
            match &card.waiting_for {
                Some(step) => format!("daemon.session_starting_step\u{1f}{step}"),
                None => "daemon.session_starting".to_owned(),
            },
        ),
        JobState::Working => (SessionState::Working, String::new()),
        JobState::Waiting => (
            SessionState::Waiting,
            card.waiting_for.clone().unwrap_or_default(),
        ),
        // Its turn is over: nothing waits for a decision of the person, and it is not done.
        JobState::Idle => (SessionState::Idle, "daemon.session_idle".to_owned()),
        JobState::Unresponsive => (
            SessionState::Failed,
            "daemon.session_unresponsive".to_owned(),
        ),
        JobState::Exited if card.crashes > 0 => {
            (SessionState::Failed, "daemon.session_stopped".to_owned())
        }
        JobState::Exited => (SessionState::Done, String::new()),
    };
    Session {
        id: card.id.clone(),
        title: title_of(card),
        project: super::backlog::project_of(&card.cwd).display().to_string(),
        branch: branch_of(&card.cwd),
        state,
        status,
        account: String::new(),
        started_at: card.started as i64,
        ended_at: (card.state == JobState::Exited).then_some(card.updated as i64),
        objective: None,
        ticket: ticket_of(&card.args),
        segments: Vec::new(),
        host: None,
        progress: None,
        resumes_at: None,
        running: Vec::new(),
        doing: None,
        model: model_of(&card.args),
        step: None,
    }
}

/// The step of its ticket each session of `cards` runs, from the task graph at `graph`, in the
/// order the pilot planned them; none read while no card works on a ticket.
fn session_steps(graph: &Path, cards: &[Card]) -> BTreeMap<String, tmrw_web_types::SessionStep> {
    if !cards.iter().any(|card| ticket_of(&card.args).is_some()) {
        return BTreeMap::new();
    }
    let steps = tmrw_store::ticket_steps(graph).unwrap_or_default();
    steps
        .values()
        .flat_map(|steps| {
            let count = u32::try_from(steps.len()).unwrap_or(u32::MAX);
            steps.iter().zip(1u32..).filter_map(move |(step, index)| {
                let session = step.session_id.clone()?;
                Some((session, tmrw_web_types::SessionStep { index, count }))
            })
        })
        .collect()
}

/// The first item of the backlog of the project at `root` still to do, for a session with no
/// plan of its own.
fn backlog_next(root: &Path) -> Option<String> {
    let snapshot = super::backlog_of(root)?.read().ok()?;
    snapshot
        .tickets()
        .iter()
        .find(|ticket| ticket.state() != tmrw_work::TicketState::Delivered)
        .map(|ticket| ticket.title().to_owned())
}

/// A session this machine started on a host, as the Vue and Sessions show it: the card its host
/// gave at the last look, in the project here, with its host.
fn away_row(away: &super::routing::Away) -> Session {
    let card = away.card.clone().unwrap_or_else(|| Card {
        id: away.id.clone(),
        name: String::new(),
        cwd: PathBuf::new(),
        pid: None,
        kind: super::jobs::Kind::Background,
        state: JobState::Starting,
        waiting_for: None,
        crashes: 0,
        started: 0,
        updated: 0,
        args: Vec::new(),
        pilot: false,
        stopped: false,
        cause: None,
    });
    Session {
        project: away.project.clone(),
        branch: away.branch.clone(),
        host: Some(away.host.clone()),
        ..row(&card)
    }
}

/// The page of a session this machine started on a host: what the last look saw of it, with the
/// diff its host gave by `session.diff`.
fn away_page(away: &super::routing::Away) -> SessionProjection {
    let row = away_row(away);
    let identity = SessionIdentity {
        id: SessionId(away.id.clone()),
        title: row.title,
        project: away.project.clone(),
        account: String::new(),
        model: String::new(),
        host: away.host.clone(),
        version: String::new(),
        worktree: away.copy.clone(),
        journal: String::new(),
        permission: PermissionMode::Ask,
        started_at: row.started_at,
        classifier: None,
    };
    let ended = matches!(row.state, SessionState::Done | SessionState::Failed);
    let mut page = SessionProjection::replay(identity, &[], ended);
    let patch = match &away.diff_error {
        Some(message) => Err(tmrw_core::SnapshotError::Failed {
            message: message.clone(),
        }),
        None => Ok(away.diff.clone()),
    };
    let diff = tmrw_core::Event::Diff {
        session_id: SessionId(away.id.clone()),
        scope: tmrw_core::DiffScope::Session,
        patch,
    };
    page.apply(&diff, jiff::Timestamp::now().as_second().max(0) as u64);
    page
}

/// A session waiting for a place, as the Sessions page shows it.
fn queued_row(queued: &super::queue::Queued) -> Session {
    let title: String = queued
        .text
        .lines()
        .next()
        .unwrap_or_default()
        .chars()
        .take(60)
        .collect();
    Session {
        id: queued.id.clone(),
        title,
        project: queued.project.clone(),
        branch: String::new(),
        state: SessionState::Queued,
        status: Phrase::new("daemon.queued").into(),
        account: String::new(),
        started_at: queued.at as i64,
        ended_at: None,
        objective: None,
        ticket: None,
        segments: Vec::new(),
        host: None,
        progress: None,
        resumes_at: None,
        running: Vec::new(),
        doing: None,
        model: None,
        step: None,
    }
}

/// The places of agents while `running` sessions run: `maxConcurrent` of the user's settings;
/// with `auto`, those running and as many more as the free cores and memory hold, as the engine
/// admits its nodes.
pub(super) fn session_cap(running: usize) -> usize {
    let cwd = std::env::current_dir().unwrap_or_default();
    let configured = tmrw_config::Dirs::from_env().ok().and_then(|dirs| {
        tmrw_config::Config::load(&cwd, dirs.config())
            .max_concurrent()
            .ok()
            .flatten()
    });
    let probe = tmrw_config::Probe::new(&cwd);
    let machine = probe.light();
    let load = tmrw_core::Load {
        cores: machine.cpus(),
        load: probe.load_average(),
        total_mb: machine.memory().map(|memory| memory.total_mb()),
        available_mb: machine.memory().map(|memory| memory.available_mb()),
        ..tmrw_core::Load::default()
    };
    tmrw_core::Admission::new(configured).capacity(running, &load)
}

/// The places a session in `project` shares, the nearest wins: `maxConcurrent` set by the
/// project itself, else the places of its group; `None` leaves it to the ceiling of the daemon.
pub(super) fn share_of(data: &Path, project: &Path) -> Option<super::queue::Share> {
    let own = tmrw_config::Dirs::from_env().ok().and_then(|dirs| {
        let effective = tmrw_config::SettingsStore::open(
            tmrw_config::Schema::builtin(),
            project,
            dirs.config(),
        )
        .get("maxConcurrent", None)
        .ok()?;
        matches!(effective.decided_by(), Some(tmrw_config::Scope::Project))
            .then(|| effective.value()?.as_u64())
            .flatten()
    });
    if let Some(places) = own {
        let places = usize::try_from(places).unwrap_or(usize::MAX);
        return Some(super::queue::Share::new(
            places,
            vec![project.to_path_buf()],
        ));
    }
    let group = crate::projects::SessionGroup::of(data, project)?;
    // The places set on the group, else the `maxConcurrent` of its folder's `tmrw.jsonc`.
    let places = match group.group().settings().slots {
        Some(slots) => usize::try_from(slots).unwrap_or(usize::MAX),
        None => {
            let dirs = tmrw_config::Dirs::from_env().ok()?;
            let folder = group.folder()?;
            let effective = tmrw_config::SettingsStore::open(
                tmrw_config::Schema::builtin(),
                folder,
                dirs.config(),
            )
            .get("maxConcurrent", None)
            .ok()?;
            matches!(effective.decided_by(), Some(tmrw_config::Scope::Project))
                .then(|| effective.value()?.as_u64())
                .flatten()
                .and_then(|places| usize::try_from(places).ok())?
        }
    };
    let folders = group
        .paths()
        .iter()
        .cloned()
        .chain(group.folder().map(Path::to_path_buf))
        .collect();
    Some(super::queue::Share::new(places, folders))
}

/// The `autonomy` setting a session started in `root` takes, as the web shows it: the user's
/// level for the project (`projects.<root>.autonomy` of the user file) over every file's.
pub(super) fn autonomy(root: &Path) -> Autonomy {
    let Ok(dirs) = tmrw_config::Dirs::from_env() else {
        return Autonomy::Cautious;
    };
    let config = tmrw_config::Config::load(root, dirs.config());
    if let Ok(Some(level)) = config.project_autonomy(root) {
        return autonomy_level(level);
    }
    let config = match crate::projects::SessionGroup::of(dirs.data(), root) {
        Some(group) => match group.folder() {
            Some(folder) => config.in_group(folder),
            None => config,
        },
        None => config,
    };
    autonomy_of(&config)
}

/// The `guardProfile` in force for a session group started in `root`.
fn guard_profile(root: &Path) -> String {
    let Ok(dirs) = tmrw_config::Dirs::from_env() else {
        return "fast".to_owned();
    };
    let config = tmrw_config::Config::load(root, dirs.config());
    config
        .guard_profile_for(root)
        .ok()
        .flatten()
        .or_else(|| config.guard_profile().ok())
        .unwrap_or("fast")
        .to_owned()
}

fn autonomy_of(config: &tmrw_config::Config) -> Autonomy {
    autonomy_level(config.autonomy().unwrap_or_default())
}

pub(super) fn autonomy_level(level: &str) -> Autonomy {
    match level {
        "balanced" => Autonomy::Balanced,
        "autonomous" => Autonomy::Autonomous,
        _ => Autonomy::Cautious,
    }
}

/// Refuses a model a client asks for (`set_model`, `--model` of a session started from the web)
/// that tmrw does not know for a session in `root`, and logs it: a model of the catalogs, an
/// alias of Claude Code (`opus`, `default`, `opusplan`), a model of an endpoint the config
/// declares (`name/model`), or a model the settings name ([`ModelSettings::declares`],
/// `executorModel`, `strongModel`, `lightModel`) is known.
///
/// [`ModelSettings::declares`]: crate::model_settings::ModelSettings::declares
fn known_model(root: &Path, model: &str) -> Result<(), Rejected> {
    let dirs = tmrw_config::Dirs::from_env().ok();
    known_model_in(root, dirs.as_ref().map(tmrw_config::Dirs::config), model)
}

/// [`known_model`], the user's files read from `config_dir` (`~/.config/tmrw`).
fn known_model_in(root: &Path, config_dir: Option<&Path>, model: &str) -> Result<(), Rejected> {
    let name = model.trim();
    if name.eq_ignore_ascii_case(tmrw_tui::AUTO_MODEL) {
        return Ok(());
    }
    let catalog = [
        tmrw_provider::ANTHROPIC,
        tmrw_provider::OPENAI,
        tmrw_provider::GEMINI,
    ]
    .iter()
    .flat_map(|provider| crate::session::catalog(provider))
    .any(|known| known.eq_ignore_ascii_case(name));
    let alias = tmrw_provider::ClaudeModel::alias(name).is_some()
        || ["default", "opusplan"]
            .iter()
            .any(|alias| alias.eq_ignore_ascii_case(name));
    if catalog || alias || config_dir.is_some_and(|dir| declared_model(root, dir, name)) {
        return Ok(());
    }
    tracing::warn!("web: unknown model {name:?} refused for {}", root.display());
    Err(Rejected::new(format!("unknown model: {name}")))
}

/// Whether the config of `root` declares `model`: on one of its endpoints, or by name.
fn declared_model(root: &Path, config_dir: &Path, model: &str) -> bool {
    let config = tmrw_config::Config::load(root, config_dir);
    let endpoint = tmrw_provider::split_endpoint(model).is_some_and(|(endpoint, _)| {
        config
            .endpoints()
            .is_ok_and(|endpoints| endpoints.contains_key(endpoint))
    });
    let named = [
        config.executor_model(),
        config.strong_model(),
        config.light_model(),
    ]
    .into_iter()
    .any(|name| name.ok().flatten() == Some(model));
    endpoint
        || named
        || crate::model_settings::ModelSettings::read(root, config_dir).declares(model)
}

/// The arguments of a session started from the composer: its model, effort, agent, budget, and
/// the permission mode of the autonomy level it chose, which wins over the `autonomy` setting.
fn start_args(session: &tmrw_web_types::NewSession) -> Vec<String> {
    let mode = match session.autonomy {
        Autonomy::Cautious => "default",
        Autonomy::Balanced => "acceptEdits",
        Autonomy::Autonomous => "bypassPermissions",
    };
    let mut args = vec![format!("--permission-mode={mode}")];
    if let Some(model) = &session.model {
        args.push(format!("--model={model}"));
    }
    if let Some(effort) = &session.effort {
        args.push(format!("--effort={effort}"));
    }
    if let Some(agent) = &session.agent {
        args.push(format!("--agent={agent}"));
    }
    if let Some(cents) = session.budget_cents.filter(|cents| *cents > 0) {
        args.push(format!("--max-budget-usd={:.2}", cents as f64 / 100.0));
    }
    args
}

/// The source and reference of the ticket id `<source> <reference>` of the page.
fn split_ticket(id: &str) -> Option<(&str, tmrw_work::TicketRef)> {
    let (source, reference) = id.rsplit_once(' ')?;
    Some((source, tmrw_work::TicketRef::parse(reference)?))
}

/// From the path, so a project keeps its color from one start to the next.
fn folder_color(path: &str) -> u8 {
    1 + (path.bytes().map(u32::from).sum::<u32>() % 3) as u8
}

/// A folder the sessions work in, seen from the daemon: its branch, its backlog file.
fn project(path: &str) -> Project {
    let root = Path::new(path);
    let branch = std::fs::read_to_string(root.join(".git/HEAD"))
        .ok()
        .and_then(|head| {
            head.trim()
                .strip_prefix("ref: refs/heads/")
                .map(str::to_owned)
        })
        .unwrap_or_default();
    Project {
        id: path.to_owned(),
        host: "local".to_owned(),
        path: path.to_owned(),
        github: super::projects::github_remote(root).is_some(),
        name: None,
        color: folder_color(path),
        branch,
        mode: None,
        pilot: tmrw_web_types::Pilot::default(),
        autonomy: autonomy(root),
        guard: guard_profile(root),
        sandbox_off: super::system::project_sandbox_off(path),
        level: super::level::wire(super::level::in_force(root)),
        ticket_source: TicketSource::None,
        repo: None,
        synced_at: None,
        backlog_file: root
            .join("docs/backlog.md")
            .is_file()
            .then(|| "docs/backlog.md".to_owned()),
        slots: 0,
        tickets: 0,
        pull_requests: 0,
        extensions: 0,
        ahead: 0,
    }
}

/// The answer that leaves a stuck session as it is: a phrase the web translates.
const LEAVE: &str = "daemon.leave";
/// The answer that takes the third rung.
const HAND_OFF: &str = "daemon.hand_off";

/// The largest file a notice offers for download from the page.
const ATTACHMENT_MAX: u64 = 100 * 1024 * 1024;

/// The prefix of the decisions of the inbox in the Vue.
const INBOX: &str = "inbox";

/// The entry of the inbox a decision id names: `inbox/<id>` as the Vue gives it, or the bare id
/// the cards, the notifications and `tmrw inbox` show. A request of a session is `<session>/<id>`.
fn inbox_id(id: &str) -> Option<&str> {
    match id.strip_prefix(&format!("{INBOX}/")) {
        Some(entry) => Some(entry),
        None => (!id.contains('/')).then_some(id),
    }
}
/// The entries of the inbox read in one page, and how often the Vue reads them again.
const INBOX_SHOWN: usize = 50;
const INBOX_EVERY: std::time::Duration = std::time::Duration::from_secs(5);
/// How often the pilot's state and the backlog files are looked at for a move.
const WATCH_EVERY: std::time::Duration = std::time::Duration::from_millis(250);

/// Where the backlog files of `roots` stand: the latest change and the count of the files of each
/// `.tmrw/backlog` (an item written, added, removed or renamed moves it).
fn backlog_stamp(roots: &[String]) -> Vec<(u128, usize)> {
    roots
        .iter()
        .map(|root| {
            let dir = Path::new(root).join(".tmrw/backlog");
            let mut stamp = (modified(&dir), 0);
            for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                stamp.0 = stamp.0.max(modified(&entry.path()));
                stamp.1 += 1;
            }
            stamp
        })
        .collect()
}

/// When `path` last changed, in nanoseconds; 0 when it is not there.
fn modified(path: &Path) -> u128 {
    std::fs::metadata(path)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |at| at.as_nanos())
}

/// Whether an entry of the inbox shows in « À toi »: every one that waits (plan § 1, B1), a
/// framing question or a question whose recommendation applies after a delay as much as a merge,
/// a budget, a plan B or a notice. Only a call to approve does not: it waits for a person in its
/// session, whose page shows it.
fn blocks(entry: &tmrw_core::InboxEntry) -> bool {
    entry.kind != tmrw_core::InboxKind::Permission
}

/// Whether the session of `entry` settles it itself, to take its answer back (a question it
/// parked, a hand-off it climbed to): every other entry is the daemon's own (merge, framing,
/// trust, budget, notice), settled in the journal at once, whatever session it names.
fn session_settles(entry: &tmrw_core::InboxEntry) -> bool {
    use tmrw_core::InboxKind;
    matches!(entry.kind, InboxKind::Question | InboxKind::Escalation)
        && entry.question["options"].is_null()
}

/// The ticket an entry waits for, from what the pilot filed it with: its card shows it.
fn entry_ticket(entry: &tmrw_core::InboxEntry) -> Option<String> {
    ["mission", "ticket"]
        .iter()
        .filter_map(|key| entry.question[*key].as_str())
        .find(|ticket| !ticket.is_empty() && !ticket.starts_with("node-"))
        .map(str::to_owned)
}

/// Every entry of the inbox that waits, oldest first: the first page alone holds the leftovers
/// of deleted projects, which the snapshot drops, and hid what came after them.
fn all_pending(
    journal: &tmrw_store::Journal,
) -> Result<Vec<tmrw_core::InboxEntry>, tmrw_store::Error> {
    let (mut entries, mut after) = (Vec::new(), 0);
    loop {
        let page = journal.inbox_pending(after, INBOX_SHOWN)?;
        entries.extend(page.entries);
        match page.next {
            Some(next) => after = next,
            None => return Ok(entries),
        }
    }
}

/// The mark of the option the model recommends: a question that has one in each of its questions
/// takes it by itself when nobody answers in time.
const RECOMMENDED: &str = "(Recommended)";

/// How long a recommendation waits once the person opened its question.
const HOLD_MS: i64 = 5 * 60 * 1000;

/// Pushes the delay of the waiting entry `id` to [`HOLD_MS`] from now when it was due sooner: the
/// person reads its question. An entry without a delay, or settled, stays as it is, even when it
/// was settled between the person's read and this write.
fn hold_decision(journal: &Path, id: &str) -> Result<(), tmrw_store::Error> {
    let journal = tmrw_store::Journal::open(journal)?;
    let now = jiff::Timestamp::now().as_millisecond();
    journal.hold_inbox(id, now + HOLD_MS, now).map(|_| ())
}

/// What the person answered an entry: the option they picked, else the words they wrote.
fn person_choice(entry: &tmrw_core::InboxEntry) -> Option<String> {
    let answer = entry.answer.as_ref()?;
    if let Some(choice) = answer["choice"]
        .as_str()
        .or_else(|| answer["text"].as_str())
        .or_else(|| answer.as_str())
    {
        return Some(choice.to_owned());
    }
    let replied = serde_json::from_value::<tmrw_tools::Answer>(answer.clone()).ok()?;
    match replied {
        tmrw_tools::Answer::Replied { replies, .. } => {
            replies.into_iter().next().map(|(_, reply)| match reply {
                tmrw_tools::Reply::Picked(picked) => picked.join(", "),
                tmrw_tools::Reply::Wrote(words) => words,
            })
        }
        _ => None,
    }
}

/// The commands that reverse what the delay applied for `entry`, when every option it picked
/// carries its `undo`; `None` when the effect cannot be taken back.
fn inverse_of(entry: &tmrw_core::InboxEntry) -> Option<Vec<String>> {
    if entry.kind != tmrw_core::InboxKind::Question {
        return None;
    }
    let inquiry = serde_json::from_value::<tmrw_tools::Inquiry>(entry.question.clone()).ok()?;
    let answer = serde_json::from_value(entry.answer.clone()?).ok()?;
    inquiry.inverse(&answer)
}

/// Runs the inverse commands one after the other in `project`, each within a minute; the first
/// to fail stops the rest and says why.
fn run_inverse(commands: &[String], project: &std::path::Path) -> Result<(), String> {
    const LIMIT: std::time::Duration = std::time::Duration::from_secs(60);
    for command in commands {
        let mut child = std::process::Command::new("sh")
            .args(["-c", command])
            .current_dir(project)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|error| format!("the inverse `{command}` does not start: {error}"))?;
        let started = std::time::Instant::now();
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) if started.elapsed() < LIMIT => {
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!("the inverse `{command}` did not end"));
                }
            }
        };
        if !status.success() {
            return Err(format!("the inverse `{command}` failed ({status})"));
        }
    }
    Ok(())
}

/// An entry the inbox holds, as a decision of the Vue: what channels show of it (title, context,
/// options), its choices offered as answers, the recommended one first.
/// The share of the week the subscription in use took, as its quota says; 0 without one.
fn week_used() -> u32 {
    tmrw_config::Dirs::from_env()
        .ok()
        .map(|dirs| super::accounts::listed(&dirs.accounts_registry(), None))
        .unwrap_or_default()
        .iter()
        .find_map(|account| match account.usage {
            tmrw_web_types::Usage::Subscription { window_7d, .. } => Some(u32::from(window_7d)),
            _ => None,
        })
        .unwrap_or(0)
}

/// Whether the productivity `ticket` (`tracked:<root>#item:…`, `backlog:<file>#…`) is of the
/// project at `root`.
fn ticket_in(ticket: &str, root: &str) -> bool {
    ticket
        .split_once(':')
        .and_then(|(_, rest)| rest.strip_prefix(root))
        .is_some_and(|rest| rest.starts_with(['#', '/']))
}

fn inbox_decision(entry: &tmrw_core::InboxEntry) -> Option<Decision> {
    use tmrw_core::InboxKind;
    let question = &entry.question;
    let first = &question["questions"][0];
    let pick = |key: &str| {
        [&question[key], &first[key]]
            .into_iter()
            .find(|value| !value.is_null())
            .cloned()
    };
    let text = |value: Option<serde_json::Value>| {
        value.and_then(|value| value.as_str().map(str::to_owned))
    };
    let label = |option: &serde_json::Value| {
        option
            .as_str()
            .or_else(|| option["choice"].as_str())
            .or_else(|| option["label"].as_str())
            .map(str::to_owned)
    };
    let (kind, signal) = match entry.kind {
        InboxKind::Budget => (DecisionKind::Budget, Signal::Warn),
        InboxKind::Notice => (DecisionKind::Question, Signal::Good),
        InboxKind::Escalation | InboxKind::PlanB => (DecisionKind::Question, Signal::Bad),
        InboxKind::Framing => (DecisionKind::Scoping, Signal::Warn),
        InboxKind::Merge => (DecisionKind::Delivery, Signal::Warn),
        InboxKind::Trust => (DecisionKind::Question, Signal::Good),
        // A question parked by a session nobody attends.
        InboxKind::Question => (DecisionKind::Question, Signal::Good),
        // A call to approve is never parked: it waits for a person in its session.
        InboxKind::Permission => return None,
    };
    let title = match entry.kind {
        InboxKind::PlanB => Phrase::new("daemon.plan_b").into(),
        InboxKind::Escalation => match question["model"].as_str() {
            Some(model) => Phrase::new("daemon.stuck").with(model).into(),
            None => Phrase::new("daemon.stuck_strong").into(),
        },
        InboxKind::Notice => {
            let notice = text(pick("notice")).unwrap_or_default();
            match question["file"].as_str() {
                Some(file) => format!("{notice} `{file}`").trim().to_owned(),
                None => notice,
            }
        }
        InboxKind::Trust => Phrase::new("daemon.trust")
            .with(question["name"].as_str().unwrap_or_default())
            .into(),
        // A step that leaves other steps of its ticket unmerged does not deliver the ticket: it
        // says which step it merges, never « Livrer ».
        InboxKind::Merge
            if question["subject"].is_string()
                && question["steps"].as_u64().unwrap_or(0) > 1
                && question["delivers"] != true =>
        {
            Phrase::new("daemon.merge_step")
                .with(question["subject"].as_str().unwrap_or_default())
                .with(question["step"].as_u64().unwrap_or(0))
                .with(question["steps"].as_u64().unwrap_or(0))
                .into()
        }
        InboxKind::Merge if question["subject"].is_string() => Phrase::new("daemon.deliver")
            .with(question["subject"].as_str().unwrap_or_default())
            .into(),
        _ => super::work::write_title(entry)
            .map(String::from)
            .or_else(|| text(pick("title")))
            .or_else(|| text(pick("question")))
            .or_else(|| text(pick("text")))
            .unwrap_or_else(|| entry.kind.as_str().to_owned()),
    };
    let mut options: Vec<String> = match entry.kind {
        InboxKind::Notice if question["retry"].is_string() => vec![
            Phrase::new("daemon.retry").into(),
            Phrase::new("daemon.seen").into(),
        ],
        InboxKind::Notice if question["undo_skill"].is_string() => vec![
            Phrase::new("daemon.undo").into(),
            Phrase::new("daemon.seen").into(),
        ],
        InboxKind::Notice => vec![Phrase::new("daemon.seen").into()],
        InboxKind::Escalation => vec![HAND_OFF.to_owned(), LEAVE.to_owned()],
        InboxKind::PlanB => question["options"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(super::plan_b::label)
            .collect(),
        _ => pick("options")
            .and_then(|options| options.as_array().cloned())
            .unwrap_or_default()
            .iter()
            .filter_map(label)
            .collect(),
    };
    let recommended = match entry.kind {
        InboxKind::PlanB => entry.recommendation.as_ref().and_then(super::plan_b::label),
        _ => entry.recommendation.as_ref().and_then(label),
    };
    if let Some(recommended) = recommended {
        options.retain(|option| *option != recommended);
        options.insert(0, recommended);
    }
    if super::work::asks_a_write(entry) {
        options = options
            .iter()
            .map(|option| super::work::shown(option))
            .collect();
    }
    let detail = match kind {
        DecisionKind::Budget => Detail::Budget {
            accounts: Vec::new(),
        },
        DecisionKind::Scoping => Detail::Scoping {
            questions: vec![Question {
                id: format!("{INBOX}/{}", entry.id),
                text: title.clone(),
                options: options.clone(),
                previews: None,
            }],
        },
        _ if entry.kind == InboxKind::Merge && question["step"].is_u64() => {
            let count = |key: &str| u32::try_from(question[key].as_u64().unwrap_or(0)).unwrap_or(0);
            Detail::Merge {
                session: entry.session.0.clone(),
                summary: text(pick("summary")).unwrap_or_default(),
                ticket: text(pick("subject")).unwrap_or_default(),
                step: count("step"),
                steps: count("steps"),
                deps: question["deps"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|dep| dep.as_str().map(str::to_owned))
                    .collect(),
                proved: count("proved"),
                criteria: count("criteria"),
                files: question["files"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|file| {
                        Some(tmrw_web_types::MergeFile {
                            path: file["path"].as_str()?.to_owned(),
                            added: file["added"].as_u64().and_then(|n| u32::try_from(n).ok()),
                        })
                    })
                    .collect(),
                base_dirty: question["hold"]
                    .as_str()
                    .map(super::review::dirty_files)
                    .unwrap_or_default(),
            }
        }
        _ if entry.kind == InboxKind::Notice => {
            let file = question["file"].as_str().map(str::to_owned);
            Detail::Notice {
                text: text(pick("notice")).unwrap_or_default(),
                download: file
                    .as_ref()
                    .map(|_| format!("/api/attachment?id={}", entry.id)),
                file,
            }
        }
        _ => Detail::Question {
            question: Question {
                id: String::new(),
                text: title.clone(),
                options: options.clone(),
                previews: option_previews(question),
            },
        },
    };
    let (why, if_no) = match entry.kind {
        InboxKind::Merge => (
            question["hold"]
                .as_str()
                .and_then(super::review::hold_phrase)
                .map(|phrase| phrase.to_string()),
            Some(Phrase::new("daemon.if_no_deliver").to_string()),
        ),
        InboxKind::Escalation => (
            Some(Phrase::new("daemon.why_stuck").to_string()),
            Some(Phrase::new("daemon.if_no_stuck").to_string()),
        ),
        _ => (None, None),
    };
    Some(Decision {
        id: format!("{INBOX}/{}", entry.id),
        kind,
        title,
        context: text(pick("context"))
            .or_else(|| text(pick("brief")))
            .unwrap_or_else(|| entry.project.clone()),
        impact: 50,
        impact_label: String::new(),
        signal,
        estimate_secs: 0,
        created_at: entry.created_at / 1000,
        // A notice and an escalation answer with a short phrase; any other entry picks its first
        // option, which can be a whole sentence: the button says the verb, the row the option.
        action: match entry.kind {
            InboxKind::Notice | InboxKind::Escalation => {
                options.first().cloned().unwrap_or_default()
            }
            _ => Phrase::new("daemon.accept").into(),
        },
        recommended: match entry.kind {
            InboxKind::Notice | InboxKind::Escalation => None,
            _ => options.first().cloned(),
        },
        why,
        if_no,
        due_at: entry.due_at.map(|ms| ms / 1000),
        objective: None,
        project: Some(entry.project.clone()),
        ticket: entry_ticket(entry),
        outside_envelope: !entry.reversible && entry.kind != InboxKind::Notice,
        session: Some(entry.session.0.clone()),
        detail,
    })
}

/// Whether answering `entry`, already settled, with `choice` and `note` says nothing new: no
/// answer, or the choice that settled it. A page that read the question before the delay took
/// its recommendation sends it again; only another answer is a conflict.
fn settled_alike(entry: &tmrw_core::InboxEntry, choice: Option<&str>, note: Option<&str>) -> bool {
    let settled = entry
        .answer
        .as_ref()
        .and_then(|answer| answer.as_str().or_else(|| answer["choice"].as_str()));
    note.is_none_or(|note| note.trim().is_empty())
        && choice.is_none_or(|choice| settled == Some(choice))
}

/// Whether `entry` is a question the pilot parked while framing a project (not an approval).
fn is_pilot_framing(entry: &tmrw_core::InboxEntry) -> bool {
    entry.kind == tmrw_core::InboxKind::Framing && entry.question["mission"].is_string()
}

/// The decisions of the queue, the framing questions of one project gathered in a single decision
/// « Cadrage de <projet> » which lists each question with its recommendation; the others stay as
/// they are, in order.
fn group_framing(decisions: Vec<(&tmrw_core::InboxEntry, Decision)>) -> Vec<Decision> {
    let mut out: Vec<Decision> = Vec::new();
    let mut heads: HashMap<String, usize> = HashMap::new();
    for (entry, decision) in decisions {
        let Some(project) = is_pilot_framing(entry)
            .then(|| entry.project.clone())
            .filter(|project| !project.is_empty())
        else {
            out.push(decision);
            continue;
        };
        match heads.get(&project) {
            None => {
                heads.insert(project, out.len());
                out.push(decision);
            }
            Some(&at) => {
                let head = &mut out[at];
                if let (Detail::Scoping { questions }, Detail::Scoping { questions: more }) =
                    (&mut head.detail, decision.detail)
                {
                    questions.extend(more);
                    head.title = Phrase::new("daemon.framing_of")
                        .with(
                            Path::new(&project)
                                .file_name()
                                .map_or(project.clone(), |name| {
                                    name.to_string_lossy().into_owned()
                                }),
                        )
                        .into();
                    head.recommended = None;
                    head.context = String::new();
                }
            }
        }
    }
    out
}

/// The answer the person gives an entry of the inbox: `{choice, text}` as the channels give it,
/// or, to a parked question, the option picked for each question (or the note written instead).
fn inbox_answer(
    entry: &tmrw_core::InboxEntry,
    choice: Option<String>,
    note: Option<String>,
) -> serde_json::Value {
    let note = note.filter(|note| !note.trim().is_empty());
    // A question the daemon filed (a lost step, a permission, a decision of a ticket) reads the
    // choice itself; only a question a session parked is replied to as the tool expects.
    if entry.kind == tmrw_core::InboxKind::Question && !entry.question["questions"].is_array() {
        let choice = choice.or_else(|| {
            entry
                .recommendation
                .as_ref()
                .and_then(|recommended| recommended.as_str())
                .map(str::to_owned)
        });
        return json_answer(choice, note);
    }
    if entry.kind == tmrw_core::InboxKind::Question {
        let replies = entry.question["questions"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|question| {
                let text = question["question"].as_str()?.to_owned();
                let reply = match (&note, &choice) {
                    (Some(note), _) => tmrw_tools::Reply::Wrote(note.clone()),
                    (None, Some(choice)) => tmrw_tools::Reply::Picked(vec![choice.clone()]),
                    (None, None) => tmrw_tools::Reply::Picked(vec![
                        question["options"][0]["label"].as_str()?.to_owned(),
                    ]),
                };
                Some((text, reply))
            })
            .collect();
        let answer = tmrw_tools::Answer::Replied {
            replies,
            notes: BTreeMap::new(),
        };
        return serde_json::to_value(answer).unwrap_or_default();
    }
    json_answer(choice, note)
}

/// An answer the daemon reads: the choice and the note of the person.
fn json_answer(choice: Option<String>, note: Option<String>) -> serde_json::Value {
    let mut answer = serde_json::Map::new();
    if let Some(choice) = choice {
        answer.insert("choice".into(), choice.into());
    }
    if let Some(text) = note {
        answer.insert("text".into(), text.into());
    }
    serde_json::Value::Object(answer)
}

fn canonical(folder: &Path) -> PathBuf {
    folder
        .canonicalize()
        .unwrap_or_else(|_| folder.to_path_buf())
}

/// The answer of the Vue to a permission: a note refuses with what to do instead; a text rewritten
/// from the call's proposal becomes the input of the call, which the policy weighs again.
fn permission_answer(
    choice: Option<String>,
    note: Option<String>,
    edited: Option<String>,
    proposal: Option<&tmrw_core::Proposal>,
) -> tmrw_tools::Answer {
    match note.filter(|note| !note.trim().is_empty()) {
        Some(instruction) => tmrw_tools::Answer::Deny {
            instruction: Some(instruction),
        },
        None if choice.as_deref() == Some("deny") => tmrw_tools::Answer::Deny { instruction: None },
        None => match edited.zip(proposal) {
            Some((text, proposal)) => tmrw_tools::Answer::Edited {
                updated_input: proposal.rewritten(text),
            },
            None => tmrw_tools::Answer::Allow,
        },
    }
}

/// The requests the session waits on, as decisions of the Vue.
/// A reply that only tells `text`.
fn answer(text: String) -> Reply {
    Reply::Answer {
        text,
        actions: Vec::new(),
    }
}

/// What `/model` offers a session on `model` in `cwd`: the models of its provider, and the levels
/// of effort each takes.
fn choices(model: &str, cwd: &Path) -> Vec<tmrw_web_types::ModelChoice> {
    let endpoints = tmrw_config::Dirs::from_env()
        .ok()
        .and_then(|dirs| {
            tmrw_config::Config::load(cwd, dirs.config())
                .endpoints()
                .ok()
        })
        .unwrap_or_default();
    choices_with(model, &endpoints)
}

/// [`choices`], the `endpoints` of the settings given: a session on a model of one of them is
/// offered the models it declares, as `endpoint/model`.
fn choices_with(
    model: &str,
    endpoints: &serde_json::Map<String, serde_json::Value>,
) -> Vec<tmrw_web_types::ModelChoice> {
    let names: Vec<String> = match tmrw_provider::split_endpoint(model)
        .and_then(|(endpoint, _)| Some((endpoint, endpoints.get(endpoint)?)))
    {
        Some((endpoint, declared)) => declared["models"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(serde_json::Value::as_str)
            .map(|name| format!("{endpoint}/{name}"))
            .collect(),
        None => crate::session::catalog(tmrw_provider::route(model))
            .iter()
            .map(|name| (*name).to_owned())
            .collect(),
    };
    names
        .into_iter()
        .map(|name| tmrw_web_types::ModelChoice {
            efforts: tmrw_provider::ClaudeModel::parse(&name)
                .map(|claude| {
                    claude
                        .efforts()
                        .map(|effort| effort.as_str().to_owned())
                        .collect()
                })
                .unwrap_or_default(),
            name,
        })
        .collect()
}

fn decisions(session: &str, projection: &SessionProjection, now: i64) -> Vec<Decision> {
    let head = projection.head();
    let decision = |request: &str, kind, title: String, action: String, detail, signal| Decision {
        id: format!("{session}/{request}"),
        kind,
        title,
        context: head.title.clone(),
        impact: 50,
        impact_label: String::new(),
        signal,
        estimate_secs: 0,
        created_at: now,
        action,
        recommended: None,
        why: None,
        if_no: None,
        due_at: None,
        objective: None,
        project: Some(head.project.clone()),
        ticket: None,
        outside_envelope: false,
        session: Some(session.to_owned()),
        detail,
    };
    let mut list: Vec<Decision> = projection
        .permissions()
        .iter()
        .map(|p| {
            let mut d = decision(
                &p.id,
                DecisionKind::Permission,
                format!("{} : {}", p.tool, p.summary),
                Phrase::new("daemon.allow").into(),
                Detail::Permission {
                    command: p.summary.clone(),
                    note: p.caution.clone().unwrap_or_else(|| p.reason.clone()),
                    proposal: projection.proposal(&p.id).map(|x| x.text().to_owned()),
                },
                if p.irreversible {
                    Signal::Bad
                } else {
                    Signal::Warn
                },
            );
            d.outside_envelope = p.irreversible;
            d
        })
        .collect();
    // Questions whose every question has a recommendation apply it by themselves: they block
    // nobody.
    let recommended = |ask: &tmrw_web_types::Ask| {
        ask.questions.iter().all(|question| {
            question
                .options
                .iter()
                .any(|option| option.label.contains(RECOMMENDED))
        })
    };
    list.extend(projection.asks().iter().filter_map(|ask| {
        if recommended(ask) {
            return None;
        }
        let first = ask.questions.first()?;
        Some(decision(
            &ask.id,
            DecisionKind::Question,
            first.question.clone(),
            first
                .options
                .first()
                .map(|o| o.label.clone())
                .unwrap_or_default(),
            Detail::Question {
                question: Question {
                    id: String::new(),
                    text: first.question.clone(),
                    options: first.options.iter().map(|o| o.label.clone()).collect(),
                    previews: None,
                },
            },
            Signal::Good,
        ))
    }));
    list
}

/// The pages the options of an inbox question offer (`previews`, which the engine adds to a choice
/// between mockups): each with its captures, served beside it.
pub(super) fn option_previews(
    question: &serde_json::Value,
) -> Option<Vec<tmrw_web_types::OptionPreview>> {
    let previews: Vec<_> = question["previews"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|preview| {
            let option = preview["option"].as_str()?.to_owned();
            let id = preview["artifact"].as_str()?;
            Some(tmrw_web_types::OptionPreview {
                option,
                link: format!("/a/{id}"),
                desktop: format!("/a/{id}/desktop.png"),
                mobile: format!("/a/{id}/mobile.png"),
            })
        })
        .collect();
    (!previews.is_empty()).then_some(previews)
}

/// The `completeAnswers` setting of the user: the answers go to the pages whole.
fn complete_answers() -> bool {
    tmrw_config::Dirs::from_env()
        .ok()
        .and_then(|dirs| {
            tmrw_config::SettingsStore::open(
                tmrw_config::Schema::builtin(),
                Path::new("/"),
                dirs.config(),
            )
            .get("completeAnswers", None)
            .ok()?
            .value()?
            .as_bool()
        })
        .unwrap_or(false)
}

/// The page of a session from its card: its head, before its events.
/// The page of a session the daemon hears of: what it already said, from the journal, when it
/// started before the page (a terminal session, or any session after a restart of the daemon).
fn page(card: &Card, journal: &Path) -> SessionProjection {
    let mut identity = identity(card);
    // The title of the list: its name, its item's, the small model's, else its first prompt.
    if identity.title.is_empty() {
        identity.title = opening_titles(journal, vec![(card.id.clone(), card.updated)])
            .pop()
            .map(|(_, _, title)| title)
            .unwrap_or_default();
    }
    let Journaled { messages, stops } = tmrw_store::Journal::open(journal)
        .ok()
        .map(|journal| Journaled::of(&journal, &card.id))
        .unwrap_or_default();
    let called = last_model(journal, &card.id);
    if !called.is_empty() {
        identity.model = called;
    }
    if messages.is_empty() {
        return SessionProjection::new(identity).on_branch(branch_of(&card.cwd));
    }
    SessionProjection::replay_noticing(identity, &messages, false, &stops)
        .on_branch(branch_of(&card.cwd))
}

/// The messages of the session `id` as its page tells them: a row holds the blocks of a message
/// under its role; what tmrw adds for the model alone (system messages, `<system-reminder>`
/// blocks) is no prompt of the person.
fn journaled(journal: &tmrw_store::Journal, id: &str) -> Vec<tmrw_provider::Message> {
    Journaled::of(journal, id).messages
}

/// The messages of a session as its page tells them, and where the runs that stopped without a
/// result ended in them.
#[derive(Default)]
struct Journaled {
    messages: Vec<tmrw_provider::Message>,
    /// `(count, cause)`: the run whose messages end at the `count`th stopped for `cause`.
    stops: Vec<(usize, String)>,
}

impl Journaled {
    fn of(journal: &tmrw_store::Journal, id: &str) -> Self {
        let mut journaled = Self::default();
        let rows = journal.messages(id).unwrap_or_default();
        // A workflow session (the node of an item) says nothing itself: its page tells what the
        // sessions it started did, one after the other.
        if rows.is_empty() {
            for child in journal.children(id).unwrap_or_default() {
                journaled.push(journal.messages(&child).unwrap_or_default());
                if let Ok(Some(tmrw_tools::SubagentEnd::Error { message })) =
                    journal.subagent_end(&child)
                    && message.starts_with("the agent gave no result")
                {
                    journaled
                        .stops
                        .push((journaled.messages.len(), stop_cause(&message)));
                }
            }
        } else {
            journaled.push(rows);
        }
        journaled
    }

    fn push(&mut self, rows: Vec<tmrw_core::JournaledMessage>) {
        self.messages.extend(
            rows.into_iter()
                .filter(|row| row.role != tmrw_provider::Role::System)
                .filter_map(|row| {
                    let content: Vec<tmrw_provider::ContentBlock> =
                        serde_json::from_str(&row.json).ok()?;
                    let content: Vec<_> = content
                        .into_iter()
                        .filter_map(|block| match block {
                            tmrw_provider::ContentBlock::Text { text, citations }
                                if text.trim_start().starts_with("<system-reminder>") =>
                            {
                                let typed = without_reminders(&text);
                                (!typed.is_empty()).then(|| tmrw_provider::ContentBlock::Text {
                                    text: typed.to_owned(),
                                    citations,
                                })
                            }
                            other => Some(other),
                        })
                        .collect();
                    (!content.is_empty()).then_some(tmrw_provider::Message {
                        role: row.role,
                        content,
                    })
                }),
        );
    }
}

/// The exit of a run that gave no result, from the sentence that says it
/// (`the agent gave no result (<exit>): ...`).
fn stop_cause(message: &str) -> String {
    message
        .strip_prefix("the agent gave no result (")
        .and_then(|rest| rest.split_once("): "))
        .map_or_else(|| "?".to_owned(), |(exit, _)| exit.to_owned())
}

/// What the person wrote in `text`: the `<system-reminder>` sections tmrw put before it go (the
/// prompt of an item starts with its role and its ledger).
fn without_reminders(text: &str) -> &str {
    const CLOSE: &str = "</system-reminder>";
    let mut rest = text.trim_start();
    while let Some(after) = rest.strip_prefix("<system-reminder>") {
        match after.find(CLOSE) {
            Some(end) => rest = after[end + CLOSE.len()..].trim_start(),
            None => return "",
        }
    }
    rest
}

/// The page of the session `id` from the journal alone, ended; none when the journal lacks it.
fn archived_page(path: &Path, id: &str) -> Option<SessionProjection> {
    let journal = tmrw_store::Journal::open(path).ok()?;
    if !journal.has_session(id).ok()? {
        return None;
    }
    let Journaled { messages, stops } = Journaled::of(&journal, id);
    let title = opening_titles(path, vec![(id.to_owned(), 0)])
        .pop()
        .map(|(_, _, title)| title)
        .unwrap_or_default();
    let identity = SessionIdentity {
        id: SessionId(id.to_owned()),
        title,
        project: String::new(),
        account: String::new(),
        model: journal
            .last_model_in_tree(id)
            .ok()
            .flatten()
            .unwrap_or_default(),
        host: String::new(),
        worktree: String::new(),
        journal: String::new(),
        permission: PermissionMode::Ask,
        started_at: 0,
        classifier: None,
        version: super::protocol::VERSION.to_owned(),
    };
    Some(SessionProjection::replay_noticing(
        identity, &messages, true, &stops,
    ))
}

/// The model a worker was started on: its `--model`, else the `model` of the settings of its
/// folder, aliases expanded as the session expands them; the default of tmrw without either.
fn started_model(args: &[String], settings: &crate::model_settings::ModelSettings) -> String {
    let mut cli = <crate::cli::Cli as clap::Parser>::parse_from(["tmrw"]);
    cli.model = args
        .iter()
        .position(|arg| arg == "--model")
        .and_then(|at| args.get(at + 1).cloned());
    cli.model_name_or(settings.default_model(), settings.oss_provider())
}

/// The model the session last called, from its journal; empty before its first call.
fn last_model(journal: &Path, id: &str) -> String {
    tmrw_store::Journal::open(journal)
        .ok()
        .and_then(|journal| journal.last_model_in_tree(id).ok().flatten())
        .unwrap_or_default()
}

fn identity(card: &Card) -> SessionIdentity {
    SessionIdentity {
        id: SessionId(card.id.clone()),
        title: title_of(card),
        project: super::backlog::project_of(&card.cwd).display().to_string(),
        account: super::quota::account_flag(&card.args).unwrap_or_default(),
        model: tmrw_config::Dirs::from_env().map_or_else(
            |_| tmrw_config::default_model(),
            |dirs| {
                let settings = crate::model_settings::ModelSettings::read(&card.cwd, dirs.config());
                started_model(&card.args, &settings)
            },
        ),
        host: String::new(),
        worktree: card.cwd.display().to_string(),
        journal: String::new(),
        permission: PermissionMode::Ask,
        started_at: card.started as i64,
        classifier: tmrw_config::Dirs::from_env()
            .ok()
            .and_then(|dirs| crate::session::auto_classifier_unavailable(dirs.config())),
        version: super::protocol::VERSION.to_owned(),
    }
}

/// The quiet hours of `channels.quietHours` in the user file, 22:00 to 08:00 unless set.
/// The language of the person, as in the terminal: the `lang` setting when it names one, else
/// Claude Code's `language`, else the locale of the daemon.
fn language(config_dir: Option<&Path>) -> String {
    let Some(config_dir) = config_dir else {
        return String::new();
    };
    let cwd = std::env::current_dir().unwrap_or_default();
    let store = tmrw_config::SettingsStore::open(tmrw_config::Schema::builtin(), &cwd, config_dir);
    let forced = store.get("lang", None).ok();
    let forced = forced
        .as_ref()
        .and_then(|effective| effective.value()?.as_str());
    let vars: std::collections::HashMap<String, String> = std::env::vars().collect();
    match crate::session::person_lang(forced, &cwd, &vars) {
        tmrw_config::Lang::Fr => "fr",
        tmrw_config::Lang::En => "en",
    }
    .to_owned()
}

/// `eurPer100Usd`, its default when the user did not set it.
fn eur_per_100_usd() -> Option<u32> {
    let dirs = tmrw_config::Dirs::from_env().ok()?;
    let cwd = std::env::current_dir().unwrap_or_default();
    let store =
        tmrw_config::SettingsStore::open(tmrw_config::Schema::builtin(), &cwd, dirs.config());
    let rate = store.get("eurPer100Usd", None).ok()?;
    u32::try_from(rate.value()?.as_u64()?).ok()
}

fn quiet_hours() -> Option<QuietHours> {
    let default = QuietHours {
        from: 22 * 60,
        to: 8 * 60,
    };
    let Ok(dirs) = tmrw_config::Dirs::from_env() else {
        return Some(default);
    };
    let cwd = std::env::current_dir().unwrap_or_default();
    match tmrw_config::Config::load(&cwd, dirs.config()).channels() {
        Ok(channels) => channels.quiet.map(|(from, to)| QuietHours { from, to }),
        Err(_) => Some(default),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn workflow_title_names_the_script() {
        let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            super::workflow_title(&args(&["workflow", "flow.js", "--permission-mode=x"]))
                .as_deref(),
            Some("flow")
        );
        assert_eq!(
            super::workflow_title(&args(&["workflow", "review"])).as_deref(),
            Some("review")
        );
        assert_eq!(super::workflow_title(&args(&["-p", "hi"])), None);
    }

    #[test]
    fn rewind_takes_the_time_of_the_chosen_prompt() {
        let times = [100, 200, 300];
        assert_eq!(super::prompt_time(&times, 1), Some(300));
        assert_eq!(super::prompt_time(&times, 3), Some(100));
        assert_eq!(super::prompt_time(&times, 4), None);
        assert_eq!(super::prompt_time(&times, 0), None);
    }

    #[test]
    fn the_ticket_of_a_session_is_the_one_its_options_name() {
        let args = |list: &[&str]| list.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>();
        assert_eq!(
            super::ticket_of(&args(&["--ticket", "tracked:/p#item:a1", "-p"])).as_deref(),
            Some("tracked:/p#item:a1")
        );
        assert_eq!(
            super::ticket_of(&args(&["--ticket=x"])).as_deref(),
            Some("x")
        );
        assert_eq!(super::ticket_of(&args(&["-p", "--ticket"])), None);
    }

    #[test]
    fn what_a_page_asks_as_it_opens_is_not_refused_for_a_session_without_a_worker() {
        use tmrw_core::Command;
        for asked in [
            Command::MissionView,
            Command::Commands,
            Command::Title,
            Command::History { everywhere: false },
        ] {
            assert!(super::asks_to_view(&asked), "{asked:?}");
        }
        assert!(!super::asks_to_view(&Command::Interrupt));
    }

    #[test]
    fn model_offers_the_models_of_the_provider_with_their_efforts() {
        let none = serde_json::Map::new();
        let claude = super::choices_with("claude-opus-5-5", &none);
        let opus = claude.iter().find(|c| c.name == "claude-opus-5-5").unwrap();
        assert!(opus.efforts.iter().any(|effort| effort == "high"));
        assert!(claude.iter().all(|c| c.name.starts_with("claude-")));

        let openai = super::choices_with("gpt-5.2", &none);
        assert!(openai.iter().any(|c| c.name == "gpt-5-mini"));
        assert!(super::choices_with("ollama/qwen3", &none).is_empty());
    }

    #[test]
    fn a_session_on_an_endpoint_is_offered_the_models_it_declares() {
        let endpoints = serde_json::json!({ "mock": { "base_url": "http://127.0.0.1:1/v1", "models": ["alpha", "beta"] } });
        let endpoints = endpoints.as_object().unwrap();
        let names: Vec<String> = super::choices_with("mock/alpha", endpoints)
            .into_iter()
            .map(|choice| choice.name)
            .collect();
        assert_eq!(names, ["mock/alpha", "mock/beta"]);
        assert!(super::choices_with("other/alpha", endpoints).is_empty());
    }

    #[tokio::test]
    async fn the_daemon_api_reads_its_mcp_servers_with_their_state() {
        let home = tempfile::tempdir().unwrap();
        let cwd = tempfile::tempdir().unwrap();
        std::fs::write(
            cwd.path().join(".mcp.json"),
            r#"{"mcpServers":{"gone":{"command":"/nonexistent/tmrw-mcp-test"}}}"#,
        )
        .unwrap();
        let env: HashMap<String, String> =
            [("HOME".to_owned(), home.path().display().to_string())].into();
        let dirs = tmrw_config::Dirs::from_vars(&env).unwrap();

        let workspace =
            super::DaemonWorkspace::start(cwd.path().to_owned(), dirs, env).expect("started");
        workspace._mcp.as_ref().unwrap().settled().await;

        let servers = workspace.read.mcp();
        let gone = servers
            .as_array()
            .unwrap()
            .iter()
            .find(|server| server["name"] == "gone")
            .expect("the declared server is listed");
        assert_eq!(gone["status"], "failed");
        assert!(gone["error"].is_string());
    }

    use super::*;

    #[test]
    fn a_session_on_a_host_is_listed_with_its_host_and_reviewed_with_the_diff_of_its_host() {
        let away = super::super::routing::Away {
            id: "s1".into(),
            host: "big".into(),
            project: "/p/code".into(),
            copy: "/srv/code".into(),
            branch: "tmrw/s1".into(),
            diff: "+two\n".into(),
            ..Default::default()
        };
        let row = away_row(&away);
        assert_eq!(row.host.as_deref(), Some("big"));
        assert_eq!(
            (row.project.as_str(), row.branch.as_str()),
            ("/p/code", "tmrw/s1")
        );
        assert_eq!(row.state, SessionState::Working);
        let detail = away_page(&away).detail();
        assert_eq!(detail.head.host, "big");
        assert_eq!(
            detail.diff.map(|diff| diff.patch).as_deref(),
            Some("+two\n")
        );
    }

    #[test]
    fn the_autonomy_chosen_in_the_composer_sets_the_permission_mode_of_the_session() {
        let mut session = tmrw_web_types::NewSession {
            text: "x".to_owned(),
            project: "/p".to_owned(),
            objective: None,
            autonomy: Autonomy::Cautious,
            account: None,
            model: Some("m".to_owned()),
            effort: None,
            agent: None,
            budget_cents: None,
            new_worktree: false,
            when: tmrw_web_types::StartWhen::Now,
            attachments: Vec::new(),
            host: None,
        };
        assert_eq!(
            start_args(&session),
            ["--permission-mode=default", "--model=m"]
        );
        session.autonomy = Autonomy::Balanced;
        assert_eq!(start_args(&session)[0], "--permission-mode=acceptEdits");
        session.autonomy = Autonomy::Autonomous;
        assert_eq!(
            start_args(&session)[0],
            "--permission-mode=bypassPermissions"
        );
    }

    #[test]
    fn a_model_outside_the_catalog_is_refused_unless_the_config_declares_it() {
        let user = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        let known = |model: &str| known_model_in(project.path(), Some(user.path()), model);
        assert!(known("claude-opus-5-5").is_ok());
        assert!(known("gpt-5.2").is_ok());
        assert!(known("opus[1m]").is_ok());
        let refused = known("claude-imaginary-9").unwrap_err();
        assert_eq!(refused.to_string(), "unknown model: claude-imaginary-9");
        assert!(known("vllm/qwen3").is_err());

        std::fs::write(
            user.path().join("tmrw.jsonc"),
            r#"{ "endpoints": { "vllm": { "base_url": "http://localhost:8000/v1" } },
                 "modelOverrides": { "my-model": "claude-opus-5-5" } }"#,
        )
        .unwrap();
        assert!(known("vllm/qwen3").is_ok());
        assert!(known("my-model").is_ok());
        assert!(known("other/qwen3").is_err());
    }

    #[test]
    fn a_project_shows_the_autonomy_its_settings_set() {
        let user = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        let load = || tmrw_config::Config::load(project.path(), user.path());
        assert_eq!(autonomy_of(&load()), Autonomy::Cautious);
        std::fs::write(
            user.path().join("tmrw.jsonc"),
            r#"{"autonomy": "autonomous"}"#,
        )
        .unwrap();
        assert_eq!(autonomy_of(&load()), Autonomy::Autonomous);
    }

    #[test]
    fn an_edited_proposal_becomes_the_input_of_the_call() {
        let input = serde_json::json!({"file_path": "a.rs", "content": "fn a() {}"});
        let proposal = tmrw_core::Proposal::of("Write", &input).unwrap();
        let answer = permission_answer(None, None, Some("fn b() {}".into()), Some(&proposal));
        assert_eq!(
            answer,
            tmrw_tools::Answer::Edited {
                updated_input: serde_json::json!({"file_path": "a.rs", "content": "fn b() {}"})
            }
        );
        assert_eq!(
            permission_answer(None, None, Some("x".into()), None),
            tmrw_tools::Answer::Allow
        );
        assert!(matches!(
            permission_answer(None, Some("non".into()), Some("x".into()), Some(&proposal)),
            tmrw_tools::Answer::Deny { .. }
        ));
    }

    fn waiting(session: &str) -> Decision {
        Decision {
            id: format!("{session}/r1"),
            kind: DecisionKind::Permission,
            title: "Bash : rm -rf target".to_owned(),
            context: String::new(),
            impact: 50,
            impact_label: String::new(),
            signal: Signal::Warn,
            estimate_secs: 0,
            created_at: 0,
            action: "Allow".to_owned(),
            recommended: None,
            why: None,
            if_no: None,
            due_at: None,
            objective: None,
            project: None,
            ticket: None,
            outside_envelope: false,
            session: None,
            detail: Detail::Permission {
                command: "rm -rf target".to_owned(),
                note: String::new(),
                proposal: None,
            },
        }
    }

    #[test]
    fn a_project_gone_from_the_registry_leaves_the_pages() {
        let mut vue = Vue::default();
        let both = ["/p/a".to_owned(), "/p/b".to_owned()];
        let none = BTreeMap::new();
        vue.refresh(&[], &[], &[], Vec::new(), &both, &none);
        let deltas = vue.refresh(&[], &[], &[], Vec::new(), &both[..1], &none);
        assert!(
            matches!(&deltas[..], [Delta { change: Change::ProjectRemove { id }, .. }] if id == "/p/b")
        );
    }

    #[test]
    fn a_new_sandbox_mode_reaches_the_pages_once() {
        let mut vue = Vue::default();
        let told = vue.sandbox_changed("off");
        assert!(
            matches!(&told[..], [Delta { change: Change::SandboxChanged { mode }, .. }] if mode == "off")
        );
        assert!(vue.sandbox_changed("off").is_empty());
        assert_eq!(vue.sandbox_changed("regular").len(), 1);
    }

    #[test]
    fn a_refresh_keeps_the_decisions_of_the_inbox_and_drops_those_of_a_gone_session() {
        let mut vue = Vue::default();
        vue.decide(INBOX, vec![waiting(INBOX)]);
        vue.decide("gone", vec![waiting("gone")]);
        let deltas = vue.refresh(&[], &[], &[], Vec::new(), &[], &BTreeMap::new());
        assert!(vue.decisions.contains_key("inbox/r1"));
        assert!(!vue.decisions.contains_key("gone/r1"));
        let removed: Vec<_> = deltas
            .iter()
            .filter_map(|delta| match &delta.change {
                Change::DecisionRemove { id } => Some(id.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(removed, ["gone/r1"]);
    }

    #[test]
    fn a_snoozed_decision_leaves_the_vue_and_comes_back_when_its_time_is_up() {
        let mut vue = Vue::default();
        vue.rows.insert(
            "s1".to_owned(),
            serde_json::from_value(serde_json::json!({
                "id": "s1", "title": "t", "project": "/p", "branch": "main",
                "state": "waiting", "status": "", "account": "", "started_at": 0,
                "ended_at": null, "objective": null, "ticket": null, "segments": []
            }))
            .unwrap(),
        );
        vue.decide("s1", vec![waiting("s1")]);
        let removed = vue.snooze("s1/r1").unwrap();
        assert!(matches!(&removed[0].change, Change::DecisionRemove { id } if id == "s1/r1"));
        assert!(vue.decisions.is_empty());
        vue.decide("s1", vec![waiting("s1")]);
        assert!(
            vue.decisions.is_empty(),
            "the session asks again, it stays aside"
        );
        assert!(vue.wake().is_empty());

        vue.snoozed.get_mut("s1/r1").unwrap().0 = std::time::Instant::now();
        let back = vue.wake();
        assert!(matches!(&back[0], Change::DecisionUpsert { value } if value.id == "s1/r1"));
        assert!(vue.decisions.contains_key("s1/r1"));
        assert!(vue.snooze("absent").is_none());
    }

    #[test]
    fn an_idle_session_does_not_wait_for_a_decision() {
        let card = |state, waiting_for: Option<&str>| Card {
            id: "s1".into(),
            name: "t".into(),
            cwd: PathBuf::from("/p"),
            pid: None,
            kind: super::super::jobs::Kind::Background,
            state,
            waiting_for: waiting_for.map(str::to_owned),
            crashes: 0,
            started: 0,
            updated: 0,
            args: Vec::new(),
            pilot: false,
            stopped: false,
            cause: None,
        };
        assert_eq!(row(&card(JobState::Idle, None)).state, SessionState::Idle);
        let asking = row(&card(JobState::Waiting, Some("permission")));
        assert_eq!(asking.state, SessionState::Waiting);
    }

    #[test]
    fn a_session_of_the_daemon_carries_its_pushed_state_with_the_backlog_as_next() {
        let project = tempfile::tempdir().unwrap();
        std::fs::create_dir(project.path().join("docs")).unwrap();
        std::fs::write(
            project.path().join("docs/backlog.md"),
            "# Backlog\n\n- [x] Fait\n- [ ] Le suivant\n",
        )
        .unwrap();
        let card = Card {
            id: "s1".into(),
            name: "t".into(),
            cwd: project.path().to_owned(),
            pid: None,
            kind: super::super::jobs::Kind::Background,
            state: JobState::Working,
            waiting_for: None,
            crashes: 0,
            started: 0,
            updated: 0,
            args: Vec::new(),
            pilot: false,
            stopped: false,
            cause: None,
        };
        let mut vue = Vue::default();
        vue.refresh(
            std::slice::from_ref(&card),
            &[],
            &[],
            Vec::new(),
            &[],
            &BTreeMap::new(),
        );
        let progress: tmrw_core::Progress = serde_json::from_value(serde_json::json!({
            "trigger": "turn", "done": [], "doing": [], "agents": 0,
            "finished": 0, "total": 0, "waiting": 0
        }))
        .unwrap();
        let line =
            tmrw_web_types::ProgressLine::of(&progress).or_next(|| backlog_next(project.path()));
        assert_eq!(line.next.as_deref(), Some("Le suivant"));
        let deltas = vue.progressed("s1", line);
        assert!(
            matches!(&deltas[0].change, Change::SessionUpsert { value } if value.progress.is_some())
        );
        let resumes = BTreeMap::from([("s1".to_owned(), 1_800_000_000)]);
        let deltas = vue.refresh(&[card], &[], &[], Vec::new(), &[], &resumes);
        assert!(
            vue.rows["s1"].progress.is_some(),
            "a refresh keeps the pushed state"
        );
        assert!(
            matches!(&deltas[0].change, Change::SessionUpsert { value } if value.resumes_at == Some(1_800_000_000)),
            "the hour of the reopening goes out live"
        );
    }
}

#[cfg(test)]
mod inbox_tests {
    use super::*;
    use serde_json::json;
    use tmrw_core::{InboxEntry, InboxKind, InboxState, SessionId};

    fn entry(
        kind: InboxKind,
        question: serde_json::Value,
        recommendation: Option<serde_json::Value>,
    ) -> InboxEntry {
        InboxEntry {
            id: "e1".to_owned(),
            session: SessionId("s1".to_owned()),
            project: "/p".to_owned(),
            kind,
            question,
            recommendation,
            reversible: false,
            due_at: None,
            state: InboxState::Pending,
            answer: None,
            settled_by: None,
            created_at: 5_000,
            updated_at: 5_000,
        }
    }

    /// The backend of the daemon on the journal of `data`, as the web server builds it.
    fn backend(data: &Path) -> DaemonBackend {
        let journal = data.join("journal.db");
        let jobs = Jobs::open(data.join("jobs"));
        DaemonBackend::new(
            jobs.clone(),
            Routines::new(Some(journal.clone()), jobs),
            Arc::new(Work::new(Some(journal.clone()), data.join("visits"))),
            data,
            Some(journal),
            None,
        )
    }

    #[tokio::test]
    async fn a_framing_question_the_delay_settled_while_it_was_read_takes_its_answer_again_without_error()
     {
        let data = tempfile::tempdir().unwrap();
        let backend = backend(data.path());
        let journal = tmrw_store::Journal::open(data.path().join("journal.db")).unwrap();
        let asked = entry(
            InboxKind::Framing,
            json!({ "text": "Où ranger les notes ?", "mission": "m", "options": ["Fichier JSON", "SQLite"] }),
            Some(json!("Fichier JSON")),
        );
        journal
            .record_inbox(&InboxEntry {
                state: InboxState::Settled,
                answer: Some(json!("Fichier JSON")),
                settled_by: Some(tmrw_core::SettledBy::Delay),
                ..asked
            })
            .unwrap();

        assert!(
            backend.settle("e1", None, None).await.is_ok(),
            "the recommendation, which the delay took"
        );
        assert!(
            backend
                .settle("e1", Some("Fichier JSON".into()), None)
                .await
                .is_ok(),
            "the same choice"
        );
        assert!(
            backend
                .settle("e1", Some("SQLite".into()), None)
                .await
                .is_err(),
            "another answer is a conflict"
        );
        let kept = journal.inbox_entry("e1").unwrap().unwrap();
        assert_eq!(kept.answer, Some(json!("Fichier JSON")));
        assert_eq!(kept.settled_by, Some(tmrw_core::SettledBy::Delay));
    }

    /// Every kind of the inbox, listed by a match without a catch-all: a new kind fails to build
    /// here until the contract below says where the web shows it.
    fn every_kind() -> Vec<InboxKind> {
        let all = [
            InboxKind::Question,
            InboxKind::Permission,
            InboxKind::Framing,
            InboxKind::Budget,
            InboxKind::PlanB,
            InboxKind::Escalation,
            InboxKind::Notice,
            InboxKind::Merge,
            InboxKind::Trust,
        ];
        for kind in all {
            match kind {
                InboxKind::Question
                | InboxKind::Permission
                | InboxKind::Framing
                | InboxKind::Budget
                | InboxKind::PlanB
                | InboxKind::Escalation
                | InboxKind::Notice
                | InboxKind::Merge
                | InboxKind::Trust => {}
            }
        }
        all.to_vec()
    }

    /// Contract of plan § 1 (B1): every wait of the daemon has its form in the web. Each kind of
    /// the inbox is a decision of « À toi », with an answer in one click, a delay or not; a call to
    /// approve is the one exception, shown by the page of its session. Each waiting state of a
    /// node of the graph is one of these kinds: a gate is a framing question, a held PR a merge
    /// or the permission its sessions lacked (a question).
    #[test]
    fn every_wait_of_the_daemon_has_a_web_form() {
        use tmrw_store::NodeState;
        for kind in every_kind() {
            for due_at in [None, Some(9_000)] {
                let waiting = InboxEntry {
                    due_at,
                    ..entry(
                        kind,
                        json!({ "text": "Q ?", "options": ["a", "b"], "notice": "n" }),
                        Some(json!("a")),
                    )
                };
                if kind == InboxKind::Permission {
                    assert!(!blocks(&waiting), "a call to approve waits in its session");
                    continue;
                }
                assert!(
                    blocks(&waiting),
                    "{kind:?} (due {due_at:?}) is not in « À toi »"
                );
                let decision = inbox_decision(&waiting)
                    .unwrap_or_else(|| panic!("{kind:?} has no form in the web"));
                assert!(!decision.title.is_empty(), "{kind:?} has no title");
                assert!(!decision.action.is_empty(), "{kind:?} has no button");
            }
        }
        for state in [
            NodeState::Pending,
            NodeState::Ready,
            NodeState::Running,
            NodeState::WaitingDecision,
            NodeState::Done,
            NodeState::Failed,
            NodeState::Parked,
        ] {
            let kinds: &[InboxKind] = match state {
                NodeState::WaitingDecision => {
                    &[InboxKind::Framing, InboxKind::Merge, InboxKind::Question]
                }
                NodeState::Pending
                | NodeState::Ready
                | NodeState::Running
                | NodeState::Done
                | NodeState::Failed
                | NodeState::Parked => &[],
            };
            for kind in kinds {
                assert!(every_kind().contains(kind) && *kind != InboxKind::Permission);
            }
        }
    }

    #[test]
    fn a_decision_is_resolved_by_the_id_shown_or_the_bare_one() {
        assert_eq!(inbox_id("inbox/e1"), Some("e1"));
        assert_eq!(inbox_id("e1"), Some("e1"));
        assert_eq!(inbox_id("s1/req"), None);
    }

    #[test]
    fn a_decision_of_the_pilot_names_its_ticket_and_settles_in_the_journal() {
        let merge = entry(
            InboxKind::Merge,
            json!({ "subject": "Init", "mission": "tracked:/p#item:ab12", "hold": "adds a dependency" }),
            Some(json!("merge")),
        );
        let decision = inbox_decision(&merge).unwrap();
        assert_eq!(decision.ticket.as_deref(), Some("tracked:/p#item:ab12"));
        assert_eq!(decision.recommended.as_deref(), Some("merge"));
        assert!(
            !session_settles(&merge),
            "the merge is the daemon's, not the session's"
        );
        let parked = entry(InboxKind::Question, json!({ "questions": [] }), None);
        assert!(session_settles(&parked));
        let filed = entry(InboxKind::Question, json!({ "options": ["a"] }), None);
        assert!(!session_settles(&filed));
        let orphan = entry(
            InboxKind::Notice,
            json!({ "notice": "n", "mission": "node-3" }),
            None,
        );
        assert_eq!(entry_ticket(&orphan), None);
    }

    #[test]
    fn a_question_the_delay_decided_and_asked_again_waits_in_the_queue_with_its_recommendation() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("journal.db");
        let journal = tmrw_store::Journal::open(&path).unwrap();
        // The leftovers of deleted projects fill more than the first page of the inbox.
        for n in 0..INBOX_SHOWN + 5 {
            journal
                .record_inbox(&InboxEntry {
                    id: format!("old-{n}"),
                    project: "/gone".to_owned(),
                    ..entry(InboxKind::Notice, json!({ "notice": "n" }), None)
                })
                .unwrap();
        }
        let decided = InboxEntry {
            id: "first".to_owned(),
            kind: InboxKind::Framing,
            question: json!({
                "text": "Stockage ?", "mission": "tracked:/p#item:psew",
                "options": ["En mémoire", "Fichier JSON"],
            }),
            recommendation: Some(json!("Fichier JSON")),
            reversible: true,
            due_at: Some(1_000),
            state: InboxState::Settled,
            answer: Some(json!("Fichier JSON")),
            settled_by: Some(tmrw_core::SettledBy::Delay),
            ..entry(InboxKind::Framing, json!({}), None)
        };
        journal.record_inbox(&decided).unwrap();
        let mut graph = tmrw_store::TaskGraph::open(&path).unwrap();
        let asked = super::super::planning::Planning::new(&mut graph, &path)
            .reask(decided, Some(std::time::Duration::from_secs(60)), 5_000)
            .unwrap();

        let pending = all_pending(&journal).unwrap();
        let shown = pending
            .iter()
            .find(|entry| entry.id == asked.id)
            .expect("past the first page");
        assert!(blocks(shown), "in « À toi », delay or not");
        assert_eq!(
            shown.due_at,
            Some(65_000),
            "with a delay: the pilot does not stop for it"
        );
        let decision = inbox_decision(shown).unwrap();
        assert_eq!(decision.id, format!("{INBOX}/{}", asked.id));
        assert_eq!(decision.recommended.as_deref(), Some("Fichier JSON"));
        assert_eq!(decision.due_at, Some(65));
        let Detail::Scoping { questions } = decision.detail else {
            panic!("a framing question");
        };
        assert_eq!(questions[0].options, ["Fichier JSON", "En mémoire"]);
        let answered = journal
            .inbox_entry(decision.id.strip_prefix(&format!("{INBOX}/")).unwrap())
            .unwrap();
        assert!(answered.is_some(), "the id of the queue settles it");
    }

    #[test]
    fn only_the_merge_that_delivers_its_ticket_says_deliver() {
        let title = |question: serde_json::Value| {
            inbox_decision(&entry(InboxKind::Merge, question, Some(json!("merge"))))
                .unwrap()
                .title
        };
        let sep = Phrase::SEPARATOR;
        assert_eq!(
            title(json!({ "subject": "Init", "step": 3, "steps": 14, "delivers": false })),
            format!("daemon.merge_step{sep}Init{sep}3{sep}14"),
            "steps of the ticket wait for their merge"
        );
        assert_eq!(
            title(json!({ "subject": "Init", "step": 3, "steps": 14 })),
            format!("daemon.merge_step{sep}Init{sep}3{sep}14"),
            "asked before the daemon knew"
        );
        for last in [
            json!({ "subject": "Init", "step": 14, "steps": 14, "delivers": true }),
            json!({ "subject": "Init", "step": 1, "steps": 1, "delivers": true }),
        ] {
            assert_eq!(title(last), format!("daemon.deliver{sep}Init"));
        }
    }

    #[test]
    fn a_merge_left_to_a_person_waits_under_deliveries() {
        let merge = entry(
            InboxKind::Merge,
            json!({ "text": "Merge the PR of \"x\"? It adds a dependency." }),
            Some(json!("merge")),
        );
        assert_eq!(inbox_decision(&merge).unwrap().kind, DecisionKind::Delivery);
    }

    #[test]
    fn the_entries_of_the_inbox_are_decisions_of_the_vue_with_the_recommended_choice_first() {
        let escalation = entry(
            InboxKind::Escalation,
            json!({"rung": "handoff", "model": "opus", "ticket": "#12", "brief": "State: stuck."}),
            Some(json!({"model": "opus", "handoff": true})),
        );
        let decision = inbox_decision(&escalation).unwrap();
        assert_eq!(decision.id, "inbox/e1");
        assert_eq!(decision.title, "daemon.stuck\u{1f}opus");
        assert_eq!(decision.context, "State: stuck.");
        assert_eq!(decision.action, HAND_OFF);
        assert_eq!(decision.created_at, 5);
        assert!(decision.outside_envelope);
        let Detail::Question { question } = decision.detail else {
            panic!("an escalation is a question");
        };
        assert_eq!(question.options, [HAND_OFF, LEAVE]);

        let notice = entry(
            InboxKind::Notice,
            json!({"notice": "Le rapport", "file": "/p/rapport.pdf"}),
            None,
        );
        let decision = inbox_decision(&notice).unwrap();
        assert_eq!(decision.title, "Le rapport `/p/rapport.pdf`");
        assert_eq!(decision.action, "daemon.seen");
        assert_eq!(
            decision.detail,
            Detail::Notice {
                text: "Le rapport".to_owned(),
                file: Some("/p/rapport.pdf".to_owned()),
                download: Some("/api/attachment?id=e1".to_owned()),
            }
        );
        assert!(!decision.outside_envelope);

        let asked = entry(
            InboxKind::Question,
            json!({"questions": [{"question": "Quelle base ?", "header": "Base",
                "options": [{"label": "SQLite"}, {"label": "Postgres"}]}]}),
            None,
        );
        let decision = inbox_decision(&asked).unwrap();
        assert_eq!(decision.title, "Quelle base ?");
        assert_eq!(decision.action, "daemon.accept");
        assert_eq!(decision.recommended.as_deref(), Some("SQLite"));
        let answer = inbox_answer(&asked, Some("Postgres".to_owned()), None);
        let answer: tmrw_tools::Answer = serde_json::from_value(answer).unwrap();
        let tmrw_tools::Answer::Replied { replies, .. } = answer else {
            panic!("a question is replied");
        };
        assert_eq!(
            replies["Quelle base ?"],
            tmrw_tools::Reply::Picked(vec!["Postgres".to_owned()])
        );
        let channel = inbox_answer(
            &escalation,
            Some("retry".to_owned()),
            Some("vite".to_owned()),
        );
        assert_eq!(channel, json!({"choice": "retry", "text": "vite"}));
        let lost = entry(
            InboxKind::Question,
            json!({"text": "La copie de travail…", "options": ["Relancer l'étape", "Abandonner"],
                "lost": "b", "node": 3}),
            Some(json!("Relancer l'étape")),
        );
        assert_eq!(
            inbox_answer(&lost, Some("Abandonner".to_owned()), None),
            json!({"choice": "Abandonner"}),
            "the daemon reads the choice of a question it filed"
        );
        assert_eq!(
            inbox_answer(&lost, None, None),
            json!({"choice": "Relancer l'étape"}),
            "accepted: its recommendation"
        );
    }
    #[test]
    fn a_worker_runs_on_its_model_option_else_the_model_of_the_settings() {
        let dir = tempfile::tempdir().unwrap();
        let tmrw = dir.path().join("tmrw");
        let none = crate::model_settings::ModelSettings::read_from(dir.path(), &tmrw, None);
        let args = ["--model".to_owned(), "demo/model".to_owned()];
        assert_eq!(started_model(&args, &none), "demo/model");
        std::fs::create_dir_all(&tmrw).unwrap();
        std::fs::write(tmrw.join("tmrw.jsonc"), r#"{"model": "opus"}"#).unwrap();
        let opus = crate::model_settings::ModelSettings::read_from(dir.path(), &tmrw, None);
        assert!(
            started_model(&[], &opus).contains("opus"),
            "the settings' model, not Sonnet"
        );
    }

    #[test]
    fn a_session_only_the_journal_knows_opens_ended_in_read_mode() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("journal.db");
        assert!(archived_page(&path, "gone").is_none());
        let journal = tmrw_store::Journal::open(&path).unwrap();
        journal.open_session("gone", "/work").unwrap();
        journal
            .append(
                "gone",
                &tmrw_provider::SharedMessage::new(&tmrw_provider::Message {
                    role: tmrw_provider::Role::User,
                    content: vec![tmrw_provider::ContentBlock::text("fix it")],
                }),
            )
            .unwrap();
        journal
            .record_turn_usage("gone", "demo/model", &tmrw_provider::Usage::default())
            .unwrap();
        let detail = archived_page(&path, "gone").unwrap().detail();
        assert_eq!(detail.head.model, "demo/model");
        assert!(matches!(
            detail.head.state,
            SessionState::Done | SessionState::Failed
        ));
    }

    #[test]
    fn the_page_of_a_workflow_tells_why_a_run_stopped_and_stays_unfailed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("journal.db");
        let journal = tmrw_store::Journal::open(&path).unwrap();
        journal.open_session("flow", "/work").unwrap();
        for (child, text) in [("c1", "first try"), ("c2", "second try")] {
            journal.open_child_session(child, "flow", "/work").unwrap();
            journal
                .append(
                    child,
                    &tmrw_provider::SharedMessage::new(&tmrw_provider::Message {
                        role: tmrw_provider::Role::User,
                        content: vec![tmrw_provider::ContentBlock::text(text)],
                    }),
                )
                .unwrap();
        }
        journal
            .record_subagent_end(
                "c1",
                &tmrw_tools::SubagentEnd::Error {
                    message: "the agent gave no result (signal: 9 (SIGKILL)): empty".into(),
                },
            )
            .unwrap();
        journal
            .record_subagent_end("c2", &tmrw_tools::SubagentEnd::Completed)
            .unwrap();
        let page = archived_page(&path, "flow").unwrap().detail();
        assert_ne!(page.head.state, SessionState::Failed);
        let notices: Vec<_> = page
            .turns
            .iter()
            .enumerate()
            .flat_map(|(at, turn)| {
                turn.blocks.iter().filter_map(move |block| match block {
                    tmrw_web_types::Block::Notice { text, .. } => Some((at, text.clone())),
                    _ => None,
                })
            })
            .collect();
        assert_eq!(notices.len(), 1, "{notices:?}");
        assert_eq!(notices[0].0, 0, "under the turn of the run that stopped");
        assert!(notices[0].1.contains("signal: 9 (SIGKILL)"), "{notices:?}");
    }

    fn settled_question(undo: Option<&str>) -> tmrw_core::InboxEntry {
        let option = |label: &str, undo: Option<&str>| serde_json::json!({"label": label, "description": "-", "undo": undo});
        tmrw_core::InboxEntry {
            id: "d1".into(),
            session: tmrw_core::SessionId("s".into()),
            project: String::new(),
            kind: tmrw_core::InboxKind::Question,
            question: serde_json::json!({"questions": [{
                "question": "Which?", "header": "H", "multiSelect": false,
                "options": [option("a (Recommended)", undo), option("b", None)],
            }]}),
            recommendation: None,
            reversible: true,
            due_at: None,
            state: tmrw_core::InboxState::Applied,
            answer: Some(serde_json::json!({
                "type": "replied",
                "replies": {"Which?": {"type": "picked", "value": ["a (Recommended)"]}},
                "notes": {},
            })),
            settled_by: Some(tmrw_core::SettledBy::Delay),
            created_at: 0,
            updated_at: 0,
        }
    }

    #[test]
    fn a_decision_has_an_inverse_only_when_what_it_picked_carries_its_undo() {
        assert_eq!(
            super::inverse_of(&settled_question(Some("rm made"))),
            Some(vec!["rm made".to_owned()])
        );
        assert_eq!(super::inverse_of(&settled_question(None)), None);
    }

    #[test]
    fn the_inverse_runs_in_the_project_and_its_failure_is_told() {
        let project = tempfile::tempdir().unwrap();
        std::fs::write(project.path().join("made"), "").unwrap();
        super::run_inverse(&["rm made".to_owned()], project.path()).unwrap();
        assert!(!project.path().join("made").exists());
        let why = super::run_inverse(&["rm made".to_owned()], project.path()).unwrap_err();
        assert!(why.contains("rm made"), "{why}");
    }
}
