//! Where the tickets of a project live: the seam each adapter implements (backlog file, GitHub,
//! trackers, programs).

use std::future::Future;
use std::path::Path;
use std::sync::Arc;

use crate::{Error, Snapshot, TicketRef, TicketState};

/// A ticket tmrw is asked to create, on an explicit request only (« Nouveau ticket », D6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewTicket {
    pub title: String,
    /// The objective it goes under.
    pub objective: Option<String>,
    /// The epic it is a child of.
    pub parent: Option<TicketRef>,
}

/// A change of a ticket the person asked for: each field set is written, the others are kept.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TicketEdit {
    pub title: Option<String>,
    pub state: Option<TicketState>,
    /// The objective it moves under; `Some(None)` takes it out of any.
    pub objective: Option<Option<String>>,
}

/// The source of a project the `tickets.source` setting names: a backlog file by its path
/// relative to the root (`docs/backlog.md` when unset), the issues of `github:<owner>/<repo>`, a
/// project board `github-project:<owner>/<number>`, a Linear team `linear:<TEAM>`, a Jira project
/// `jira:<site>/<KEY>`, or a program that speaks the protocol of `cmd:<exe> [args]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceSetting {
    Backlog(Option<String>),
    Github(String),
    GithubProject(String),
    Linear(String),
    Jira(String),
    Command(String),
}

type Prefix = (&'static str, fn(String) -> SourceSetting);

impl SourceSetting {
    const PREFIXES: [Prefix; 5] = [
        ("github:", Self::Github),
        ("github-project:", Self::GithubProject),
        ("linear:", Self::Linear),
        ("jira:", Self::Jira),
        ("cmd:", Self::Command),
    ];

    pub fn parse(setting: Option<&str>) -> Self {
        let Some(value) = setting.map(str::trim) else {
            return Self::Backlog(None);
        };
        Self::PREFIXES
            .iter()
            .find_map(|(prefix, make)| {
                let rest = value.strip_prefix(prefix)?.trim();
                Some(make(rest.to_owned()))
            })
            .unwrap_or_else(|| Self::Backlog(Some(value.to_owned())))
    }

    /// The path of the backlog file it names, `None` for the default one. A remote source keeps
    /// the default backlog file beside it.
    pub fn backlog(&self) -> Option<&Path> {
        match self {
            Self::Backlog(Some(path)) => Some(Path::new(path)),
            _ => None,
        }
    }

    /// The `owner/repo` of the GitHub source it names.
    pub fn github(&self) -> Option<&str> {
        match self {
            Self::Github(repo) => Some(repo),
            _ => None,
        }
    }

    /// Whether it names a source away from the repository: a tracker or a program.
    pub fn is_remote(&self) -> bool {
        !matches!(self, Self::Backlog(_))
    }

    /// What the setting holds for this source; for a remote source, its id too.
    pub fn value(&self) -> Option<String> {
        let (prefix, rest) = match self {
            Self::Backlog(path) => return path.clone(),
            Self::Github(rest) => ("github:", rest),
            Self::GithubProject(rest) => ("github-project:", rest),
            Self::Linear(rest) => ("linear:", rest),
            Self::Jira(rest) => ("jira:", rest),
            Self::Command(rest) => ("cmd:", rest),
        };
        Some(format!("{prefix}{rest}"))
    }

    /// The remote source it names, reading its tokens from `keys` and running a program in
    /// `root`; `None` for a backlog file.
    pub fn open(&self, root: &Path, keys: Arc<dyn Keyring>) -> Option<crate::Remote> {
        crate::Remote::open(self, root, keys)
    }
}

/// Where an adapter finds the token of a tracker (`github`, `linear`, `jira`), read at each use
/// and never kept.
pub trait Keyring: Send + Sync {
    fn token(&self, tracker: &str) -> Option<String>;
}

/// A source of tickets. It is the truth: [`TicketSource::snapshot`] reads it as it is now, and
/// the writes change states (decision D6), and what the person asks for: a new ticket, an edit, an
/// order.
pub trait TicketSource {
    /// What identifies the source in the journal: `backlog:<path>`, `github:<owner>/<repo>`.
    fn id(&self) -> &str;

    /// The objectives and tickets of the source now.
    fn snapshot(&mut self) -> impl Future<Output = Result<Snapshot, Error>> + Send;

    /// Creates a ticket and returns its reference.
    fn create(
        &mut self,
        ticket: NewTicket,
    ) -> impl Future<Output = Result<TicketRef, Error>> + Send;

    /// Moves a ticket to `state`: delivered checks its box or closes its issue.
    fn set_state(
        &mut self,
        ticket: &TicketRef,
        state: TicketState,
    ) -> impl Future<Output = Result<(), Error>> + Send;

    /// Writes `edit` on a ticket, at the person's request.
    fn update(
        &mut self,
        ticket: &TicketRef,
        edit: TicketEdit,
    ) -> impl Future<Output = Result<(), Error>> + Send;

    /// Puts the tickets of `order` in that order, the first one first: the order the pilot takes
    /// them in. The others keep their places.
    fn reorder(&mut self, order: &[TicketRef]) -> impl Future<Output = Result<(), Error>> + Send;

    /// Gives a ticket to `assignee`, or to nobody.
    fn assign(
        &mut self,
        ticket: &TicketRef,
        assignee: Option<&str>,
    ) -> impl Future<Output = Result<(), Error>> + Send;

    /// Writes `summary` as the one comment tmrw keeps on a ticket of an external tool (ADR 0023:
    /// state, criteria x/y, pending question, tmrw link), replacing the one it wrote before. A
    /// source that is the reference itself has nowhere to report and does nothing.
    fn report(
        &mut self,
        _ticket: &TicketRef,
        _summary: &str,
    ) -> impl Future<Output = Result<(), Error>> + Send {
        async { Ok(()) }
    }
}
