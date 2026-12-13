//! The throwaway machine of the end-to-end tests of the pilot: a home of its own, a git project
//! with up to three items that wait on each other (B after A, C after B), the real daemon, and a
//! scripted model behind a local Chat Completions endpoint (nothing leaves the machine).
#![allow(dead_code, reason = "each test binary uses its part of the machine")]

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

/// How long the whole delivery may take; each wait is bounded by a condition, never a sleep.
const DEADLINE: Duration = Duration::from_secs(240);

/// An item of the backlog and what its executor does.
pub struct Item {
    /// What the executor writes in its file.
    pub key: &'static str,
    pub title: &'static str,
    pub file: &'static str,
}

pub const ITEMS: [Item; 3] = [
    Item {
        key: "alpha",
        title: "Add the alpha file",
        file: "alpha.txt",
    },
    Item {
        key: "beta",
        title: "Add the beta file",
        file: "beta.txt",
    },
    Item {
        key: "gamma",
        title: "Add the gamma file",
        file: "gamma.txt",
    },
];

/// What a request to the model was: its role and the item it works for.
#[derive(Clone, Debug)]
struct Request {
    kind: &'static str,
    item: Option<&'static str>,
    /// What the last tool answered, when the request follows a tool call: shown when a wait fails.
    #[allow(dead_code, reason = "read through Debug in the state of a failure")]
    tool: Option<String>,
}

/// The model: answers as the roles of the pilot expect, logs every request.
pub struct Model {
    url: String,
    seen: Arc<Mutex<Vec<Request>>>,
}

