//! The fallback: a git worktree, made and removed by the one worktree service of the harness, as
//! the subagents of `isolation: "worktree"` get today.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

use futures::future::BoxFuture;
use tmrw_worktree::{Request, Worktrees};

use crate::{Spec, Workspace};

pub(crate) struct GitWorktree {
    root: PathBuf,
    path: PathBuf,
    name: String,
    branch: Option<String>,
    service: Worktrees,
}

impl GitWorktree {
    pub(crate) fn create(
        spec: Spec<'_>,
        service: Worktrees,
    ) -> BoxFuture<'static, Result<Box<dyn Workspace>, String>> {
        let (root, name) = (spec.root.to_path_buf(), spec.name.to_owned());
        Box::pin(async move {
            let branch = format!("worktree-{}", name.replace('/', "+"));
            let made = service
                .create(Request {
                    owner: &name,
                    session: &name,
                    launch: &root,
                    name: &name,
                    branch: &branch,
                    what: "agent worktree",
                    pooled: false,
                })
                .await?;
            Ok(Box::new(Self {
                root: made.root,
                path: made.path,
                name,
                branch: made.branch,
                service,
            }) as Box<dyn Workspace>)
        })
    }
}

impl Workspace for GitWorktree {
    fn path(&self) -> &Path {
        &self.path
    }

    fn command(&self, argv: &[OsString]) -> Result<Command, String> {
        let program = argv.first().ok_or("no command to run")?;
        let mut command = Command::new(program);
        command.args(&argv[1..]).current_dir(&self.path);
        Ok(command)
    }

    fn location(&self) -> &Path {
        &self.path
    }

    fn changed(&self) -> bool {
        Command::new("git")
            .arg("-C")
            .arg(&self.path)
            .args(["status", "--porcelain"])
            .output()
            .map_or(true, |output| {
                !output.status.success() || !output.stdout.is_empty()
            })
    }

    fn destroy(self: Box<Self>) -> BoxFuture<'static, Result<(), String>> {
        Box::pin(async move {
            self.service
                .remove(&self.name, &self.root, &self.path, self.branch.as_deref())
                .await
        })
    }
}
