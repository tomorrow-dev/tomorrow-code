//! Kills the real `tmrw` binary with SIGKILL and resumes it with `--continue` against a local
//! server that speaks the Messages API: the request of the resumed run must be valid, and the
//! journal must hold every message once.

use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tmrw_provider::{ContentBlock, Recorded, Role};
use tmrw_store::{INTERRUPTED, Journal};

enum Reply {
    /// A complete SSE answer.
    Sse(String),
    /// The start of an answer, then silence: the process is killed while it streams.
    Stall(String),
    /// A complete SSE answer, after the pause.
    Delayed(Duration, String),
}

struct Server {
    url: String,
    bodies: Arc<Mutex<Vec<Value>>>,
}

impl Server {
    fn start(replies: Vec<Reply>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let bodies = Arc::new(Mutex::new(Vec::new()));
        let seen = bodies.clone();
        let mut replies = VecDeque::from(replies);
        std::thread::spawn(move || {
            // Stalled connections stay open until the test process ends.
            let mut held = Vec::new();
            for stream in listener.incoming() {
                let mut socket = stream.unwrap();
                let body = read_body(&mut socket);
                seen.lock().unwrap().push(body);
                let mut reply = replies.pop_front().expect("a reply is queued");
                if let Reply::Delayed(pause, body) = reply {
                    std::thread::sleep(pause);
                    reply = Reply::Sse(body);
                }
                let (head, reply, stalled) = match reply {
                    Reply::Delayed(..) => unreachable!("slept above"),
                    Reply::Sse(body) => (
                        format!(
                            "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                            body.len()
                        ),
                        body,
                        false,
                    ),
                    Reply::Stall(body) => (
                        "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\n".to_string(),
                        body,
                        true,
                    ),
                };
                socket.write_all(head.as_bytes()).unwrap();
                socket.write_all(reply.as_bytes()).unwrap();
                if stalled {
                    held.push(socket);
                }
            }
        });
        Self { url, bodies }
    }

    fn requests(&self) -> Vec<Value> {
        self.bodies.lock().unwrap().clone()
    }

