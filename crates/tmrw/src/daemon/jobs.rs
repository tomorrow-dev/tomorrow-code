//! The sessions the daemon knows. A background session is a `tmrw` worker in a pseudo-terminal
//! that the daemon owns, with a ring of its output and a card in the jobs folder, written by the
//! daemon alone. An interactive session in the foreground only announces its state on the
//! control channel and is forgotten when the channel closes.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use nix::sys::signal::{Signal, kill};
use nix::unistd::Pid;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tmrw_core::{Inbox, InboxKind, Parked, SessionId, WaitingSession};
use tokio::sync::{broadcast, mpsc, watch};

use super::guard::{self, Adopted, Guardian};
use super::protocol::{REFUSED, RpcError};
use super::pty::Pty;

/// How often a session says it is alive.
pub const BEAT_EVERY: Duration = Duration::from_secs(5);
/// A session that did not say so for this long "isn't responding".
const BEAT_LOST: Duration = Duration::from_secs(15);
/// What the ring of a worker keeps of its terminal output.
const RING: usize = 256 * 1024;
/// How long a worker has to end after SIGTERM before SIGKILL.
const TERM_WAIT: Duration = Duration::from_secs(5);
/// Consecutive crashes after which a session is not started again (worker_crash_loop).
const MAX_CRASHES: u32 = 3;
/// Room of the news feed; a listener further behind loses some and says so.
const NEWS: usize = 4096;
/// How many news the log remembers the session of, so that a listener that fell behind learns
/// whose it lost.
const NEWS_LOG: usize = 64 * 1024;
/// Why a session of the pilot ended when a signal took it down (a restart of the service): no
/// crash, its node starts again.
pub const INTERRUPTED: &str = "interrupted by the service";
const CRASH_LOOP: &str = "worker crashed repeatedly; use respawn to try again";
/// What a worker is told when it takes a session over in the middle of a turn: recovered after
/// a crash, or handed over by a screen that closed (`/background`).
pub(super) const CONTINUE: &str = "Go on with what you were doing when I interrupted you.";
/// How long a worker may start without saying anything before it no longer counts as in a turn:
/// a turn needs the session up, and a session up reports at once. One stuck before (a screen that
/// waits for the person in an older version) does not hold an update.
const START_GRACE: u64 = 10 * 60;
/// The terminal a worker starts in, until someone attaches.
const START_SIZE: (u16, u16) = (120, 40);
/// The longest title a notice of end quotes, in characters.
const TITLE_CHARS: usize = 80;

/// What a session is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobState {
    Starting,
    Working,
    Waiting,
    Idle,
    Exited,
    /// No beat for a while (ENORESPONSE); never stored, only shown.
    Unresponsive,
}

impl JobState {
    /// The answer to the OSC 7501 of the terminal that attaches: what the session does now.
    pub fn osc_7501(self) -> String {
        let state = match self {
            Self::Starting | Self::Working => "working",
            Self::Waiting => "waiting",
            Self::Idle | Self::Exited | Self::Unresponsive => "idle",
        };
        format!("\x1b]7501;state={state}\x07")
    }

    fn running(self) -> bool {
        self != Self::Exited
    }
}

impl Card {
    /// Whether its last run ended in error. The crash count spans the runs of the session (a
    /// crash loop), the cause is reset at each start: a run that ends without one, done or
    /// stopped, did not fail even after an earlier crash.
    pub fn failed(&self) -> bool {
        self.cause.is_some()
    }

    /// Whether a signal of the service, not a failure, ended its last run.
    pub fn interrupted(&self) -> bool {
        self.cause.as_deref() == Some(INTERRUPTED)
    }

    /// Counts the end of a session the daemon lost when it stopped: a crash, except for a session
    /// of the pilot, which the service took down with it and which goes on.
    fn lost(&mut self) {
        if !self.pilot {
            self.crashes += 1;
            self.cause = Some("the daemon lost it as it stopped".to_owned());
        }
    }

    /// Whether the session is in a turn at `now` (seconds): working, or starting for less than
    /// [`START_GRACE`]. A session that waits for the person is not.
    fn in_turn(&self, now: u64) -> bool {
        match self.state {
            JobState::Working => true,
            JobState::Starting => now.saturating_sub(self.updated) < START_GRACE,
            JobState::Waiting | JobState::Idle | JobState::Exited | JobState::Unresponsive => false,
        }
    }
}

/// Where a session runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Background,
    Interactive,
}

/// The card of a session: what `tmrw agents --json` lists and what the jobs folder keeps.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Card {
    pub id: String,
    pub name: String,
    pub cwd: PathBuf,
    pub pid: Option<u32>,
    pub kind: Kind,
    pub state: JobState,
    #[serde(default)]
    pub waiting_for: Option<String>,
    pub crashes: u32,
    pub started: u64,
    pub updated: u64,
    /// The options the worker was started with, for `respawn`; kept in the file only.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
    /// Started by the pilot for a node of the graph: its end tells nobody, the item does; kept
    /// in the file only.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pilot: bool,
    /// The person stopped the session last time it ended; kept in the file only.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stopped: bool,
    /// Why the session ended in error last time: how the program ended, then the last line of
    /// its output that names the failure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cause: Option<String>,
}

impl Card {
    /// The card as the clients see it.
    pub fn public(&self) -> Value {
        let mut value = json!(self);
        if let Some(map) = value.as_object_mut() {
            map.remove("args");
            map.remove("pilot");
        }
        value
    }
}

/// How to start a worker.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Launch {
    /// The id of the session the worker runs.
    pub id: String,
    pub name: Option<String>,
    pub cwd: PathBuf,
    /// The `tmrw` that starts it.
    pub exe: PathBuf,
    /// The options of the client, without the prompt, `--bg`, `--resume` and `--session-id`.
    pub args: Vec<String>,
    pub prompt: Option<String>,
    pub env: Vec<(String, String)>,
    /// The session to continue; the same as `id` to go on under it.
    pub resume_from: Option<String>,
}

/// `--{flag}={value}` in `args` in place of the value the flag had, written `--flag=v` or
/// `--flag v`; every other option of the launch stays as it was. In the line of a workflow, a
/// flag the `workflow` subcommand does not take (`--model`, `--account`) goes in front of it.
pub(crate) fn set_flag(args: &mut Vec<String>, flag: &str, value: &str) {
    let (name, prefix) = (format!("--{flag}"), format!("--{flag}="));
    let mut kept = Vec::with_capacity(args.len() + 1);
    let mut options = std::mem::take(args).into_iter().peekable();
    while let Some(arg) = options.next() {
        if arg == name {
            let _ = options.next_if(|next| !next.starts_with('-'));
        } else if !arg.starts_with(&prefix) {
            kept.push(arg);
        }
    }
    let at = match kept.iter().position(|arg| arg == "workflow") {
        Some(workflow) if !workflow_takes(flag) => workflow,
        _ => kept.len(),
    };
    kept.insert(at, format!("{prefix}{value}"));
    *args = kept;
}

/// Whether the `workflow` subcommand has the option `--{flag}` of its own.
fn workflow_takes(flag: &str) -> bool {
    use clap::CommandFactory;
    crate::cli::Cli::command()
        .find_subcommand("workflow")
        .is_some_and(|workflow| {
            workflow
                .get_arguments()
                .any(|arg| arg.get_long() == Some(flag))
        })
}

impl Launch {
    /// `--{flag}={value}` in place of the value the flag had, if any.
    fn set_flag(&mut self, flag: &str, value: &str) {
        set_flag(&mut self.args, flag, value);
    }

    /// A workflow is no session: it takes neither `--resume` nor a prompt.
    fn workflow(&self) -> bool {
        self.args.iter().any(|arg| arg == "workflow")
    }

