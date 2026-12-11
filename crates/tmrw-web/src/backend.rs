//! What the server asks of the daemon: the state of a page, its deltas from a `seq`, and the
//! execution of a command. The daemon implements it on its registry of sessions; the tests on a
//! fake.

use std::fmt;
use std::sync::Arc;

use crate::terminal::Terminals;
use crate::workspace::Workspace;
use async_trait::async_trait;
use tmrw_web_types::{Command, Delta, DetailDelta, Reply, SessionDetail, Snapshot};
use tokio::sync::broadcast;

/// The deltas a client missed since its `seq`, then the live ones.
pub enum Follow<D> {
    /// The deltas after `since` that the backend still holds, in order, then the live feed. The
    /// two may overlap: the server drops what it already sent.
    From {
        missed: Vec<D>,
        live: broadcast::Receiver<D>,
    },
    /// `since` is older than what the backend keeps: the client starts over from a snapshot.
    Lost,
}

/// A command the backend refused, with why, for the person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rejected(String);

impl Rejected {
    pub fn new(reason: impl Into<String>) -> Self {
        Self(reason.into())
    }
}

impl fmt::Display for Rejected {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Rejected {}

#[async_trait]
pub trait Backend: Send + Sync + 'static {
    /// The Vue at its current `seq`.
    fn snapshot(&self) -> Snapshot;

    /// The deltas of the Vue after `since`; with no `since`, the live ones only.
    fn follow(&self, since: Option<u64>) -> Follow<Delta>;

    /// One session at its current `seq`; `None` for an unknown session.
    fn session(&self, id: &str) -> Option<SessionDetail>;

    /// The deltas of one session after `since`; `None` for an unknown session.
    fn follow_session(&self, id: &str, since: Option<u64>) -> Option<Follow<DetailDelta>>;

    /// Runs a command; a reply when it answers in place (`Reply`), `None` when its effect comes
    /// back as deltas.
    async fn execute(&self, command: Command) -> Result<Option<Reply>, Rejected>;

    /// Removes a session and its worktree bookkeeping; refused when the backend keeps them.
    async fn delete_session(&self, _id: &str) -> Result<(), Rejected> {
        Err(Rejected::new("this backend does not delete sessions"))
    }

    /// The persistent terminals of the daemon; `None` when it has none.
    fn terminals(&self) -> Option<Arc<dyn Terminals>> {
        None
    }

    /// The read-only page of a shared session; `None` for a token that is unknown, revoked or
    /// expired, and for a backend that shares nothing.
    fn shared_page(&self, _token: &str) -> Option<String> {
        None
    }

    /// The pages `Artifact` published, which `/a/<id>` serves; `None` when the daemon keeps none.
    fn artifacts(&self) -> Option<Arc<dyn tmrw_tools::ArtifactShelf>> {
        None
    }

    /// Fires the webhook trigger `id` of the project at `root` with its own `token`; refused when
    /// the backend hosts no triggers, the token is wrong or the trigger unknown.
    fn fire_trigger(
        &self,
        _root: &str,
        _id: &str,
        _token: &str,
        _payload: Option<&str>,
    ) -> Result<(), Rejected> {
        Err(Rejected::new("this backend hosts no triggers"))
    }

    /// What the API reads of the workspace; `None` when the daemon gives none.
    /// What the System page shows of the host, without the devices, which the server adds;
    /// `None` when the backend has no host to report.
    async fn system(&self) -> Option<tmrw_web_types::SystemReport> {
        None
    }

    /// Where a new session of `project` would start; `None` when the backend has no hosts.
    async fn route(&self, _project: &str) -> Option<tmrw_web_types::HostRoute> {
        None
    }

    /// The Settings page read at `scope`; `None` when the backend keeps no settings.
    fn settings(&self, _scope: &str) -> Option<Result<tmrw_web_types::SettingsDoc, Rejected>> {
        None
    }

    fn workspace(&self) -> Option<Arc<Workspace>> {
        None
    }

    /// The skills, agents, servers and instructions the sessions of `project` load; `None` when
    /// the backend keeps none.
    fn extensions(&self, _project: Option<&str>) -> Option<tmrw_web_types::Extensions> {
        None
    }

    /// The skill `name` of the sessions of `project` (the user's without one), as its page edits
    /// it; `None` when the backend keeps none, `Some(None)` when there is no such skill.
    fn skill(
        &self,
        _project: Option<&str>,
        _name: &str,
    ) -> Option<Option<tmrw_web_types::SkillText>> {
        None
    }

    /// The plugins the known marketplaces offer; `None` when the backend keeps none.
    fn marketplace(&self) -> Option<Vec<tmrw_web_types::MarketPlugin>> {
        None
    }

    /// A page of the sessions of the history by day, those that match `q`, `state`, `repo` and
    /// `source` (`tmrw`, `claude-code`, `opencode`), after the cursor `after`, with the sessions
    /// found in their conversations after the first `hits_from`; `None` when the backend keeps no
    /// journal.
    fn history(
        &self,
        _q: &str,
        _state: Option<tmrw_web_types::SessionState>,
        _repo: Option<&str>,
        _source: Option<&str>,
        _hits_from: usize,
        _after: Option<&str>,
    ) -> Option<tmrw_web_types::History> {
        None
    }

    /// The thread of the session of another tool `key`, read-only; `None` when the backend
    /// reads no other tool.
    fn external(&self, _key: &str) -> Option<Result<tmrw_web_types::ExternalThread, Rejected>> {
        None
    }

    /// What the folder of the session `id` sets (`/sandbox`, `/permissions`); `None` for an
    /// unknown session.
    fn session_settings(&self, _id: &str) -> Option<tmrw_web_types::SessionSettings> {
        None
    }