impl Model {
    pub fn start(world: PathBuf) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v1", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut socket) = stream else { continue };
                let log = log.clone();
                let world = world.clone();
                std::thread::spawn(move || {
                    let Some(body) = read_request(&mut socket) else {
                        return;
                    };
                    let request = classify(&body);
                    log.lock().unwrap().push(request.clone());
                    let reply = answer(&request, &world);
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

    pub fn count(&self, kind: &str, item: &str) -> usize {
        self.seen
            .lock()
            .unwrap()
            .iter()
            .filter(|request| request.kind == kind && request.item == Some(item))
            .count()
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

fn text_of(content: &Value) -> String {
    match content {
        Value::String(text) => text.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter_map(|part| part["text"].as_str())
            .collect(),
        _ => String::new(),
    }
}

/// The role of a request: the planner and the cold review answer through `StructuredOutput`, the
/// first turn of any other session is the executor of an item, the rest (tool results, the phases
/// of the item script) only say it is done.
fn classify(body: &Value) -> Request {
    let messages = body["messages"].as_array().cloned().unwrap_or_default();
    let everything: String = messages
        .iter()
        .map(|message| text_of(&message["content"]))
        .collect::<Vec<_>>()
        .join("\n");
    // The item named first: a prompt names its own item before its neighbours and predecessors.
    let item = ITEMS
        .iter()
        .filter_map(|item| everything.find(item.title).map(|at| (at, item.key)))
        .min()
        .map(|(_, key)| key);
    let structured = body["tools"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|tool| tool["function"]["name"] == "StructuredOutput");
    let kind = if let Some(tool) = structured {
        let properties = &tool["function"]["parameters"]["properties"];
        if properties.get("prs").is_some() {
            "plan"
        } else if properties.get("blocking").is_some() {
            "review"
        } else {
            "structured"
        }
    } else if messages
        .iter()
        .any(|message| message["role"] == "assistant")
    {
        "turn"
    } else {
        "executor"
    };
    let tool = messages
        .last()
        .filter(|message| message["role"] == "tool")
        .map(|message| text_of(&message["content"]).chars().take(400).collect());
    Request { kind, item, tool }
}

fn chunk(delta: Value, finish: Option<&str>) -> Value {
    json!({
        "id": "mock", "object": "chat.completion.chunk", "model": "m",
        "choices": [{ "index": 0, "delta": delta, "finish_reason": finish }],
    })
}

fn tool_call(name: &str, arguments: &Value) -> Vec<Value> {
    vec![
        chunk(
            json!({ "role": "assistant", "tool_calls": [{
                "index": 0, "id": "call_1", "type": "function",
                "function": { "name": name, "arguments": arguments.to_string() },
            }]}),
            None,
        ),
        chunk(json!({}), Some("tool_calls")),
    ]
}

fn say(text: &str) -> Vec<Value> {
    vec![
        chunk(json!({ "role": "assistant", "content": text }), None),
        chunk(json!({}), Some("stop")),
    ]
}

fn answer(request: &Request, world: &Path) -> String {
    let item = request
        .item
        .and_then(|key| ITEMS.iter().find(|item| item.key == key));
    let mut chunks = match (request.kind, item) {
        ("plan", Some(item)) => tool_call(
            "StructuredOutput",
            &json!({ "prs": [{
                "key": "pr1", "title": item.title, "scope": item.file, "files": [item.file],
                "criteria": [{ "text": format!("{} holds {}", item.file, item.key),
                               "proof_command": format!("grep -qx {} {}", item.key, item.file) }],
            }]}),
        ),
        ("review", _) => tool_call("StructuredOutput", &json!({ "blocking": [], "notes": [] })),
        ("structured", _) => say("{}"),
        ("executor", Some(item)) => tool_call(
            "Bash",
            &json!({ "command": work(item, world), "description": "do the item" }),
        ),
        _ => say("Done."),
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

/// The shell of an executor: it logs that it ran, B waits for the gate the test opens once the
/// daemon has restarted (both in `$TMPDIR`, the one place outside its worktree the sandbox of the
/// Bash tool lets it write), then the file of the item is written and committed.
fn work(item: &Item, world: &Path) -> String {
    let runs = world.join("tmp/runs.log");
    let gate = world.join("tmp/gate");
    let wait = if item.key == "beta" {
        format!(
            "touch {waiting} && while [ ! -f {gate} ]; do sleep 0.1; done && ",
            waiting = world.join("tmp/waiting").display(),
            gate = gate.display()
        )
    } else {
        String::new()
    };
    format!(
        "echo {id} >> {runs} && {wait}echo {id} > {file} && git add {file} && git commit -qm '{title}'",
        id = item.key,
        runs = runs.display(),
        file = item.file,
        title = item.title,
    )
}

/// The throwaway machine: a home of its own, the project, the daemon.
pub struct World {
    dir: tempfile::TempDir,
    pub model: Model,
    daemon: Option<Child>,
    /// The ids of the items, in the order of `ITEMS`.
    ids: Vec<String>,
}

impl World {
    pub fn new() -> Self {
        // Not under /tmp nor a cache folder: the daemon leaves those out of its projects.
        let dir = tempfile::Builder::new()
            .prefix("tmrw-autopilot.")
            .tempdir_in("/var/tmp")
            .unwrap();
        let model = Model::start(dir.path().to_path_buf());
        let world = Self {
            dir,
            model,
            daemon: None,
            ids: Vec::new(),
        };
        for sub in [
            "home/config/tmrw",
            "home/data",
            "home/state",
            "home/cache",
            "run",
            "tmp",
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
            "[user]\n\tname = autopilot\n\temail = autopilot@example.test\n[init]\n\tdefaultBranch = main\n",
        )
        .unwrap();
        let web = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let config = json!({
            "projects": { world.project().display().to_string(): { "level": "autopilot" } },
            "executorModel": "mock/m",
            "strongModel": "mock/m",
            "lightModel": "mock/m",
            "endpoints": { "mock": { "base_url": world.model.url, "local": true, "models": ["m"] } },
            "web": { "port": web },
        });
        std::fs::write(
            world.path("home/config/tmrw/tmrw.jsonc"),
            serde_json::to_string_pretty(&config).unwrap(),
        )
        .unwrap();
        world.backlog();
        world
    }

    pub fn path(&self, sub: &str) -> PathBuf {
        self.dir.path().join(sub)
    }

    pub fn project(&self) -> PathBuf {
        self.path("proj")
    }

    /// The project: a git checkout without a remote, its code committed on `main`.
    pub fn backlog(&self) {
        std::fs::create_dir_all(self.project()).unwrap();
        std::fs::write(self.project().join("README.md"), "# demo\n").unwrap();
        self.git(&["init", "-q"]);
        self.git(&["add", "-A"]);
        self.git(&["commit", "-qm", "demo"]);
    }

    /// The first `count` items, as `tmrw ticket add` files them, `.tmrw/` left uncommitted; each one
    /// waits for the one before, written in its file as the person would.
    pub fn tickets(&mut self, count: usize) {
        for item in ITEMS.iter().take(count) {
            let added = self.tmrw(&["ticket", "add", item.title]);
            let said = self.said(&added);
            assert!(added.status.success(), "{said}");
            let id = said.split_once(':').unwrap().0.trim().to_owned();
            if let Some(before) = self.ids.last() {
                let file = self.file_of(&id).unwrap();
                let text = std::fs::read_to_string(&file).unwrap();
                let (front, body) = text[4..].split_once("---\n").unwrap();
                std::fs::write(
                    &file,
                    format!("---\n{front}after:\n  - {before}\n---\n{body}"),
                )
                .unwrap();
            }
            self.ids.push(id);
        }
    }

    /// The id `tmrw ticket add` gave the item.
    pub fn id(&self, item: &Item) -> &str {
        let index = ITEMS
            .iter()
            .position(|other| other.key == item.key)
            .unwrap();
        &self.ids[index]
    }

    pub fn file_of(&self, id: &str) -> Option<PathBuf> {
        std::fs::read_dir(self.project().join(".tmrw/backlog"))
            .ok()?
            .flatten()
            .map(|entry| entry.path())
            .find(|path| {
                path.file_name()
                    .is_some_and(|name| name.to_string_lossy().starts_with(&format!("{id}-")))
            })
    }

    pub fn git(&self, args: &[&str]) -> Option<String> {
        let out = self.command("git").args(args).output().unwrap();
        out.status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
    }

    /// A command in the project (beside it once it is deleted), with nothing of the real home.
    pub fn command(&self, program: &str) -> Command {
        let mut command = Command::new(program);
        let project = self.project();
        command
            .current_dir(if project.is_dir() {
                project
            } else {
                self.dir.path().to_path_buf()
            })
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

    pub fn tmrw(&self, args: &[&str]) -> Output {
        self.command(env!("CARGO_BIN_EXE_tmrw"))
            .args(args)
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }

    pub fn start(&mut self) {
        let log = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.path("daemon.out"))
            .unwrap();
        let child = self
            .command(env!("CARGO_BIN_EXE_tmrw"))
            .args(["daemon", "run"])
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

    /// The daemon stops as an update restarts it: its sessions go on, the next one adopts them.
    pub fn restart(&mut self) {
        let stop = self.tmrw(&["daemon", "stop", "--keep-workers"]);
        assert!(stop.status.success(), "{}", self.said(&stop));
        let mut child = self.daemon.take().unwrap();
        let end = Instant::now() + Duration::from_secs(30);
        while child.try_wait().unwrap().is_none() {
            assert!(Instant::now() < end, "the daemon does not stop");
            std::thread::sleep(Duration::from_millis(50));
        }
        self.start();
    }

    pub fn said(&self, output: &Output) -> String {
        format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    }

    /// Waits until `condition` holds, up to the deadline of the test.
    pub fn until(&self, what: &str, condition: impl Fn() -> bool) {
        let end = Instant::now() + DEADLINE;
        while !condition() {
            let blocked = ITEMS
                .iter()
                .take(self.ids.len())
                .find(|item| self.status(item).as_deref() == Some("blocked"));
            assert!(
                blocked.is_none(),
                "{what}: {} is blocked\n{}",
                blocked.map_or("", |item| item.key),
                self.state()
            );
            assert!(
                Instant::now() < end,
                "{what}: not after {DEADLINE:?}\n{}",
                self.state()
            );
            std::thread::sleep(Duration::from_millis(200));
        }
    }

    /// The status of an item in the checkout of the project (`.tmrw/` is not committed).
    pub fn status(&self, item: &Item) -> Option<String> {
        status_in(&std::fs::read_to_string(self.file_of(self.id(item))?).ok()?)
    }

    pub fn pilot(&self) -> String {
        self.said(&self.tmrw(&["pilot", "status"]))
    }

    /// What to look at when a wait fails.
    pub fn state(&self) -> String {
        let statuses: Vec<String> = ITEMS
            .iter()
            .enumerate()
            .map(|(index, item)| {
                let status = self.ids.get(index).and_then(|_| self.status(item));
                format!("{}={status:?}", item.key)
            })
            .collect();
        let daemon =
            std::fs::read_to_string(self.path("home/state/tmrw/daemon.log")).unwrap_or_default();
        let tail: Vec<&str> = daemon.lines().rev().take(60).collect();
        format!(
            "items: {}\npilot: {}\nlog of main:\n{}\nmodel: {:?}\ndaemon:\n{}",
            statuses.join(" "),
            self.pilot(),
            self.git(&["log", "--oneline", "main"]).unwrap_or_default(),
            self.model.seen.lock().unwrap(),
            tail.into_iter().rev().collect::<Vec<_>>().join("\n"),
        )
    }

    pub fn runs(&self, item: &Item) -> usize {
        std::fs::read_to_string(self.path("tmp/runs.log"))
            .unwrap_or_default()
            .lines()
            .filter(|line| *line == item.key)
            .count()
    }
}

fn status_in(text: &str) -> Option<String> {
    text.lines()
        .find_map(|line| line.strip_prefix("status: "))
        .map(str::to_owned)
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = self.tmrw(&["daemon", "stop"]);
        if let Some(mut child) = self.daemon.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        // A failure keeps the machine for a look.
        if std::thread::panicking() {
            self.dir.disable_cleanup(true);
            eprintln!("kept: {}", self.dir.path().display());
        }
    }
}
