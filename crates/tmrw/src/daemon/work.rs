//! The work in the daemon: one task per project reads its sources on a cadence (60 s while a
//! client is attached, 5 min otherwise, at once on demand), journals what changed and tells the
//! attached clients the deltas. The task of a project is the only writer of what it observes.
//! The daemon also keeps the last visit of each client, for the digest.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::json;
use tmrw_core::WorkEvent;
use tmrw_store::{Journal, ObservedTicket, TicketObservation};
use tmrw_web_types::Phrase;
use tmrw_work::{
    BacklogFile, NewTicket, Remote, Snapshot, SourceSetting, Sync, Ticket, TicketEdit, TicketRef,
    TicketSource, TicketState,
};
use tokio::sync::{Notify, broadcast};
use tokio::task::JoinHandle;

/// How often the sources are read while a client is attached, and when none is.
const ATTACHED_EVERY: Duration = Duration::from_secs(60);
const IDLE_EVERY: Duration = Duration::from_secs(300);

/// The tickets one journal page returns.
const PAGE: usize = 1000;

/// The synchronisation of the projects and the visits of the clients.
#[derive(Debug)]
pub(super) struct Work {
    journal: Option<PathBuf>,
    visits: Visits,
    projects: Mutex<HashMap<PathBuf, Project>>,
    events: broadcast::Sender<String>,
    attached: Arc<AtomicUsize>,
    /// The target date each source gives its objectives (a milestone's `due_on`), in seconds,
    /// by objective id.
    dues: Arc<Mutex<HashMap<String, i64>>>,
    /// The proofs each session of the daemon made, by its id, until it ends.
    proofs: Mutex<HashMap<String, Vec<tmrw_core::Proof>>>,
}

/// A state tmrw writes to the source `source` of a project: the synchronisation remembers it, so
/// that the source moving the ticket elsewhere afterwards is a conflict.
#[derive(Debug)]
struct Write {
    source: String,
    reference: TicketRef,
    state: TicketState,
    /// What proves the work of a ticket written delivered.
    proofs: Vec<tmrw_core::Proof>,
}

/// Why a box of the backlog is not checked when the write has nothing to prove the work.
const UNPROVED: &str =
    "not checked: no proof attached (commit, green verification, pull request or capture)";

impl Write {
    /// Why tmrw does not write it: a ticket delivered with no proof stays where it is.
    fn refusal(&self) -> Option<&'static str> {
        (self.state == TicketState::Delivered && self.proofs.is_empty()).then_some(UNPROVED)
    }

    /// The comment tmrw keeps on the ticket of an external tool (ADR 0023): where it stands in
    /// tmrw and what proves the work.
    fn summary(&self) -> String {
        let mut summary = format!("**tmrw** : {}", self.state.as_str());
        for proof in &self.proofs {
            summary.push_str("\n- ");
            summary.push_str(&proof.label());
        }
        summary
    }
}

/// What a session that ended tells the GitHub issue it worked on, through `gh`: a comment with
/// its proofs, and the issue closed when a pull request it made is merged.
#[derive(Debug, Clone, PartialEq, Eq)]
struct IssueReport {
    repo: String,
    number: String,
    proofs: Vec<tmrw_core::Proof>,
}

impl IssueReport {
    /// The report of `reference` (`#87`) of the source `github:<owner/repo>`; `None` otherwise.
    fn of(source: &str, reference: &str, proofs: Vec<tmrw_core::Proof>) -> Option<Self> {
        let repo = source.strip_prefix("github:")?;
        let number = reference.strip_prefix('#')?;
        (!repo.is_empty() && !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit())).then(
            || Self {
                repo: repo.to_owned(),
                number: number.to_owned(),
                proofs,
            },
        )
    }

    fn issue(&self) -> String {
        format!("{}#{}", self.repo, self.number)
    }

    /// The comment: the proofs one per line, or why the issue stays open without any.
    fn body(&self) -> String {
        use tmrw_core::Proof;
        if self.proofs.is_empty() {
            return format!("tmrw: {UNPROVED}.");
        }
        let lines: Vec<String> = self
            .proofs
            .iter()
            .map(|proof| match proof {
                Proof::Commit { sha, repo: None } => format!("- commit {sha}"),
                Proof::Commit {
                    sha,
                    repo: Some(repo),
                } => format!("- commit {sha} ({repo})"),
                Proof::Check {
                    command, exit_code, ..
                } => format!("- `{command}` → exit {exit_code}"),
                Proof::PullRequest { url, state } => format!("- {url} ({state})"),
                Proof::Capture { path } => format!("- capture `{path}`"),
            })
            .collect();
        format!("tmrw: done, with its proofs:\n\n{}", lines.join("\n"))
    }

    /// Whether a pull request among the proofs is merged, as `gh` says now.
    fn merged(&self, gh: &impl super::pr_set::Launcher, dir: &Path) -> bool {
        self.proofs.iter().any(|proof| match proof {
            tmrw_core::Proof::PullRequest { url, .. } => gh
                .run(
                    dir,
                    "gh",
                    &["pr", "view", url, "--json", "state", "-q", ".state"],
                )
                .is_ok_and(|state| state.trim() == "MERGED"),
            _ => false,
        })
    }

    /// Comments on the issue, then closes it when its pull request is merged.
    fn send(&self, gh: &impl super::pr_set::Launcher, dir: &Path) -> Result<(), String> {
        let (repo, number) = (self.repo.as_str(), self.number.as_str());
        let body = self.body();
        gh.run(
            dir,
            "gh",
            &["issue", "comment", number, "-R", repo, "--body", &body],
        )?;
        if self.merged(gh, dir) {
            gh.run(
                dir,
                "gh",
                &[
                    "issue",
                    "close",
                    number,
                    "-R",
                    repo,
                    "--reason",
                    "completed",
                ],
            )?;
        }
        Ok(())
    }
}

