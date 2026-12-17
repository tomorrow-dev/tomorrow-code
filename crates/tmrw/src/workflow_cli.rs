//! `tmrw workflow <script|name>`: runs a workflow script outside a conversation. Every `agent()`
//! is a fresh `tmrw -p` of its own, at most as many at once as the machine allows; each call is
//! journaled by position, so `--resume <run>` reuses what a stopped run already got. With `--bg`
//! the run is a job of the daemon, which counts it among its places (`tmrw logs` shows it).

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Mutex, PoisonError};

use clap::Args;
use futures::future::BoxFuture;
use serde_json::{Value, json};
use tmrw_core::{AgentLauncher, CallLog, CallStatus, LaunchFailure, RecordedCall, WorkflowRunner};
use tmrw_repl::StopSignal;
use tmrw_store::Journal;
use tmrw_tools::SubagentEnd;
use tokio::io::AsyncWriteExt as _;
use tokio::sync::Semaphore;

/// The session the journal files the runs of this command under: a run resumes only there.
const SESSION: &str = "tmrw-workflow";

/// The variable through which the daemon names the run of the workflow a job of its own runs, so
/// that it can resume that run when it starts the job again.
pub(crate) const RUN_VAR: &str = "TMRW_WORKFLOW_RUN";

/// The run of the workflow the daemon's job `job` runs.
pub(crate) fn run_of_job(job: &str) -> String {
    format!("wf_{job}")
}

#[derive(Debug, Args)]
pub struct WorkflowArgs {
    /// The script file, or the name of a workflow of `.claude/workflows` (the project's, then
    /// the user's)
    pub script: String,
    /// The value the script reads as `args`, in JSON
    #[arg(long, value_name = "JSON")]
    pub args: Option<String>,
    /// Reuse the calls of a stopped run, up to the first that changed
    #[arg(long, value_name = "RUN_ID")]
    pub resume: Option<String>,
    /// Run it as a job of the daemon
    #[arg(long)]
    pub bg: bool,
    /// The `--permission-mode` every `agent()` starts in: the engine sets it from the level of
    /// the project, since a session of a worktree has no one to answer
    #[arg(long, value_name = "MODE")]
    pub permission_mode: Option<String>,
    /// A folder every `agent()` may read and write beside its working directory: the engine
    /// gives the folder of the step, where its session writes its report
    #[arg(long = "add-dir", value_name = "DIR")]
    pub add_dir: Vec<PathBuf>,
}

impl WorkflowArgs {
    /// The command line of the same run without `--bg`, for the daemon.
    pub fn foreground(&self) -> Vec<String> {
        let mut argv = vec!["workflow".to_owned(), self.script.clone()];
        if let Some(args) = &self.args {
            argv.extend(["--args".to_owned(), args.clone()]);
        }
        if let Some(run) = &self.resume {
            argv.extend(["--resume".to_owned(), run.clone()]);
        }
        if let Some(mode) = &self.permission_mode {
            argv.push(format!("--permission-mode={mode}"));
        }
        for dir in &self.add_dir {
            argv.push(format!("--add-dir={}", dir.display()));
        }
        argv
    }

    /// Runs the script here; returns the exit code.
    pub async fn run(
        &self,
        dirs: &tmrw_config::Dirs,
        out: &mut impl Write,
        err: &mut impl Write,
    ) -> i32 {
        match self.execute(dirs, err).await {
            Ok(result) => {
                let _ = writeln!(out, "{result}");
                0
            }
            Err(error) => {
                let _ = writeln!(err, "Error: {error}");
                1
            }
        }
    }

