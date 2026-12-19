//! What the screen asks of the host that started the session: which models it can use, which past
//! sessions the project has, and to carry on in another session or with another model. The core
//! has one session per pair of channels, so each of these hands the screen a new pair.

use std::fmt;

use futures::future::BoxFuture;
use tmrw_core::{Command, Event};
use tmrw_provider::{Effort, Message};
use tokio::sync::mpsc::{Receiver, Sender};

use crate::app::Header;

/// Where the user goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Switch {
    /// A new, empty session (`/clear`).
    New,
    /// A session of the journal, with its past (`/resume`).
    Resume(String),
    /// The same conversation, answered by another model from the next turn on (`/model`).
    Model(String),
    /// The same, chosen in the model picker: `PreModelSwitch` hooks read `source: "picker"`.
    Picked(String),
    /// The same, asked for by a client of the SDK (`set_model`): `source: "sdk"`.
    Sdk(String),
    /// The same as `Model`, once the person confirmed what a `PreModelSwitch` hook asked: the
    /// hooks are not asked again.
    Confirmed(String),
    /// The same conversation on the model the Router chose at a frontier (cache cold, new
    /// session): `PreModelSwitch` hooks read `source: "auto"`.
    Routed(String),
    /// A branch of the conversation at this point, named when the name is not empty (`/branch`):
    /// the original stays in the journal for `/resume`.
    Branch(String),
}

/// What a worker of the daemon writes on its terminal to have the terminal attached to it let go
/// (`/background`, or leaving with work in flight): `ESC ] 7503 BEL`, which no terminal shows. The
/// session goes on in the worker.
pub const DETACH_REQUEST: &[u8] = b"\x1b]7503\x07";

/// What becomes of the session when the screen closes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exit {
    /// It ends; the journal keeps it.
    Closed,
    /// A worker of the daemon goes on with it under the same id (`/background`).
    Background,
    /// The worker that runs it is stopped (`/stop`, in a background session).
    Stop,
    /// The session goes to the daemon of another host (`/teleport`, `/tp`).
    Teleport,
    /// The session starts again on the account that has room, the one the status line offered
    /// (Meta+S).
    SwitchAccount,
    /// The screen opens again in the project the start line offered, from the home folder.
    OpenProject,
}

/// The project a launch from the home folder offers to open instead (Enter on an empty input).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectOffer {
    path: String,
    shown: String,
}

impl ProjectOffer {
    /// `shown` is `path` as the line writes it, the home folder as `~`.
    pub fn new(path: String, shown: String) -> Self {
        Self { path, shown }
    }

    pub fn path(&self) -> &str {
        &self.path
    }

    pub fn shown(&self) -> &str {
        &self.shown
    }
}

/// What `run` hands back when the screen closes.
#[derive(Debug, Clone)]
pub struct Leaving {
    pub exit: Exit,
    /// Something was still at work: leaving passes to the background when the daemon runs.
    pub working: bool,
    /// A turn was running: the worker that takes the session over goes on with it.
    pub turn: bool,
    pub session: String,
    /// The host `/teleport` named, when the exit is `Exit::Teleport`.
    pub teleport: Option<String>,
    /// The account the session goes on with, when the exit is `Exit::SwitchAccount`.
    pub account: Option<String>,
    /// The folder the screen opens again in, when the exit is `Exit::OpenProject`.
    pub project: Option<String>,
    lang: tmrw_config::Lang,
    recapped: bool,
}

impl Leaving {
    pub(crate) fn new(
        exit: Exit,
        (working, turn): (bool, bool),
        session: String,
        teleport: Option<String>,
        lang: tmrw_config::Lang,
        recapped: bool,
    ) -> Self {
        Self {
            exit,
            working,
            turn,
            session,
            teleport,
            account: None,
            project: None,
            lang,
            recapped,
        }
    }

    #[must_use]
    pub(crate) fn with_account(self, account: Option<String>) -> Self {
        Self { account, ..self }
    }

