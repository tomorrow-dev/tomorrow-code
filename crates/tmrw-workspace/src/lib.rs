//! Where a subagent works (ADR 0021): a Tomorrow Source workspace, an overlayfs mounted in a user
//! namespace over a shared snapshot and warm build, or a git worktree where user namespaces are
//! missing.
//!
//! - [`Choice`]: which of the two this machine gets, and why it falls back
//!   ([`Choice::detect`], also reachable as `<dyn Workspace>::choose()`).
//! - [`Workspace`]: one place of work: its path, commands run in it, its removal. Made by
//!   [`Choice::create`].
//!
//! - [`run_helper`]: the namespace helper a Tomorrow Source workspace re-executes the binary as; the
//!   binary calls it first in `main`, before any thread starts.
//!
//! - [`ToolServer`]: the tools of an agent run inside its workspace, by the binary started there
//!   as their server ([`server_dir`], [`serve`]).
//!
//! The binary calls [`run_helper`] and serves the tools; the isolated subagents get a Tomorrow
//! Source workspace where [`Choice`] allows it (see `crates/tmrw/src/session/agent_worktree.rs`).

mod choice;
#[cfg(target_os = "linux")]
mod proposal;
mod scope;
mod tools;
#[cfg(target_os = "linux")]
mod tsrc;
#[cfg(target_os = "linux")]
mod warm;
mod worktree;

use std::ffi::OsString;
use std::path::Path;
use std::process::Command;

use futures::future::BoxFuture;

pub use choice::{Choice, Spec};
#[cfg(target_os = "linux")]
pub use proposal::Proposal;
pub use tools::{INTEGRATE, ToolServer, integrate, serve, server_dir, server_sandbox};
#[cfg(target_os = "linux")]
pub use warm::WarmSeed;

/// Serves the commands of a Tomorrow Source workspace, which re-execute the current binary to enter
/// their namespaces in a single-threaded process. Call first in `main`, before any thread starts:
/// `Some(code)` means this process was the helper and must exit with `code`.
#[must_use]
pub fn run_helper() -> Option<i32> {
    #[cfg(target_os = "linux")]
    return tsrc_ws::run_helper();
    #[cfg(not(target_os = "linux"))]
    None
}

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

    /// Where the workspace lies on the host: what is kept of it when it is not destroyed.
    fn location(&self) -> &Path;

    /// Whether the agent changed something in it, a file or a commit: what destroying it would
    /// lose. When it cannot be told, it did.
    fn changed(&self) -> bool;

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
