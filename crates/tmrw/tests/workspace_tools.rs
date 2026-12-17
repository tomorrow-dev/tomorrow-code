//! The tools of a subagent run inside its Tomorrow Source workspace: Write, Bash and Read see the
//! same file there, which the repository on the host never sees, and the workspace goes without a
//! process left. The work committed in a workspace is integrated into `main` by `tsrc integrate`;
//! uncommitted work goes back to the agent. It returns early on a machine that falls back to git
//! worktrees. Without the test harness: the workspace re-executes this binary as its helper and as
//! the server of the tools, which `main` serves first.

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
    if let Some(code) = tmrw_sandbox::run_helper() {
        std::process::exit(code.into());
    }
    if let Some(code) = tmrw_workspace::run_helper() {
        std::process::exit(code);
    }
    if let Some(work) = tmrw_workspace::server_dir() {
        let _ = tmrw::session::serve_workspace_tools(work);
        return;
    }
    // A workspace has a private `/tmp`, where a binary built under it cannot be started again.
    let exe = std::env::current_exe().unwrap();
    if exe.starts_with("/tmp") || std::env::var_os("TMPDIR").is_some_and(|tmp| exe.starts_with(tmp))
    {
        eprintln!("skipped: the test binary is under a temporary directory the workspace hides");
        return;
    }
    let runtime = tokio::runtime::Runtime::new().unwrap();
    runtime.block_on(the_tools_share_the_workspace_and_leave_the_host_alone());
    runtime.block_on(committed_work_is_integrated_into_main());
    runtime.block_on(the_sandbox_holds_inside_the_workspace());
    runtime.block_on(the_person_s_sandbox_settings_hold_inside_the_workspace());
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
    let server = ToolServer::start(&*workspace, None).unwrap();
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

async fn committed_work_is_integrated_into_main() {
    let choice = <dyn Workspace>::choose();
    if choice.fallback().is_some() {
        return;
    }
    let repo = tempfile::tempdir().unwrap();
    let root = repo.path();
    git(root, &["init", "-q", "-b", "main"]);
    std::fs::write(root.join("README"), "base\n").unwrap();
    git(root, &["add", "README"]);
    git(root, &["commit", "-qm", "base"]);

    let worktrees = Worktrees::new(tmrw_hooks::Hooks::default(), WorktreeSettings::default());
    let workspace = choice
        .create(
            Spec {
                root,
                name: "agent-integrate",
            },
            &worktrees,
        )
        .await
        .unwrap();
    let server = ToolServer::start(&*workspace, None).unwrap();
    let file = workspace.path().join("done.txt");
    server
        .call(
            "Write",
            json!({"file_path": file.to_str().unwrap(), "content": "done\n"}),
        )
        .await
        .unwrap();
    let again = server.integrate().await.unwrap();
    assert!(again.is_some_and(|again| again.contains("uncommitted")));

    let commit = "git add done.txt && git -c user.name=t -c user.email=t@t \
                  -c commit.gpgsign=false commit -qm done";
    server
        .call("Bash", json!({"command": commit}))
        .await
        .unwrap();
    assert_eq!(server.integrate().await.unwrap(), None);
    server.stop().await;
    workspace.destroy().await.unwrap();

    let show = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["show", "main:done.txt"])
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&show.stdout), "done\n");
    eprintln!("ok: committed work is integrated");
}

/// Refuses every host but one, as a gate that asks the person would.
struct OnlyExample;

impl tmrw_sandbox::Gate for OnlyExample {
    fn check<'a>(&'a self, host: &'a str, _port: u16) -> tmrw_sandbox::Checking<'a> {
        let verdict = match host {
            "example.com" => tmrw_sandbox::Verdict::Allow,
            _ => tmrw_sandbox::Verdict::Deny(format!("{host}: refused")),
        };
        Box::pin(std::future::ready(verdict))
    }
}

async fn the_sandbox_holds_inside_the_workspace() {
    let choice = <dyn Workspace>::choose();
    if choice.fallback().is_some() {
        return;
    }
    let home = tempfile::tempdir().unwrap();
    let config =
        tmrw_sandbox::Config::new(home.path().to_path_buf(), std::sync::Arc::new(OnlyExample))
            .unwrap();
    let sandbox = match tmrw_sandbox::Sandbox::new(config) {
        Ok(sandbox) => sandbox,
        Err(error) => {
            eprintln!("skipped: {}", error.0);
            return;
        }
    };
    let socket = sandbox.proxy_socket().await.unwrap();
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
                name: "agent-sandbox",
            },
            &worktrees,
        )
        .await
        .unwrap();
    let rules = sandbox.workspace_rules();
    let server = ToolServer::start(&*workspace, Some((&socket, &rules))).unwrap();
    let shell = server
        .call(
            "Bash",
            json!({"command": "echo w > made.txt && cat made.txt; echo $TMRW_SANDBOX; \
                touch /usr/tmrw-escape 2>&1 || echo ro-ok; \
                curl -s -o /dev/null -w '%{http_code}' https://refused.invalid/ || echo net-refused"}),
        )
        .await
        .unwrap();
    server.stop().await;
    workspace.destroy().await.unwrap();
    assert!(shell.contains('w') && shell.contains('1'), "{shell}");
    assert!(shell.contains("ro-ok"), "{shell}");
    assert!(
        shell.contains("net-refused") || shell.contains("403"),
        "{shell}"
    );
    eprintln!("ok: the sandbox holds inside the workspace");
}

async fn the_person_s_sandbox_settings_hold_inside_the_workspace() {
    let choice = <dyn Workspace>::choose();
    if choice.fallback().is_some() {
        return;
    }
    let home = tempfile::tempdir().unwrap();
    let secret = home.path().join("secret");
    std::fs::write(&secret, "hidden\n").unwrap();
    let outside = tempfile::tempdir().unwrap();
    let config =
        tmrw_sandbox::Config::new(home.path().to_path_buf(), std::sync::Arc::new(OnlyExample))
            .unwrap()
            .deny_read(std::slice::from_ref(&secret))
            .unwrap()
            .allow_write(&[outside.path().to_path_buf()])
            .unwrap();
    let sandbox = match tmrw_sandbox::Sandbox::new(config) {
        Ok(sandbox) => sandbox,
        Err(error) => {
            eprintln!("skipped: {}", error.0);
            return;
        }
    };
    let socket = sandbox.proxy_socket().await.unwrap();
    let rules = sandbox.workspace_rules();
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
                name: "agent-settings",
            },
            &worktrees,
        )
        .await
        .unwrap();
    let server = ToolServer::start(&*workspace, Some((&socket, &rules))).unwrap();
    let command = format!(
        "cat {} 2>/dev/null || echo read-refused; echo out > {}/made && echo write-ok",
        secret.display(),
        outside.path().display()
    );
    let shell = server
        .call("Bash", json!({ "command": command }))
        .await
        .unwrap();
    server.stop().await;
    workspace.destroy().await.unwrap();
    assert!(
        !shell.contains("hidden") && shell.contains("read-refused"),
        "{shell}"
    );
    assert!(shell.contains("write-ok"), "{shell}");
    assert_eq!(
        std::fs::read_to_string(outside.path().join("made")).unwrap(),
        "out\n"
    );
    eprintln!("ok: the person's sandbox settings hold inside the workspace");
}