    pub(crate) fn with_project(self, project: Option<String>) -> Self {
        Self { project, ..self }
    }

    /// The last line on the terminal: how to come back, `attached` when a worker has the session.
    pub fn closing(&self, attached: bool) -> Option<String> {
        match (self.exit, attached) {
            (Exit::Stop | Exit::Teleport | Exit::SwitchAccount | Exit::OpenProject, _) => None,
            (_, true) => Some(crate::narration::attach_with(self.lang, &self.session)),
            (Exit::Background, false) => {
                Some(crate::narration::resume_with(self.lang, &self.session))
            }
            (Exit::Closed, false) => self
                .recapped
                .then(|| crate::narration::resume_with(self.lang, &self.session)),
        }
    }
}

/// A question of the framing of a project that waits for the person: its options, the
/// recommended one first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FramingQuestion {
    pub id: String,
    pub text: String,
    pub options: Vec<String>,
}

/// A past session of the project, as the selector lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionEntry {
    pub id: String,
    /// What the user first asked.
    pub title: String,
    /// When it last moved, in milliseconds since the epoch.
    pub last_active_ms: i64,
    /// The pull request the session is linked to.
    pub pr: Option<i64>,
}

/// A session of another tool (Claude Code, opencode) in the project, which `/resume` lists
/// read-only beside those of tmrw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternalEntry {
    /// `claude-code:<id>` or `opencode:<id>`.
    pub key: String,
    /// The tool, as the list labels it.
    pub source: String,
    pub title: String,
    pub last_active_ms: i64,
    pub messages: u32,
}

/// One turn of the thread of another tool's session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternalTurn {
    pub assistant: bool,
    pub text: String,
    /// The files its tools changed.
    pub files: Vec<String>,
}

/// A prompt typed earlier, as ↑ and Ctrl+R go back to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PastPrompt {
    pub text: String,
    /// The directory it was typed in.
    pub project: String,
    /// It comes from Claude Code's history, which tmrw reads and never writes.
    pub from_claude_code: bool,
}

/// The session the host opened.
pub struct Opened {
    pub header: Header,
    /// The messages to show, for a session that has a past.
    pub past: Vec<Message>,
    pub commands: Sender<Command>,
    pub events: Receiver<Event>,
}

/// When the session wakes by itself: the `ScheduleWakeup` that waits.
pub trait Wakeups: Send + Sync + fmt::Debug {
    /// The instant of the next wakeup, in Unix seconds.
    fn next(&self) -> Option<u64>;
}

/// The offer to install the service while a transient daemon runs without one: answered once,
/// and the host remembers the answer.
pub trait ServiceOffer: Send + Sync + fmt::Debug {
    /// Keeps the answer; `install` installs the service in the background.
    fn answer(&self, install: bool) -> Result<(), String>;
}

/// The tip of the day (decision « Découverte des fonctions propres à tmrw »): the host keeps the
/// day and the tips already shown, so that the terminal and the web never repeat one.
pub trait Discovery: Send + Sync + fmt::Debug {
    /// The tip for the start of a session, in `lang`, kept as shown; `None` when tips are off,
    /// before the third session, or once one was shown today.
    fn tip(&self, lang: tmrw_config::Lang) -> Option<String>;

    /// « Plus d'astuces »: no tip shows again until the setting turns them back on.
    fn turn_off(&self) -> Result<(), String>;
}

/// The account a session runs on and what its usage windows leave (Quota géré).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Standing {
    pub account: String,
    /// What is left of the 5 h window, in percent.
    pub five_hour_left: u8,
    /// What is left of the 7 d window, in percent.
    pub seven_day_left: u8,
    /// When the queue « after the reopening » takes the work back, in Unix seconds.
    pub resumes_at: Option<u64>,
    /// The account with room the session could go on with, offered in the status line while
    /// its own is nearly full; never imposed on a session the person watches.
    pub switch_to: Option<String>,
}