/// What the person asks of the tickets of a project, from the web or the TUI: written at the
/// source at once, on their explicit request.
#[derive(Debug, Clone)]
pub(super) enum Ask {
    Create(NewTicket),
    Update(TicketRef, TicketEdit),
    /// The tickets in this order, the first one first.
    Reorder(Vec<TicketRef>),
}

impl Ask {
    /// Writes it at `source`; a created ticket gives its reference.
    async fn on(
        self,
        source: &mut impl TicketSource,
    ) -> Result<Option<TicketRef>, tmrw_work::Error> {
        match self {
            Self::Create(ticket) => source.create(ticket).await.map(Some),
            Self::Update(ticket, edit) => source.update(&ticket, edit).await.map(|()| None),
            Self::Reorder(order) => source.reorder(&order).await.map(|()| None),
        }
    }
}

#[derive(Debug)]
struct Project {
    now: Arc<Notify>,
    writes: tokio::sync::mpsc::UnboundedSender<Write>,
    task: JoinHandle<()>,
    /// The id of its remote source (GitHub, a tracker, a program), when it has one.
    remote: Option<String>,
}

/// The last state the journal saw of a ticket of a watched project.
pub(super) struct WatchedTicket {
    pub(super) root: PathBuf,
    pub(super) row: ObservedTicket,
    /// The last session linked to it.
    pub(super) session: Option<String>,
}

impl Work {
    pub(super) fn new(journal: Option<PathBuf>, visits: PathBuf) -> Self {
        Self {
            journal,
            visits: Visits(visits),
            projects: Mutex::new(HashMap::new()),
            events: broadcast::channel(256).0,
            attached: Arc::new(AtomicUsize::new(0)),
            dues: Arc::new(Mutex::new(HashMap::new())),
            proofs: Mutex::new(HashMap::new()),
        }
    }

    /// The session `session` told `event`: a proof it made is kept for its ticket.
    pub(super) fn heard(&self, session: &str, event: &tmrw_core::Event) {
        let mut proofs = self
            .proofs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let kept = proofs.entry(session.to_owned()).or_default();
        if let tmrw_core::Event::Proof { proof, .. } = event {
            kept.push(proof.clone());
        }
    }

    /// The session `session`, heard working in the project at `root`, ended well: the box of
    /// the backlog item it worked on is checked with the proofs it made (a ticket of a tracker is
    /// delivered), or stays unchecked with the reason when it made none. False when it worked on
    /// no ticket.
    pub(super) fn ended(&self, root: &Path, session: &str) -> bool {
        let Some(proofs) = self
            .proofs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(session)
        else {
            return false;
        };
        let work = self
            .journal
            .as_ref()
            .and_then(|journal| Journal::open(journal).ok())
            .and_then(|journal| journal.session_work(session).ok().flatten());
        let Some((source, reference)) = work.and_then(|work| Some((work.source?, work.reference?)))
        else {
            return false;
        };
        if let Some(report) = IssueReport::of(&source, &reference, proofs.clone()) {
            let root = root.to_owned();
            std::thread::spawn(move || {
                if let Err(message) = report.send(&super::pr_set::System, &root) {
                    tracing::warn!(
                        "the report of {session_issue} failed: {message}",
                        session_issue = report.issue()
                    );
                }
            });
            return true;
        }
        // A backlog item gets its box checked, a ticket of a tracker or a program its delivered
        // state, through the task of the project.
        !source.starts_with("github:")
            && self.write(root, &source, &reference, TicketState::Delivered, proofs)
    }

    /// The target date the source of the objective `id` gives it, in seconds.
    pub(super) fn due(&self, id: &str) -> Option<i64> {
        self.dues
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(id)
            .copied()
    }

    /// The deltas, as notification lines.
    pub(super) fn subscribe(&self) -> broadcast::Receiver<String> {
        self.events.subscribe()
    }

    /// The channel the notifications go out on.
    pub(super) fn sender(&self) -> broadcast::Sender<String> {
        self.events.clone()
    }

    /// A client is attached: the sources are read faster until it goes.
    pub(super) fn attach(&self) {
        self.attached.fetch_add(1, Ordering::Relaxed);
    }

    pub(super) fn detach(&self) {
        self.attached.fetch_sub(1, Ordering::Relaxed);
    }

    /// Starts the task of the project at `root`, with `remote` as its remote source (by default
    /// the one its `tickets.source` names), or reads it again at once if it runs.
    pub(super) fn watch(&self, root: PathBuf, remote: Option<SourceSetting>) -> Result<(), String> {
        let journal = self
            .journal
            .clone()
            .ok_or("the daemon has no journal to record the work in")?;
        let mut projects = self.lock();
        if let Some(project) = projects.get(&root) {
            project.now.notify_one();
            return Ok(());
        }
        let remote = remote
            .or_else(|| Some(super::tickets_source(&root)))
            .filter(SourceSetting::is_remote);
        let now = Arc::new(Notify::new());
        let (writes, wanted) = tokio::sync::mpsc::unbounded_channel();
        let source = remote.as_ref().and_then(SourceSetting::value);
        let task = tokio::spawn(
            Synchroniser {
                root: root.clone(),
                remote,
                journal,
                events: self.events.clone(),
                attached: self.attached.clone(),
                now: now.clone(),
                dues: self.dues.clone(),
            }
            .run(wanted),
        );
        projects.insert(
            root,
            Project {
                now,
                writes,
                task,
                remote: source,
            },
        );
        Ok(())
    }