    fn argv(&self) -> Vec<String> {
        if self.workflow() {
            return self.workflow_argv();
        }
        let mut argv = Vec::new();
        match &self.resume_from {
            Some(from) if *from == self.id => argv.extend(["--resume".to_owned(), from.clone()]),
            Some(from) => argv.extend([
                "--resume".to_owned(),
                from.clone(),
                "--fork-session".to_owned(),
                "--session-id".to_owned(),
                self.id.clone(),
            ]),
            None => argv.extend(["--session-id".to_owned(), self.id.clone()]),
        }
        argv.extend(self.args.iter().cloned());
        if let Some(name) = &self.name {
            argv.extend(["--name".to_owned(), name.clone()]);
        }
        argv.extend(
            self.prompt
                .clone()
                .or_else(|| self.prompted().then(|| CONTINUE.to_owned())),
        );
        argv
    }

    /// Whether the session runs one turn on a prompt it must be given (`-p` with no other input):
    /// started again from its journal without one (a respawn, « Relancer », the quota reopening,
    /// a recovery after a restart), it goes on with [`CONTINUE`] instead of dying on « Input must
    /// be provided … when using --print » (4kee).
    fn prompted(&self) -> bool {
        let print = self.args.iter().any(|arg| arg == "-p" || arg == "--print");
        let streamed = self
            .args
            .iter()
            .any(|arg| arg.starts_with("--input-format"));
        print && !streamed && self.resume_from.is_some()
    }

    /// A workflow started again under its own id resumes its run, which [`Self::env`] names
    /// after the job: the `agent()` calls it got are not played again. Its name stays on its card.
    fn workflow_argv(&self) -> Vec<String> {
        let mut argv = vec!["--session-id".to_owned(), self.id.clone()];
        argv.extend(self.args.iter().cloned());
        if self.resume_from.as_deref() == Some(self.id.as_str()) {
            argv.extend([
                "--resume".to_owned(),
                crate::workflow_cli::run_of_job(&self.id),
            ]);
        }
        argv
    }

    /// The variables of the worker: its job, and the run of its workflow.
    fn env(&self) -> Vec<(String, String)> {
        let mut env = self.env.clone();
        let workflow = crate::workflow_cli::RUN_VAR;
        env.retain(|(name, _)| name != "TMRW_JOB_ID" && name != workflow);
        env.push(("TMRW_JOB_ID".to_owned(), self.id.clone()));
        if self.workflow() {
            env.push((
                workflow.to_owned(),
                crate::workflow_cli::run_of_job(&self.id),
            ));
        }
        env
    }
}

/// What a session says of itself on the control channel.
#[derive(Debug, Clone, Deserialize)]
pub struct Report {
    pub id: String,
    pub state: JobState,
    #[serde(default)]
    pub waiting_for: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub cwd: Option<PathBuf>,
    #[serde(default)]
    pub pid: Option<u32>,
}

/// Why a background session failed, in one short sentence, from the end of its output: what git
/// says about a missing identity in plain words, else the last line that names an error.
fn failure_cause(tail: &[u8]) -> String {
    let mut text = String::new();
    let mut chars = String::from_utf8_lossy(tail)
        .chars()
        .collect::<Vec<_>>()
        .into_iter();
    while let Some(ch) = chars.next() {
        if ch == '\u{1b}' {
            match chars.next() {
                Some('[') => {
                    for next in chars.by_ref() {
                        if next.is_ascii_alphabetic() {
                            break;
                        }
                    }
                }
                Some(']') => {
                    for next in chars.by_ref() {
                        if next == '\u{7}' {
                            break;
                        }
                    }
                }
                _ => {}
            }
        } else if ch == '\r' {
            text.push('\n');
        } else if !ch.is_control() || ch == '\n' {
            text.push(ch);
        }
    }
    if text.contains("Author identity unknown") || text.contains("unable to auto-detect email") {
        return "git does not know your name and email yet (tmrw project identity \"Your Name\" you@example.com)".to_owned();
    }
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    let named = lines.iter().rev().find(|line| {
        let lower = line.to_lowercase();
        lower.contains("error") || lower.contains("fatal") || lower.contains("failed")
    });
    match named.or(lines.last()) {
        Some(line) => line
            .chars()
            .take(160)
            .collect::<String>()
            .trim_end_matches('.')
            .to_owned(),
        None => "it stopped before finishing".to_owned(),
    }
}

/// The output of a worker, as far back as the ring goes.
#[derive(Debug, Default)]
struct Ring(VecDeque<u8>);

impl Ring {
    fn push(&mut self, bytes: &[u8]) {
        self.0.extend(bytes);
        let over = self.0.len().saturating_sub(RING);
        self.0.drain(..over);
    }

    fn bytes(&self) -> Vec<u8> {
        self.0.iter().copied().collect()
    }
}

struct Worker {
    pty: Pty,
    pid: u32,
    ring: Arc<Mutex<Ring>>,
    output: broadcast::Sender<Arc<[u8]>>,
}

struct Job {
    card: Card,
    launch: Launch,
    worker: Option<Worker>,
    /// The end of the terminal output of the last worker, kept when it exits so that `logs` still
    /// answers; not kept across a daemon restart.
    last_output: Option<Vec<u8>>,
    last_beat: Option<Instant>,
    stopping: bool,
    /// Ended because the daemon stops without keeping its workers: a session of the pilot reads
    /// interrupted by the service, as at an update, and its step goes on at the next start.
    interrupting: bool,
    /// Stopped to start again at once (`relaunch_with`): the exit between the two is no end, and
    /// the card says it starts, so that the executor does not close its node.
    relaunching: bool,
    /// What the session was doing when the daemon went; set by `open`, taken by `recover`.
    lost: Option<JobState>,
}

impl Job {
    fn view(&self) -> Card {
        let mut card = self.card.clone();
        let lost = self
            .last_beat
            .is_some_and(|beat| beat.elapsed() > BEAT_LOST);
        if lost && card.state.running() {
            card.state = JobState::Unresponsive;
        }
        if self.relaunching && card.state == JobState::Exited {
            card.state = JobState::Starting;
        }
        card
    }
}

struct Subscriber {
    session: Option<String>,
    sender: mpsc::UnboundedSender<String>,
    told: Vec<WaitingSession>,
}

#[derive(Default)]
struct Inner {
    jobs: HashMap<String, Job>,
    subscribers: HashMap<u64, Subscriber>,
    /// The interactive session each connection announced.
    owners: HashMap<u64, String>,
}

/// What an attached client gets: the screen so far, then the output as it comes.
pub struct Attachment {
    pub replay: Vec<u8>,
    pub output: broadcast::Receiver<Arc<[u8]>>,
    pub pty: Pty,
    pub card: Card,
}

/// The sessions of the daemon.
pub struct Jobs {
    dir: PathBuf,
    inner: Mutex<Inner>,
    /// Touched on each change of a card, for the web server's Vue.
    changed: watch::Sender<()>,
    /// Where the end of a background session is parked, once the daemon has a journal.
    ends: OnceLock<Inbox>,
    /// What the sessions do, event by event, for the web pages: `{id, event}` or `{id, prompt}`.
    news: broadcast::Sender<News>,
    log: Mutex<NewsLog>,
}

/// A news of a session, numbered from 1 in the order of the feed.
#[derive(Clone, Debug)]
pub struct News {
    pub seq: u64,
    pub item: Value,
}

/// The session of each of the last [`NEWS_LOG`] news, by number.
#[derive(Debug, Default)]
struct NewsLog {
    last: u64,
    sessions: VecDeque<(u64, Option<String>)>,
}

impl NewsLog {
    fn note(&mut self, session: Option<&str>) -> u64 {
        self.last += 1;
        if self.sessions.len() == NEWS_LOG {
            self.sessions.pop_front();
        }
        self.sessions
            .push_back((self.last, session.map(str::to_owned)));
        self.last
    }

