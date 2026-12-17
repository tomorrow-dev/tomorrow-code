//! A scripted Chat Completions model any daemon test can plug in: it listens on 127.0.0.1:0,
//! asks the script of the test for each reply and keeps a journal of what it was asked.
#![allow(dead_code, reason = "each test binary uses its part of the model")]

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

/// One request to the model, as a script needs to read it.
#[derive(Clone, Debug)]
pub struct Seen {
    body: Value,
    index: usize,
}

impl Seen {
    pub fn messages(&self) -> Vec<Value> {
        self.body["messages"]
            .as_array()
            .cloned()
            .unwrap_or_default()
    }

    /// The names of the tools offered to the model.
    pub fn tool_names(&self) -> Vec<String> {
        self.body["tools"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|tool| tool["function"]["name"].as_str().map(str::to_owned))
            .collect()
    }

    pub fn offers(&self, tool: &str) -> bool {
        self.tool_names().iter().any(|name| name == tool)
    }

    /// The `properties` of a tool offered to the model, when it is.
    pub fn tool_properties(&self, tool: &str) -> Option<Value> {
        self.body["tools"]
            .as_array()?
            .iter()
            .find(|candidate| candidate["function"]["name"] == tool)
            .map(|found| found["function"]["parameters"]["properties"].clone())
    }

    pub fn has_assistant_turn(&self) -> bool {
        self.messages()
            .iter()
            .any(|message| message["role"] == "assistant")
    }

    pub fn first_user_text(&self) -> String {
        self.messages()
            .iter()
            .find(|message| message["role"] == "user")
            .map(|message| text_of(&message["content"]))
            .unwrap_or_default()
    }

    /// The text of every message, joined.
    pub fn everything(&self) -> String {
        self.messages()
            .iter()
            .map(|message| text_of(&message["content"]))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// What the last tool answered, when the request follows a tool call.
    pub fn last_tool_text(&self) -> Option<String> {
        self.messages()
            .last()
            .filter(|message| message["role"] == "tool")
            .map(|message| text_of(&message["content"]))
    }

    /// How many requests the model had seen before this one.
    pub fn earlier_requests(&self) -> usize {
        self.index
    }
}

/// What the model answers.
pub enum Reply {
    Say(String),
    Tools(Vec<(String, Value)>),
    /// The connection is closed without an answer.
    Drop,
}

impl Reply {
    pub fn say(text: impl Into<String>) -> Self {
        Self::Say(text.into())
    }

    pub fn tool(name: &str, args: Value) -> Self {
        Self::Tools(vec![(name.to_owned(), args)])
    }

    pub fn tools(calls: Vec<(String, Value)>) -> Self {
        Self::Tools(calls)
    }

    pub fn drop() -> Self {
        Self::Drop
    }
}

/// The part of a test that decides what the model says.
pub trait Script: Send + Sync + 'static {
    fn answer(&self, request: &Seen) -> Reply;
}

pub struct FakeModel {
    url: String,
    seen: Arc<Mutex<Vec<Seen>>>,
}

impl FakeModel {
    pub fn start(script: impl Script) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v1", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        let script = Arc::new(script);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut socket) = stream else { continue };
                let log = log.clone();
                let script = script.clone();
                std::thread::spawn(move || {
                    let Some(body) = read_request(&mut socket) else {
                        return;
                    };
                    let request = {
                        let mut journal = log.lock().unwrap();
                        let request = Seen {
                            body,
                            index: journal.len(),
                        };
                        journal.push(request.clone());
                        request
                    };
                    let reply = match script.answer(&request) {
                        Reply::Drop => return,
                        Reply::Say(text) => say(&text),
                        Reply::Tools(calls) => tool_calls(&calls),
                    };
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

    pub fn url(&self) -> &str {
        &self.url
    }

    pub fn requests(&self) -> Vec<Seen> {
        self.seen.lock().unwrap().clone()
    }

    /// The `endpoints` entry of a config that points the daemon at this model.
    pub fn endpoint_config(&self) -> Value {
        json!({ "fake": { "base_url": self.url, "models": ["claude-sonnet-5-5", "claude-opus-5-5"] } })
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

pub fn text_of(content: &Value) -> String {
    match content {
        Value::String(text) => text.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter_map(|part| part["text"].as_str())
            .collect(),
        _ => String::new(),
    }
}

fn chunk(delta: Value, finish: Option<&str>) -> Value {
    json!({
        "id": "mock", "object": "chat.completion.chunk", "model": "m",
        "choices": [{ "index": 0, "delta": delta, "finish_reason": finish }],
    })
}

fn stream(mut chunks: Vec<Value>) -> String {
    chunks.push(json!({
        "id": "mock", "object": "chat.completion.chunk", "model": "m", "choices": [],
        "usage": { "prompt_tokens": 100, "completion_tokens": 20, "total_tokens": 120 },
    }));
    let mut out: String = chunks
        .iter()
        .map(|chunk| format!("data: {chunk}\n\n"))
        .collect();
    out.push_str("data: [DONE]\n\n");
    out
}

fn tool_calls(calls: &[(String, Value)]) -> String {
    let listed: Vec<Value> = calls
        .iter()
        .enumerate()
        .map(|(index, (name, arguments))| {
            json!({
                "index": index, "id": format!("call_{index}"), "type": "function",
                "function": { "name": name, "arguments": arguments.to_string() },
            })
        })
        .collect();
    stream(vec![
        chunk(json!({ "role": "assistant", "tool_calls": listed }), None),
        chunk(json!({}), Some("tool_calls")),
    ])
}

fn say(text: &str) -> String {
    stream(vec![
        chunk(json!({ "role": "assistant", "content": text }), None),
        chunk(json!({}), Some("stop")),
    ])
}