    /// Moves the ticket `reference` of `source` (of the project at `root`) to `state` at the
    /// source; false when the project is not watched or the reference is not one.
    pub(super) fn write(
        &self,
        root: &Path,
        source: &str,
        reference: &str,
        state: TicketState,
        proofs: Vec<tmrw_core::Proof>,
    ) -> bool {
        let Some(reference) = TicketRef::parse(reference) else {
            return false;
        };
        self.lock().get(root).is_some_and(|project| {
            project
                .writes
                .send(Write {
                    source: source.to_owned(),
                    reference,
                    state,
                    proofs,
                })
                .is_ok()
        })
    }

    /// Watches `root` again with `remote` as its only remote source (`Some(None)`: its backlog
    /// file alone), or stops watching it. The choice is written to `tickets.source` of the
    /// project, so it outlives the daemon.
    pub(super) fn connect(
        &self,
        root: PathBuf,
        remote: Option<Option<SourceSetting>>,
    ) -> Result<(), String> {
        let setting = super::tickets_source(&root);
        let wanted = match &remote {
            Some(Some(source)) => Some(source.value()),
            _ if setting.is_remote() => Some(None),
            _ => None,
        };
        if let Some(value) = wanted {
            let dirs = tmrw_config::Dirs::from_env().map_err(|error| error.to_string())?;
            tmrw_config::SettingsStore::open(tmrw_config::Schema::builtin(), &root, dirs.config())
                .set_tickets_source(value.as_deref())
                .map_err(|error| error.to_string())?;
        }
        if let Some(project) = self.lock().remove(&root) {
            project.task.abort();
        }
        match remote {
            Some(remote) => self.watch(root, remote),
            None => Ok(()),
        }
    }

    /// The source of tickets of `root` the page shows: its remote source when it has one (with
    /// the repository of GitHub issues), else its backlog file when it is watched.
    pub(super) fn source(&self, root: &Path) -> (tmrw_web_types::TicketSource, Option<String>) {
        use tmrw_web_types::TicketSource as Shown;
        let projects = self.lock();
        let Some(project) = projects.get(root) else {
            return (Shown::None, None);
        };
        match project
            .remote
            .as_deref()
            .map(|id| SourceSetting::parse(Some(id)))
        {
            Some(SourceSetting::Github(repo)) => (Shown::GithubIssues, Some(repo)),
            Some(SourceSetting::GithubProject(_)) => (Shown::GithubProjects, None),
            Some(SourceSetting::Linear(_)) => (Shown::Linear, None),
            Some(SourceSetting::Jira(_)) => (Shown::Jira, None),
            Some(SourceSetting::Command(_)) => (Shown::Command, None),
            _ if super::backlog_of(root).is_some() => (Shown::BacklogFile, None),
            _ => (Shown::None, None),
        }
    }

    /// The tickets of `roots`, each watched from now on: the last state the journal saw of
    /// each, from the backlog file of the project and its GitHub source.
    pub(super) fn tickets(&self, roots: &[PathBuf]) -> Vec<WatchedTicket> {
        for root in roots {
            let _ = self.watch(root.clone(), None);
        }
        let Some(journal) = self
            .journal
            .as_ref()
            .and_then(|path| Journal::open(path).ok())
        else {
            return Vec::new();
        };
        let projects = self.lock();
        let mut tickets = Vec::new();
        for root in roots {
            let backlog = super::backlog_of(root).map(|file| TicketSource::id(&file).to_owned());
            let remote = projects
                .get(root)
                .and_then(|project| project.remote.clone());
            for source in backlog.into_iter().chain(remote) {
                for row in remembered(&journal, &source) {
                    let session = journal
                        .ticket_sessions(&source, &row.ticket.reference, PAGE)
                        .ok()
                        .and_then(|sessions| sessions.into_iter().last());
                    tickets.push(WatchedTicket {
                        root: root.clone(),
                        row,
                        session,
                    });
                }
            }
        }
        tickets
    }

    /// Writes `ask` at the source `source` of the project at `root` (`None`: the one its
    /// `tickets.source` names, its backlog file made when missing), then reads the project again.
    /// The person asked for it: the policy's question is theirs to answer, and answered.
    pub(super) async fn ask(
        &self,
        root: &Path,
        source: Option<&str>,
        ask: Ask,
    ) -> Result<Option<TicketRef>, String> {
        let setting = super::tickets_source(root);
        let remote = match source {
            Some(id) => Some(SourceSetting::parse(Some(id))).filter(SourceSetting::is_remote),
            None => Some(setting.clone()).filter(SourceSetting::is_remote),
        };
        // Only the source the project names is written: a program runs on this machine.
        if let Some(asked) = &remote
            && asked.value() != setting.value()
            && asked.github().is_none()
        {
            return Err(format!(
                "{} is not the source of {}",
                asked.value().unwrap_or_default(),
                root.display()
            ));
        }
        let made = match remote.and_then(|remote| super::remote_of(root, &remote)) {
            Some(mut remote) => {
                remote.approve_next();
                ask.on(&mut remote).await
            }
            None => {
                let existed = super::backlog_of(root).is_some();
                let mut file = super::ensure_backlog(root)?;
                if source.is_some_and(|id| id != TicketSource::id(&file)) {
                    return Err(format!(
                        "{} is not a source of {}",
                        source.unwrap_or_default(),
                        root.display()
                    ));
                }
                if let Some(journal) = self
                    .journal
                    .as_ref()
                    .and_then(|path| Journal::open(path).ok())
                {
                    let id = TicketSource::id(&file).to_owned();
                    file.remember(
                        remembered(&journal, &id)
                            .iter()
                            .filter_map(ticket)
                            .collect(),
                    );
                }
                let made = ask.on(&mut file).await;
                if !existed && let Some(project) = self.lock().remove(root) {
                    // The task of the project read no backlog when it started.
                    project.task.abort();
                }
                made
            }
        }
        .map_err(|error| error.to_string())?;
        self.watch(root.to_owned(), None)?;
        Ok(made)
    }