    async fn execute(
        &self,
        dirs: &tmrw_config::Dirs,
        err: &mut impl Write,
    ) -> Result<String, String> {
        let cwd = std::env::current_dir().map_err(|error| error.to_string())?;
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let source = source(&self.script, &cwd, home.as_deref())?;
        let script = tmrw_repl::Workflow::parse(&source)?;
        let args: Value = match &self.args {
            Some(text) => serde_json::from_str(text).map_err(|error| format!("--args: {error}"))?,
            None => json!({}),
        };
        let journal = Journal::open(dirs.data().join("journal.db")).map_err(|e| e.to_string())?;
        link_to_ticket(&journal);
        let own = std::env::var(RUN_VAR).ok().filter(|run| !run.is_empty());
        let (run, prior) = match &self.resume {
            // The daemon starts its job again only once the worker ended: the run it named and
            // still marked running was cut, its calls are taken up.
            Some(run) if own.as_deref() == Some(run.as_str()) => (
                run.clone(),
                journal
                    .workflow_calls(SESSION, run)
                    .map_err(|e| e.to_string())?,
            ),
            Some(run) => (run.clone(), journal.resumable_workflow_calls(SESSION, run)?),
            None => (
                own.unwrap_or_else(|| format!("wf_{}", crate::session::uuid().replace('-', ""))),
                Vec::new(),
            ),
        };
        journal
            .mark_workflow_run(SESSION, &run, true)
            .map_err(|e| e.to_string())?;
        let _ = writeln!(err, "run {run} ({})", script.meta().name);
        let log = Journaled {
            journal: Mutex::new(journal),
            run: run.clone(),
        };
        let mut launcher = Children::new(
            cwd,
            self.permission_mode.clone(),
            dirs.data().join("journal.db"),
        );
        launcher.add_dir = self.add_dir.clone();
        let runner = WorkflowRunner::new(&launcher, &log, prior);
        let stop = StopSignal::new();
        let outcome = tokio::select! {
            output = script.run(&args, &runner, &stop) => output,
            _ = tokio::signal::ctrl_c() => {
                stop.stop();
                Err(format!("stopped: `tmrw workflow {} --resume {run}` goes on", self.script))
            }
        };
        let _ = log
            .journal
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .mark_workflow_run(SESSION, &run, false);
        let output = outcome?;
        match output.error() {
            Some(error) => Err(error.to_owned()),
            None => Ok(output.result().unwrap_or(output.stdout()).to_owned()),
        }
    }
}

/// Links the job of a workflow the pilot runs for a tracked item to that item: the agents it
/// starts are its children, so they count at the cost of the ticket.
fn link_to_ticket(journal: &Journal) {
    let (Ok(job), Ok(ticket)) = (std::env::var("TMRW_JOB_ID"), std::env::var("TMRW_TICKET")) else {
        return;
    };
    let Some((root, id)) = ticket.rsplit_once('#') else {
        return;
    };
    let id = id.to_owned();
    let Some(source) = crate::daemon::source_id(Path::new(root)) else {
        return;
    };
    let reference = if id.starts_with("item:") {
        id
    } else {
        format!("item:{id}")
    };
    let _ = journal.record_session_work(&tmrw_store::SessionWork {
        session_id: job,
        source: Some(source),
        reference: Some(reference),
        objective: None,
    });
}

/// The script `named`: a file, else `<name>.js` in `.tmrw/workflows` or `.claude/workflows` (read
/// only) of the project then of `home`.
fn source(named: &str, cwd: &Path, home: Option<&Path>) -> Result<String, String> {
    if named == crate::daemon::item_script::BUILTIN {
        return Ok(crate::daemon::item_script::DEFAULT.to_owned());
    }
    let file = cwd.join(named);
    if file.is_file() {
        return std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()));
    }
    let found = std::iter::once(cwd)
        .chain(home)
        .flat_map(|root| {
            [".tmrw/workflows", ".claude/workflows"]
                .map(|folder| root.join(folder).join(format!("{named}.js")))
        })
        .find(|path| path.is_file())
        .ok_or_else(|| format!("no workflow file or saved workflow named {named}"))?;
    std::fs::read_to_string(&found).map_err(|e| format!("{}: {e}", found.display()))
}

/// The journal of the calls of one run.
struct Journaled {
    journal: Mutex<Journal>,
    run: String,
}

impl CallLog for Journaled {
    fn record(&self, call: &RecordedCall) {
        let journal = self.journal.lock().unwrap_or_else(PoisonError::into_inner);
        if let Err(error) = journal.record_workflow_call(SESSION, &self.run, call) {
            tracing::warn!("workflow call not journaled: {error}");
        }
    }
}

/// Each `agent()` as a `tmrw -p` of its own, a few at once.
struct Children {
    cwd: PathBuf,
    permission_mode: Option<String>,
    /// The folders each agent may read and write beside its working directory.
    add_dir: Vec<PathBuf>,
    /// The journal, and the session of the daemon this run is the node of: its children are the
    /// sessions the page of that session tells.
    journal: PathBuf,
    parent: Option<String>,
    places: Semaphore,
}

