//! The daemon restarted under a running session, as the service is (stabilization 0.2.0, parcours
//! 27): `tmrw update` (the binary replaced, then systemd's SIGTERM) and the daemon's own update
//! (`stop --keep-workers`). The session is kept and adopted, never started again: its command runs
//! once, its turn is not replayed, and neither restart counts as a crash. A scripted model behind
//! a local Chat Completions endpoint plays the session; nothing leaves the machine.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

/// How long each wait may take; each one is bounded by a condition, never a sleep.
const DEADLINE: Duration = Duration::from_secs(120);
/// The word the daemon gives a session it starts again instead of adopting it.
const CONTINUE: &str = "Go on with what you were doing";

/// The model: its first answer runs the command of the session, every later one ends the turn.
struct Model {
    url: String,
    /// The text of every request, in order.
    seen: Arc<Mutex<Vec<String>>>,
}

impl Model {
    fn start(command: String) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v1", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut socket) = stream else { continue };
                let (log, command) = (log.clone(), command.clone());
                std::thread::spawn(move || {
                    let Some(body) = read_request(&mut socket) else {
                        return;
                    };
                    let messages = body["messages"].as_array().cloned().unwrap_or_default();
                    let first = !messages
                        .iter()
                        .any(|message| message["role"] == "assistant");
                    log.lock().unwrap().push(body.to_string());
                    let reply = answer(first, &command);
                    let _ = socket.write_all(
                        format!(
                            "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{reply}",
                            reply.len()
                        )
                        .as_bytes(),
                    );
                });
            }
        });
        Self { url, seen }
    }

    fn requests(&self) -> Vec<String> {
        self.seen.lock().unwrap().clone()
    }
}

fn read_request(socket: &mut TcpStream) -> Option<Value> {
    let mut data = Vec::new();
    let mut chunk = [0u8; 16384];
    loop {
        let read = socket.read(&mut chunk).ok()?;
        if read == 0 {
            return None;
        }
        data.extend_from_slice(&chunk[..read]);
        let Some(end) = data.windows(4).position(|window| window == b"\r\n\r\n") else {
            continue;
        };
        let head = String::from_utf8_lossy(&data[..end]).to_lowercase();
        let length = head
            .lines()
            .find_map(|line| line.strip_prefix("content-length:"))
            .map_or(0, |value| value.trim().parse::<usize>().unwrap_or(0));
        if data.len() >= end + 4 + length {
            return serde_json::from_slice(&data[end + 4..end + 4 + length]).ok();
        }
    }
}

fn chunk(delta: Value, finish: Option<&str>) -> Value {
    json!({
        "id": "mock", "object": "chat.completion.chunk", "model": "m",
        "choices": [{ "index": 0, "delta": delta, "finish_reason": finish }],
    })
}

fn answer(first: bool, command: &str) -> String {
    let mut chunks = if first {
        vec![
            chunk(
                json!({ "role": "assistant", "tool_calls": [{
                    "index": 0, "id": "call_1", "type": "function",
                    "function": { "name": "Bash", "arguments": json!({
                        "command": command, "description": "do the work",
                    }).to_string() },
                }]}),
                None,
            ),
            chunk(json!({}), Some("tool_calls")),
        ]
    } else {
        vec![
            chunk(json!({ "role": "assistant", "content": "Done." }), None),
            chunk(json!({}), Some("stop")),
        ]
    };
    chunks.push(json!({
        "id": "mock", "object": "chat.completion.chunk", "model": "m", "choices": [],
        "usage": { "prompt_tokens": 100, "completion_tokens": 20, "total_tokens": 120 },
    }));
    let mut stream: String = chunks
        .iter()
        .map(|chunk| format!("data: {chunk}\n\n"))
        .collect();
    stream.push_str("data: [DONE]\n\n");
    stream
}

/// The throwaway machine: a home of its own, a project, the installed binary, the daemon.
struct World {
    dir: tempfile::TempDir,
    model: Model,
    daemon: Option<Child>,
}

