//! The backlog and the roadmap of a project in tmrw mode: one Markdown file per item under
//! `.tmrw/backlog/`, one per milestone under `.tmrw/roadmap/`, versioned with the code. An item
//! is ranked by a fractional key, so moving it rewrites its file only.

mod check;
mod conflict;
mod first_run;
mod frontmatter;
mod import;
mod item;
mod milestone;
mod propose;
mod rank;
mod source;
mod store;
mod triage;

pub use check::{Problem, ProblemKind, check};
pub use conflict::{AppetiteConflict, PriorityConflict};
pub use first_run::{FirstRun, Stage};
pub use import::Imported;
pub use item::{Criterion, Item, Link, LinkKind, Status};
pub use milestone::{Horizon, Milestone, PilotMode};
pub use propose::{Proposal, Proposed, Written, open_issues};
pub use rank::between;
pub use store::{NewItem, Placement, TrackedStore};
pub use triage::{Verdict, duplicates};