impl Children {
    fn new(cwd: PathBuf, permission_mode: Option<String>, journal: PathBuf) -> Self {
        let cores = std::thread::available_parallelism().map_or(1, usize::from);
        Self {
            cwd,
            permission_mode,
            add_dir: Vec::new(),
            journal,
            parent: std::env::var("TMRW_JOB_ID").ok(),
            places: Semaphore::new(cores.saturating_sub(2).clamp(1, 16)),
        }
    }
}

/// The command line of `tmrw -p` for the options of an `agent()` call, and its prompt, given on
/// stdin: on the command line, a `pkill -f <word>` of another agent killed every phase whose
/// prompt quoted the word (ol55 on the VPS: three steps dead at once of `pkill -f 'vite --port'`).
pub(crate) fn agent_argv(options: &Value) -> Result<(Vec<String>, String), String> {
    let prompt = options["prompt"]
        .as_str()
        .filter(|prompt| !prompt.trim().is_empty())
        .ok_or("agent() needs a prompt")?;
    let mut argv = vec![
        "-p".to_owned(),
        "--output-format".to_owned(),
        "json".to_owned(),
    ];
    for (option, flag) in [
        ("subagent_type", "--agent"),
        ("agentType", "--agent"),
        ("model", "--model"),
        ("effort", "--effort"),
    ] {
        if let Some(value) = options[option].as_str() {
            argv.extend([flag.to_owned(), value.to_owned()]);
        }
    }
    if let Some(schema) = options.get("schema").filter(|schema| schema.is_object()) {
        argv.extend(["--json-schema".to_owned(), schema.to_string()]);
    }
    Ok((argv, prompt.to_owned()))
}

/// How the failure of a run that wrote no readable result starts.
const NO_RESULT: &str = "the agent gave no result";

/// The value of an `agent()` call from the JSON result of `tmrw -p`.
fn agent_result(stdout: &[u8]) -> Result<Value, LaunchFailure> {
    let failed = |message: String| LaunchFailure {
        status: CallStatus::Failed,
        message,
    };
    let result: Value =
        serde_json::from_slice(stdout).map_err(|error| failed(format!("{NO_RESULT}: {error}")))?;
    if result["is_error"].as_bool().unwrap_or(false) {
        let errors = result["errors"].to_string();
        return Err(failed(
            result["result"].as_str().map_or(errors, str::to_owned),
        ));
    }
    Ok(
        match result
            .get("structured_output")
            .filter(|value| !value.is_null())
        {
            Some(value) => value.clone(),
            None => result["result"].clone(),
        },
    )
}

/// How many times an `agent()` whose run gave no result at all (an empty or cut output: the
/// process died, was killed, or wrote nothing) is started: once more, then its failure says why.
const ATTEMPTS: u32 = 2;

/// The longest end of the output of a run that gave no result a failure quotes.
const TAIL: usize = 2000;

/// Why a run of `tmrw -p` that gave no value failed: its exit, then the end of what it wrote.
fn no_result(
    error: &str,
    status: std::process::ExitStatus,
    stdout: &[u8],
    stderr: &[u8],
) -> String {
    let tail = |bytes: &[u8]| {
        let text = String::from_utf8_lossy(bytes);
        let text = text.trim();
        let start = text
            .char_indices()
            .rev()
            .nth(TAIL.saturating_sub(1))
            .map_or(0, |(at, _)| at);
        text[start..].to_owned()
    };
    let mut why = format!("the agent gave no result ({status}): {error}");
    for (name, bytes) in [("stderr", stderr), ("stdout", stdout)] {
        let text = tail(bytes);
        if !text.is_empty() {
            why.push_str(&format!("\n{name}, end:\n{text}"));
        }
    }
    why
}

