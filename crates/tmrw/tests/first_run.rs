//! First launch on a blank machine: the first answer comes fast, a launch from `~` offers the last
//! active project, and a session in `~` never snapshots it. Runs the real `tmrw` binary against a
//! local server that speaks the Messages API.

use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

struct Server {
    url: String,
    arrivals: Arc<Mutex<Vec<Instant>>>,
}

impl Server {
    fn start(replies: Vec<String>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let arrivals = Arc::new(Mutex::new(Vec::new()));
        let seen = arrivals.clone();
        let mut replies = VecDeque::from(replies);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut socket = stream.unwrap();
                read_body(&mut socket);
                seen.lock().unwrap().push(Instant::now());
                let body = replies.pop_front().expect("a reply is queued");
                let head = format!(
                    "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                    body.len()
                );
                socket.write_all(head.as_bytes()).unwrap();
                socket.write_all(body.as_bytes()).unwrap();
            }
        });
        Self { url, arrivals }
    }

    fn first_request(&self) -> Option<Instant> {
        self.arrivals.lock().unwrap().first().copied()
    }
}

fn read_body(socket: &mut std::net::TcpStream) -> Value {
    let mut data = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        let read = socket.read(&mut chunk).unwrap();
        assert!(
            read > 0,
            "connection closed before the request was complete"
        );
        data.extend_from_slice(&chunk[..read]);
        let Some(end) = data.windows(4).position(|window| window == b"\r\n\r\n") else {
            continue;
        };
        let head = String::from_utf8_lossy(&data[..end]).to_lowercase();
        let length = head
            .lines()
            .find_map(|line| line.strip_prefix("content-length:"))
            .map_or(0, |value| value.trim().parse::<usize>().unwrap());
        if data.len() >= end + 4 + length {
            return serde_json::from_slice(&data[end + 4..end + 4 + length]).unwrap();
        }
    }
}

fn sse(events: &[Value]) -> String {
    events
        .iter()
        .map(|event| {
            format!(
                "event: {}\ndata: {event}\n\n",
                event["type"].as_str().unwrap()
            )
        })
        .collect()
}

fn message_start() -> Value {
    json!({
        "type": "message_start",
        "message": {
            "id": "msg_1", "type": "message", "role": "assistant", "model": "test",
            "content": [], "stop_reason": null,
            "usage": { "input_tokens": 1, "output_tokens": 1 },
        },
    })
}

fn tool_use_reply(id: &str, command: &str) -> String {
    let input = json!({ "command": command });
    sse(&[
        message_start(),
        json!({ "type": "content_block_start", "index": 0, "content_block": {
            "type": "tool_use", "id": id, "name": "Bash", "input": {} } }),
        json!({ "type": "content_block_delta", "index": 0, "delta": {
            "type": "input_json_delta",
            "partial_json": input.to_string() } }),
        json!({ "type": "content_block_stop", "index": 0 }),
        json!({ "type": "message_delta",
            "delta": { "stop_reason": "tool_use", "stop_sequence": null },
            "usage": { "output_tokens": 5 } }),
        json!({ "type": "message_stop" }),
    ])
}

fn text_events(text: &str) -> Vec<Value> {
    vec![
        message_start(),
        json!({ "type": "content_block_start", "index": 0,
            "content_block": { "type": "text", "text": "" } }),
        json!({ "type": "content_block_delta", "index": 0,
            "delta": { "type": "text_delta", "text": text } }),
        json!({ "type": "content_block_stop", "index": 0 }),
        json!({ "type": "message_delta",
            "delta": { "stop_reason": "end_turn", "stop_sequence": null },
            "usage": { "output_tokens": 3 } }),
        json!({ "type": "message_stop" }),
    ]
}

fn text_reply(text: &str) -> String {
    sse(&text_events(text))
}
/// The crate folder, or the real home when the checkout itself lies under `/tmp`.
fn base() -> PathBuf {
    let crate_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    if crate_dir.starts_with("/tmp") || crate_dir.starts_with(std::env::temp_dir()) {
        PathBuf::from(std::env::var_os("HOME").expect("HOME is set"))
    } else {
        crate_dir
    }
}

/// A fake home outside `/tmp` and any `target` folder, which the registry leaves out.
struct Env {
    home: tempfile::TempDir,
    server: Server,
}

