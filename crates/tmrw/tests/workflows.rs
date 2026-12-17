//! The workflows end to end, on the real daemon: a script of three agents on a scripted model
//! (nothing leaves the machine) returns each result although one agent dies as it starts, and the
//! agents of a ticket count at its cost.

mod pilot_world;

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use pilot_world::fake_model::{FakeModel, Reply, Script, Seen};
use serde_json::{Value, json};
use tmrw_core::CallStatus;
use tmrw_tools::SubagentEnd;

const DEADLINE: Duration = Duration::from_secs(120);

/// The scripted model of the workflow: each agent answers with the result of its name; the first
/// request of BETA is held until the test has killed the process that sent it.
struct FlowScript {
    beta_seen: Arc<AtomicBool>,
    beta_killed: Arc<AtomicBool>,
}

impl Script for FlowScript {
    fn answer(&self, request: &Seen) -> Reply {
        let task = request.first_user_text();
        for name in ["alpha", "beta", "gamma"] {
            if !task.contains(&format!("Task {}", name.to_uppercase())) {
                continue;
            }
            if name == "beta" && !self.beta_seen.swap(true, Ordering::SeqCst) {
                let end = Instant::now() + Duration::from_secs(60);
                while !self.beta_killed.load(Ordering::SeqCst) && Instant::now() < end {
                    std::thread::sleep(Duration::from_millis(20));
                }
                return Reply::drop();
            }
            return Reply::say(format!("result of {name}"));
        }
        Reply::say("Done.")
    }
}

/// The throwaway machine of the workflow: a home of its own, a git project, the daemon.
struct WorkflowWorld {
    dir: tempfile::TempDir,
    model: FakeModel,
    beta_seen: Arc<AtomicBool>,
    beta_killed: Arc<AtomicBool>,
    port: u16,
}

impl WorkflowWorld {
    fn new() -> Self {
        let dir = tempfile::Builder::new()
            .prefix("tmrw-workflow.")
            .tempdir_in("/var/tmp")
            .unwrap();
        let beta_seen = Arc::new(AtomicBool::new(false));
        let beta_killed = Arc::new(AtomicBool::new(false));
        let model = FakeModel::start(FlowScript {
            beta_seen: beta_seen.clone(),
            beta_killed: beta_killed.clone(),
        });
        let port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let world = Self {
            dir,
            model,
            beta_seen,
            beta_killed,
            port,
        };
        for sub in [
            "home/config/tmrw",
            "home/data",
            "home/state",
            "home/cache",
            "run",
            "tmp",
            "proj",
        ] {
            std::fs::create_dir_all(world.path(sub)).unwrap();
        }
        std::fs::set_permissions(
            world.path("run"),
            std::os::unix::fs::PermissionsExt::from_mode(0o700),
        )
        .unwrap();
        std::fs::write(
            world.path("home/.gitconfig"),
            "[user]\n\tname = flow\n\temail = flow@example.test\n[init]\n\tdefaultBranch = main\n",
        )
        .unwrap();
        let config = json!({
            "model": "fake/claude-sonnet-5-5",
            "endpoints": world.model.endpoint_config(),
            "web": { "port": port },
        });
        std::fs::write(
            world.path("home/config/tmrw/tmrw.jsonc"),
            serde_json::to_string_pretty(&config).unwrap(),
        )
        .unwrap();
        std::fs::write(world.path("proj/README.md"), "# demo\n").unwrap();
        std::fs::write(
            world.path("proj/flow.js"),
            "export const meta = { name: 'flow', description: 'three agents' }\n\
             return await Promise.all(['ALPHA','BETA','GAMMA'].map((t) =>\n  \
             agent({ prompt: `Task ${t}: say done.`, model: 'fake/claude-opus-5-5' })))\n",
        )
        .unwrap();
        world.git(&["init", "-q"]);
        world.git(&["add", "-A"]);
        world.git(&["commit", "-qm", "demo"]);
        world
    }

    fn path(&self, sub: &str) -> PathBuf {
        self.dir.path().join(sub)
    }

    fn command(&self, program: &str) -> Command {
        let mut command = Command::new(program);
        command
            .current_dir(self.path("proj"))
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("LANG", "C.UTF-8")
            .env("HOME", self.path("home"))
            .env("XDG_CONFIG_HOME", self.path("home/config"))
            .env("XDG_DATA_HOME", self.path("home/data"))
            .env("XDG_STATE_HOME", self.path("home/state"))
            .env("XDG_CACHE_HOME", self.path("home/cache"))
            .env("XDG_RUNTIME_DIR", self.path("run"))
            .env("TMPDIR", self.path("tmp"));
        command
    }

