//! The tools of an agent, run inside its workspace (ADR 0021, amendment of 2026-12-12): a server
//! started in the workspace's namespaces ([`ToolServer::start`]) answers the calls of the host,
//! one JSON object per line on its stdin and stdout, so that the paths the tools see are the
//! workspace's own.
//!
//! - request: `{"id": 1, "tool": "Read", "input": {...}}`
//! - answer: `{"id": 1, "ok": ...}` or `{"id": 1, "err": "..."}`, where `ok` is the text of the
//!   result or, for a result with blocks (the image or the PDF pages of Read), their JSON array
//!
//! The reserved tool [`INTEGRATE`] integrates the work committed in the workspace ([`integrate`]).
//!
//! The server runs in a cgroup that caps its CPU and memory ([`crate::scope`]).
//!
//! The binary serves it ([`serve`]) when [`server_dir`] says it was started as the server. The
//! server ends when its stdin closes, and its commands with it: it adopts every process its
//! commands leave behind, and kills them all before it exits.

use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use futures::future::BoxFuture;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin};
use tokio::sync::oneshot;

use crate::Workspace;
use crate::scope::Scope;

/// First argument of the binary started as the tool server; the second is the workspace path.
const SERVER: &str = "__tmrw-workspace-tools";
/// The tool of the server that integrates the workspace's work, at the end of the agent's task.
pub const INTEGRATE: &str = "__integrate";
/// The variable that gives the server the socket of the host's sandbox proxy: its Bash commands
/// run sandboxed inside the workspace and go out through it.
const PROXY: &str = "TMRW_WORKSPACE_PROXY";
/// The variable that gives the server the person's sandbox settings, as the host's sandbox writes
/// them, so that `allowWrite`, `denyRead` and the credentials hold in the workspace too.
const RULES: &str = "TMRW_WORKSPACE_SANDBOX";
/// How long the server has to end its commands once its stdin closes.
const GRACE: Duration = Duration::from_secs(5);

type Answer = Result<Value, String>;
type Pending = Arc<Mutex<HashMap<u64, oneshot::Sender<Answer>>>>;

/// The server of one workspace, seen from the host.
pub struct ToolServer {
    stdin: tokio::sync::Mutex<Option<ChildStdin>>,
    child: tokio::sync::Mutex<Child>,
    pending: Pending,
    next: AtomicU64,
}

impl ToolServer {
    /// Starts the current binary as the tool server of `workspace`, inside it. With `sandbox`, the
    /// socket of the host's sandbox proxy and the person's sandbox settings, its Bash commands run
    /// in a sandbox under those settings that goes out through it ([`server_sandbox`]).
    ///
    /// # Errors
    /// The binary cannot be found or started.
    pub fn start(
        workspace: &dyn Workspace,
        sandbox: Option<(&Path, &str)>,
    ) -> Result<Self, String> {
        let exe = std::env::current_exe().map_err(|error| error.to_string())?;
        let argv = [
            exe.into_os_string(),
            OsString::from(SERVER),
            workspace.path().as_os_str().to_owned(),
        ];
        let mut server = workspace.command(&argv)?;
        match sandbox {
            Some((socket, rules)) => server.env(PROXY, socket).env(RULES, rules),
            None => server.env_remove(PROXY).env_remove(RULES),
        };
        // The scope wraps the entry into the workspace, so its caps cover every command of the agent.
        if let Some(scope) = Scope::from_env() {
            server = scope.wrap(&server);
        }
        let mut command = tokio::process::Command::from(server);
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        let mut child = command.spawn().map_err(|error| error.to_string())?;
        let stdin = child.stdin.take().ok_or("no stdin")?;
        let stdout = child.stdout.take().ok_or("no stdout")?;
        let pending = Pending::default();
        tokio::spawn(read_answers(stdout, pending.clone()));
        Ok(Self {
            stdin: tokio::sync::Mutex::new(Some(stdin)),
            child: tokio::sync::Mutex::new(child),
            pending,
            next: AtomicU64::new(1),
        })
    }