impl Env {
    fn new(replies: Vec<String>) -> Self {
        let home = tempfile::Builder::new()
            .prefix(".first-run-")
            .tempdir_in(base())
            .unwrap();
        let data = home.path().join("data").join("tmrw");
        std::fs::create_dir_all(&data).unwrap();
        std::fs::write(
            data.join("auth.json"),
            json!({ "anthropic": { "type": "api", "key": "sk-ant-test" } }).to_string(),
        )
        .unwrap();
        for sub in ["config", "run", "work/proj"] {
            std::fs::create_dir_all(home.path().join(sub)).unwrap();
        }
        let status = Command::new("git")
            .args(["init", "-q"])
            .current_dir(home.path().join("work/proj"))
            .status()
            .unwrap();
        assert!(status.success());
        Self {
            home,
            server: Server::start(replies),
        }
    }

    fn home(&self) -> PathBuf {
        self.home.path().canonicalize().unwrap()
    }

    fn data(&self) -> PathBuf {
        self.home().join("data").join("tmrw")
    }

    fn command(&self, dir: &Path) -> Command {
        let home = self.home();
        let mut command = Command::new(env!("CARGO_BIN_EXE_tmrw"));
        command
            .arg("--no-daemon")
            .current_dir(dir)
            .env("HOME", &home)
            .env("XDG_DATA_HOME", home.join("data"))
            .env("XDG_STATE_HOME", home.join("data"))
            .env("XDG_CONFIG_HOME", home.join("config"))
            .env("XDG_RUNTIME_DIR", home.join("run"))
            .env("ANTHROPIC_BASE_URL", &self.server.url)
            .env_remove("CLAUDE_CONFIG_DIR")
            .env_remove("TMRW_WORKSPACE")
            .stdin(Stdio::null());
        command
    }

    /// Runs `tmrw -p hi` in `dir`; returns the output and the delay before the first request.
    fn prompt(&self, dir: &Path) -> (Output, Duration) {
        let start = Instant::now();
        let output = self
            .command(dir)
            .args(["-p", "hi", "--output-format", "json"])
            .output()
            .unwrap();
        let first = self
            .server
            .first_request()
            .expect("the server received a request")
            .duration_since(start);
        (output, first)
    }
}

fn ok(output: &Output) {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn the_first_answer_on_a_blank_machine_comes_within_five_seconds() {
    let env = Env::new(vec![text_reply("pong")]);
    assert!(!env.data().join("journal.db").exists());
    let (output, first) = env.prompt(&env.home().join("work/proj"));
    ok(&output);
    assert!(
        first < Duration::from_secs(5),
        "first request after {first:?}"
    );
    let answer: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(answer["result"], "pong");
}

#[test]
fn a_launch_from_home_offers_the_last_active_project() {
    let env = Env::new(vec![text_reply("pong")]);
    let home = env.home();
    assert!(tmrw::projects::LastProject::instead_of(&home, &env.data(), Some(&home)).is_none());
    let proj = home.join("work/proj");
    let (output, _) = env.prompt(&proj);
    ok(&output);
    let added = env
        .command(&home)
        .args(["project", "add"])
        .arg(&proj)
        .output()
        .unwrap();
    ok(&added);
    let last = tmrw::projects::LastProject::instead_of(&home, &env.data(), Some(&home))
        .expect("the last project is offered");
    assert_eq!(last.shown(), "~/work/proj");
}

#[test]
fn a_session_in_home_snapshots_nothing() {
    let env = Env::new(vec![tool_use_reply("t1", "true"), text_reply("done")]);
    let home = env.home();
    for index in 0..10 {
        let file = std::fs::File::create(home.join(format!("big-{index}.bin"))).unwrap();
        file.set_len(20 * 1024 * 1024).unwrap();
    }
    let start = Instant::now();
    let (output, _) = env.prompt(&home);
    ok(&output);
    assert!(
        start.elapsed() < Duration::from_secs(5),
        "took {:?}",
        start.elapsed()
    );
    let prefix = format!("{}-", home.file_name().unwrap().to_string_lossy());
    assert!(
        shadow_repos(&env.data(), &prefix, 3).is_empty(),
        "a snapshot of ~ was taken"
    );
}

fn shadow_repos(dir: &Path, prefix: &str, depth: usize) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return found;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let hex = name
            .strip_prefix(prefix)
            .filter(|rest| rest.len() == 16 && rest.chars().all(|c| c.is_ascii_hexdigit()));
        if hex.is_some() {
            found.push(entry.path());
        }
        if depth > 1 && entry.path().is_dir() {
            found.extend(shadow_repos(&entry.path(), prefix, depth - 1));
        }
    }
    found
}