    /// The ids (`<source> <reference>`) of the tickets of the backlog file of `root`, in its
    /// order: the order of priority.
    pub(super) fn order(&self, root: &Path) -> Vec<String> {
        let Some(mut file) = super::backlog_of(root) else {
            return Vec::new();
        };
        let id = TicketSource::id(&file).to_owned();
        if let Some(journal) = self
            .journal
            .as_ref()
            .and_then(|path| Journal::open(path).ok())
        {
            file.remember(
                remembered(&journal, &id)
                    .iter()
                    .filter_map(ticket)
                    .collect(),
            );
        }
        file.order()
            .unwrap_or_default()
            .into_iter()
            .map(|reference| format!("{id} {reference}"))
            .collect()
    }

    /// Reads the sources of `root`, or of every project, at once.
    pub(super) fn sync(&self, root: Option<&Path>) {
        for (path, project) in self.lock().iter() {
            if root.is_none_or(|root| root == path) {
                project.now.notify_one();
            }
        }
    }

    /// Records a visit of `client` and returns the one before it, in ms since the epoch.
    pub(super) fn visit(&self, client: &str) -> Option<i64> {
        self.visits.record(client)
    }

    /// What happened since `since` (ms since the epoch): the tickets by their last state (to
    /// decide, in progress, delivered) and what the sessions linked to them cost.
    pub(super) fn digest(&self, since: i64) -> serde_json::Value {
        let Some(journal) = self
            .journal
            .as_deref()
            .and_then(|path| Journal::open(path).ok())
        else {
            return json!({});
        };
        let mut last: BTreeMap<(String, String), String> = BTreeMap::new();
        let mut after = 0;
        while let Ok(page) = journal.ticket_transitions(since, after, PAGE) {
            let Some(end) = page.last().map(|row| row.seq) else {
                break;
            };
            after = end;
            for row in page {
                let ticket = row.ticket;
                last.insert((ticket.source, ticket.reference), ticket.state);
            }
        }
        let count = |state: TicketState| {
            last.values()
                .filter(|name| name.as_str() == state.as_str())
                .count()
        };
        let sessions: Vec<String> = last
            .keys()
            .filter_map(|(source, reference)| journal.ticket_sessions(source, reference, PAGE).ok())
            .flatten()
            .collect();
        let cost = journal.sessions_cost(&sessions).unwrap_or_default();
        json!({
            "since": since,
            "to_decide": count(TicketState::Waiting),
            "in_progress": count(TicketState::Working),
            "delivered": count(TicketState::Delivered),
            "cost_micro_usd": cost.cost_micro_usd,
        })
    }

