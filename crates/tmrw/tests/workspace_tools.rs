//! The tools of a subagent run inside its Tomorrow Source workspace: Write, Bash and Read see the
//! same file there, which the repository on the host never sees, and the workspace goes without a
//! process left. It returns early on a machine that falls back to git worktrees. Without the test
//! harness: the workspace re-executes this binary as its helper and as the server of the tools,
//! which `main` serves first.

use std::process::Command;

use serde_json::json;
use tmrw_workspace::{Spec, ToolServer, Workspace};
use tmrw_worktree::{WorktreeSettings, Worktrees};

fn git(dir: &std::path::Path, args: &[&str]) {
    let status = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?}");
}

fn main() {
    if let Some(code) = tmrw_workspace::run_helper() {
        std::process::exit(code);
    }
    if let Some(work) = tmrw_workspace::server_dir() {
        let _ = tmrw::session::serve_workspace_tools(work);
        return;
    }
    tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(the_tools_share_the_workspace_and_leave_the_host_alone());
}

async fn the_tools_share_the_workspace_and_leave_the_host_alone() {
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
    git(root, &["commit", "-qm", "base"]);

    let worktrees = Worktrees::new(tmrw_hooks::Hooks::default(), WorktreeSettings::default());
    let workspace = choice
        .create(
            Spec {
                root,
                name: "agent-tools",
            },
            &worktrees,
        )
        .await
        .unwrap();
    let server = ToolServer::start(&*workspace).unwrap();
    let file = workspace.path().join("new.txt");
    let file = file.to_str().unwrap();

    server
        .call("Write", json!({"file_path": file, "content": "inside\n"}))
        .await
        .unwrap();
    let shell = server
        .call("Bash", json!({"command": "cat new.txt README; nohup sleep 300 >/dev/null 2>&1 & echo $! > pid"}))
        .await
        .unwrap();
    assert!(
        shell.contains("inside") && shell.contains("base"),
        "{shell}"
    );
    let read = server
        .call("Read", json!({"file_path": file}))
        .await
        .unwrap();
    assert!(read.contains("inside"), "{read}");
    assert!(server.call("Nope", json!({})).await.is_err());

    assert!(!root.join("new.txt").exists());
    assert_eq!(
        std::fs::read_to_string(root.join("README")).unwrap(),
        "base\n"
    );

    server.stop().await;
    assert!(workspace.changed());
    let location = workspace.location().to_path_buf();
    assert!(location.join("u/new.txt").exists());
    let pid = std::fs::read_to_string(location.join("u/pid")).unwrap();
    workspace.destroy().await.unwrap();
    assert!(!location.exists());
    // What a command left running is gone with the server.
    let stat = std::fs::read_to_string(format!("/proc/{}/stat", pid.trim())).unwrap_or_default();
    assert!(!stat.contains("(sleep)"), "left running: {stat}");
    eprintln!("ok: the tools share the workspace");
}