impl World {
    fn new() -> Self {
        // Not under /tmp nor a cache folder: the daemon leaves those out of its projects.
        let dir = tempfile::Builder::new()
            .prefix("tmrw-restart.")
            .tempdir_in("/var/tmp")
            .unwrap();
        let path = |sub: &str| dir.path().join(sub);
        // The command of the session: it says it runs, waits for the gate the test opens once the
        // daemon restarted twice, then writes its result.
        let command = format!(
            "echo run >> {runs} && touch {waiting} && while [ ! -f {gate} ]; do sleep 0.1; done && echo done > result.txt",
            runs = path("tmp/runs.log").display(),
            waiting = path("tmp/waiting").display(),
            gate = path("tmp/gate").display(),
        );
        let model = Model::start(command);
        for sub in [
            "home/config/tmrw",
            "home/data",
            "home/state",
            "home/cache",
            "bin",
            "run",
            "tmp",
            "proj",
        ] {
            std::fs::create_dir_all(path(sub)).unwrap();
        }
        std::fs::set_permissions(
            path("run"),
            std::os::unix::fs::PermissionsExt::from_mode(0o700),
        )
        .unwrap();
        let web = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let config = json!({
            "endpoints": { "mock": { "base_url": model.url, "local": true, "models": ["m"] } },
            "web": { "port": web },
        });
        std::fs::write(
            path("home/config/tmrw/tmrw.jsonc"),
            serde_json::to_string_pretty(&config).unwrap(),
        )
        .unwrap();
        // The folder trusted as Claude Code keeps it: the session never waits to be asked.
        std::fs::write(
            path("home/.claude.json"),
            json!({ "projects": { path("proj").display().to_string(): {
                "hasTrustDialogAccepted": true,
            }}})
            .to_string(),
        )
        .unwrap();
        let world = Self {
            dir,
            model,
            daemon: None,
        };
        world.install();
        world
    }

    fn path(&self, sub: &str) -> PathBuf {
        self.dir.path().join(sub)
    }

    /// The installed binary, put in place as `tmrw update` does: a new file renamed over it.
    fn install(&self) {
        let staged = self.path("bin/.tmrw.new");
        std::fs::copy(env!("CARGO_BIN_EXE_tmrw"), &staged).unwrap();
        std::fs::rename(&staged, self.exe()).unwrap();
    }

    fn exe(&self) -> PathBuf {
        self.path("bin/tmrw")
    }

    /// A command in the project, with nothing of the real home and no update check.
    fn command(&self, program: &Path) -> Command {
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
            .env("TMPDIR", self.path("tmp"))
            .env("DISABLE_AUTOUPDATER", "1");
        command
    }

    fn tmrw(&self, args: &[&str]) -> Output {
        self.command(&self.exe())
            .args(args)
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }

    fn said(output: &Output) -> String {
        format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    }

    /// The daemon as the service runs it.
    fn start(&mut self) {
        self.start_as("service");
    }

    fn start_as(&mut self, origin: &str) {
        let log = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.path("daemon.out"))
            .unwrap();
        let child = self
            .command(&self.exe())
            .args(["daemon", "run", "--origin", origin])
            .stdin(Stdio::null())
            .stdout(log.try_clone().unwrap())
            .stderr(log)
            .spawn()
            .unwrap();
        self.daemon = Some(child);
        self.until("the daemon answers", || {
            self.tmrw(&["daemon", "status"]).status.success()
        });
    }

    /// Waits for the daemon to end, as systemd does before starting the next one.
    fn ended(&mut self) {
        let mut child = self.daemon.take().unwrap();
        let end = Instant::now() + Duration::from_secs(30);
        loop {
            if let Some(status) = child.try_wait().unwrap() {
                assert!(status.success(), "the daemon ended with {status}");
                return;
            }
            assert!(Instant::now() < end, "the daemon does not stop");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// `tmrw update`: the binary replaced under the running daemon, then `systemctl restart`,
    /// which stops the service with SIGTERM.
    fn update_by_hand(&mut self) {
        self.install();
        self.terminate();
        self.start();
    }

    /// SIGTERM, as systemd stops the service; the daemon must end cleanly, exit code 0.
    fn terminate(&mut self) {
        let pid = self.daemon.as_ref().unwrap().id().to_string();
        let killed = Command::new("kill").args(["-TERM", &pid]).status().unwrap();
        assert!(killed.success());
        self.ended();
    }

    /// Starts the session and waits for it to run its command.
    fn session(&self) {
        let started = self.tmrw(&[
            "--bg",
            "--model",
            "mock/m",
            "--permission-mode",
            "bypassPermissions",
            "Do the work.",
        ]);
        assert!(started.status.success(), "{}", Self::said(&started));
        self.until("the session works", || self.path("tmp/waiting").exists());
    }

    fn incidents(&self) -> Vec<tmrw_store::DaemonIncident> {
        tmrw_store::Journal::open(self.path("home/data/tmrw/journal.db"))
            .unwrap()
            .daemon_incidents(10)
            .unwrap()
    }

    fn log(&self) -> String {
        std::fs::read_to_string(self.path("home/state/tmrw/daemon.log")).unwrap_or_default()
    }

    /// The daemon's own update: it stops keeping its workers, the service starts the new binary.
    fn update_itself(&mut self) {
        self.install();
        let stop = self.tmrw(&["daemon", "stop", "--keep-workers"]);
        assert!(stop.status.success(), "{}", Self::said(&stop));
        self.ended();
        self.start();
    }

    /// The card of the only session.
    fn card(&self) -> Value {
        let cards: Vec<Value> = std::fs::read_dir(self.path("home/state/tmrw/jobs"))
            .into_iter()
            .flatten()
            .flatten()
            .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "json"))
            .filter_map(|entry| std::fs::read(entry.path()).ok())
            .filter_map(|bytes| serde_json::from_slice(&bytes).ok())
            .collect();
        assert!(cards.len() <= 1, "one session, kept: {cards:?}");
        cards.into_iter().next().unwrap_or(Value::Null)
    }

    fn until(&self, what: &str, condition: impl Fn() -> bool) {
        let end = Instant::now() + DEADLINE;
        while !condition() {
            assert!(
                Instant::now() < end,
                "{what}: not after {DEADLINE:?}\n{}",
                self.state()
            );
            std::thread::sleep(Duration::from_millis(200));
        }
    }

    fn runs(&self) -> usize {
        std::fs::read_to_string(self.path("tmp/runs.log"))
            .unwrap_or_default()
            .lines()
            .count()
    }

    /// What to look at when a wait fails.
    fn state(&self) -> String {
        let log =
            std::fs::read_to_string(self.path("home/state/tmrw/daemon.log")).unwrap_or_default();
        let tail: Vec<&str> = log.lines().rev().take(40).collect();
        format!(
            "card: {}\nruns: {}\nrequests: {}\ndaemon:\n{}",
            self.card(),
            self.runs(),
            self.model.requests().len(),
            tail.into_iter().rev().collect::<Vec<_>>().join("\n"),
        )
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = self.tmrw(&["daemon", "stop"]);
        if let Some(mut child) = self.daemon.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        if std::thread::panicking() {
            self.dir.disable_cleanup(true);
            eprintln!("kept: {}", self.dir.path().display());
        }
    }
}