    /// Calls `tool` with `input` in the workspace, for its text.
    ///
    /// # Errors
    /// The tool's own error, or the server is gone.
    pub async fn call(&self, tool: &str, input: Value) -> Result<String, String> {
        self.call_content(tool, input).await.map(|ok| match ok {
            Value::String(text) => text,
            blocks => blocks.to_string(),
        })
    }

    /// Calls `tool` with `input` in the workspace, for its result as the server sent it: a text,
    /// or the JSON array of its blocks.
    ///
    /// # Errors
    /// The tool's own error, or the server is gone.
    pub async fn call_content(&self, tool: &str, input: Value) -> Answer {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let (sender, answer) = oneshot::channel();
        lock(&self.pending).insert(id, sender);
        let mut line = json!({"id": id, "tool": tool, "input": input}).to_string();
        line.push('\n');
        let sent = match self.stdin.lock().await.as_mut() {
            Some(stdin) => stdin.write_all(line.as_bytes()).await.is_ok(),
            None => false,
        };
        if !sent {
            lock(&self.pending).remove(&id);
            return Err(gone());
        }
        answer.await.unwrap_or_else(|_| Err(gone()))
    }

    /// Integrates the work committed in the workspace ([`integrate`]): `None` once it is in the
    /// target branch, else what the agent must do first.
    ///
    /// # Errors
    /// The integration cannot run (no target branch, git failing), or the server is gone.
    pub async fn integrate(&self) -> Result<Option<String>, String> {
        let answer = self.call_content(INTEGRATE, Value::Null).await?;
        Ok(answer["message"].as_str().map(str::to_owned))
    }

    /// Ends the server: its stdin closes, and it is killed if it has not ended within a few
    /// seconds.
    pub async fn stop(&self) {
        self.stdin.lock().await.take();
        let mut child = self.child.lock().await;
        if tokio::time::timeout(GRACE, child.wait()).await.is_err() {
            let _ = child.kill().await;
        }
    }
}

fn gone() -> String {
    "the tool server of the workspace is gone".to_owned()
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

async fn read_answers(stdout: tokio::process::ChildStdout, pending: Pending) {
    let mut lines = BufReader::new(stdout).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        let Ok(mut answer) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        let Some(id) = answer["id"].as_u64() else {
            continue;
        };
        let result = match answer.get_mut("ok") {
            Some(ok) => Ok(ok.take()),
            None => Err(answer["err"].as_str().unwrap_or_default().to_owned()),
        };
        if let Some(sender) = lock(&pending).remove(&id) {
            let _ = sender.send(result);
        }
    }
    // The server ended: every call still waiting fails.
    lock(&pending).clear();
}

/// The workspace path when this process was started as a tool server.
#[must_use]
pub fn server_dir() -> Option<PathBuf> {
    let mut args = std::env::args_os().skip(1);
    (args.next().as_deref() == Some(SERVER.as_ref())).then(|| args.next().map(PathBuf::from))?
}

/// In the tool server, when its commands are sandboxed: the socket of the host's sandbox proxy and
/// the person's sandbox settings.
#[must_use]
pub fn server_sandbox() -> Option<(PathBuf, String)> {
    let socket = std::env::var_os(PROXY).map(PathBuf::from)?;
    Some((
        socket,
        std::env::var(RULES).unwrap_or_else(|_| "{}".to_owned()),
    ))
}

/// Serves the calls read on stdin with `call`, each in its own task, until stdin closes.
pub async fn serve(call: impl Fn(String, Value) -> BoxFuture<'static, Answer>) {
    #[cfg(target_os = "linux")]
    let _ = nix::sys::prctl::set_child_subreaper(true);
    let (sender, mut answers) = tokio::sync::mpsc::unbounded_channel::<String>();
    let writer = tokio::spawn(async move {
        let mut stdout = tokio::io::stdout();
        while let Some(line) = answers.recv().await {
            if stdout.write_all(line.as_bytes()).await.is_err() || stdout.flush().await.is_err() {
                break;
            }
        }
    });
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    let mut calls = tokio::task::JoinSet::new();
    while let Ok(Some(line)) = lines.next_line().await {
        let Ok(mut request) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        let id = request["id"].clone();
        let tool = request["tool"].as_str().unwrap_or_default().to_owned();
        let running = call(tool, request["input"].take());
        let sender = sender.clone();
        calls.spawn(async move {
            let answer = match running.await {
                Ok(ok) => json!({"id": id, "ok": ok}),
                Err(err) => json!({"id": id, "err": err}),
            };
            let _ = sender.send(format!("{answer}\n"));
        });
    }
    // Stdin closed: the calls still running are dropped, and their commands killed with them.
    calls.shutdown().await;
    drop(sender);
    let _ = writer.await;
    #[cfg(target_os = "linux")]
    kill_descendants();
}