    pub(super) fn shutdown(&self) {
        for (_, project) in self.lock().drain() {
            project.task.abort();
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<PathBuf, Project>> {
        self.projects
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// The last visit of each client, in a file beside the daemon's lock.
#[derive(Debug)]
struct Visits(PathBuf);

impl Visits {
    fn record(&self, client: &str) -> Option<i64> {
        let mut visits: BTreeMap<String, i64> = std::fs::read_to_string(&self.0)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        let previous = visits.insert(client.to_owned(), now_ms());
        if let Ok(text) = serde_json::to_string(&visits) {
            let _ = std::fs::write(&self.0, text);
        }
        previous
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as i64)
}

/// What a source remembers between two readings.
#[derive(Default)]
struct Memory {
    sync: Sync,
    last: Vec<Ticket>,
    objectives: Option<Vec<String>>,
}

/// The task of one project.
struct Synchroniser {
    root: PathBuf,
    remote: Option<SourceSetting>,
    journal: PathBuf,
    events: broadcast::Sender<String>,
    attached: Arc<AtomicUsize>,
    now: Arc<Notify>,
    dues: Arc<Mutex<HashMap<String, i64>>>,
}

impl Synchroniser {
    async fn run(self, mut wanted: tokio::sync::mpsc::UnboundedReceiver<Write>) {
        let mut backlog = super::backlog_of(&self.root);
        if let (Some(file), Ok(journal)) = (backlog.as_mut(), Journal::open(&self.journal)) {
            let id = TicketSource::id(file).to_owned();
            file.remember(
                remembered(&journal, &id)
                    .iter()
                    .filter_map(ticket)
                    .collect(),
            );
        }
        let mut remote = self
            .remote
            .as_ref()
            .and_then(|setting| super::remote_of(&self.root, setting));
        let mut memories: HashMap<String, Memory> = HashMap::new();
        // The writes the policy asked a person about, by the id of their decision in the inbox.
        let mut asked: HashMap<String, Write> = HashMap::new();
        loop {
            for (write, approved) in self.answered(&mut asked) {
                if let (true, Some(source)) = (approved, remote.as_mut()) {
                    source.approve_next();
                    self.apply(&mut backlog, &mut remote, write, &mut memories, &mut asked)
                        .await;
                }
            }
            if let Some(source) = backlog.as_mut() {
                self.read(source, &mut memories).await;
            }
            if let Some(source) = remote.as_mut() {
                self.read(source, &mut memories).await;
            }
            let every = if self.attached.load(Ordering::Relaxed) > 0 {
                ATTACHED_EVERY
            } else {
                IDLE_EVERY
            };
            tokio::select! {
                () = tokio::time::sleep(every) => {}
                () = self.now.notified() => {}
                Some(write) = wanted.recv() => {
                    self.apply(&mut backlog, &mut remote, write, &mut memories, &mut asked)
                        .await;
                }
            }
        }
    }

    /// Moves a ticket at its source. A write the policy asks about goes to the inbox, and is
    /// done again once a person approves it.
    async fn apply(
        &self,
        backlog: &mut Option<BacklogFile>,
        remote: &mut Option<Remote>,
        write: Write,
        memories: &mut HashMap<String, Memory>,
        asked: &mut HashMap<String, Write>,
    ) {
        // A box checked with nothing to prove the work stays unchecked, with the reason.
        if let Some(reason) = write.refusal() {
            let event = WorkEvent::SyncFailed {
                source: write.source,
                message: format!("{}: {reason}", write.reference),
            };
            let line = json!({ "jsonrpc": "2.0", "method": "work", "params": event });
            let _ = self.events.send(line.to_string());
            return;
        }
        let done = match (backlog, remote) {
            (Some(file), _) if TicketSource::id(file) == write.source => {
                file.set_state(&write.reference, write.state).await
            }
            (_, Some(remote)) if TicketSource::id(remote) == write.source => {
                match remote.set_state(&write.reference, write.state).await {
                    Ok(()) => remote.report(&write.reference, &write.summary()).await,
                    failed => failed,
                }
            }
            _ => return,
        };
        let event = match done {
            Ok(()) => {
                memories
                    .entry(write.source.clone())
                    .or_default()
                    .sync
                    .wrote(write.reference, write.state);
                return;
            }
            Err(tmrw_work::Error::Approval(reason)) => {
                let entry = approval_question(&self.root, &write, &reason);
                match Journal::open(&self.journal).and_then(|j| j.record_inbox(&entry)) {
                    Ok(()) => {
                        asked.insert(entry.id, write);
                        return;
                    }
                    Err(error) => WorkEvent::SyncFailed {
                        source: write.source,
                        message: error.to_string(),
                    },
                }
            }
            Err(error) => WorkEvent::SyncFailed {
                source: write.source,
                message: error.to_string(),
            },
        };
        let line = json!({ "jsonrpc": "2.0", "method": "work", "params": event });
        let _ = self.events.send(line.to_string());
    }

    /// The asked writes a person answered, each with whether it was approved.
    fn answered(&self, asked: &mut HashMap<String, Write>) -> Vec<(Write, bool)> {
        if asked.is_empty() {
            return Vec::new();
        }
        let Ok(journal) = Journal::open(&self.journal) else {
            return Vec::new();
        };
        let decided: Vec<(String, bool)> = asked
            .keys()
            .filter_map(|id| {
                let entry = journal.inbox_entry(id).ok()??;
                Some((id.clone(), approved(&entry)?))
            })
            .collect();
        decided
            .into_iter()
            .filter_map(|(id, yes)| Some((asked.remove(&id)?, yes)))
            .collect()
    }

    async fn read(&self, source: &mut impl TicketSource, memories: &mut HashMap<String, Memory>) {
        let id = source.id().to_owned();
        let events = match source.snapshot().await {
            Ok(snapshot) => {
                let project = self.root.display().to_string();
                let mut dues = self
                    .dues
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                for objective in snapshot.objectives() {
                    let key = super::objectives::id(&project, objective.name());
                    match objective.due() {
                        Some(at_ms) => dues.insert(key, at_ms / 1000),
                        None => dues.remove(&key),
                    };
                }
                drop(dues);
                let memory = memories.entry(id.clone()).or_default();
                record(&self.journal, &id, &snapshot, memory).unwrap_or_else(|message| {
                    vec![WorkEvent::SyncFailed {
                        source: id,
                        message,
                    }]
                })
            }
            Err(error) => vec![WorkEvent::SyncFailed {
                source: id,
                message: error.to_string(),
            }],
        };
        for event in events {
            let line = json!({ "jsonrpc": "2.0", "method": "work", "params": event });
            let _ = self.events.send(line.to_string());
        }
    }
}

/// Journals what changed in `snapshot` and returns the deltas.
fn record(
    path: &Path,
    source: &str,
    snapshot: &Snapshot,
    memory: &mut Memory,
) -> Result<Vec<WorkEvent>, String> {
    let journal = Journal::open(path).map_err(|error| error.to_string())?;
    let stored: HashMap<String, TicketObservation> = remembered(&journal, source)
        .into_iter()
        .map(|row| (row.ticket.reference.clone(), row.ticket))
        .collect();
    let changes = memory.sync.compare(snapshot, &memory.last);
    let mut events = Vec::new();
    for conflict in changes.conflicts {
        // The source has the last word; the person is told in the inbox what tmrw's write lost.
        let notice = format!(
            "Ticket {} \"{}\" changed at the source after tmrw wrote it: tmrw wrote {}, the \
             source shows {}. The source wins.",
            conflict.reference,
            conflict.title,
            conflict.written.as_str(),
            conflict.seen.as_str()
        );
        journal
            .record_inbox(&conflict_notice(source, &notice))
            .map_err(|error| error.to_string())?;
        events.push(WorkEvent::TicketConflict {
            source: source.to_owned(),
            reference: conflict.reference.to_string(),
            title: conflict.title,
            written: conflict.written.as_str().to_owned(),
            seen: conflict.seen.as_str().to_owned(),
        });
    }
    for ticket in changes.observed {
        let seen = observation(source, &ticket);
        let before = stored.get(&seen.reference);
        if before == Some(&seen) {
            continue;
        }
        journal
            .record_ticket_observation(&seen)
            .map_err(|error| error.to_string())?;
        events.push(WorkEvent::TicketChanged {
            source: source.to_owned(),
            reference: seen.reference,
            title: seen.title,
            state: seen.state,
            previous: before.map(|before| before.state.clone()),
        });
    }
    let objectives: Vec<String> = snapshot
        .objectives()
        .iter()
        .map(|objective| objective.name().to_owned())
        .collect();
    if memory
        .objectives
        .as_ref()
        .is_some_and(|before| *before != objectives)
    {
        events.push(WorkEvent::ObjectivesChanged {
            source: source.to_owned(),
            objectives: objectives.clone(),
        });
    }
    memory.objectives = Some(objectives);
    memory.last = snapshot.tickets().to_vec();
    Ok(events)
}

/// The choice of the inbox that lets an asked write of an issue go.
const APPROVE: &str = "Approuver";
const REFUSE: &str = "Refuser";

/// The decision of the inbox that asks a person about `write`, which the policy did not let go
/// by itself (an issue of a public repository closed or reopened).
fn approval_question(root: &Path, write: &Write, reason: &str) -> tmrw_core::InboxEntry {
    let now = now_ms();
    let action = match write.state {
        TicketState::Delivered => "Fermer",
        _ => "Rouvrir ou modifier",
    };
    tmrw_core::InboxEntry {
        id: crate::session::uuid(),
        session: tmrw_core::SessionId(String::new()),
        project: root.display().to_string(),
        kind: tmrw_core::InboxKind::Framing,
        question: json!({
            "title": format!("{action} l'issue {} de {} ?", write.reference, write.source),
            "text": reason,
            "options": [APPROVE, REFUSE],
            "write": write.reference.as_str(),
            "source": write.source,
            "close": write.state == TicketState::Delivered,
        }),
        recommendation: Some(json!(APPROVE)),
        reversible: true,
        // Approved by itself after the question delay, like any framing question: an answer
        // nobody gives never stops the pilot.
        due_at: super::planning::framing_delay(root)
            .map(|delay| now.saturating_add(i64::try_from(delay.as_millis()).unwrap_or(i64::MAX))),
        state: tmrw_core::InboxState::Pending,
        answer: None,
        settled_by: None,
        created_at: now,
        updated_at: now,
    }
}

/// Whether `entry` asks a person about a write of a ticket: once answered, its source is read
/// again at once, so an approved write goes without waiting for the next reading.
pub(super) fn asks_a_write(entry: &tmrw_core::InboxEntry) -> bool {
    entry.question["write"].is_string()
}

/// The title of the decision `entry` that asks about a write, as a phrase the web translates.
pub(super) fn write_title(entry: &tmrw_core::InboxEntry) -> Option<Phrase> {
    let question = &entry.question;
    let reference = question["write"].as_str()?;
    let key = if question["close"].as_bool() == Some(true) {
        "daemon.issue_close"
    } else {
        "daemon.issue_reopen"
    };
    Some(
        Phrase::new(key)
            .with(reference)
            .with(question["source"].as_str().unwrap_or_default()),
    )
}

/// An option of the decision that asks about a write, as the web shows it.
pub(super) fn shown(option: &str) -> String {
    match option {
        APPROVE => Phrase::new("daemon.approve").into(),
        REFUSE => Phrase::new("daemon.refuse").into(),
        other => other.to_owned(),
    }
}

/// Whether a person approved the write `entry` asks about; `None` while it waits. An answer
/// without a choice took the recommended one, the approval.
fn approved(entry: &tmrw_core::InboxEntry) -> Option<bool> {
    matches!(
        entry.state,
        tmrw_core::InboxState::Settled | tmrw_core::InboxState::Applied
    )
    .then(|| {
        entry
            .answer
            .as_ref()
            .and_then(|answer| answer["choice"].as_str())
            .is_none_or(|choice| choice == APPROVE)
    })
}

/// The notice of the inbox that tells a conflict of `source`.
fn conflict_notice(source: &str, notice: &str) -> tmrw_core::InboxEntry {
    let now = now_ms();
    tmrw_core::InboxEntry {
        id: crate::session::uuid(),
        session: tmrw_core::SessionId(String::new()),
        project: source.to_owned(),
        kind: tmrw_core::InboxKind::Notice,
        question: json!({ "notice": notice }),
        recommendation: None,
        reversible: true,
        due_at: None,
        state: tmrw_core::InboxState::Pending,
        answer: None,
        settled_by: None,
        created_at: now,
        updated_at: now,
    }
}

fn observation(source: &str, ticket: &Ticket) -> TicketObservation {
    TicketObservation {
        source: source.to_owned(),
        reference: ticket.reference().to_string(),
        title: ticket.title().to_owned(),
        state: ticket.state().as_str().to_owned(),
        objective: ticket.objective().map(str::to_owned),
        parent: ticket.parent().map(ToString::to_string),
        labels: ticket.labels().to_vec(),
        assignee: ticket.assignee().map(str::to_owned),
        url: ticket.url().map(str::to_owned),
        source_updated_at: None,
    }
}

/// The last state the journal saw of each ticket of `source`.
fn remembered(journal: &Journal, source: &str) -> Vec<ObservedTicket> {
    let mut all = Vec::new();
    let mut after: Option<String> = None;
    while let Ok(page) = journal.latest_tickets(source, after.as_deref(), PAGE) {
        let Some(last) = page.last() else { break };
        after = Some(last.ticket.reference.clone());
        let full = page.len() == PAGE;
        all.extend(page);
        if !full {
            break;
        }
    }
    all
}

/// A ticket of the journal, as the source gave it, for the backlog to match edited lines against.
fn ticket(row: &ObservedTicket) -> Option<Ticket> {
    let observed = &row.ticket;
    let mut ticket = Ticket::new(
        TicketRef::parse(&observed.reference)?,
        observed.title.clone(),
        TicketState::parse(&observed.state)?,
    );
    if let Some(objective) = &observed.objective {
        ticket = ticket.in_objective(objective.clone());
    }
    Some(ticket)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ticket_delivered_without_proof_is_not_checked() {
        let write = |state, proofs| Write {
            source: "backlog:/p/docs/backlog.md".to_owned(),
            reference: TicketRef::issue(1),
            state,
            proofs,
        };
        assert_eq!(
            write(TicketState::Delivered, vec![]).refusal(),
            Some(UNPROVED)
        );
        let commit = tmrw_core::Proof::Commit {
            sha: "1a2b3c4".into(),
            repo: None,
        };
        assert_eq!(write(TicketState::Delivered, vec![commit]).refusal(), None);
        assert_eq!(write(TicketState::Working, vec![]).refusal(), None);
    }

    #[tokio::test]
    async fn a_session_that_ends_delivers_its_backlog_item_with_the_proofs_it_made() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("p");
        std::fs::create_dir_all(root.join("docs")).unwrap();
        std::fs::write(
            root.join("docs/backlog.md"),
            "# Backlog\n\n- [ ] A1. Router\n",
        )
        .unwrap();
        let journal = dir.path().join("journal.db");
        let work = Work::new(Some(journal.clone()), dir.path().join("visits"));
        let source = format!("backlog:{}", root.join("docs/backlog.md").display());
        Journal::open(&journal)
            .unwrap()
            .record_session_work(&tmrw_store::SessionWork {
                session_id: "s1".into(),
                source: Some(source.clone()),
                reference: Some("#1".into()),
                objective: None,
            })
            .unwrap();
        work.watch(root.clone(), None).unwrap();
        let proof = tmrw_core::Event::Proof {
            session_id: tmrw_core::SessionId("s1".into()),
            proof: tmrw_core::Proof::Commit {
                sha: "1a2b3c4".into(),
                repo: None,
            },
        };
        work.heard("s1", &proof);
        assert_eq!(
            work.proofs.lock().unwrap()["s1"].len(),
            1,
            "the proof is kept for the ticket"
        );
        assert!(work.ended(&root, "s1"), "the write goes to the project");
        assert!(!work.ended(&root, "s1"), "only once");
        assert!(
            !work.ended(&root, "unknown"),
            "a session never heard writes nothing"
        );
    }

    /// `gh` as the tests see it: the calls it got, and the state of every pull request.
    struct Gh {
        calls: std::cell::RefCell<Vec<String>>,
        state: &'static str,
    }

    impl super::super::pr_set::Launcher for Gh {
        fn run(&self, _dir: &Path, program: &str, args: &[&str]) -> Result<String, String> {
            self.calls
                .borrow_mut()
                .push(format!("{program} {}", args[..2].join(" ")));
            Ok(format!("{}\n", self.state))
        }
    }

    #[test]
    fn a_session_that_ends_on_an_issue_comments_its_proofs_and_closes_it_once_its_pr_is_merged() {
        let proofs = vec![
            tmrw_core::Proof::Commit {
                sha: "1a2b3c4".into(),
                repo: None,
            },
            tmrw_core::Proof::PullRequest {
                url: "https://github.com/acme/app/pull/9".into(),
                state: "open".into(),
            },
        ];
        assert_eq!(
            IssueReport::of("backlog:/p/docs/backlog.md", "#1", vec![]),
            None
        );
        let report = IssueReport::of("github:acme/app", "#87", proofs).unwrap();
        assert!(report.body().contains("- commit 1a2b3c4"));
        assert!(report.body().contains("pull/9"));
        for (state, closed) in [("MERGED", true), ("OPEN", false)] {
            let gh = Gh {
                calls: Default::default(),
                state,
            };
            report.send(&gh, Path::new("/")).unwrap();
            let calls = gh.calls.into_inner();
            assert_eq!(calls[0], "gh issue comment");
            assert_eq!(
                calls.contains(&"gh issue close".to_owned()),
                closed,
                "{state}"
            );
        }
        let bare = IssueReport::of("github:acme/app", "#87", vec![]).unwrap();
        assert!(
            bare.body().contains("no proof"),
            "comment only, with the reason"
        );
    }

    #[test]
    fn an_issue_write_the_policy_asks_about_waits_for_a_person_in_the_inbox() {
        let dir = tempfile::tempdir().unwrap();
        let journal = Journal::open(dir.path().join("journal.db")).unwrap();
        let write = Write {
            source: "github:me/project".to_owned(),
            reference: TicketRef::issue(12),
            state: TicketState::Delivered,
            proofs: vec![tmrw_core::Proof::PullRequest {
                url: "https://github.com/me/project/pull/3".into(),
                state: "merged".into(),
            }],
        };
        let entry = approval_question(dir.path(), &write, "public repository");
        journal.record_inbox(&entry).unwrap();
        let stored = journal.inbox_entry(&entry.id).unwrap().unwrap();
        assert_eq!(stored.kind, tmrw_core::InboxKind::Framing);
        assert_eq!(stored.question["options"], json!([APPROVE, REFUSE]));
        assert_eq!(approved(&stored), None, "it waits for a person");
        assert!(asks_a_write(&stored));
        assert_eq!(
            write_title(&stored).unwrap().to_string(),
            "daemon.issue_close\u{1f}#12\u{1f}github:me/project"
        );
        assert_eq!(shown(APPROVE), "daemon.approve");
        assert!(!asks_a_write(&conflict_notice("github:me/project", "n")));
        let settled = |choice: &str| tmrw_core::InboxEntry {
            state: tmrw_core::InboxState::Settled,
            answer: Some(json!({ "choice": choice })),
            ..stored.clone()
        };
        assert_eq!(approved(&settled(APPROVE)), Some(true));
        assert_eq!(approved(&settled(REFUSE)), Some(false));
        let accepted = tmrw_core::InboxEntry {
            state: tmrw_core::InboxState::Settled,
            answer: Some(json!({})),
            ..stored.clone()
        };
        assert_eq!(approved(&accepted), Some(true), "the recommended choice");
    }

    #[test]
    fn a_ticket_the_source_moved_after_tmrw_wrote_it_is_told_in_the_inbox() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("journal.db");
        let mut memory = Memory::default();
        memory.sync.wrote(TicketRef::issue(7), TicketState::Working);
        let closed = Ticket::new(TicketRef::issue(7), "Router", TicketState::Delivered);
        let snapshot = Snapshot::new(Vec::new(), vec![closed]);
        let events = record(&path, "github:o/r", &snapshot, &mut memory).unwrap();
        assert!(
            events
                .iter()
                .any(|event| matches!(event, WorkEvent::TicketConflict { .. }))
        );
        let pending = Journal::open(&path)
            .unwrap()
            .inbox_pending(0, 10)
            .unwrap()
            .entries;
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].kind, tmrw_core::InboxKind::Notice);
        let notice = pending[0].question["notice"].as_str().unwrap();
        assert!(
            notice.contains("#7") && notice.contains("delivered"),
            "{notice}"
        );
        let again = record(&path, "github:o/r", &snapshot, &mut memory).unwrap();
        assert!(again.is_empty(), "told once");
    }