/// Where the account of the session stands; read at each frame, so kept cheap by the host.
pub trait Accounting: Send + Sync + fmt::Debug {
    fn standing(&self) -> Option<Standing>;
}

/// Why the backlog pilot of the project of the session stopped; read at each frame, so kept cheap
/// by the host.
pub trait PilotWatch: Send + Sync + fmt::Debug {
    fn stop(&self) -> Option<String>;
}

/// What `/model` takes for the choice of the Router instead of a model.
pub const AUTO_MODEL: &str = "auto";

pub trait SessionHost: Send + Sync + fmt::Debug {
    /// The models the session's provider serves, to choose from.
    fn models(&self) -> Vec<String>;

    /// The signed-in accounts as `(provider, name)`, the default of each provider first; empty when
    /// the host keeps none.
    fn accounts(&self) -> Vec<(String, String)> {
        Vec::new()
    }

    /// The sessions of the project that hold messages, the most recent first.
    ///
    /// # Errors
    /// A message for the user.
    fn sessions(&self) -> Result<Vec<SessionEntry>, String>;

    /// The sessions of other tools in the project, the most recent first; read-only.
    fn external_sessions(&self) -> Vec<ExternalEntry> {
        Vec::new()
    }

    /// The thread of the session of another tool `key`, read-only.
    ///
    /// # Errors
    /// A message for the user.
    fn external_thread(&self, _key: &str) -> Result<Vec<ExternalTurn>, String> {
        Err("the sessions of other tools are not read here".to_owned())
    }

    /// Takes up the session of another tool `key` in a new session of tmrw in the same project,
    /// from a recap of it, or whole (`full`, Claude Code only); returns the new session's id.
    ///
    /// # Errors
    /// A message for the user.
    fn adopt_external(&self, _key: &str, _full: bool) -> Result<String, String> {
        Err("the sessions of other tools are not read here".to_owned())
    }

    /// Writes the report of the sessions of the last `days` days, read from the journal, and
    /// returns where. `None` when no session qualified.
    ///
    /// # Errors
    /// A message for the user.
    fn insights(&self, _days: u32) -> Result<Option<std::path::PathBuf>, String> {
        Err("the journal is not available".to_owned())
    }

    /// The totals of the sessions of the last `days` days, read from the journal, as lines of
    /// text for `/stats`.
    ///
    /// # Errors
    /// A message for the user.
    fn stats(&self, _days: u32) -> Result<String, String> {
        Err("the journal is not available".to_owned())
    }

    /// The cockpit (`/cockpit`): to decide, in progress, delivered, cost, progress by objective,
    /// cache hit rate and the digest since the last visit, as lines of text.
    ///
    /// # Errors
    /// A message for the user.
    fn cockpit(&self) -> Result<String, String> {
        Err("the journal is not available".to_owned())
    }

    /// The questions of the framing of the project that wait for the person, in the order they
    /// were asked.
    fn framing(&self) -> Vec<FramingQuestion> {
        Vec::new()
    }

    /// Settles framing questions, `(id, option)` each; how many were settled.
    ///
    /// # Errors
    /// A message for the user.
    fn answer_framing(&self, _answers: &[(String, String)]) -> Result<usize, String> {
        Err("no question waits".to_owned())
    }

    /// The skills the agent proposed at the end of an item and that wait for the person, as
    /// `(name, description)`.
    fn proposed_skills(&self) -> Vec<(String, String)> {
        Vec::new()
    }

    /// The items of the project that wait to be tried, one line each: what changes, the link to
    /// test and where the before and after captures are.
    fn items_to_try(&self) -> Vec<String> {
        Vec::new()
    }

    /// The proposed items of the tracked backlog that wait for the person, as `(id, title,
    /// duplicate)`: the duplicate is the id of an item whose title says the same, if any.
    fn proposed_items(&self) -> Vec<(String, String, Option<String>)> {
        Vec::new()
    }