impl Children {
    /// One run of `tmrw -p` for `options`, in a child session of its own.
    async fn run_once(&self, options: &Value) -> Result<Value, LaunchFailure> {
        let failed = |message: String| LaunchFailure {
            status: CallStatus::Failed,
            message,
        };
        let (mut argv, mut prompt) = agent_argv(options).map_err(failed)?;
        // The diff the agent reads, given rather than looked for (qczt: 40 s median of
        // exploration before the first change).
        if let Some(base) = options["diff"].as_str() {
            prompt.push_str(&diff_since(&self.cwd, base));
        }
        if let Some(mode) = &self.permission_mode {
            argv.insert(3, format!("--permission-mode={mode}"));
        }
        // Right after `-p`: an option of several values is never last before the prompt.
        for dir in &self.add_dir {
            argv.insert(1, format!("--add-dir={}", dir.display()));
        }
        let mut session = None;
        if let Some(parent) = &self.parent {
            let child = crate::session::uuid();
            let cwd = self.cwd.display().to_string();
            if Journal::open(&self.journal)
                .and_then(|journal| {
                    journal.open_child_session(&child, parent, &cwd)?;
                    // The page of the workflow says which phase runs from this title.
                    match options["phase"].as_str() {
                        Some(phase) => {
                            journal.record_title(&child, tmrw_store::TitleKind::Custom, phase)
                        }
                        None => Ok(()),
                    }
                })
                .is_ok()
            {
                argv.extend(["--session-id".to_owned(), child.clone()]);
                session = Some(child);
            }
        }
        let _place = self
            .places
            .acquire()
            .await
            .map_err(|error| failed(error.to_string()))?;
        let exe = std::env::current_exe().map_err(|error| failed(error.to_string()))?;
        let mut command = tokio::process::Command::new(exe);
        if let Some(gate) = review_gate(
            std::env::var("TMRW_REVIEW").ok(),
            std::env::var(crate::session::AUTOPILOT_VAR).is_ok_and(|value| value == "1"),
        ) {
            command.env("TMRW_REVIEW", gate);
        }
        let mut child = command
            .args(&argv)
            .current_dir(&self.cwd)
            .env_remove("TMRW_JOB_ID")
            .env_remove(RUN_VAR)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(|error| failed(error.to_string()))?;
        let stdin = child.stdin.take();
        // A child that dies before reading says why in its output: the write's error adds nothing.
        let feed = async move {
            if let Some(mut stdin) = stdin {
                let _ = stdin.write_all(prompt.as_bytes()).await;
            }
        };
        let ((), output) = tokio::join!(feed, child.wait_with_output());
        let output = output.map_err(|error| failed(error.to_string()))?;
        let outcome =
            agent_result(&output.stdout).map_err(|failure| match is_no_result(&failure) {
                true => failed(no_result(
                    &failure.message,
                    output.status,
                    &output.stdout,
                    &output.stderr,
                )),
                false => failure,
            });
        self.end(session.as_deref(), &outcome);
        outcome
    }

    /// The end of the run of `child`, written by the type that launched it: its journal says
    /// why a run that gave no result stopped; with no session of its own, stderr does.
    fn end(&self, child: Option<&str>, outcome: &Result<Value, LaunchFailure>) {
        let end = match outcome {
            Ok(_) => SubagentEnd::Completed,
            Err(failure) => SubagentEnd::Error {
                message: failure.message.clone(),
            },
        };
        match child {
            Some(child) => {
                let _ = Journal::open(&self.journal)
                    .and_then(|journal| journal.record_subagent_end(child, &end));
            }
            None => {
                if let Some(failure) = outcome.as_ref().err().filter(|f| is_no_result(f)) {
                    eprintln!("{}", failure.message);
                }
            }
        }
    }
}

/// The cold review gate of a phase of a workflow of the pilot (`pilot`, `TMRW_REVIEW`): off,
/// since its item script reviews the work itself, once; a judge started again at each write of
/// each phase was 1 334 judges stopped half-way over five days on the VPS, a tenth of the spend.
/// `always`, set by the person, stays. Any other workflow keeps the gate it has: `None`.
fn review_gate(set: Option<String>, pilot: bool) -> Option<String> {
    pilot.then(|| {
        set.filter(|mode| mode == "always")
            .unwrap_or_else(|| "never".to_owned())
    })
}

/// The longest diff an agent gets in its prompt; past it, only the summary and how to read it.
const DIFF_LIMIT: usize = 40_000;