    /// The sessions of the news numbered strictly between `after` and `before`; `None` when the
    /// log no longer reaches back to them.
    fn between(&self, after: u64, before: u64) -> Option<HashSet<String>> {
        let first = self.sessions.front().map_or(self.last + 1, |(seq, _)| *seq);
        if after + 1 < first {
            return None;
        }
        Some(
            self.sessions
                .iter()
                .filter(|(seq, _)| *seq > after && *seq < before)
                .filter_map(|(_, session)| session.clone())
                .collect(),
        )
    }
}

impl std::fmt::Debug for Jobs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Jobs")
            .field("dir", &self.dir)
            .finish_non_exhaustive()
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

fn refusal(message: impl Into<String>) -> RpcError {
    RpcError::new(REFUSED, message)
}

impl Jobs {
    /// The sessions the folder remembers: a worker that was running when the daemon went is
    /// exited now.
    pub fn open(dir: PathBuf) -> Arc<Self> {
        let jobs = Arc::new(Self {
            dir,
            inner: Mutex::default(),
            changed: watch::channel(()).0,
            ends: OnceLock::new(),
            news: broadcast::channel(NEWS).0,
            log: Mutex::default(),
        });
        let entries = std::fs::read_dir(&jobs.dir).into_iter().flatten().flatten();
        let mut inner = jobs.lock();
        for entry in entries {
            let Ok(text) = std::fs::read_to_string(entry.path()) else {
                continue;
            };
            let Ok(mut card) = serde_json::from_str::<Card>(&text) else {
                continue;
            };
            card.pid = None;
            if !card.cwd.is_dir() {
                let _ = std::fs::remove_file(entry.path());
                continue;
            }
            let mut lost = None;
            if card.state.running() {
                if card.kind == Kind::Background {
                    lost = Some(card.state);
                }
                card.state = JobState::Exited;
            }
            let launch = Launch {
                id: card.id.clone(),
                name: None,
                cwd: card.cwd.clone(),
                exe: std::env::current_exe().unwrap_or_default(),
                args: card.args.clone(),
                prompt: None,
                env: std::env::vars().collect(),
                resume_from: Some(card.id.clone()),
            };
            inner.jobs.insert(
                card.id.clone(),
                Job {
                    card,
                    launch,
                    worker: None,
                    last_output: None,
                    last_beat: None,
                    stopping: false,
                    interrupting: false,
                    relaunching: false,
                    lost,
                },
            );
        }
        drop(inner);
        jobs
    }

    /// Starts again the background sessions the daemon left running: the worker goes on from the
    /// journal, the calls in flight are closed as interrupted by the history repair and the shell
    /// commands are not run again. A session that crashed [`MAX_CRASHES`] times in a row stays
    /// exited.
    pub fn recover(self: &Arc<Self>) {
        let lost: Vec<(String, JobState)> = self
            .lock()
            .jobs
            .iter_mut()
            .filter_map(|(id, job)| job.lost.take().map(|state| (id.clone(), state)))
            .collect();
        for (id, state) in lost {
            if self.adopt(&id, state) {
                continue;
            }
            let launch = {
                let mut inner = self.lock();
                let Some(job) = inner.jobs.get_mut(&id) else {
                    continue;
                };
                job.card.lost();
                if job.card.crashes >= MAX_CRASHES {
                    job.card.waiting_for = Some(CRASH_LOOP.to_owned());
                    job.card.updated = now();
                    self.write_card(&job.card);
                    continue;
                }
                let mut launch = job.launch.clone();
                launch.prompt = matches!(state, JobState::Starting | JobState::Working)
                    .then(|| CONTINUE.to_owned());
                launch
            };
            if let Err(error) = self.spawn(launch) {
                tracing::warn!("cannot recover {id}: {error:?}");
            }
        }
    }

    /// Takes back the worker of `id` from its guardian, which kept it while no daemon ran: the
    /// session goes on where it was. A worker that ended meanwhile is exited with its end.
    /// `false` when there is no guardian to ask: the session is started again.
    fn adopt(self: &Arc<Self>, id: &str, state: JobState) -> bool {
        let guardian = Guardian::of(&self.dir, id);
        let adopted = match guardian.adopt() {
            Ok(adopted) => adopted,
            Err(_) => {
                let Some(end) = guardian.end_line() else {
                    return false;
                };
                let success = guard::exit_success(&end);
                let pilot = self.lock().jobs.get(id).is_some_and(|job| job.card.pilot);
                if pilot && guardian.killed() {
                    // The service took the worker down with it: the pilot's session goes on.
                    guardian.clean();
                    return false;
                }
                guardian.clean();
                let mut inner = self.lock();
                if let Some(job) = inner.jobs.get_mut(id) {
                    job.card.updated = now();
                    if success {
                        job.card.crashes = 0;
                        job.card.cause = None;
                    } else {
                        job.card.crashes += 1;
                        job.card.cause = Some(guard::exit_cause(&end));
                    }
                    if !job.card.pilot {
                        self.notice_end(job, success, &[]);
                    }
                    self.write_card(&job.card);
                }
                self.broadcast(&mut inner);
                return true;
            }
        };
        let pid = adopted.pid;
        let worker = match self.take_over(id, guardian, adopted) {
            Ok(worker) => worker,
            Err(error) => {
                tracing::warn!("cannot adopt the worker of {id}: {error}");
                return false;
            }
        };
        let mut inner = self.lock();
        if let Some(job) = inner.jobs.get_mut(id) {
            job.worker = Some(worker);
            job.last_output = None;
            job.card.pid = Some(pid);
            job.card.state = state;
            job.card.updated = now();
            self.write_card(&job.card);
        }
        self.broadcast(&mut inner);
        true
    }

    /// What a session did, as it said it; nobody may listen.
    pub fn news(&self, params: Value) {
        if self.news.receiver_count() > 0 {
            let mut log = self.log.lock().unwrap_or_else(PoisonError::into_inner);
            let seq = log.note(params["id"].as_str());
            let _ = self.news.send(News { seq, item: params });
        }
    }

    /// The news of the sessions, from now on.
    pub fn follow_news(&self) -> broadcast::Receiver<News> {
        self.news.subscribe()
    }

    /// The sessions whose news numbered strictly between `after` and `before` a listener that fell
    /// behind lost; `None` when that is no longer known.
    pub fn lost_news(&self, after: u64, before: u64) -> Option<HashSet<String>> {
        self.log
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .between(after, before)
    }

    /// Hands `command` to the session `id` over its control channel; `false` when it has none.
    /// An answer goes to every process that holds the session (`tmrw -c` twice): the one that asked
    /// takes it, the others ignore an id they do not wait for. Any other command goes to one, so
    /// that a prompt never runs twice.
    pub fn command(&self, id: &str, command: &tmrw_core::Command) -> bool {
        let line = json!({
            "jsonrpc": "2.0",
            "method": "command",
            "params": { "command": command },
        })
        .to_string();
        let answer = matches!(
            command,
            tmrw_core::Command::Permission { .. } | tmrw_core::Command::Decide { .. }
        );
        let inner = self.lock();
        let mut holders = inner
            .subscribers
            .values()
            .filter(|subscriber| subscriber.session.as_deref() == Some(id));
        match answer {
            // Every holder gets the answer: no short circuit.
            true => {
                holders
                    .filter(|subscriber| subscriber.sender.send(line.clone()).is_ok())
                    .count()
                    > 0
            }
            false => holders
                .next()
                .is_some_and(|subscriber| subscriber.sender.send(line).is_ok()),
        }
    }

    /// Hands `command` to every session with a control channel.
    pub fn command_all(&self, command: &tmrw_core::Command) {
        let line = json!({
            "jsonrpc": "2.0",
            "method": "command",
            "params": { "command": command },
        })
        .to_string();
        for subscriber in self.lock().subscribers.values() {
            if subscriber.session.is_some() {
                let _ = subscriber.sender.send(line.clone());
            }
        }
    }