    /// The cards of the tracked backlog of the project, for `/board`.
    fn board_cards(&self) -> Vec<crate::board::Card> {
        Vec::new()
    }

    /// Moves the item `id` to `status` (`/board`, `[` and `]`); the line to tell the person.
    ///
    /// # Errors
    /// A message for the user: the move is refused.
    fn move_item(&self, _id: &str, _status: &str) -> Result<String, String> {
        Err("/board is not available in this session.".to_owned())
    }

    /// Decides the proposed item `id`: `accept`, `later` or `reject`; the line to tell the person.
    ///
    /// # Errors
    /// A message for the user.
    fn triage_item(&self, _id: &str, _verdict: &str) -> Result<String, String> {
        Err("no item is proposed".to_owned())
    }

    /// Folds the duplicate `from` into `into`; the line to tell the person.
    ///
    /// # Errors
    /// A message for the user.
    fn merge_items(&self, _from: &str, _into: &str) -> Result<String, String> {
        Err("no item is proposed".to_owned())
    }

    /// Keeps (`keep`) or discards the proposed skill `name`; the line to tell the person.
    ///
    /// # Errors
    /// A message for the user.
    fn decide_skill(&self, _name: &str, _keep: bool) -> Result<String, String> {
        Err("no skill is proposed".to_owned())
    }

    /// A new read-only link to the session, or, with `revoke`, the revocation of its links.
    ///
    /// # Errors
    /// A message for the user.
    fn share(&self, _session_id: &str, _revoke: bool) -> Result<String, String> {
        Err("the journal is not available".to_owned())
    }

    /// `/project new|add|clone|list|remove`: what was done, in a line or a few.
    ///
    /// # Errors
    /// A message for the user.
    fn project(&self, _args: &str) -> Result<String, String> {
        Err("the projects are not available".to_owned())
    }

    /// `/config level=…`: chooses the level of autonomy of the project, with what it sets
    /// (the permissions, the guard profile, the merge, the pilot).
    ///
    /// # Errors
    /// A message for the user.
    fn choose_level(&self, _level: &str) -> Result<String, String> {
        Err("the level cannot be set here".to_owned())
    }

    /// `/project` in the background (a clone takes a while): its answer comes on the channel.
    fn project_in_background(
        &self,
        args: &str,
    ) -> std::sync::mpsc::Receiver<Result<String, String>> {
        let (sender, receiver) = std::sync::mpsc::channel();
        let _ = sender.send(self.project(args));
        receiver
    }

    /// The efforts the user can choose for `model`, lowest first; none when the model takes no
    /// effort or the host does not know.
    fn efforts(&self, _model: &str) -> Vec<Effort> {
        Vec::new()
    }

    /// `/effort <level>` remembers the level of `model` in the user's settings; `None` is
    /// `auto`, which hands the effort back to the table of the core.
    ///
    /// # Errors
    /// A message for the user.
    fn remember_effort(&self, _model: &str, _effort: Option<Effort>) -> Result<(), String> {
        Err("the effort cannot be remembered in this session".to_owned())
    }

    /// The model a `PreModelSwitch` hook asked the person to confirm a switch to, when the last
    /// switch stopped on that question.
    fn take_confirmation(&self) -> Option<String> {
        None
    }

    /// `/model auto`: the model is not held any more, the Router chooses it at the next frontier.
    ///
    /// # Errors
    /// A message for the user when the Router is not in `on` mode.
    fn route_by_router(&self) -> Result<(), String> {
        Err("the Router is not available in this session.".to_owned())
    }

    /// The model the Router switches to before the next prompt, when the cache is cold and the
    /// model was not chosen; `None` to stay.
    fn routed(&self) -> Option<String> {
        None
    }

    /// Whether `model` has a fast tier (`/fast`).
    fn fast_mode(&self, _model: &str) -> bool {
        false
    }

    /// The session started in the fast tier (`fastMode`).
    fn fast_at_start(&self) -> bool {
        false
    }