/// The section of a prompt with the diff of the worktree `cwd` since `base`: its summary, the new
/// files, then the diff itself when it is not too long; empty when nothing changed. tmrw's own
/// files (`.tmrw/`) are left out.
fn diff_since(cwd: &Path, base: &str) -> String {
    let git = |args: &[&str]| {
        std::process::Command::new("git")
            .arg("-C")
            .arg(cwd)
            .args(args)
            .output()
            .ok()
            .filter(|out| out.status.success())
            .map(|out| String::from_utf8_lossy(&out.stdout).trim_end().to_owned())
            .unwrap_or_default()
    };
    let outside = ":(exclude).tmrw";
    let stat = git(&["diff", "--stat", base, "--", ".", outside]);
    let new = git(&[
        "ls-files",
        "--others",
        "--exclude-standard",
        "--",
        ".",
        outside,
    ]);
    if stat.is_empty() && new.is_empty() {
        return String::new();
    }
    let mut section =
        format!("\n\n## The diff of this step (`git diff {base}`)\n```\n{stat}\n```\n");
    if !new.is_empty() {
        section.push_str(&format!("New files, not committed yet:\n```\n{new}\n```\n"));
    }
    let diff = git(&["diff", base, "--", ".", outside]);
    if diff.len() <= DIFF_LIMIT {
        section.push_str(&format!("```diff\n{diff}\n```\n"));
    } else {
        section.push_str(&format!(
            "The diff is too long to be given here: read it with `git diff {base} -- <file>`.\n"
        ));
    }
    section
}

/// Whether `failure` is a run that wrote no result at all, which is started again.
fn is_no_result(failure: &LaunchFailure) -> bool {
    failure.message.starts_with(NO_RESULT)
}

/// The outcome of `run`, started once more when it gave no result.
async fn retried<F, Fut>(mut run: F) -> Result<Value, LaunchFailure>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Result<Value, LaunchFailure>>,
{
    let mut attempt = 1;
    loop {
        match run().await {
            Err(failure) if is_no_result(&failure) && attempt < ATTEMPTS => {
                tracing::warn!("agent() gave no result, started again: {}", failure.message);
                attempt += 1;
            }
            outcome => return outcome,
        }
    }
}

impl AgentLauncher for Children {
    fn launch(&self, options: Value) -> BoxFuture<'_, Result<Value, LaunchFailure>> {
        Box::pin(async move { retried(|| self.run_once(&options)).await })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_agent_call_becomes_a_print_run_and_its_result_a_value() {
        let (argv, prompt) = agent_argv(&json!({
            "prompt": "find the bugs",
            "subagent_type": "Explore",
            "schema": {"type": "object"}
        }))
        .unwrap();
        assert_eq!(
            argv,
            [
                "-p",
                "--output-format",
                "json",
                "--agent",
                "Explore",
                "--json-schema",
                r#"{"type":"object"}"#,
            ]
        );
        assert_eq!(
            prompt, "find the bugs",
            "on stdin, out of reach of a pkill -f"
        );
        assert!(agent_argv(&json!({"prompt": " "})).is_err());
        let done = br#"{"type":"result","is_error":false,"result":"two"}"#;
        assert_eq!(agent_result(done).unwrap(), json!("two"));
        let typed = br#"{"is_error":false,"result":"","structured_output":{"n":2}}"#;
        assert_eq!(agent_result(typed).unwrap(), json!({"n": 2}));
        let broken = br#"{"is_error":true,"result":"quota"}"#;
        assert_eq!(agent_result(broken).unwrap_err().message, "quota");
    }