    #[tokio::test]
    async fn the_tickets_of_a_project_come_from_its_backlog_once_watched() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("project");
        std::fs::create_dir_all(root.join("docs")).unwrap();
        std::fs::write(
            root.join(BacklogFile::DEFAULT),
            "## Objectif\n\n- [ ] Écrire le test\n- [x] Livrer\n",
        )
        .unwrap();
        let work = Work::new(
            Some(dir.path().join("journal.db")),
            dir.path().join("visits"),
        );
        let mut tickets = work.tickets(std::slice::from_ref(&root));
        for _ in 0..100 {
            if tickets.len() == 2 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
            tickets = work.tickets(std::slice::from_ref(&root));
        }
        let mut titles: Vec<(&str, &str)> = tickets
            .iter()
            .map(|ticket| {
                (
                    ticket.row.ticket.title.as_str(),
                    ticket.row.ticket.state.as_str(),
                )
            })
            .collect();
        titles.sort_unstable();
        assert_eq!(
            titles,
            [("Livrer", "delivered"), ("Écrire le test", "todo")]
        );
        assert!(tickets.iter().all(|ticket| ticket.root == root));
        let shown = |work: &Work| work.source(&root).0;
        assert_eq!(shown(&work), tmrw_web_types::TicketSource::BacklogFile);
        work.connect(
            root.clone(),
            Some(Some(SourceSetting::Github("me/project".to_owned()))),
        )
        .unwrap();
        assert_eq!(
            work.source(&root),
            (
                tmrw_web_types::TicketSource::GithubIssues,
                Some("me/project".to_owned())
            )
        );
        let restarted = Work::new(
            Some(dir.path().join("journal.db")),
            dir.path().join("visits"),
        );
        restarted.watch(root.clone(), None).unwrap();
        assert_eq!(
            restarted.source(&root).0,
            tmrw_web_types::TicketSource::GithubIssues,
            "the connected source outlives the daemon"
        );
        restarted.shutdown();
        work.connect(
            root.clone(),
            Some(Some(SourceSetting::Command("/bin/true".to_owned()))),
        )
        .unwrap();
        assert_eq!(shown(&work), tmrw_web_types::TicketSource::Command);
        work.connect(root.clone(), None).unwrap();
        assert_eq!(shown(&work), tmrw_web_types::TicketSource::None);
        assert_eq!(
            super::super::tickets_source(&root),
            tmrw_work::SourceSetting::Backlog(None)
        );
        work.shutdown();
    }
}