    /// `/fast on|off` remembered in the user's settings; `false` when the fast mode lasts one
    /// session (`fastModePerSessionOptIn`).
    ///
    /// # Errors
    /// A message for the user.
    fn remember_fast(&self, _on: bool) -> Result<bool, String> {
        Ok(false)
    }

    /// The model `/advisor` shows: the `advisorModel` of the settings.
    fn advisor_model(&self) -> Option<String> {
        None
    }

    /// `/advisor <model>|off` remembered in the user's settings; the tool follows from the next
    /// session.
    ///
    /// # Errors
    /// A message for the user.
    fn remember_advisor(&self, _model: Option<&str>) -> Result<(), String> {
        Err("not available in this session".to_owned())
    }

    /// The tokens `model` can hold in a request, when the host knows it: the status line shows
    /// how much of it the conversation uses.
    fn context_window(&self, _model: &str) -> Option<u64> {
        None
    }

    /// Names the session `id` (`/rename`).
    ///
    /// # Errors
    /// A message for the user.
    fn rename(&self, _id: &str, _name: &str) -> Result<(), String> {
        Err("/rename is not available in this session.".to_owned())
    }

    /// Hides the session `id` from the listings (`/archive`).
    ///
    /// # Errors
    /// A message for the user.
    fn archive(&self, _id: &str) -> Result<(), String> {
        Err("/archive is not available in this session.".to_owned())
    }

    /// Erases the session `id` from the journal (`/delete`).
    ///
    /// # Errors
    /// A message for the user.
    fn delete(&self, _id: &str) -> Result<(), String> {
        Err("/delete is not available in this session.".to_owned())
    }

    /// Copies the session `id` into a new background session that starts with `prompt`, and
    /// returns its id (`/fork`).
    ///
    /// # Errors
    /// A message for the user.
    fn fork(&self, _id: &str, _prompt: &str) -> Result<String, String> {
        Err("/fork is not available in this session.".to_owned())
    }

    /// The title the session `id` was given, by the person or else by the small model.
    fn title(&self, _id: &str) -> Option<String> {
        None
    }

    /// When each prompt of the session `id` was sent, in milliseconds since the epoch, oldest
    /// first: `/rewind` puts the files back as they were then.
    fn prompt_times(&self, _id: &str) -> Vec<i64> {
        Vec::new()
    }

    /// The permission mode the session `id` was in at `at_ms` (milliseconds since the epoch):
    /// `/rewind` takes it back with the conversation.
    fn permission_mode_at(&self, _id: &str, _at_ms: i64) -> Option<String> {
        None
    }

    /// The prompts typed earlier, newest first: those of this project, or of all of them when
    /// `everywhere`.
    fn prompt_history(&self, _everywhere: bool) -> Vec<PastPrompt> {
        Vec::new()
    }

    /// The person sent `text` in the session `id`: it goes to the history of the prompts.
    fn remember_prompt(&self, _id: &str, _text: &str) {}

    /// The input the person left unsent in this project, kept across a crash or a switch.
    fn draft(&self) -> Option<String> {
        None
    }

    /// Keeps `text` as the unsent input of this project; an empty one forgets it.
    fn save_draft(&self, _text: &str) {}

    /// The result of the call `call` of the session `id` as the journal keeps it, whole: what
    /// `o` shows in Ctrl+O.
    fn tool_output(&self, _id: &str, _call: &str) -> Option<String> {
        None
    }

    /// The messages of the `ordinal`-th prompt of the session `id` and of what answered it, the
    /// prompt first, read from the journal by pages: what an evicted turn gets back on unfolding.
    fn turn_messages(&self, _id: &str, _ordinal: usize) -> Option<Vec<Message>> {
        None
    }

    /// The file of the journal that holds the sessions (`/rollout`).
    fn journal_path(&self) -> Option<String> {
        None
    }