/// Integrates the work committed in the git checkout `dir` by `tsrc integrate` (ADR 0021): rebase
/// on the target branch of `tsrc.toml` (`main` without it), its verification, then the target moves
/// forward. Answers `{}` once integrated, else `{"message": ...}`: what the agent must do first,
/// left in place in its workspace (uncommitted files, a conflict, a red verification).
///
/// # Errors
/// The integration cannot run: no target branch, `tsrc.toml` invalid, git failing.
pub fn integrate(dir: &Path) -> Result<Value, String> {
    let status = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["status", "--porcelain"])
        .output()
        .map_err(|error| error.to_string())?;
    if !status.stdout.is_empty() {
        return Ok(
            json!({"message": "Your workspace has uncommitted changes. Commit your work \
            (or remove what must not be kept), then end your turn: it is integrated then."}),
        );
    }
    integrate_committed(dir)
}

#[cfg(target_os = "linux")]
fn integrate_committed(dir: &Path) -> Result<Value, String> {
    use tsrc_integrate::Outcome;
    let outcome = tsrc_integrate::integrate(dir).map_err(|error| format!("{error:#}"))?;
    let message = match outcome {
        Outcome::Integrated { .. } | Outcome::UpToDate => return Ok(json!({})),
        Outcome::RebaseInProgress => {
            "A rebase is in progress in your workspace: finish it (`git rebase --continue`), then \
             end your turn: your work is integrated then."
                .to_owned()
        }
        Outcome::Conflict { files } => format!(
            "Your work could not be integrated: the rebase on the target branch stopped on \
             conflicts in {}. Resolve each file (keep both sides' intent), `git add` it, \
             `git rebase --continue`, then end your turn: your work is integrated then.",
            files.join(", ")
        ),
        Outcome::VerifyFailed { command, output } => format!(
            "Your work could not be integrated: after the rebase, the verification `{command}` \
             failed:\n{output}\nFix it, commit, then end your turn: your work is integrated then."
        ),
    };
    Ok(json!({"message": message}))
}

#[cfg(not(target_os = "linux"))]
fn integrate_committed(_dir: &Path) -> Result<Value, String> {
    Err("Tomorrow Source integrates on Linux only".to_owned())
}

/// Kills the processes the commands left, which this server adopted, until none is left.
#[cfg(target_os = "linux")]
fn kill_descendants() {
    use nix::sys::signal::{Signal, kill};
    use nix::sys::wait::{WaitPidFlag, waitpid};
    use nix::unistd::Pid;

    let me = std::process::id().to_string();
    for _ in 0..100 {
        let children: Vec<i32> = std::fs::read_dir("/proc")
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let pid: i32 = entry.file_name().to_str()?.parse().ok()?;
                let stat = std::fs::read_to_string(entry.path().join("stat")).ok()?;
                let ppid = stat.get(stat.rfind(')')? + 2..)?.split(' ').nth(1)?;
                (ppid == me).then_some(pid)
            })
            .collect();
        if children.is_empty() {
            return;
        }
        for pid in children {
            let _ = kill(Pid::from_raw(pid), Signal::SIGKILL);
        }
        std::thread::sleep(Duration::from_millis(20));
        while let Ok(status) = waitpid(None, Some(WaitPidFlag::WNOHANG)) {
            if status == nix::sys::wait::WaitStatus::StillAlive {
                break;
            }
        }
    }
}