    /// What the projects took of the spending, the top sessions of `project` alone when given;
    /// `None` when the backend keeps no journal.
    fn capacity(&self, _project: Option<&str>) -> Option<tmrw_web_types::CapacityReport> {
        None
    }

    /// The evening summary, of `project` alone when given; `None` when the backend keeps no
    /// productivity journal.
    fn summary(&self, _project: Option<&str>) -> Option<tmrw_web_types::EveningSummary> {
        None
    }

    /// The person read the notes of the installed version.
    fn summary_seen(&self) {}

    /// The news of each version; `None` when the backend has no changelog.
    fn whats_new(&self) -> Option<tmrw_web_types::WhatsNew> {
        None
    }

    /// Sets the hour of the evening summary (`HH:MM`), or turns it off with `None`.
    fn summary_at(&self, _at: Option<String>) -> Result<(), Rejected> {
        Err(Rejected::new("this backend keeps no evening summary"))
    }

    /// Puts the decision `id` the delay settled back to the person.
    fn summary_undo(&self, _id: &str) -> Result<(), Rejected> {
        Err(Rejected::new("this backend keeps no evening summary"))
    }

    /// The id of the tip of the day for the page `place` (`home`, `work`, `sessions`); `None` when
    /// there is none to show, or the backend keeps no tips.
    fn tip(&self, _place: &str) -> Option<String> {
        None
    }

    /// The person closed the tip of the day: it does not come back today.
    fn tip_closed(&self) {}

    /// The text of the evening notification when its hour has come and it was not sent today.
    fn evening_due(&self) -> Option<String> {
        None
    }

    /// The review of `period`, of the project or group `project` alone when given, without the
    /// time of the agent (the costly part) unless `agent_time`; `None` when the backend keeps no
    /// journal.
    fn bilan(
        &self,
        _period: tmrw_web_types::BilanPeriod,
        _project: Option<&str>,
        _agent_time: bool,
    ) -> Option<tmrw_web_types::Bilan> {
        None
    }

    /// The setup analysis of `project`; `None` when the backend keeps no project.
    fn setup(&self, _project: &str) -> Option<tmrw_web_types::SetupReport> {
        None
    }

    /// What tmrw reads of Claude Code for `project`; `None` when the backend keeps no project.
    fn compat(&self, _project: &str) -> Option<tmrw_web_types::CompatReport> {
        None
    }

    /// The page of the objective `id`: `Some(None)` when there is none of that id.
    fn objective(&self, _id: &str) -> Option<Option<tmrw_web_types::ObjectiveDetail>> {
        None
    }

    /// What the New project dialog offers on `host`, the repositories of the org of `group` when
    /// it is linked to one; `None` when the backend adds no project.
    async fn discover(
        &self,
        _host: &str,
        _group: Option<&str>,
    ) -> Option<tmrw_web_types::Discovery> {
        None
    }

    /// The registry of the projects; `None` when the backend keeps none.
    fn registry(&self) -> Option<tmrw_web_types::ProjectRegistry> {
        None
    }

    /// The open pull requests of the projects, or of `project` alone when given; `None` when the
    /// backend follows none.
    async fn pull_requests(&self, _project: Option<&str>) -> Option<tmrw_web_types::PullRequests> {
        None
    }

    /// The file the notice `id` of the inbox names: its name and its bytes. `Some(None)` when
    /// there is no such notice or file, `None` when the backend has no inbox.
    async fn attachment(&self, _id: &str) -> Option<Option<(String, Vec<u8>)>> {
        None
    }

    /// The delivery of the pull request `number`: `Some(None)` when no project has it, `None`
    /// when the backend cannot read pull requests.
    async fn delivery(&self, _number: u32) -> Option<Option<tmrw_web_types::Delivery>> {
        None
    }

    /// The tickets of the projects, as their sources last showed them; `None` when the backend
    /// follows no source.
    fn tickets(&self) -> Option<Vec<tmrw_web_types::Ticket>> {
        None
    }

    /// The tracked backlogs and roadmaps of the projects, or of `project` alone when given;
    /// `None` when the backend follows no project.
    fn backlog(&self, _project: Option<&str>) -> Option<tmrw_web_types::Backlog> {
        None
    }

    /// The flow of the items of `project` that a filter keeps (`milestone:<id> status:<state>`);
    /// `None` when the backend keeps no journal.
    fn backlog_metrics(
        &self,
        _project: &str,
        _filter: &str,
    ) -> Option<tmrw_web_types::BacklogMetrics> {
        None
    }

    /// The level, the pause and the settings with their source of `project`, for the Autonomy
    /// screen; `None` when the backend does not follow it.
    fn autonomy(&self, _project: &str) -> Option<tmrw_web_types::AutonomyView> {
        None
    }

    /// The capture `shot` (`before` or `after`) the item `id` of `project` delivered with.
    fn backlog_proof(&self, _project: &str, _id: &str, _shot: &str) -> Option<Vec<u8>> {
        None
    }

    /// Keeps an error the web client reported; `false` when the backend keeps none.
    fn record_client_error(&self, _error: tmrw_web_types::ClientErrorReport) -> bool {
        false
    }

    /// The errors the web client reported, repeats counted, the latest first; `None` when the
    /// backend keeps none.
    fn client_errors(&self) -> Option<Vec<tmrw_web_types::ClientError>> {
        None
    }

    /// Where the files attached to a new session are kept; `None` when the backend takes none.
    fn uploads(&self) -> Option<crate::Uploads> {
        None
    }

    /// The project the Code page reads, its id and its folder: `project` when the backend knows it;
    /// `None` otherwise, without guessing one.
    fn code_root(&self, _project: Option<&str>) -> Option<(String, std::path::PathBuf)> {
        None
    }
}