    #[tokio::test]
    async fn an_agent_that_gives_no_result_runs_once_more_then_says_why() {
        use std::os::unix::process::ExitStatusExt;
        let empty = agent_result(b"").unwrap_err();
        assert!(is_no_result(&empty));
        let status = std::process::ExitStatus::from_raw(9);
        let why = no_result(&empty.message, status, b"", b"panicked at worker.rs:12\n");
        assert!(why.starts_with(NO_RESULT), "{why}");
        assert!(why.contains("panicked at worker.rs:12"), "{why}");
        let long = "x".repeat(TAIL * 2);
        let why = no_result(&empty.message, status, long.as_bytes(), b"");
        assert!(why.len() < TAIL + 200, "only the end is quoted");

        let runs = std::sync::atomic::AtomicU32::new(0);
        let answer = retried(|| {
            let run = runs.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            async move {
                match run {
                    0 => agent_result(b""),
                    _ => Ok(json!("done")),
                }
            }
        })
        .await;
        assert_eq!(answer.unwrap(), json!("done"));
        assert_eq!(runs.load(std::sync::atomic::Ordering::SeqCst), 2);

        runs.store(0, std::sync::atomic::Ordering::SeqCst);
        let answer = retried(|| {
            runs.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            async { agent_result(b"") }
        })
        .await;
        assert!(is_no_result(&answer.unwrap_err()));
        assert_eq!(runs.load(std::sync::atomic::Ordering::SeqCst), ATTEMPTS);

        runs.store(0, std::sync::atomic::Ordering::SeqCst);
        let refused = retried(|| {
            runs.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            async { agent_result(br#"{"is_error":true,"result":"quota"}"#) }
        })
        .await;
        assert_eq!(refused.unwrap_err().message, "quota");
        assert_eq!(
            runs.load(std::sync::atomic::Ordering::SeqCst),
            1,
            "an error said is not retried"
        );
    }

    #[test]
    fn a_run_that_died_keeps_its_cause_in_the_journal_and_the_next_one_its_end() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("journal.db");
        let journal = Journal::open(&path).unwrap();
        journal.open_child_session("c1", "p", "/").unwrap();
        journal.open_child_session("c2", "p", "/").unwrap();
        let children = Children::new(dir.path().to_path_buf(), None, path);
        let dead = Err(LaunchFailure {
            status: CallStatus::Failed,
            message: format!("{NO_RESULT} (signal: 9): empty"),
        });
        children.end(Some("c1"), &dead);
        children.end(Some("c2"), &Ok(json!("done")));
        match journal.subagent_end("c1").unwrap() {
            Some(SubagentEnd::Error { message }) => assert!(message.contains("signal: 9")),
            other => panic!("{other:?}"),
        }
        assert_eq!(
            journal.subagent_end("c2").unwrap(),
            Some(SubagentEnd::Completed)
        );
    }

    #[test]
    fn an_agent_that_reads_the_diff_gets_it_in_its_prompt() {
        let dir = tempfile::tempdir().unwrap();
        let git = |args: &[&str]| {
            assert!(
                std::process::Command::new("git")
                    .arg("-C")
                    .arg(dir.path())
                    .args(["-c", "user.name=t", "-c", "user.email=t@t"])
                    .args(args)
                    .status()
                    .unwrap()
                    .success()
            );
        };
        git(&["init", "-q"]);
        std::fs::write(dir.path().join("a.rs"), "fn a() {}\n").unwrap();
        git(&["add", "."]);
        git(&["commit", "-qm", "base"]);
        assert_eq!(diff_since(dir.path(), "HEAD"), "", "nothing changed");
        std::fs::write(dir.path().join("a.rs"), "fn b() {}\n").unwrap();
        std::fs::write(dir.path().join("new.rs"), "fn c() {}\n").unwrap();
        std::fs::create_dir_all(dir.path().join(".tmrw")).unwrap();
        std::fs::write(dir.path().join(".tmrw/own.md"), "x").unwrap();
        let section = diff_since(dir.path(), "HEAD");
        assert!(section.contains("+fn b() {}"), "{section}");
        assert!(section.contains("new.rs"), "{section}");
        assert!(
            !section.contains("own.md"),
            "tmrw's files left out: {section}"
        );
    }

    #[test]
    fn the_phases_of_a_workflow_of_the_pilot_run_without_the_cold_review_gate_unless_asked() {
        assert_eq!(review_gate(None, true).as_deref(), Some("never"));
        assert_eq!(
            review_gate(Some("auto".into()), true).as_deref(),
            Some("never")
        );
        assert_eq!(
            review_gate(Some("always".into()), true).as_deref(),
            Some("always")
        );
        // A workflow the person starts keeps the gate of its sessions.
        assert_eq!(review_gate(None, false), None);
        assert_eq!(review_gate(Some("auto".into()), false), None);
    }

    #[test]
    fn a_saved_workflow_is_found_by_its_name() {
        let project = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        let saved = home.path().join(".claude/workflows");
        std::fs::create_dir_all(&saved).unwrap();
        std::fs::write(saved.join("audit.js"), "export const meta = {}").unwrap();
        assert!(source("audit", project.path(), Some(home.path())).is_ok());
        assert!(source("absent", project.path(), Some(home.path())).is_err());
    }
}
