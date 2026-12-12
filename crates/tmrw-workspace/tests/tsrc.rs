//! A Tomorrow Source workspace made, used and removed for real: no privilege, under a second. It
//! returns early on a machine that falls back to git worktrees. Without the test harness: the
//! workspace re-executes this binary as its helper, which `main` serves first.

use std::ffi::OsString;
use std::process::Command;

use tmrw_workspace::{Spec, Workspace};
use tmrw_worktree::{WorktreeSettings, Worktrees};

fn git(dir: &std::path::Path, args: &[&str]) {
    let status = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?}");
}

fn main() {
    if let Some(code) = tmrw_workspace::run_helper() {
        std::process::exit(code);
    }
    tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(a_workspace_sees_the_commit_keeps_its_changes_apart_and_is_removed());
}

async fn a_workspace_sees_the_commit_keeps_its_changes_apart_and_is_removed() {
    let choice = <dyn Workspace>::choose();
    if let Some(reason) = choice.fallback() {
        eprintln!("skipped: {reason}");
        return;
    }
    let repo = tempfile::tempdir().unwrap();
    let root = repo.path();
    git(root, &["init", "-q"]);
    std::fs::write(root.join("README"), "base\n").unwrap();
    git(root, &["add", "README"]);
    git(
        root,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "-qm",
            "base",
        ],
    );

    let worktrees = Worktrees::new(tmrw_hooks::Hooks::default(), WorktreeSettings::default());
    let workspace = choice
        .create(
            Spec {
                root,
                name: "agent-1",
            },
            &worktrees,
        )
        .await
        .unwrap();
    let argv: Vec<OsString> = ["sh", "-c", "cat README && echo mine > README && pwd"]
        .map(OsString::from)
        .to_vec();
    let output = workspace.command(&argv).unwrap().output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(stdout, format!("base\n{}\n", workspace.path().display()));
    assert_eq!(
        std::fs::read_to_string(root.join("README")).unwrap(),
        "base\n"
    );

    workspace.destroy().await.unwrap();
    assert!(!root.join(".tmrw/tsrc/workspaces/agent-1").exists());
}