    fn git(&self, args: &[&str]) {
        let out = self.command("git").args(args).output().unwrap();
        assert!(out.status.success(), "{}", said(&out));
    }

    fn tmrw(&self, args: &[&str]) -> Output {
        self.command(env!("CARGO_BIN_EXE_tmrw"))
            .args(args)
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }

    #[allow(
        clippy::zombie_processes,
        reason = "the daemon outlives the call; the test stops it by command"
    )]
    fn start(&self) {
        let log = std::fs::File::create(self.path("daemon.out")).unwrap();
        self.command(env!("CARGO_BIN_EXE_tmrw"))
            .args(["daemon", "run"])
            .stdin(Stdio::null())
            .stdout(log.try_clone().unwrap())
            .stderr(log)
            .spawn()
            .unwrap();
        self.until("the daemon answers", || {
            self.tmrw(&["daemon", "status"]).status.success()
        });
    }

    /// Runs `flow.js` in the background and returns the id of its session.
    fn run_workflow(&self) -> String {
        let started = self.tmrw(&[
            "workflow",
            "flow.js",
            "--bg",
            "--permission-mode",
            "bypassPermissions",
        ]);
        assert!(started.status.success(), "{}", said(&started));
        eprintln!("workflow --bg: {}", said(&started));
        said(&started)
            .split_whitespace()
            .find(|word| word.len() >= 8 && word.chars().all(|c| c.is_ascii_hexdigit() || c == '-'))
            .expect("an id")
            .to_owned()
    }

    /// Kills, as an out-of-memory kill would, the agent process that sent the first request of BETA.
    fn kill_beta(&self) {
        self.until("beta asks the model", || {
            self.beta_seen.load(Ordering::SeqCst)
        });
        let root = self.dir.path().to_path_buf();
        let mut killed = false;
        for entry in std::fs::read_dir("/proc").unwrap().flatten() {
            let pid = entry.file_name().to_string_lossy().into_owned();
            if !pid.chars().all(|c| c.is_ascii_digit()) {
                continue;
            }
            let Ok(cmdline) = std::fs::read(entry.path().join("cmdline")) else {
                continue;
            };
            let cmdline = String::from_utf8_lossy(&cmdline).replace('\0', " ");
            let Ok(cwd) = std::fs::read_link(entry.path().join("cwd")) else {
                continue;
            };
            if cmdline.contains(" -p --output-format") && cwd.starts_with(&root) {
                let _ = Command::new("kill").args(["-9", &pid]).status();
                killed = true;
            }
        }
        self.beta_killed.store(true, Ordering::SeqCst);
        assert!(killed, "no agent process to kill");
    }

    fn said_logs_all(&self) -> String {
        self.page("/api/v1/sessions").to_string()
    }

    fn said_logs(&self, id: &str) -> String {
        said(&self.tmrw(&["logs", id]))
    }

    fn journal(&self) -> tmrw_store::Journal {
        tmrw_store::Journal::open(self.path("home/data/tmrw/journal.db")).unwrap()
    }

    /// A page of the web API, read as the paired test device.
    fn page(&self, path: &str) -> Value {
        let token = said(&self.tmrw(&["web", "pair", "--token", "test"]));
        let mut socket = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        write!(
            socket,
            "GET {path} HTTP/1.1\r\nhost: localhost\r\nauthorization: Bearer {}\r\nconnection: close\r\n\r\n",
            token.trim()
        )
        .unwrap();
        let mut raw = String::new();
        socket.read_to_string(&mut raw).unwrap();
        let (_, body) = raw.split_once("\r\n\r\n").unwrap();
        serde_json::from_str(body).unwrap_or_else(|error| panic!("{error}: {raw}"))
    }

    fn until(&self, what: &str, mut condition: impl FnMut() -> bool) {
        let end = Instant::now() + DEADLINE;
        while !condition() {
            assert!(
                Instant::now() < end,
                "{what}: not after {DEADLINE:?}\n{}",
                self.said_logs_all()
            );
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

fn said(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

impl Drop for WorkflowWorld {
    fn drop(&mut self) {
        let _ = self.tmrw(&["daemon", "stop"]);
        if std::thread::panicking() {
            self.dir.disable_cleanup(true);
            eprintln!("kept: {}", self.dir.path().display());
        }
    }
}

#[test]
fn a_workflow_of_three_agents_returns_each_result_and_survives_one_death_at_start() {
    let world = WorkflowWorld::new();
    world.start();
    let short = world.run_workflow();
    world.kill_beta();
    let mut full = String::new();
    world.until("the session is listed", || {
        let rows = world.page("/api/v1/sessions");
        let found = rows.as_array().and_then(|rows| {
            rows.iter()
                .find_map(|row| row["id"].as_str().filter(|id| id.starts_with(&short)))
        });
        full = found.unwrap_or_default().to_owned();
        found.is_some()
    });
    let id = full;
    let listed = || {
        world
            .page("/api/v1/sessions")
            .as_array()
            .and_then(|rows| rows.iter().find(|row| row["id"] == id.as_str()).cloned())
    };
    world.until("the session is done", || {
        listed().is_some_and(|row| row["state"] == "done")
    });

    let logs = world.said_logs(&id);
    for result in ["result of alpha", "result of beta", "result of gamma"] {
        assert!(logs.contains(result), "{result}: {logs}");
    }

    let journal = world.journal();
    let children = journal.children(&id).unwrap();
    assert_eq!(
        children.len(),
        4,
        "three agents and the start again of one: {children:?}"
    );
    let ends: Vec<_> = children
        .iter()
        .map(|child| journal.subagent_end(child).unwrap())
        .collect();
    let dead = ends
        .iter()
        .position(|end| matches!(end, Some(SubagentEnd::Error { message }) if message.contains("signal: 9")))
        .unwrap_or_else(|| panic!("no agent ended by signal 9: {ends:?}"));
    assert_eq!(
        ends.iter()
            .filter(|end| matches!(end, Some(SubagentEnd::Completed)))
            .count(),
        3,
        "{ends:?}"
    );
    assert!(
        ends[dead + 1..]
            .iter()
            .any(|end| matches!(end, Some(SubagentEnd::Completed))),
        "the start again of the dead one comes after it: {ends:?}"
    );
    let run = logs
        .split_whitespace()
        .find(|word| word.starts_with("wf_"))
        .unwrap();
    let calls = journal.workflow_calls("tmrw-workflow", run).unwrap();
    assert_eq!(calls.len(), 3, "{calls:?}");
    assert!(
        calls.iter().all(|call| call.status == CallStatus::Done),
        "{calls:?}"
    );

    let page = world.page(&format!("/api/v1/sessions/{id}"));
    assert_eq!(page["head"]["model"], "fake/claude-opus-5-5", "{page}");
    assert_eq!(page["head"]["title"], "flow", "{page}");
    assert_ne!(page["head"]["state"], "failed", "{page}");
    let warns = page["turns"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|turn| turn["blocks"].as_array().cloned().unwrap_or_default())
        .filter(|block| block["block"] == "notice" && block["level"] == "warn")
        .count();
    assert!(warns >= 1, "{page}");
    assert_eq!(listed().unwrap()["title"], "flow");
}

#[test]
fn the_agents_of_a_ticket_count_at_its_cost() {
    let mut world = pilot_world::World::new_remote();
    world.start();
    let added = world.tmrw(&["project", "add"]);
    assert!(added.status.success(), "{}", said(&added));
    world.tickets(1);
    // The agents of a ticket link to it through the backlog their worktree holds.
    world.git(&["add", "-A"]);
    world.git(&["commit", "-qm", "the ticket"]);
    let on = world.tmrw(&["pilot", "on"]);
    assert!(on.status.success(), "{}", said(&on));
    let [alpha, ..] = &pilot_world::ITEMS;
    world.until("the item is done", || {
        world.status(alpha).as_deref() == Some("done")
    });

    let path = world.path("home/data/tmrw/journal.db");
    let journal = tmrw_store::Journal::open(&path).unwrap();
    let raw = rusqlite::Connection::open(&path).unwrap();
    let (source, reference): (String, String) = raw
        .query_row(
            "SELECT source, reference FROM session_work WHERE reference IS NOT NULL LIMIT 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap_or_else(|error| {
            panic!(
                "no session linked to the ticket: {error}\n{}",
                world.state()
            )
        });
    let mut tree = journal.ticket_sessions(&source, &reference, 50).unwrap();
    let mut at = 0;
    while at < tree.len() {
        for kid in journal.children(&tree[at]).unwrap() {
            if !tree.contains(&kid) {
                tree.push(kid);
            }
        }
        at += 1;
    }
    assert!(tree.len() >= 3, "agent sessions of the ticket: {tree:?}");
    let spent = journal.ticket_spent_usd(&source, &reference).unwrap();
    assert!(spent > 0.0, "{spent}");
    let summed = journal.sessions_cost(&tree).unwrap().cost_micro_usd as f64 / 1e6;
    assert!((spent - summed).abs() < 1e-9, "{spent} vs {summed}");
}
