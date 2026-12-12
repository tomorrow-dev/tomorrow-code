//! Where a subagent works (ADR 0021): a Tomorrow Source workspace, an overlayfs mounted in a user
//! namespace over a shared snapshot and warm build, or a git worktree where user namespaces are
//! missing.
//!
//! - [`Choice`]: which of the two this machine gets, and why it falls back
//!   ([`Choice::detect`], also reachable as `<dyn Workspace>::choose()`).
//! - [`Workspace`]: one place of work: its path, commands run in it, its removal. Made by
//!   [`Choice::create`].
//!
//! Nothing calls this crate yet; the subagents move onto it in a later lot.

mod choice;
#[cfg(target_os = "linux")]
mod tsrc;
mod worktree;

use std::ffi::OsString;
use std::path::Path;
use std::process::Command;

use futures::future::BoxFuture;

pub use choice::{Choice, Spec};

/// One place of work, owned by one agent.
pub trait Workspace: Send + Sync {
    /// The directory of the work, as the commands of [`Workspace::command`] see it.
    fn path(&self) -> &Path;

    /// A command that runs `argv` in the workspace, at [`Workspace::path`]. Spawning it is left to
    /// the caller.
    ///
    /// # Errors
    /// An empty `argv`.
    fn command(&self, argv: &[OsString]) -> Result<Command, String>;

    /// Removes the workspace and what was done in it.
    fn destroy(self: Box<Self>) -> BoxFuture<'static, Result<(), String>>;
}

impl dyn Workspace {
    /// The kind of workspace this machine supports; see [`Choice::detect`].
    #[must_use]
    pub fn choose() -> Choice {
        Choice::detect()
    }
}