    /// Wakes on each change of a card.
    pub fn changes(&self) -> watch::Receiver<()> {
        self.changed.subscribe()
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The session `query` names: a prefix of its id, or a part of its name.
    ///
    /// # Errors
    /// No session matches, or several do.
    pub fn resolve(&self, query: &str) -> Result<String, RpcError> {
        let inner = self.lock();
        resolve_in(&inner, query)
    }

    /// Starts a worker for `launch`.
    ///
    /// # Errors
    /// The session runs already, or the worker cannot start.
    pub fn spawn(self: &Arc<Self>, launch: Launch) -> Result<Card, RpcError> {
        self.start(launch, false)
    }

    /// Starts a worker for a node of the pilot, whose end parks no notice.
    ///
    /// # Errors
    /// The session runs already, or the worker cannot start.
    pub fn spawn_pilot(self: &Arc<Self>, launch: Launch) -> Result<Card, RpcError> {
        self.start(launch, true)
    }

    fn start(self: &Arc<Self>, launch: Launch, pilot: bool) -> Result<Card, RpcError> {
        let mut inner = self.lock();
        if inner
            .jobs
            .get(&launch.id)
            .is_some_and(|job| job.worker.is_some())
        {
            return Err(refusal(format!(
                "session {} is already running",
                short(&launch.id)
            )));
        }
        let crashes = inner.jobs.get(&launch.id).map_or(0, |job| job.card.crashes);
        let started = inner
            .jobs
            .get(&launch.id)
            .map_or_else(now, |job| job.card.started);
        let name = launch
            .name
            .clone()
            .or_else(|| inner.jobs.get(&launch.id).map(|job| job.card.name.clone()))
            .unwrap_or_else(|| short(&launch.id).to_owned());
        let pilot = pilot || inner.jobs.get(&launch.id).is_some_and(|job| job.card.pilot);
        let worker = self.start_worker(&launch)?;
        let card = Card {
            id: launch.id.clone(),
            name,
            cwd: launch.cwd.clone(),
            pid: Some(worker.pid),
            kind: Kind::Background,
            state: JobState::Starting,
            waiting_for: None,
            crashes,
            started,
            updated: now(),
            args: launch.args.clone(),
            pilot,
            stopped: false,
            cause: None,
        };
        self.write_card(&card);
        inner.jobs.insert(
            launch.id.clone(),
            Job {
                card: card.clone(),
                launch,
                worker: Some(worker),
                last_output: None,
                last_beat: None,
                stopping: false,
                interrupting: false,
                relaunching: false,
                lost: None,
            },
        );
        self.broadcast(&mut inner);
        Ok(card)
    }

    fn start_worker(self: &Arc<Self>, launch: &Launch) -> Result<Worker, RpcError> {
        let mut env = launch.env();
        if !env.iter().any(|(name, _)| name == "TERM") {
            env.push(("TERM".to_owned(), "xterm-256color".to_owned()));
        }
        let guardian = Guardian::of(&self.dir, &launch.id);
        let (adopted, mut process) = guardian
            .start(&launch.exe, &launch.argv(), &launch.cwd, &env, START_SIZE)
            .map_err(|error| refusal(format!("cannot start the session: {error}")))?;
        // The guardian outlives a daemon that goes; while this one runs, it reaps it.
        tokio::spawn(async move {
            let _ = process.wait().await;
        });
        self.take_over(&launch.id, guardian, adopted)
            .map_err(|error| refusal(format!("cannot start the session: {error}")))
    }

    /// Reads the terminal a guardian handed over, and waits for the end it tells.
    fn take_over(
        self: &Arc<Self>,
        id: &str,
        guardian: Guardian,
        adopted: Adopted,
    ) -> std::io::Result<Worker> {
        let Adopted {
            master,
            pid,
            replay,
            link,
        } = adopted;
        let pty = Pty::from_master(master)?;
        let mut ring = Ring::default();
        ring.push(&super::attach::without_detach(&replay));
        let ring = Arc::new(Mutex::new(ring));
        let (output, _) = broadcast::channel(256);
        let reading = pty.clone();
        let (ring_for_reader, output_for_reader) = (ring.clone(), output.clone());
        tokio::spawn(async move {
            let mut buf = vec![0u8; 8192];
            while let Ok(read) = reading.read(&mut buf).await {
                if read == 0 {
                    break;
                }
                ring_for_reader
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(&super::attach::without_detach(&buf[..read]));
                let _ = output_for_reader.send(Arc::from(&buf[..read]));
            }
        });
        let jobs = self.clone();
        let id = id.to_owned();
        tokio::spawn(async move {
            let end = guard::wait_end(link, guardian.clone()).await;
            guardian.clean();
            jobs.exited(&id, pid, &end);
        });
        Ok(Worker {
            pty,
            pid,
            ring,
            output,
        })
    }

    /// The end of a background session parks a notice in `inbox`.
    pub fn notify_ends(&self, inbox: Inbox) {
        let _ = self.ends.set(inbox);
    }

    /// The end of a session the person started in the background, named by its title, never by
    /// its id; the sessions of the pilot tell nothing, their item does.
    fn notice_end(&self, job: &Job, success: bool, tail: &[u8]) {
        let Some(inbox) = self.ends.get().cloned() else {
            return;
        };
        let card = &job.card;
        // The name of a card of the pilot is its node's title: the ticket's title, then its objective.
        let title = Some(super::autonomy::node_subject(&card.name))
            .filter(|name| !name.is_empty() && *name != short(&card.id))
            .or_else(|| {
                job.launch
                    .prompt
                    .as_deref()
                    .and_then(|prompt| prompt.lines().map(str::trim).find(|line| !line.is_empty()))
                    .map(str::to_owned)
            })
            .map(|title| match title.char_indices().nth(TITLE_CHARS) {
                Some((at, _)) => format!("{}…", &title[..at]),
                None => title,
            });
        let question = if success {
            let notice = match &title {
                Some(title) => tmrw_web_types::Phrase::new("daemon.task_done").with(title),
                None => tmrw_web_types::Phrase::new("daemon.task_done_untitled"),
            };
            json!({"notice": String::from(notice)})
        } else {
            let notice = tmrw_web_types::Phrase::new("daemon.task_failed")
                .with(title.as_deref().unwrap_or(&card.name))
                .with(failure_cause(tail));
            json!({"notice": String::from(notice), "retry": card.id})
        };
        let parked = Parked {
            session: SessionId(card.id.clone()),
            project: card.cwd.to_string_lossy().into_owned(),
            kind: InboxKind::Notice,
            question,
            recommendation: None,
            reversible: false,
        };
        tokio::spawn(async move {
            let _ = inbox.park(parked).await;
        });
    }

    fn exited(&self, id: &str, pid: u32, end: &str) {
        let success = guard::exit_success(end);
        let mut inner = self.lock();
        if let Some(job) = inner.jobs.get_mut(id)
            && job.worker.as_ref().is_some_and(|worker| worker.pid == pid)
        {
            let tail = job
                .worker
                .as_ref()
                .map(|worker| {
                    worker
                        .ring
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .bytes()
                })
                .unwrap_or_default();
            job.worker = None;
            job.last_output = Some(tail.clone());
            job.card.pid = None;
            job.card.state = JobState::Exited;
            job.card.waiting_for = None;
            job.card.updated = now();
            if job.interrupting {
                job.card.cause = Some(INTERRUPTED.to_owned());
            } else if success {
                job.card.crashes = 0;
                job.card.cause = None;
            } else if job.card.pilot && !job.stopping && guard::exit_killed(end) {
                job.card.cause = Some(INTERRUPTED.to_owned());
            } else if !job.stopping {
                job.card.crashes += 1;
                job.card.cause = Some(format!(
                    "{}: {}",
                    guard::exit_cause(end),
                    failure_cause(&tail)
                ));
            }
            job.card.stopped = job.stopping;
            if job.card.kind == Kind::Background && !job.stopping && !job.card.pilot {
                self.notice_end(job, success, &tail);
            }
            job.stopping = false;
            job.interrupting = false;
            self.write_card(&job.card);
        }
        self.broadcast(&mut inner);
    }

    /// The sessions, the newest first.
    pub fn list(&self) -> Vec<Card> {
        let mut cards: Vec<Card> = self.lock().jobs.values().map(Job::view).collect();
        cards.sort_by(|a, b| b.started.cmp(&a.started).then(a.id.cmp(&b.id)));
        cards
    }

    /// The recent terminal output of a session, as text.
    ///
    /// # Errors
    /// No such session.
    pub fn logs(&self, id: &str) -> Result<String, RpcError> {
        let inner = self.lock();
        let job = inner
            .jobs
            .get(id)
            .ok_or_else(|| refusal("no such session"))?;
        let bytes = match (&job.worker, &job.last_output) {
            (Some(worker), _) => worker
                .ring
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .bytes(),
            (None, Some(output)) => output.clone(),
            (None, None) => {
                return Err(refusal(
                    "the session has ended; its output is no longer kept",
                ));
            }
        };
        Ok(plain(&bytes))
    }

    /// Types `text` and Enter into the terminal of a session, as a person attached would.
    ///
    /// # Errors
    /// No such session, no worker, or the terminal is closed.
    pub async fn reply(&self, id: &str, text: &str) -> Result<(), RpcError> {
        let pty = {
            let inner = self.lock();
            let job = inner
                .jobs
                .get(id)
                .ok_or_else(|| refusal("no such session"))?;
            let worker = job
                .worker
                .as_ref()
                .ok_or_else(|| refusal("session has exited"))?;
            worker.pty.clone()
        };
        let mut bytes = text.replace(['\r', '\n'], " ").into_bytes();
        bytes.push(b'\r');
        pty.write_all(&bytes)
            .await
            .map_err(|error| refusal(error.to_string()))
    }

    /// Ends the worker of a session; its conversation stays in the journal.
    ///
    /// # Errors
    /// No such session.
    pub fn stop(self: &Arc<Self>, id: &str) -> Result<Card, RpcError> {
        let mut inner = self.lock();
        let job = inner
            .jobs
            .get_mut(id)
            .ok_or_else(|| refusal("no such session"))?;
        if let Some(worker) = &job.worker {
            job.stopping = true;
            terminate(worker.pid, self.clone(), id.to_owned());
        }
        Ok(job.view())
    }

    /// Gives the session another name on its card.
    ///
    /// # Errors
    /// No such session.
    pub fn rename(&self, id: &str, name: &str) -> Result<(), RpcError> {
        let mut inner = self.lock();
        let job = inner
            .jobs
            .get_mut(id)
            .ok_or_else(|| refusal("no such session"))?;
        job.card.name = name.to_owned();
        let card = job.card.clone();
        self.write_card(&card);
        self.broadcast(&mut inner);
        Ok(())
    }

    /// Removes an exited session from the list.
    ///
    /// # Errors
    /// The session still runs.
    pub fn remove(&self, id: &str) -> Result<Card, RpcError> {
        let mut inner = self.lock();
        if inner.jobs.get(id).is_some_and(|job| job.worker.is_some()) {
            return Err(refusal(format!(
                "session {} is still running. Run tmrw stop {} first.",
                short(id),
                short(id)
            )));
        }
        let job = inner
            .jobs
            .remove(id)
            .ok_or_else(|| refusal("no such session"))?;
        let _ = std::fs::remove_file(self.dir.join(format!("{id}.json")));
        self.broadcast(&mut inner);
        Ok(job.card)
    }

    /// The ids of the sessions `respawn` restarts: the one named, or all that run.
    pub fn running(&self, only: Option<&str>) -> Vec<String> {
        let inner = self.lock();
        inner
            .jobs
            .values()
            .filter(|job| job.worker.is_some() && only.is_none_or(|id| job.card.id == id))
            .map(|job| job.card.id.clone())
            .collect()
    }

    /// The sessions a screen is attached to now (`tmrw attach`, the terminal of the web).
    pub fn watched(&self) -> std::collections::BTreeSet<String> {
        self.lock()
            .jobs
            .values()
            .filter(|job| {
                job.worker
                    .as_ref()
                    .is_some_and(|worker| worker.output.receiver_count() > 0)
            })
            .map(|job| job.card.id.clone())
            .collect()
    }

    /// The sessions in a turn, by short id: an update waits until there is none.
    pub fn in_turn(&self) -> Vec<String> {
        let now = now();
        let mut ids: Vec<String> = self
            .lock()
            .jobs
            .values()
            .filter(|job| job.worker.is_some() && job.view().in_turn(now))
            .map(|job| short(&job.card.id).to_owned())
            .collect();
        ids.sort();
        ids
    }

    /// Stops the worker of `id` if it runs and starts it again on `exe`, in the same session.
    ///
    /// # Errors
    /// No such session, or the worker cannot start.
    pub async fn respawn(self: &Arc<Self>, id: &str, exe: PathBuf) -> Result<Card, RpcError> {
        self.resume(id, exe, None).await
    }

    /// Like [`Self::respawn`], with `prompt` as the first message of the new worker.
    ///
    /// # Errors
    /// No such session, or the worker cannot start.
    pub async fn resume(
        self: &Arc<Self>,
        id: &str,
        exe: PathBuf,
        prompt: Option<String>,
    ) -> Result<Card, RpcError> {
        self.stop(id)?;
        for _ in 0..100 {
            if self
                .lock()
                .jobs
                .get(id)
                .is_none_or(|job| job.worker.is_none())
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let mut launch = self
            .lock()
            .jobs
            .get(id)
            .ok_or_else(|| refusal("no such session"))?
            .launch
            .clone();
        launch.exe = exe;
        launch.prompt = prompt;
        launch.name = None;
        launch.resume_from = Some(id.to_owned());
        self.spawn(launch)
    }

    /// Starts the session again from its journal with `--{flag}={value}` in place of the value
    /// it had: another model, permission mode or account from its next turn on. Refused while a
    /// turn runs, which the restart would cut.
    ///
    /// # Errors
    /// No such session, or it is working.
    pub async fn relaunch_with(
        self: &Arc<Self>,
        id: &str,
        exe: PathBuf,
        flag: &str,
        value: &str,
    ) -> Result<Card, RpcError> {
        {
            let mut inner = self.lock();
            let job = inner
                .jobs
                .get_mut(id)
                .ok_or_else(|| refusal("no such session"))?;
            if matches!(job.view().state, JobState::Starting | JobState::Working) {
                return Err(refusal("the session is working: wait for its turn to end"));
            }
            job.launch.set_flag(flag, value);
        }
        self.relaunching(id, true);
        let card = self.respawn(id, exe).await;
        self.relaunching(id, false);
        card
    }

    /// Marks `id` as stopped to start again at once, or no more: the new worker replaces the mark.
    fn relaunching(&self, id: &str, on: bool) {
        let mut inner = self.lock();
        if let Some(job) = inner.jobs.get_mut(id) {
            job.relaunching = on;
        }
    }

    /// The screen of a session for a client that attaches, at the size of its terminal.
    ///
    /// # Errors
    /// No such session or it has exited.
    pub fn attach(&self, id: &str, (cols, rows): (u16, u16)) -> Result<Attachment, RpcError> {
        let inner = self.lock();
        let job = inner
            .jobs
            .get(id)
            .ok_or_else(|| refusal("no such session"))?;
        let name = short(id);
        let Some(worker) = &job.worker else {
            return Err(refusal(format!(
                "Session {name} has exited. `tmrw respawn {name}` restarts it (the conversation is saved)."
            )));
        };
        if job.view().state == JobState::Unresponsive {
            return Err(RpcError::refused("ENORESPONSE", "Session isn't responding"));
        }
        // Subscribe before the copy of the ring, so that nothing falls between the two.
        let output = worker.output.subscribe();
        let replay = worker
            .ring
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .bytes();
        // A size that changes makes the program repaint: one row less first.
        let _ = worker.pty.resize(cols, rows.saturating_sub(1).max(1));
        let _ = worker.pty.resize(cols, rows);
        Ok(Attachment {
            replay,
            output,
            pty: worker.pty.clone(),
            card: job.view(),
        })
    }

    /// What a session says of itself: its state, kept with the time it changed.
    pub fn publish(&self, connection: u64, report: Report) {
        let mut inner = self.lock();
        let id = report.id.clone();
        if let Some(subscriber) = inner.subscribers.get_mut(&connection) {
            subscriber.session = Some(id.clone());
        }
        let job = inner.jobs.entry(id.clone()).or_insert_with(|| {
            let card = Card {
                id: id.clone(),
                name: report.name.clone().unwrap_or_else(|| short(&id).to_owned()),
                cwd: report.cwd.clone().unwrap_or_default(),
                pid: report.pid,
                kind: Kind::Interactive,
                state: report.state,
                waiting_for: None,
                crashes: 0,
                started: now(),
                updated: now(),
                args: Vec::new(),
                pilot: false,
                stopped: false,
                cause: None,
            };
            Job {
                launch: Launch {
                    id: id.clone(),
                    name: None,
                    cwd: card.cwd.clone(),
                    exe: PathBuf::new(),
                    args: Vec::new(),
                    prompt: None,
                    env: Vec::new(),
                    resume_from: None,
                },
                card,
                worker: None,
                last_output: None,
                last_beat: None,
                stopping: false,
                interrupting: false,
                relaunching: false,
                lost: None,
            }
        });
        job.last_beat = Some(Instant::now());
        if job.card.state != report.state || job.card.waiting_for != report.waiting_for {
            if job.card.state == JobState::Starting
                && report.state != JobState::Starting
                && job.card.kind == Kind::Background
            {
                tracing::info!(
                    "session {} ready after {} s of preparation",
                    short(&job.card.id),
                    now().saturating_sub(job.card.updated)
                );
            }
            job.card.state = report.state;
            job.card.waiting_for = report.waiting_for;
            job.card.updated = now();
            if job.card.kind == Kind::Background {
                self.write_card(&job.card);
            }
        }
        if job.card.kind == Kind::Interactive
            && let Some(left) = inner.owners.insert(connection, id.clone())
            && left != id
        {
            // `/clear` or `/resume` in the terminal: the session it left is no longer shown.
            inner.jobs.remove(&left);
        }
        self.broadcast(&mut inner);
    }

    /// The session is alive.
    pub fn beat(&self, id: &str) {
        if let Some(job) = self.lock().jobs.get_mut(id) {
            job.last_beat = Some(Instant::now());
        }
    }

    /// A control channel opens: the sessions that wait come down it as they change.
    pub fn subscribe(&self, connection: u64) -> mpsc::UnboundedReceiver<String> {
        let (sender, receiver) = mpsc::unbounded_channel();
        let mut inner = self.lock();
        inner.subscribers.insert(
            connection,
            Subscriber {
                session: None,
                sender,
                told: Vec::new(),
            },
        );
        receiver
    }

    /// A connection ends: the interactive session it announced goes with it.
    pub fn disconnect(&self, connection: u64) {
        let mut inner = self.lock();
        inner.subscribers.remove(&connection);
        if let Some(id) = inner.owners.remove(&connection) {
            inner.jobs.remove(&id);
        }
        self.broadcast(&mut inner);
    }

    /// Tells each control channel the sessions that wait, others than its own, when it changed.
    fn broadcast(&self, inner: &mut Inner) {
        self.changed.send_replace(());
        let mut waiting: Vec<(&str, WaitingSession)> = inner
            .jobs
            .values()
            .filter(|job| job.card.state == JobState::Waiting)
            .map(|job| {
                (
                    job.card.id.as_str(),
                    WaitingSession::new(job.card.name.clone(), job.card.updated),
                )
            })
            .collect();
        waiting.sort_by_key(|(_, session)| session.since());
        let mut tells = Vec::new();
        for (connection, subscriber) in &inner.subscribers {
            if subscriber.session.is_none() {
                continue;
            }
            let others: Vec<WaitingSession> = waiting
                .iter()
                .filter(|(id, _)| Some(*id) != subscriber.session.as_deref())
                .map(|(_, session)| session.clone())
                .collect();
            if others != subscriber.told {
                tells.push((*connection, others));
            }
        }
        for (connection, others) in tells {
            if let Some(subscriber) = inner.subscribers.get_mut(&connection) {
                let line = json!({
                    "jsonrpc": "2.0",
                    "method": "waiting",
                    "params": { "sessions": others },
                });
                let _ = subscriber.sender.send(line.to_string());
                subscriber.told = others;
            }
        }
    }

    /// Ends the workers with the daemon, unless they are kept.
    pub async fn shutdown(self: &Arc<Self>, keep_workers: bool) {
        if keep_workers {
            return;
        }
        // A session of the pilot is interrupted, not stopped by the person: its step goes on at
        // the next start, from where it was, as after an update (decision 6muh: a voluntary restart
        // is no failure); the sessions of the person are stopped.
        let ids = self.running(None);
        for id in &ids {
            let mut inner = self.lock();
            if let Some(job) = inner.jobs.get_mut(id)
                && let Some(worker) = &job.worker
            {
                job.interrupting = job.card.pilot;
                job.stopping = !job.card.pilot;
                terminate(worker.pid, self.clone(), id.clone());
            }
        }
        for _ in 0..60 {
            if self.running(None).is_empty() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    fn write_card(&self, card: &Card) {
        self.changed.send_replace(());
        let write = || -> std::io::Result<()> {
            use std::io::Write;
            use std::os::unix::fs::PermissionsExt;
            std::fs::create_dir_all(&self.dir)?;
            std::fs::set_permissions(&self.dir, std::fs::Permissions::from_mode(0o700))?;
            let mut file = tempfile::NamedTempFile::new_in(&self.dir)?;
            file.write_all(&serde_json::to_vec_pretty(card).map_err(std::io::Error::other)?)?;
            file.persist(self.dir.join(format!("{}.json", card.id)))
                .map_err(|error| error.error)?;
            Ok(())
        };
        if let Err(error) = write() {
            tracing::warn!("cannot write the card of {}: {error}", card.id);
        }
    }
}

fn resolve_in(inner: &Inner, query: &str) -> Result<String, RpcError> {
    let lower = query.to_lowercase();
    let hex = !lower.is_empty() && lower.chars().all(|ch| ch.is_ascii_hexdigit() || ch == '-');
    let mut found: Vec<&Card> = inner
        .jobs
        .values()
        .map(|job| &job.card)
        .filter(|card| card.kind == Kind::Background)
        .filter(|card| {
            (hex && card.id.starts_with(&lower)) || card.name.to_lowercase().contains(&lower)
        })
        .collect();
    found.sort_by(|a, b| a.id.cmp(&b.id));
    match found.as_slice() {
        [] => Err(refusal(format!("No session matching \"{query}\""))),
        [card] => Ok(card.id.clone()),
        many => Err(refusal(format!(
            "\"{query}\" matches more than one session: {}. Use the id.",
            many.iter()
                .map(|card| format!("{} ({})", short(&card.id), card.name))
                .collect::<Vec<_>>()
                .join(", ")
        ))),
    }
}

/// The first 8 characters of an id: what the commands print and accept.
pub fn short(id: &str) -> &str {
    id.get(..8).unwrap_or(id)
}

/// SIGTERM now, SIGKILL if the worker is still the same one after a while.
fn terminate(pid: u32, jobs: Arc<Jobs>, id: String) {
    let Ok(raw) = i32::try_from(pid) else {
        return;
    };
    let target = Pid::from_raw(raw);
    let _ = kill(target, Signal::SIGTERM);
    tokio::spawn(async move {
        tokio::time::sleep(TERM_WAIT).await;
        let same = jobs
            .lock()
            .jobs
            .get(&id)
            .and_then(|job| job.worker.as_ref())
            .is_some_and(|worker| worker.pid == pid);
        if same {
            let _ = kill(target, Signal::SIGKILL);
        }
    });
}

/// The text of terminal output: escape sequences and control characters gone, a carriage return
/// that is not followed by a line feed a line break, blank runs shortened.
pub fn plain(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\u{1b}' => match chars.next() {
                Some('[') => {
                    for next in chars.by_ref() {
                        if ('\u{40}'..='\u{7e}').contains(&next) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    while let Some(next) = chars.next() {
                        if next == '\u{7}'
                            || (next == '\u{1b}' && chars.next_if_eq(&'\\').is_some())
                        {
                            break;
                        }
                    }
                }
                _ => {}
            },
            '\r' => {
                if chars.peek() != Some(&'\n') {
                    out.push('\n');
                }
            }
            '\n' | '\t' => out.push(ch),
            ch if ch.is_control() => {}
            ch => out.push(ch),
        }
    }
    let mut lines: Vec<&str> = Vec::new();
    for line in out.lines().map(str::trim_end) {
        if line.is_empty() && lines.last().is_none_or(|last| last.is_empty()) {
            continue;
        }
        lines.push(line);
    }
    while lines.last().is_some_and(|last| last.is_empty()) {
        lines.pop();
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 4kee: a `-p` session of the pilot started again with no prompt (Relancer, a respawn, the
    /// quota) goes on from its journal instead of failing for want of input.
    #[test]
    fn a_print_session_started_again_without_a_prompt_goes_on() {
        let launch = |args: &[&str], prompt: Option<&str>| Launch {
            id: "s".to_owned(),
            name: None,
            cwd: PathBuf::from("/p"),
            exe: PathBuf::from("/bin/true"),
            args: args.iter().map(|arg| (*arg).to_owned()).collect(),
            prompt: prompt.map(str::to_owned),
            env: Vec::new(),
            resume_from: Some("s".to_owned()),
        };
        let last = |launch: Launch| launch.argv().last().cloned().unwrap_or_default();
        assert_eq!(last(launch(&["-p"], None)), CONTINUE);
        assert_eq!(last(launch(&["-p"], Some("plan it"))), "plan it");
        assert_eq!(last(launch(&["--model=opus"], None)), "--model=opus");
        assert_eq!(
            last(launch(&["-p", "--input-format=stream-json"], None)),
            "--input-format=stream-json"
        );
    }

    #[test]
    fn the_news_log_names_the_sessions_a_late_listener_lost() {
        let mut log = NewsLog::default();
        for session in ["a", "b", "a", "c"] {
            log.note(Some(session));
        }
        let lost = log.between(1, 4).unwrap();
        assert_eq!(lost, HashSet::from(["b".to_owned(), "a".to_owned()]));
        assert!(log.between(3, 4).unwrap().is_empty(), "nothing lost");
        for _ in 0..NEWS_LOG {
            log.note(None);
        }
        assert!(log.between(1, 6).is_none(), "beyond the log");
    }

    fn ended_job(id: &str, last_output: Option<Vec<u8>>) -> Job {
        let dir = std::env::temp_dir();
        Job {
            card: card(id, &dir, JobState::Exited, 0),
            launch: Launch {
                id: id.to_owned(),
                name: None,
                cwd: dir,
                exe: PathBuf::new(),
                args: Vec::new(),
                prompt: None,
                env: Vec::new(),
                resume_from: None,
            },
            worker: None,
            last_output,
            last_beat: None,
            stopping: false,
            interrupting: false,
            relaunching: false,
            lost: None,
        }
    }

    #[test]
    fn logs_of_an_ended_session_without_kept_output_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let jobs = Jobs::open(dir.path().join("jobs"));
        let id = "ended".to_owned();
        jobs.lock().jobs.insert(id.clone(), ended_job(&id, None));
        assert!(jobs.logs(&id).is_err());
    }

    #[test]
    fn logs_of_an_ended_session_show_its_kept_output() {
        let dir = tempfile::tempdir().unwrap();
        let jobs = Jobs::open(dir.path().join("jobs"));
        let id = "ended".to_owned();
        jobs.lock()
            .jobs
            .insert(id.clone(), ended_job(&id, Some(b"bye\r\n".to_vec())));
        assert_eq!(jobs.logs(&id).unwrap(), "bye");
    }

    #[test]
    fn plain_text_drops_escapes_and_blank_runs() {
        let raw = b"\x1b[2J\x1b[1;31mhello\x1b[0m\r\n\x1b]0;title\x07\n\n\nworld\rtail\n";
        assert_eq!(plain(raw), "hello\n\nworld\ntail");
    }

    #[test]
    fn the_ring_keeps_the_end() {
        let mut ring = Ring::default();
        ring.push(&vec![b'a'; RING]);
        ring.push(b"bc");
        let bytes = ring.bytes();
        assert_eq!(bytes.len(), RING);
        assert!(bytes.ends_with(b"abc"));
    }

    fn card(id: &str, cwd: &std::path::Path, state: JobState, crashes: u32) -> Card {
        Card {
            id: id.to_owned(),
            name: id.to_owned(),
            cwd: cwd.to_owned(),
            pid: Some(4242),
            kind: Kind::Background,
            state,
            waiting_for: None,
            crashes,
            started: 1,
            updated: 1,
            args: Vec::new(),
            pilot: false,
            stopped: false,
            cause: None,
        }
    }

    #[test]
    fn a_session_killed_with_the_daemon_is_exited_then_stops_after_the_crash_loop() {
        let dir = tempfile::tempdir().unwrap();
        let cards = dir.path().join("jobs");
        std::fs::create_dir_all(&cards).unwrap();
        let looping = card("looping", dir.path(), JobState::Working, MAX_CRASHES - 1);
        std::fs::write(
            cards.join("looping.json"),
            serde_json::to_vec(&looping).unwrap(),
        )
        .unwrap();
        let jobs = Jobs::open(cards);
        let listed = jobs.list();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].state, JobState::Exited);
        assert_eq!(listed[0].pid, None);
        jobs.recover();
        let after = jobs.list();
        assert_eq!(after[0].state, JobState::Exited);
        assert_eq!(after[0].crashes, MAX_CRASHES);
        assert_eq!(after[0].waiting_for.as_deref(), Some(CRASH_LOOP));
    }

    #[test]
    fn a_session_of_the_pilot_lost_with_the_daemon_is_no_crash() {
        let dir = tempfile::tempdir().unwrap();
        let mut person = card("p", dir.path(), JobState::Working, 0);
        person.lost();
        assert_eq!(person.crashes, 1);
        let mut pilot = card("q", dir.path(), JobState::Working, 0);
        pilot.pilot = true;
        for _ in 0..MAX_CRASHES {
            pilot.lost();
        }
        assert_eq!(
            pilot.crashes, 0,
            "a restart of the service never blocks the pilot"
        );
    }

    #[test]
    fn an_answer_reaches_every_process_of_the_session_a_prompt_one() {
        let dir = tempfile::tempdir().unwrap();
        let jobs = Jobs::open(dir.path().join("jobs"));
        let mut channels: Vec<_> = (1..=2)
            .map(|connection| {
                let channel = jobs.subscribe(connection);
                let report = Report {
                    id: "s".into(),
                    state: JobState::Waiting,
                    waiting_for: None,
                    name: None,
                    cwd: None,
                    pid: None,
                };
                jobs.publish(connection, report);
                channel
            })
            .collect();
        let read = |channels: &mut Vec<mpsc::UnboundedReceiver<String>>| {
            channels
                .iter_mut()
                .map(|channel| {
                    std::iter::from_fn(|| channel.try_recv().ok())
                        .filter(|line| line.contains("\"command\""))
                        .count()
                })
                .collect::<Vec<_>>()
        };
        read(&mut channels);
        let answer = tmrw_core::Command::Permission {
            id: "perm-1".into(),
            answer: tmrw_core::Answer::Deny { instruction: None },
        };
        assert!(jobs.command("s", &answer));
        assert_eq!(read(&mut channels), [1, 1]);
        assert!(jobs.command("s", &tmrw_core::Command::Interrupt));
        assert_eq!(read(&mut channels).iter().sum::<usize>(), 1);
    }

    #[test]
    fn only_a_session_in_a_real_turn_holds_an_update() {
        let dir = tempfile::tempdir().unwrap();
        let at = |state, updated| Card {
            updated,
            ..card("s", dir.path(), state, 0)
        };
        let now = 100_000;
        assert!(at(JobState::Working, 1).in_turn(now));
        assert!(at(JobState::Starting, now - 30).in_turn(now));
        // Stuck before the session is up, on a screen nobody sees: no turn runs.
        assert!(!at(JobState::Starting, now - START_GRACE).in_turn(now));
        // Waiting for the person (the trust of the folder, a permission): no turn to cut.
        assert!(!at(JobState::Waiting, now).in_turn(now));
        assert!(!at(JobState::Idle, now).in_turn(now));
        assert!(!at(JobState::Unresponsive, now).in_turn(now));
    }

    #[test]
    fn a_session_between_its_stop_and_its_relaunch_is_not_seen_exited() {
        let dir = tempfile::tempdir().unwrap();
        let cards = dir.path().join("jobs");
        std::fs::create_dir_all(&cards).unwrap();
        let idle = card("idle", dir.path(), JobState::Exited, 0);
        std::fs::write(cards.join("idle.json"), serde_json::to_vec(&idle).unwrap()).unwrap();
        let jobs = Jobs::open(cards);
        assert_eq!(jobs.list()[0].state, JobState::Exited);
        jobs.relaunching("idle", true);
        assert_eq!(jobs.list()[0].state, JobState::Starting);
        jobs.relaunching("idle", false);
        assert_eq!(jobs.list()[0].state, JobState::Exited);
    }

    #[test]
    fn a_flag_set_again_replaces_the_value_it_had() {
        let mut launch = Launch {
            id: "s".to_owned(),
            name: None,
            cwd: PathBuf::from("/p"),
            exe: PathBuf::from("/bin/true"),
            args: vec!["--model=sonnet".to_owned(), "--effort=low".to_owned()],
            prompt: None,
            env: Vec::new(),
            resume_from: None,
        };
        launch.set_flag("model", "opus");
        launch.set_flag("permission-mode", "plan");
        assert_eq!(
            launch.args,
            ["--effort=low", "--model=opus", "--permission-mode=plan"]
        );
    }

    #[test]
    fn a_relaunch_keeps_every_option_of_the_launch_and_replaces_only_its_flag() {
        let mut launch = Launch {
            id: "s".to_owned(),
            name: Some("router".to_owned()),
            cwd: PathBuf::from("/p"),
            exe: PathBuf::from("/bin/true"),
            args: [
                "--model",
                "opus",
                "--permission-mode=plan",
                "--add-dir",
                "/q",
                "--settings",
                "s.json",
                "--mcp-config",
                "m.json",
                "--account",
                "perso",
            ]
            .map(str::to_owned)
            .to_vec(),
            prompt: None,
            env: Vec::new(),
            resume_from: Some("s".to_owned()),
        };
        launch.set_flag("account", "pro");
        assert_eq!(
            launch.argv(),
            [
                "--resume",
                "s",
                "--model",
                "opus",
                "--permission-mode=plan",
                "--add-dir",
                "/q",
                "--settings",
                "s.json",
                "--mcp-config",
                "m.json",
                "--account=pro",
                "--name",
                "router"
            ]
        );
    }

    /// The step of an item cut by a restart of the daemon: `recover` starts it again under its id
    /// with a word to go on. A workflow takes no prompt: its command line must still parse, and
    /// resume the run named after the job (seen on the VPS: `unexpected argument 'Go on…'`).
    #[test]
    fn a_workflow_started_again_resumes_its_run_and_parses() {
        let mut launch = Launch {
            id: "job-1".to_owned(),
            name: Some("step".to_owned()),
            cwd: PathBuf::from("/p"),
            exe: PathBuf::from("/bin/true"),
            args: ["--ticket", "tracked:/p#item:a1", "--account=perso"]
                .map(str::to_owned)
                .into_iter()
                .chain(super::super::item_script::argv(
                    "item.js",
                    "# Task",
                    &super::super::item_script::Step::new(super::super::item_script::Phases::same(
                        "m",
                    )),
                    Some("tracked:/p#item:a1"),
                ))
                .chain(["--permission-mode=bypassPermissions".to_owned()])
                .collect(),
            prompt: Some(CONTINUE.to_owned()),
            env: vec![("TMRW_JOB_ID".to_owned(), "other".to_owned())],
            resume_from: Some("job-1".to_owned()),
        };
        let run = crate::workflow_cli::run_of_job("job-1");
        let parsed = |launch: &Launch| {
            let cli =
                crate::cli::Cli::read(std::iter::once("tmrw".to_owned()).chain(launch.argv()))
                    .unwrap_or_else(|error| panic!("{:?}: {error}", launch.argv()));
            match cli.command {
                Some(crate::cli::Command::Workflow(args)) => args,
                other => panic!("not a workflow: {other:?}"),
            }
        };
        let args = parsed(&launch);
        assert_eq!(args.script, "item.js");
        assert_eq!(args.resume.as_deref(), Some(run.as_str()));
        assert!(
            launch
                .env()
                .contains(&("TMRW_JOB_ID".to_owned(), "job-1".to_owned()))
        );
        assert!(
            launch
                .env()
                .contains(&(crate::workflow_cli::RUN_VAR.to_owned(), run))
        );
        launch.resume_from = None;
        launch.prompt = None;
        assert_eq!(parsed(&launch).resume, None, "a first start makes its run");
    }

    /// Another model, account or permission mode on a workflow session: `--model` and
    /// `--account` belong to `tmrw`, not to its `workflow` subcommand, which refused them when
    /// they came after it; `--permission-mode` is the workflow's own.
    #[test]
    fn a_workflow_relaunched_with_another_flag_still_parses() {
        let mut launch = Launch {
            id: "job-1".to_owned(),
            name: Some("step".to_owned()),
            cwd: PathBuf::from("/p"),
            exe: PathBuf::from("/bin/true"),
            args: ["--account=perso".to_owned()]
                .into_iter()
                .chain(super::super::item_script::argv(
                    "item.js",
                    "# Task",
                    &super::super::item_script::Step::new(super::super::item_script::Phases::same(
                        "m",
                    )),
                    None,
                ))
                .chain(["--permission-mode=bypassPermissions".to_owned()])
                .collect(),
            prompt: Some(CONTINUE.to_owned()),
            env: Vec::new(),
            resume_from: Some("job-1".to_owned()),
        };
        launch.set_flag("model", "opus");
        launch.set_flag("account", "pro");
        launch.set_flag("permission-mode", "acceptEdits");
        let argv = std::iter::once("tmrw".to_owned()).chain(launch.argv());
        let cli = crate::cli::Cli::read(argv)
            .unwrap_or_else(|error| panic!("{:?}: {error}", launch.argv()));
        let Some(crate::cli::Command::Workflow(args)) = &cli.command else {
            panic!("not a workflow: {:?}", cli.command);
        };
        assert_eq!(args.permission_mode.as_deref(), Some("acceptEdits"));
        assert_eq!(args.resume, Some(crate::workflow_cli::run_of_job("job-1")));
        assert!(launch.argv().contains(&"--model=opus".to_owned()));
        assert!(launch.argv().contains(&"--account=pro".to_owned()));
        assert!(!launch.argv().contains(&"--account=perso".to_owned()));
    }
}
