//! The source a project keeps away from its repository, whichever tracker or program it is.

use std::path::Path;
use std::sync::Arc;

use crate::{
    CommandSource, Error, GithubProjectSource, GithubSource, JiraSource, Keyring, LinearSource,
    NewTicket, Snapshot, SourceSetting, TicketEdit, TicketRef, TicketSource, TicketState,
};

/// A remote source of tickets: GitHub issues or board, Linear, Jira, or a program.
pub enum Remote {
    Github(GithubSource),
    GithubProject(GithubProjectSource),
    Linear(LinearSource),
    Jira(JiraSource),
    Command(CommandSource),
}

/// Runs `$call` on the adapter inside `$remote`.
macro_rules! each {
    ($remote:expr, $source:ident => $call:expr) => {
        match $remote {
            Remote::Github($source) => $call,
            Remote::GithubProject($source) => $call,
            Remote::Linear($source) => $call,
            Remote::Jira($source) => $call,
            Remote::Command($source) => $call,
        }
    };
}

impl Remote {
    pub(crate) fn open(
        setting: &SourceSetting,
        root: &Path,
        keys: Arc<dyn Keyring>,
    ) -> Option<Self> {
        Some(match setting {
            SourceSetting::Backlog(_) => return None,
            SourceSetting::Github(repo) => Self::Github(GithubSource::new(repo.clone())),
            SourceSetting::GithubProject(board) => {
                Self::GithubProject(GithubProjectSource::new(board, keys))
            }
            SourceSetting::Linear(team) => Self::Linear(LinearSource::new(team.clone(), keys)),
            SourceSetting::Jira(project) => Self::Jira(JiraSource::new(project, keys)),
            SourceSetting::Command(line) => Self::Command(CommandSource::new(line, root)),
        })
    }

    /// A person approved the next write the policy asks about (GitHub issues only ask).
    pub fn approve_next(&mut self) {
        if let Self::Github(source) = self {
            source.approve_next();
        }
    }
}

impl TicketSource for Remote {
    fn id(&self) -> &str {
        each!(self, source => source.id())
    }

    async fn snapshot(&mut self) -> Result<Snapshot, Error> {
        each!(self, source => source.snapshot().await)
    }

    async fn create(&mut self, ticket: NewTicket) -> Result<TicketRef, Error> {
        each!(self, source => source.create(ticket).await)
    }

    async fn set_state(&mut self, ticket: &TicketRef, state: TicketState) -> Result<(), Error> {
        each!(self, source => source.set_state(ticket, state).await)
    }

    async fn update(&mut self, ticket: &TicketRef, edit: TicketEdit) -> Result<(), Error> {
        each!(self, source => source.update(ticket, edit).await)
    }

    async fn reorder(&mut self, order: &[TicketRef]) -> Result<(), Error> {
        each!(self, source => source.reorder(order).await)
    }

    async fn assign(&mut self, ticket: &TicketRef, assignee: Option<&str>) -> Result<(), Error> {
        each!(self, source => source.assign(ticket, assignee).await)
    }

    async fn report(&mut self, ticket: &TicketRef, summary: &str) -> Result<(), Error> {
        each!(self, source => source.report(ticket, summary).await)
    }
}
