//! A Tomorrow Source workspace: overlayfs in a user namespace over a snapshot of the commit,
//! mounted at [`tsrc_ws::DEFAULT_WORK`] for every agent.
//!
//! `tsrc-ws` enters new namespaces, which the kernel refuses to a threaded process: every call that
//! enters them re-executes this binary as its helper ([`crate::run_helper`]).

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

use futures::future::BoxFuture;

use crate::{Spec, Workspace};

/// Under the repository root: the shared snapshots and the workspaces.
pub(crate) const HOME: &str = ".tmrw/tsrc";
/// The FUSE server a workspace switches to after a rename from the base.
pub(crate) const FUSE: &str = "tsrc-fuse";

pub(crate) struct TsrcWorkspace {
    inner: tsrc_ws::Workspace,
    layers: Vec<tsrc_ws::Layer>,
}

impl TsrcWorkspace {
    pub(crate) fn create(spec: Spec<'_>) -> BoxFuture<'static, Result<Box<dyn Workspace>, String>> {
        let (root, name) = (spec.root.to_path_buf(), spec.name.to_owned());
        Box::pin(async move {
            tokio::task::spawn_blocking(move || Self::create_blocking(&root, &name))
                .await
                .map_err(|error| error.to_string())?
        })
    }

    fn create_blocking(root: &Path, name: &str) -> Result<Box<dyn Workspace>, String> {
        crate::Proposal::write_if_absent(root).map_err(|error| format!("tsrc.toml: {error}"))?;
        let git_dir = PathBuf::from(git(
            root,
            &["rev-parse", "--path-format=absolute", "--git-common-dir"],
        )?);
        let sha = git(root, &["rev-parse", "--verify", "HEAD^{commit}"])?;
        let home = root.join(HOME);
        let inner = tsrc_ws::Workspace::create(
            &git_dir,
            &sha,
            &home.join("snapshots").join(&sha),
            &home.join("workspaces").join(name),
            Path::new(tsrc_ws::DEFAULT_WORK),
        )
        .map_err(|error| format!("{error:#}"))?;
        let layers =
            crate::warm::WarmCache::new(root, &git_dir, &home, &sha, Path::new(FUSE)).layers();
        Ok(Box::new(Self { inner, layers }))
    }
}

impl Workspace for TsrcWorkspace {
    fn path(&self) -> &Path {
        &self.inner.work
    }

    fn command(&self, argv: &[OsString]) -> Result<Command, String> {
        if argv.is_empty() {
            return Err("no command to run".to_owned());
        }
        Ok(self.inner.command(&self.layers, argv, Path::new(FUSE)))
    }

    fn location(&self) -> &Path {
        &self.inner.dir
    }

    fn changed(&self) -> bool {
        let dir = &self.inner.dir;
        let read = |name: &str| std::fs::read_to_string(dir.join(name)).ok();
        let committed = match (read("git/HEAD"), read("sha")) {
            (Some(head), Some(sha)) => head.trim() != sha.trim(),
            _ => true,
        };
        let written = std::fs::read_dir(dir.join("u")).map_or(true, |entries| {
            entries.flatten().any(|entry| entry.file_name() != ".git")
        });
        committed || written
    }

    fn destroy(self: Box<Self>) -> BoxFuture<'static, Result<(), String>> {
        let mut command = self.inner.destroy_command();
        Box::pin(async move {
            tokio::task::spawn_blocking(move || match command.status() {
                Ok(status) if status.success() => Ok(()),
                Ok(status) => Err(format!("removing the workspace exited with {status}")),
                Err(error) => Err(error.to_string()),
            })
            .await
            .map_err(|error| error.to_string())?
        })
    }
}

pub(crate) fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .map_err(|error| format!("git: {error}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}