    /// Cuts or restarts the backlog pilot of the project of this session (Meta+A).
    ///
    /// # Errors
    /// A message for the user.
    fn pilot_switch(&self) -> Result<Pilot, String> {
        Err("the pilot is not available in this session".to_owned())
    }

    /// « go »: the next item of the backlog of the project of this session starts now (Enter on
    /// an empty input).
    ///
    /// # Errors
    /// A message for the user.
    fn pilot_next(&self) -> Result<Pilot, String> {
        Err("the pilot is not available in this session".to_owned())
    }

    /// The objectives of the project of this session, each with the mode of its pilot (`/goal`).
    ///
    /// # Errors
    /// A message for the user.
    fn goals(&self) -> Result<Vec<Goal>, String> {
        Err("the objectives are not available in this session".to_owned())
    }

    /// Sets the pilot of the objective `name` to `mode` (`auto`, `night`, `manual`), or flips it
    /// between `auto` and `manual` without one (`/goal <name>`).
    ///
    /// # Errors
    /// A message for the user: the objective is unknown or ambiguous.
    fn goal_switch(&self, _name: &str, _mode: Option<&str>) -> Result<Goal, String> {
        Err("the objectives are not available in this session".to_owned())
    }

    /// `/t <text>`: a ticket titled `title` in the source of the project of this session (its
    /// backlog file, made when missing). Returns where it went.
    ///
    /// # Errors
    /// A message for the user.
    fn capture_ticket(&self, _title: &str) -> Result<String, String> {
        Err("/t is not available in this session.".to_owned())
    }

    /// Chooses the repositories of the group that the ticket `ticket` touches (`/ticket repos`);
    /// none forgets the choice. Returns the repositories kept.
    ///
    /// # Errors
    /// A message for the user.
    fn ticket_repos(&self, _ticket: &str, _repos: &[String]) -> Result<Vec<String>, String> {
        Err("/ticket is not available in this session.".to_owned())
    }

    /// Takes the item `ticket` out of its batch (`/ticket solo`, ADR 0023): it starts on its own.
    ///
    /// # Errors
    /// A message for the user.
    fn leave_batch(&self, _ticket: &str) -> Result<(), String> {
        Err("/ticket is not available in this session.".to_owned())
    }

    /// Files `intention` as autonomous work: a « To do » item of the backlog of the session's
    /// project, which the pilot takes.
    ///
    /// # Errors
    /// A message for the user.
    fn launch_autonomous(&self, _intention: &str) -> Result<(), String> {
        Err("autonomous work is not available in this session.".to_owned())
    }

    /// The first prompt of the session `id` went: the host may title the session from it.
    fn first_prompt(&self, _id: &str, _text: &str) {}

    /// Opens the session `switch` leads to. The session that runs now is over once the new one
    /// is open: nothing runs when this is called.
    ///
    /// # Errors
    /// A message for the user: the session is unknown, the model is not the provider's.
    fn open(&self, switch: Switch) -> BoxFuture<'static, Result<Opened, String>>;
}

/// An objective of a project and the mode of its pilot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Goal {
    pub name: String,
    /// `auto`, `night` or `manual`.
    pub mode: String,
    pub done: u32,
    pub total: u32,
}

impl Goal {
    /// `Release 1.0: auto, 3/8`.
    pub fn line(&self) -> String {
        format!("{}: {}, {}/{}", self.name, self.mode, self.done, self.total)
    }
}

/// The backlog pilot of a project, as the daemon tells it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pilot {
    pub project: String,
    /// Whether it goes on by itself.
    pub on: bool,
    /// Why it stopped, when it did.
    pub stop: Option<String>,
}

impl Pilot {
    /// The line the input shows after Meta+A.
    pub fn line(&self) -> String {
        match (self.on, &self.stop) {
            (false, _) => format!("Pilot of {} cut: Meta+A restarts it", self.project),
            (true, Some(stop)) => format!("Pilot of {} on, {stop}", self.project),
            (true, None) => format!("Pilot of {} on", self.project),
        }
    }
}