    fn wait_for_requests(&self, count: usize) {
        wait_until(|| self.requests().len() >= count);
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

fn wait_until(mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while !done() {
        assert!(Instant::now() < deadline, "timed out");
        std::thread::sleep(Duration::from_millis(20));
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

fn tool_use_reply(id: &str, command: &str) -> Reply {
    call_reply(id, "Bash", json!({ "command": command }))
}

fn call_reply(id: &str, tool: &str, input: Value) -> Reply {
    Reply::Sse(sse(&[
        message_start(),
        json!({ "type": "content_block_start", "index": 0, "content_block": {
            "type": "tool_use", "id": id, "name": tool, "input": {} } }),
        json!({ "type": "content_block_delta", "index": 0, "delta": {
            "type": "input_json_delta",
            "partial_json": input.to_string() } }),
        json!({ "type": "content_block_stop", "index": 0 }),
        json!({ "type": "message_delta",
            "delta": { "stop_reason": "tool_use", "stop_sequence": null },
            "usage": { "output_tokens": 5 } }),
        json!({ "type": "message_stop" }),
    ]))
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

fn delayed(pause: Duration, reply: Reply) -> Reply {
    match reply {
        Reply::Sse(body) => Reply::Delayed(pause, body),
        other => other,
    }
}

fn text_reply(text: &str) -> Reply {
    Reply::Sse(sse(&text_events(text)))
}

struct Env {
    dir: tempfile::TempDir,
    server: Server,
    /// The directory the runs start in: `work`, or `home` for the user's home folder.
    cwd: &'static str,
}

impl Env {
    fn new(replies: Vec<Reply>) -> Self {
        Self::with(|_| replies)
    }

    /// An environment whose replies name paths of its work directory.
    fn with(replies: impl FnOnce(&std::path::Path) -> Vec<Reply>) -> Self {
        Self::in_dir("work", replies)
    }

    /// An environment whose runs start in the home folder, the replies naming paths of it.
    fn home(replies: impl FnOnce(&std::path::Path) -> Vec<Reply>) -> Self {
        Self::in_dir("home", replies)
    }

    fn in_dir(cwd: &'static str, replies: impl FnOnce(&std::path::Path) -> Vec<Reply>) -> Self {
        let dir = tempfile::tempdir().unwrap();
        for sub in ["work", "home"] {
            std::fs::create_dir(dir.path().join(sub)).unwrap();
        }
        let auth = dir.path().join("data").join("tmrw").join("auth.json");
        std::fs::create_dir_all(auth.parent().unwrap()).unwrap();
        std::fs::write(
            &auth,
            json!({ "anthropic": { "type": "api", "key": "sk-ant-test" } }).to_string(),
        )
        .unwrap();
        let start = dir.path().join(cwd).canonicalize().unwrap();
        Self {
            server: Server::start(replies(&start)),
            dir,
            cwd,
        }
    }

    fn work(&self) -> PathBuf {
        self.dir.path().join(self.cwd).canonicalize().unwrap()
    }

    fn journal(&self) -> Journal {
        Journal::open(self.dir.path().join("data").join("tmrw").join("journal.db")).unwrap()
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_tmrw"));
        command
            .arg("-p")
            .args(args)
            .current_dir(self.work())
            .env("XDG_DATA_HOME", self.dir.path().join("data"))
            .env("XDG_STATE_HOME", self.dir.path().join("data"))
            .env("HOME", self.dir.path().join("home"))
            .env("ANTHROPIC_BASE_URL", &self.server.url)
            .env_remove("CLAUDE_CONFIG_DIR")
            // A level chosen: the table of the kinds of step would tell its effort to a resumed
            // run in a system message of its own.
            .env("CLAUDE_CODE_EFFORT_LEVEL", "medium")
            .stdin(Stdio::null());
        command
    }

    /// Starts a run that never exits by itself and returns it, silent so that the tool it leaves
    /// behind cannot hold its pipes open.
    fn spawn(&self, args: &[&str]) -> Child {
        self.command(args)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap()
    }

    /// Runs to the end and returns the parsed `--output-format json` result.
    fn run(&self, args: &[&str]) -> Value {
        let output = self
            .command(args)
            .args(["--output-format", "json"])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        serde_json::from_slice(&output.stdout).unwrap()
    }

    fn session(&self) -> String {
        self.journal()
            .latest_session(&self.work().to_string_lossy())
            .unwrap()
            .expect("the run journaled a session")
    }
}

/// SIGKILL: nothing in the process gets to run again.
fn kill(mut child: Child) {
    assert!(child.try_wait().unwrap().is_none(), "the run ended early");
    child.kill().unwrap();
    child.wait().unwrap();
}

/// The request messages without the cache markers, which move to the newest block.
fn plain(messages: &[Value]) -> Vec<Value> {
    fn strip(value: &mut Value) {
        match value {
            Value::Object(map) => {
                map.remove("cache_control");
                map.values_mut().for_each(strip);
            }
            Value::Array(items) => items.iter_mut().for_each(strip),
            _ => {}
        }
    }
    let mut messages = messages.to_vec();
    messages.iter_mut().for_each(strip);
    messages
}

fn roles(messages: &[Value]) -> Vec<&str> {
    messages
        .iter()
        .map(|message| message["role"].as_str().unwrap())
        .collect()
}

/// A journal row, read as a message.
fn parsed(row: &tmrw_core::JournaledMessage) -> tmrw_provider::Message {
    Recorded::parse(row.role, row.json.clone())
        .unwrap()
        .into_message()
}

fn count(journal: &Journal, session: &str, wanted: impl Fn(&ContentBlock) -> bool) -> usize {
    journal
        .messages(session)
        .unwrap()
        .iter()
        .flat_map(|row| parsed(row).content)
        .filter(|block| wanted(block))
        .count()
}

#[test]
fn a_run_killed_during_a_tool_call_resumes_with_an_interrupted_result() {
    let env = Env::new(vec![
        tool_use_reply("toolu_killed", "sleep 20"),
        text_reply("Resumed."),
        text_reply("Resumed twice."),
    ]);
    let args = ["start the wait", "--allowedTools", "Bash"];
    let child = env.spawn(&args);
    env.server.wait_for_requests(1);
    // The tool call is journaled before the tool starts; give the shell time to start.
    wait_until(|| {
        env.journal()
            .latest_session(&env.work().to_string_lossy())
            .unwrap()
            // The context, the prompt, the names of the deferred tools and the call.
            .is_some_and(|session| env.journal().messages(&session).unwrap().len() == 4)
    });
    std::thread::sleep(Duration::from_millis(500));
    kill(child);
    let session = env.session();

    let resumed = env.run(&["carry on", "--continue"]);
    assert_eq!(resumed["result"], "Resumed.");
    assert_eq!(resumed["session_id"], session.as_str());

    let second = &env.server.requests()[1];
    let messages = second["messages"].as_array().unwrap();
    // The names of the deferred tools follow the first prompt, as a system message.
    assert_eq!(roles(messages), ["user", "system", "assistant", "user"]);
    let tool_use = &messages[2]["content"][0];
    assert_eq!(tool_use["type"], "tool_use");
    assert_eq!(tool_use["id"], "toolu_killed");
    let answer = messages[3]["content"].as_array().unwrap();
    assert_eq!(answer.len(), 2, "{answer:?}");
    assert_eq!(answer[0]["type"], "tool_result");
    assert_eq!(answer[0]["tool_use_id"], "toolu_killed");
    assert_eq!(answer[0]["is_error"], true);
    assert!(answer[0]["content"].to_string().contains(INTERRUPTED));
    assert_eq!(answer[1]["text"], "carry on");
    assert_eq!(
        second.to_string().matches("toolu_killed").count(),
        2,
        "one tool_use and one tool_result"
    );

    // Another resume: the earlier prefix is the same, byte for byte, as far as the cache sees it.
    let again = env.run(&["and again", "--continue"]);
    assert_eq!(again["result"], "Resumed twice.");
    let requests = env.server.requests();
    let third = requests[2]["messages"].as_array().unwrap();
    assert_eq!(
        roles(third),
        ["user", "system", "assistant", "user", "assistant", "user"]
    );
    assert_eq!(plain(&third[..4]), plain(messages));

    // The journal kept what happened, once: no repair rewrote it, no message is doubled.
    let journal = env.journal();
    assert_eq!(journal.messages(&session).unwrap().len(), 8);
    assert_eq!(
        count(&journal, &session, |block| matches!(
            block,
            ContentBlock::ToolUse { .. }
        )),
        1
    );
    assert_eq!(
        count(&journal, &session, |block| matches!(
            block,
            ContentBlock::ToolResult { .. }
        )),
        0
    );
    let prompts = journal
        .messages(&session)
        .unwrap()
        .into_iter()
        .filter(|row| row.role == Role::User)
        .map(|row| match &parsed(&row).content[0] {
            ContentBlock::Text { text, .. } => text.clone(),
            other => panic!("{other:?}"),
        })
        .collect::<Vec<_>>();
    assert!(
        prompts[0].starts_with("<system-reminder>"),
        "the context opens it"
    );
    assert_eq!(prompts[1..], ["start the wait", "carry on", "and again"]);
}

#[test]
fn a_run_killed_while_the_answer_streams_keeps_its_prompt_and_resumes_cleanly() {
    let partial = sse(&text_events("Half an ans")[..3]);
    let env = Env::new(vec![Reply::Stall(partial), text_reply("Back.")]);
    let child = env.spawn(&["first question"]);
    env.server.wait_for_requests(1);
    // The prompt is journaled before the model call, so the kill cannot lose it.
    wait_until(|| {
        env.journal()
            .latest_session(&env.work().to_string_lossy())
            .unwrap()
            .is_some()
    });
    std::thread::sleep(Duration::from_millis(300));
    kill(child);
    let session = env.session();
    assert_eq!(
        env.journal().messages(&session).unwrap().len(),
        3,
        "the context, the prompt and the names of the deferred tools; the partial answer is not \
         journaled"
    );

    let resumed = env.run(&["are you there", "--continue"]);
    assert_eq!(resumed["result"], "Back.");

    let sent = env.server.requests()[1]["messages"]
        .as_array()
        .unwrap()
        .clone();
    // The names of the deferred tools were journaled after the first prompt, as a system message;
    // the API takes one only before an answer or at the end, so the check of the request moves it
    // after the new prompt, which joins the first.
    assert_eq!(roles(&sent), ["user", "system"]);
    assert!(
        sent[1]
            .to_string()
            .contains("deferred tools are now available"),
        "{}",
        sent[1]
    );
    let texts = sent[0]["content"]
        .as_array()
        .unwrap()
        .iter()
        .map(|block| block["text"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert!(
        texts[0].starts_with("<system-reminder>") && texts[0].contains("# Memory"),
        "the context opens it"
    );
    assert!(
        texts[1].contains("Primary working directory"),
        "then the environment"
    );
    assert_eq!(texts[2..], ["first question", "are you there"]);
}

#[test]
fn a_run_killed_during_a_subagent_keeps_its_transcript_and_no_end_for_it() {
    let env = Env::new(vec![
        call_reply(
            "toolu_task",
            "Task",
            json!({
                "description": "wait a while",
                "prompt": "wait for it",
                "subagent_type": "general-purpose",
                "run_in_background": false,
            }),
        ),
        tool_use_reply("toolu_sub", "sleep 20"),
        text_reply("Resumed."),
    ]);
    let child = env.spawn(&["delegate the wait", "--allowedTools", "Task,Bash"]);
    env.server.wait_for_requests(2);
    // The subagent's call is journaled before its tool starts.
    let kid = || {
        let journal = env.journal();
        let session = journal
            .latest_session(&env.work().to_string_lossy())
            .unwrap()?;
        journal.children(&session).unwrap().pop()
    };
    wait_until(|| {
        kid().is_some_and(|kid| {
            count(&env.journal(), &kid, |block| {
                matches!(block, ContentBlock::ToolUse { .. })
            }) == 1
        })
    });
    std::thread::sleep(Duration::from_millis(500));
    kill(child);
    let session = env.session();
    let kid = kid().unwrap();
    let journal = env.journal();
    let prompts = journal
        .messages(&kid)
        .unwrap()
        .iter()
        .flat_map(|row| parsed(row).content)
        .filter_map(|block| match block {
            ContentBlock::Text { text, .. } => Some(text),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert!(
        prompts.iter().any(|text| text == "wait for it"),
        "{prompts:?}"
    );
    assert_eq!(
        journal.subagent_end(&kid).unwrap(),
        None,
        "killed with the process"
    );

    let resumed = env.run(&["carry on", "--continue"]);
    assert_eq!(resumed["result"], "Resumed.");
    assert_eq!(resumed["session_id"], session.as_str());
    let resumed_with = env.server.requests()[2]["messages"].to_string();
    assert!(resumed_with.contains("toolu_task"), "{resumed_with}");
    assert!(
        !resumed_with.contains("toolu_sub"),
        "the subagent's own calls stay its own"
    );
    assert_eq!(env.journal().subagent_end(&kid).unwrap(), None);
}

/// A run that reads `stream-json` on stdin, with the files snapshotted for `rewind_files`.
struct Streamed {
    child: Child,
    stdin: Option<std::process::ChildStdin>,
    lines: std::sync::mpsc::Receiver<Value>,
    stderr: PathBuf,
}

impl Streamed {
    fn start(env: &Env, args: &[&str]) -> Self {
        let mut child = env
            .command(&[
                "--input-format",
                "stream-json",
                "--output-format",
                "stream-json",
                "--verbose",
            ])
            .args(args)
            .env("CLAUDE_CODE_ENABLE_SDK_FILE_CHECKPOINTING", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(std::fs::File::create(env.dir.path().join("stderr")).unwrap())
            .spawn()
            .unwrap();
        let stdout = child.stdout.take().unwrap();
        let (sender, lines) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            use std::io::BufRead;
            for line in std::io::BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                if let Ok(value) = serde_json::from_str(&line) {
                    let _ = sender.send(value);
                }
            }
        });
        Self {
            stdin: child.stdin.take(),
            child,
            lines,
            stderr: env.dir.path().join("stderr"),
        }
    }

    fn send(&mut self, line: Value) {
        let stdin = self.stdin.as_mut().unwrap();
        writeln!(stdin, "{line}").unwrap();
        stdin.flush().unwrap();
    }

    /// The first line of stdout `wanted` takes, the ones before it skipped.
    fn until(&self, wanted: impl Fn(&Value) -> bool) -> Value {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let line = self.lines.recv_timeout(left).unwrap_or_else(|_| {
                panic!(
                    "no such line; stderr: {}",
                    std::fs::read_to_string(&self.stderr).unwrap()
                )
            });
            if wanted(&line) {
                return line;
            }
        }
    }

    fn finish(mut self) {
        drop(self.stdin.take());
        assert!(self.child.wait().unwrap().success());
    }
}

#[test]
fn a_resumed_interrupted_session_rewinds_the_files_and_keeps_its_history() {
    let env = Env::with(|work| {
        vec![
            tool_use_reply("toolu_killed", "sleep 20"),
            call_reply(
                "toolu_write",
                "Write",
                json!({ "file_path": work.join("created.txt"), "content": "created\n" }),
            ),
            tool_use_reply("toolu_edit", "printf 'after\\n' > kept.txt"),
            text_reply("Done."),
        ]
    });
    std::fs::write(env.work().join("kept.txt"), "before\n").unwrap();
    let child = env.spawn(&["start the wait", "--allowedTools", "Bash"]);
    env.server.wait_for_requests(1);
    wait_until(|| {
        env.journal()
            .latest_session(&env.work().to_string_lossy())
            .unwrap()
            .is_some_and(|session| env.journal().messages(&session).unwrap().len() == 4)
    });
    std::thread::sleep(Duration::from_millis(500));
    kill(child);
    let session = env.session();

    let created = env.work().join("created.txt");
    let mut run = Streamed::start(
        &env,
        &[
            "--continue",
            "--allowedTools",
            "Bash,Write",
            "--permission-mode",
            "acceptEdits",
        ],
    );
    run.send(json!({
        "type": "user", "uuid": "msg-change",
        "message": { "role": "user", "content": "change the files" },
    }));
    let result = run.until(|line| line["type"] == "result");
    assert_eq!(result["result"], "Done.", "{result}");
    assert!(
        result["duration_ms"].as_u64().unwrap() < 5000,
        "no snapshot holds a tool for long: {result}"
    );
    assert_eq!(result["session_id"], session.as_str());
    assert_eq!(
        std::fs::read_to_string(env.work().join("kept.txt")).unwrap(),
        "after\n"
    );
    assert!(created.exists());
    let before = env.journal().messages(&session).unwrap().len();

    let started = Instant::now();
    run.send(json!({
        "type": "control_request", "request_id": "rewind-1",
        "request": { "subtype": "rewind_files", "user_message_id": "msg-change" },
    }));
    let answer = run.until(|line| line["response"]["request_id"] == "rewind-1");
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "the rewind never blocks"
    );
    assert_eq!(answer["response"]["subtype"], "success", "{answer}");
    assert_eq!(
        answer["response"]["response"]["canRewind"], true,
        "{answer}"
    );
    run.finish();

    assert_eq!(
        std::fs::read_to_string(env.work().join("kept.txt")).unwrap(),
        "before\n",
        "the file changed by the tool is put back"
    );
    assert!(!created.exists(), "the file the tool created is gone");
    // The files go back, the conversation stays: every message of both runs is still journaled.
    let journal = env.journal();
    assert_eq!(journal.messages(&session).unwrap().len(), before);
    let ids = journal
        .messages(&session)
        .unwrap()
        .iter()
        .flat_map(|row| parsed(row).content)
        .filter_map(|block| match block {
            ContentBlock::ToolUse { id, .. } => Some(id),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(ids, ["toolu_killed", "toolu_write", "toolu_edit"]);
}

#[test]
fn a_rewind_keeps_what_the_person_changed_during_the_turn() {
    let env = Env::with(|work| {
        vec![
            call_reply(
                "toolu_write",
                "Write",
                json!({ "file_path": work.join("agent.txt"), "content": "agent\n" }),
            ),
            delayed(
                Duration::from_secs(2),
                tool_use_reply("toolu_bash", "printf x > bash.txt"),
            ),
            text_reply("Done."),
        ]
    });
    let work = env.work();
    std::fs::write(work.join("notes.txt"), "mine\n").unwrap();
    let mut run = Streamed::start(
        &env,
        &[
            "--allowedTools",
            "Bash,Write",
            "--permission-mode",
            "acceptEdits",
        ],
    );
    run.send(json!({
        "type": "user", "uuid": "msg-turn",
        "message": { "role": "user", "content": "change the files" },
    }));
    env.server.wait_for_requests(2);
    std::fs::write(work.join("notes.txt"), "edited-by-me\n").unwrap();
    std::fs::write(work.join("user-new.txt"), "new\n").unwrap();
    let result = run.until(|line| line["type"] == "result");
    assert_eq!(result["result"], "Done.", "{result}");

    run.send(json!({
        "type": "control_request", "request_id": "rewind-1",
        "request": { "subtype": "rewind_files", "user_message_id": "msg-turn" },
    }));
    let answer = run.until(|line| line["response"]["request_id"] == "rewind-1");
    run.finish();

    let names = |key: &str| {
        let mut names = answer["response"]["response"][key]
            .as_array()
            .unwrap_or_else(|| panic!("{key}: {answer}"))
            .iter()
            .map(|value| value.as_str().unwrap().to_owned())
            .collect::<Vec<_>>();
        names.sort();
        names
    };
    assert_eq!(names("filesChanged"), ["agent.txt", "bash.txt"], "{answer}");
    assert_eq!(
        names("filesKept"),
        ["notes.txt", "user-new.txt"],
        "{answer}"
    );
    assert_eq!(
        std::fs::read_to_string(work.join("notes.txt")).unwrap(),
        "edited-by-me\n"
    );
    assert!(work.join("user-new.txt").exists());
    assert!(!work.join("agent.txt").exists());
    assert!(!work.join("bash.txt").exists());
}

#[test]
fn a_fork_keeps_the_history_and_leaves_the_resumed_session_as_it_was() {
    let env = Env::new(vec![
        tool_use_reply("toolu_edit", "printf 'changed\\n' > file.txt"),
        text_reply("Changed."),
        text_reply("Forked."),
        text_reply("Original."),
    ]);
    let first = env.run(&[
        "change the file",
        "--allowedTools",
        "Bash",
        "--permission-mode",
        "acceptEdits",
    ]);
    assert_eq!(first["result"], "Changed.");
    let told = env.server.requests()[1]["messages"].to_string();
    let session = first["session_id"].as_str().unwrap().to_owned();
    let journaled = env.journal().messages(&session).unwrap().len();

    let fork = env.run(&["in the branch", "--resume", &session, "--fork-session"]);
    assert_eq!(fork["result"], "Forked.");
    let branch = fork["session_id"].as_str().unwrap().to_owned();
    assert_ne!(branch, session, "the branch has an id of its own");
    let forked = env.server.requests()[2]["messages"].to_string();
    assert!(forked.contains("toolu_edit"), "{forked}");
    assert!(forked.contains("change the file") && forked.contains("in the branch"));

    let journal = env.journal();
    assert_eq!(
        journal.forked_from(&branch).unwrap().as_deref(),
        Some(session.as_str())
    );
    assert_eq!(
        journal.messages(&session).unwrap().len(),
        journaled,
        "the branch writes nothing into the session it came from"
    );
    assert_eq!(
        std::fs::read_to_string(env.work().join("file.txt")).unwrap_or_default(),
        "changed\n",
        "a fork leaves the files alone; the tool was told {told}"
    );

    let back = env.run(&["in the original", "--resume", &session]);
    assert_eq!(back["result"], "Original.");
    assert_eq!(back["session_id"], session.as_str());
    let original = env.server.requests()[3]["messages"].to_string();
    assert!(original.contains("toolu_edit") && original.contains("in the original"));
    assert!(
        !original.contains("in the branch"),
        "the branch stays out of the original"
    );
}

#[test]
fn a_session_in_the_home_folder_says_the_files_cannot_be_rewound() {
    let env = Env::home(|home| {
        vec![
            call_reply(
                "toolu_write",
                "Write",
                json!({ "file_path": home.join("written.txt"), "content": "written\n" }),
            ),
            text_reply("Done."),
        ]
    });
    let mut run = Streamed::start(
        &env,
        &[
            "--allowedTools",
            "Write",
            "--permission-mode",
            "acceptEdits",
        ],
    );
    run.send(json!({
        "type": "user", "uuid": "msg-write",
        "message": { "role": "user", "content": "write the file" },
    }));
    let result = run.until(|line| line["type"] == "result");
    assert_eq!(result["result"], "Done.", "{result}");

    let started = Instant::now();
    run.send(json!({
        "type": "control_request", "request_id": "rewind-1",
        "request": { "subtype": "rewind_files", "user_message_id": "msg-write" },
    }));
    let answer = run.until(|line| line["response"]["request_id"] == "rewind-1");
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "the answer never blocks"
    );
    let body = &answer["response"]["response"];
    assert_eq!(body["canRewind"], false, "{answer}");
    assert!(
        body["error"]
            .as_str()
            .unwrap_or_default()
            .contains("home directory"),
        "{answer}"
    );
    run.finish();
    assert!(env.work().join("written.txt").exists());
}
