//! The domain of the work (ADR 0009, amended on 2026-12-03): objectives, epics and tickets, read
//! from the source where the project keeps them.
//!
//! The source is the truth: tmrw reads a [`Snapshot`] of it and journals what it saw, it never
//! keeps a copy to edit. An epic is a parent ticket, without an entity of its own ([`Epic`]). Each
//! source is a [`TicketSource`]: the backlog file of the project ([`BacklogFile`]), or a
//! [`Remote`] one (GitHub issues or board, Linear, Jira, any program).

mod backlog;
mod command;
mod github;
mod jira;
mod linear;
mod model;
mod projects;
mod remote;
mod source;
mod sync;
mod tracked;
mod tracker;

pub use backlog::{BacklogFile, DeliveryDates};
pub use command::CommandSource;
pub use github::{GithubEvent, GithubEvents, GithubSource};
pub use jira::JiraSource;
pub use linear::LinearSource;
pub use model::{Epic, Objective, Snapshot, Ticket, TicketRef, TicketState};
pub use projects::GithubProjectSource;
pub use remote::Remote;
pub use source::{Keyring, NewTicket, SourceSetting, TicketEdit, TicketSource};
pub use sync::{Changes, Conflict, Sync};
pub use tracked::flow;
pub use tracked::{
    Progress, TicketProgress,
    AppetiteConflict, BoardSettings, Chart, ChartBy, ChartKind, Criterion, Decision, Effective, Gate, Estimate,
    FirstRun, Health, Horizon, Imported, Item, Layout, Link, LinkKind, Milestone, MilestonePatch,
    NewItem, PilotMode, Placement, Priority, PriorityConflict, Problem, ProblemKind, Proposal,
    Proposed, Provenance, SavedView, Sheet, SkillUse, Stage, Status, Subtask, TrackedStore, Verdict, ViewGroup, ViewLayout,
    ViewSort, WipLimit, Written, between, check, duplicates, is_iteration, open_issues,
};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{path}: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("git: {0}")]
    Git(String),
    #[error("{0} is read-only for now")]
    ReadOnly(&'static str),
    #[error("github: {0}")]
    Github(String),
    #[error("github: {0} changed since tmrw read it, nothing written")]
    Conflict(String),
    #[error("needs a person's approval: {0}")]
    Approval(String),
    #[error("{0}")]
    Invalid(String),
    #[error("{0}")]
    Tracker(String),
    #[error("no ticket {0}")]
    UnknownTicket(String),
}