#[test]
fn a_session_outlives_an_update_by_hand_and_the_daemons_own_without_crash_nor_replay() {
    let mut world = World::new();
    world.start();
    world.session();
    let id = world.card()["id"].as_str().unwrap().to_owned();
    let worker = world.card()["pid"].clone();
    assert!(worker.is_u64(), "{}", world.state());

    world.update_by_hand();
    world.until("the session is adopted", || world.card()["pid"] == worker);
    world.update_itself();
    world.until("the session is adopted again", || {
        world.card()["pid"] == worker
    });

    std::fs::write(world.path("tmp/gate"), "").unwrap();
    world.until("the turn ends", || {
        world.path("proj/result.txt").exists() && world.card()["state"] == "idle"
    });

    let state = world.state();
    let card = world.card();
    assert_eq!(card["id"], id.as_str(), "the same session\n{state}");
    assert_eq!(card["pid"], worker, "never started again\n{state}");
    assert_eq!(card["crashes"], 0, "{state}");
    assert!(card.get("cause").is_none(), "{state}");
    assert_eq!(world.runs(), 1, "its command ran once\n{state}");
    assert!(
        world
            .model
            .requests()
            .iter()
            .all(|request| !request.contains(CONTINUE)),
        "adopted, never started again with a word to go on\n{state}"
    );

    let incidents = world.incidents();
    assert!(
        incidents.is_empty(),
        "a restart is no incident: {incidents:?}"
    );
    let log = world.log();
    assert!(log.contains("[daemon] exit: SIGTERM"), "{log}");
    assert_eq!(
        log.matches("[daemon] exit: ").count(),
        2,
        "both daemons ended cleanly\n{log}"
    );
}

/// A daemon that stops its sessions on SIGTERM (run by hand, not the service) waits for them to
/// end: a workflow, like a step of the pilot, takes the few seconds a plain run gets after a
/// signal, which the daemon itself once got too (seen on the VPS: `status=143` 3 s after the
/// stop, then « s'est arrêté sans fin propre » at each restart). It ends its own way, exit code 0,
/// and the next start sees no crash.
#[test]
fn a_daemon_that_stops_its_sessions_on_sigterm_ends_cleanly_and_is_no_crash() {
    let mut world = World::new();
    world.start_as("foreground");
    std::fs::write(
        world.path("proj/flow.js"),
        "export const meta = { name: 'flow', description: 'one agent' }\n\
         await agent({ prompt: 'Do the work.', model: 'mock/m' })\n",
    )
    .unwrap();
    let started = world.tmrw(&[
        "workflow",
        "flow.js",
        "--bg",
        "--permission-mode",
        "bypassPermissions",
    ]);
    assert!(started.status.success(), "{}", World::said(&started));
    world.until("the workflow works", || world.path("tmp/waiting").exists());
    let begun = Instant::now();
    world.terminate();
    assert!(
        begun.elapsed() > Duration::from_secs(3),
        "the workflow took its grace: {:?}",
        begun.elapsed()
    );
    world.start_as("foreground");

    let log = world.log();
    assert!(log.contains("[daemon] exit: SIGTERM"), "{log}");
    let incidents = world.incidents();
    assert!(
        incidents.is_empty(),
        "a stop is no crash: {incidents:?}\n{log}"
    );
}
