//! A Tomorrow Source workspace: overlayfs in a user namespace over a snapshot of the commit,
//! mounted at [`tsrc_ws::DEFAULT_WORK`] for every agent.
//!
//! `tsrc-ws` moves the calling process into new namespaces and refuses a threaded one, so every
//! call that enters them runs in a forked child, before its `exec`.

use std::ffi::OsString;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use futures::future::BoxFuture;

use crate::{Spec, Workspace};

/// Under the repository root: the shared snapshots and the workspaces.
const HOME: &str = ".tmrw/tsrc";
/// The FUSE server a workspace switches to after a rename from the base.
const FUSE: &str = "tsrc-fuse";

pub(crate) struct TsrcWorkspace {
    inner: tsrc_ws::Workspace,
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
        Ok(Box::new(Self { inner }))
    }
}

impl Workspace for TsrcWorkspace {
    fn path(&self) -> &Path {
        &self.inner.work
    }

    fn command(&self, argv: &[OsString]) -> Result<Command, String> {
        let program = argv.first().ok_or("no command to run")?;
        let mut command = Command::new(program);
        command.args(&argv[1..]);
        let (inner, argv) = (self.inner.clone(), argv.to_vec());
        #[expect(
            unsafe_code,
            reason = "pre_exec: tsrc-ws mounts and execs in the single-threaded child (ADR 0021)"
        )]
        // SAFETY: runs between fork and exec in the child only; with overlayfs `run` execs `argv`
        // and only returns on error, with FUSE it waits for `argv` and the child exits with it.
        unsafe {
            command.pre_exec(move || match inner.run(&[], &argv, Path::new(FUSE)) {
                Ok(code) => std::process::exit(code),
                Err(error) => Err(std::io::Error::other(format!("{error:#}"))),
            });
        }
        Ok(command)
    }

    fn destroy(self: Box<Self>) -> BoxFuture<'static, Result<(), String>> {
        let inner = self.inner;
        Box::pin(async move {
            tokio::task::spawn_blocking(move || {
                let mut command = Command::new("true");
                #[expect(
                    unsafe_code,
                    reason = "pre_exec: tsrc-ws deletes from a user namespace of the single-threaded child (ADR 0021)"
                )]
                // SAFETY: runs between fork and exec in the child only.
                unsafe {
                    command.pre_exec(move || {
                        inner
                            .clone()
                            .destroy()
                            .map_err(|error| std::io::Error::other(format!("{error:#}")))
                    });
                }
                match command.status() {
                    Ok(status) if status.success() => Ok(()),
                    Ok(status) => Err(format!("removing the workspace exited with {status}")),
                    Err(error) => Err(error.to_string()),
                }
            })
            .await
            .map_err(|error| error.to_string())?
        })
    }
}

fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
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
