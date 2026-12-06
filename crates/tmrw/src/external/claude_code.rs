//! Claude Code's sessions: one `.jsonl` file per session under `projects/<folder>/`. A pass
//! looks at the length of each file and reads only the lines added since the last one.

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde_json::{Value, json};

use super::{ExternalSession, KEPT, Source, Tool, Turn, short};

/// The most bytes of messages a session taken whole may weigh.
const WHOLE: usize = 2_000_000;

/// The tools whose input names a file they change.
const EDITS: [&str; 4] = ["Edit", "MultiEdit", "Write", "NotebookEdit"];

/// What one file said so far, and where its reading stopped.
struct Reading {
    /// The bytes read, up to the end of the last whole line.
    offset: u64,
    session: ExternalSession,
    named: Option<String>,
    first_prompt: Option<String>,
    last_reply: Option<String>,
}

pub struct ClaudeCode {
    root: PathBuf,
    files: HashMap<PathBuf, Reading>,
}

impl ClaudeCode {
    /// The reader of the sessions under `root` (`~/.claude/projects`).
    pub fn new(root: &Path) -> Self {
        Self {
            root: root.to_owned(),
            files: HashMap::new(),
        }
    }

    /// The files of the sessions, with their length and modification time, the most recent first.
    fn listed(&self) -> Vec<(PathBuf, u64, i64)> {
        let mut files = Vec::new();
        let Ok(folders) = std::fs::read_dir(&self.root) else {
            return files;
        };
        for folder in folders.flatten() {
            let Ok(entries) = std::fs::read_dir(folder.path()) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().is_none_or(|ext| ext != "jsonl") {
                    continue;
                }
                let Ok(meta) = entry.metadata() else {
                    continue;
                };
                let modified = meta
                    .modified()
                    .ok()
                    .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                    .map_or(0, |elapsed| i64::try_from(elapsed.as_millis()).unwrap_or(0));
                files.push((path, meta.len(), modified));
            }
        }
        files.sort_by_key(|(_, _, modified)| std::cmp::Reverse(*modified));
        files.truncate(KEPT);
        files
    }

    fn path_of(&self, id: &str) -> Result<PathBuf, String> {
        self.files
            .iter()
            .find(|(_, read)| read.session.id == id)
            .map(|(path, _)| path.clone())
            .ok_or_else(|| format!("no session {id} of Claude Code"))
    }

    /// The lines of the conversation of the file: the user's and the assistant's, out of side
    /// chains and meta lines.
    fn lines(path: &Path) -> Result<Vec<Value>, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        Ok(text
            .lines()
            .filter_map(|line| serde_json::from_str::<Value>(line).ok())
            .filter(|line| matches!(line["type"].as_str(), Some("user" | "assistant")))
            .filter(|line| line["isSidechain"] != true && line["isMeta"] != true)
            .collect())
    }
}

impl Reading {
    fn new(path: &Path) -> Self {
        let id = path
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_default();
        Self {
            offset: 0,
            session: ExternalSession {
                tool: Tool::ClaudeCode,
                id,
                title: String::new(),
                cwd: String::new(),
                project: None,
                updated_ms: 0,
                messages: 0,
                last_prompt: String::new(),
            },
            named: None,
            first_prompt: None,
            last_reply: None,
        }
    }

    /// Reads the lines added since `offset`.
    fn advance(&mut self, path: &Path, len: u64, modified: i64) {
        self.session.updated_ms = modified;
        if len < self.offset {
            *self = Self::new(path);
            self.session.updated_ms = modified;
        }
        if len == self.offset {
            return;
        }
        let Ok(mut file) = File::open(path) else {
            return;
        };
        let mut bytes = Vec::new();
        if file.seek(SeekFrom::Start(self.offset)).is_err()
            || file
                .take(len - self.offset)
                .read_to_end(&mut bytes)
                .is_err()
        {
            return;
        }
        let Some(end) = bytes.iter().rposition(|byte| *byte == b'\n') else {
            return;
        };
        for line in bytes[..end].split(|byte| *byte == b'\n') {
            if let Ok(line) = serde_json::from_slice::<Value>(line) {
                self.take(&line);
            }
        }
        self.offset += end as u64 + 1;
        self.session.title = self
            .named
            .clone()
            .or_else(|| self.first_prompt.clone())
            .unwrap_or_else(|| self.session.id.clone());
    }

    fn take(&mut self, line: &Value) {
        match line["type"].as_str() {
            Some("custom-title") => {
                self.named = line["customTitle"].as_str().map(short);
            }
            Some("ai-title") if self.named.is_none() => {
                self.named = line["aiTitle"].as_str().map(short);
            }
            Some("summary") if self.named.is_none() => {
                self.named = line["summary"].as_str().map(short);
            }
            Some(kind @ ("user" | "assistant")) => {
                if line["isSidechain"] == true || line["isMeta"] == true {
                    return;
                }
                if self.session.cwd.is_empty() {
                    if let Some(cwd) = line["cwd"].as_str() {
                        cwd.clone_into(&mut self.session.cwd);
                    }
                }
                if kind == "assistant" {
                    let id = line["message"]["id"].as_str().map(str::to_owned);
                    if id.is_none() || id != self.last_reply {
                        self.session.messages += 1;
                    }
                    self.last_reply = id;
                    return;
                }
                if let Some(prompt) = prompt(&line["message"]["content"]) {
                    self.session.messages += 1;
                    self.session.last_prompt = short(&prompt);
                    if self.first_prompt.is_none() {
                        self.first_prompt = Some(short(&prompt));
                    }
                }
            }
            _ => {}
        }
    }
}

/// The text a person typed, out of tool results and command markup.
fn prompt(content: &Value) -> Option<String> {
    let text = match content {
        Value::String(text) => text.clone(),
        Value::Array(blocks) => blocks
            .iter()
            .filter(|block| block["type"] == "text")
            .filter_map(|block| block["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        _ => return None,
    };
    let text = text.trim();
    (!text.is_empty() && !text.starts_with('<')).then(|| text.to_owned())
}

impl Source for ClaudeCode {
    fn tool(&self) -> Tool {
        Tool::ClaudeCode
    }

    fn watched(&self) -> (PathBuf, bool) {
        (self.root.clone(), true)
    }

    fn refresh(&mut self) {
        let listed = self.listed();
        self.files
            .retain(|path, _| listed.iter().any(|(listed, _, _)| listed == path));
        for (path, len, modified) in listed {
            self.files
                .entry(path.clone())
                .or_insert_with(|| Reading::new(&path))
                .advance(&path, len, modified);
        }
    }

    fn sessions(&self) -> Vec<&ExternalSession> {
        self.files
            .values()
            .map(|read| &read.session)
            .filter(|session| session.messages > 0)
            .collect()
    }

    fn thread(&self, id: &str) -> Result<Vec<Turn>, String> {
        let mut turns = Vec::new();
        for line in Self::lines(&self.path_of(id)?)? {
            let content = &line["message"]["content"];
            if line["type"] == "user" {
                if let Some(text) = prompt(content) {
                    Turn::push(&mut turns, false, &text, Vec::new());
                }
                continue;
            }
            let mut text = Vec::new();
            let mut files = Vec::new();
            for block in content.as_array().into_iter().flatten() {
                match block["type"].as_str() {
                    Some("text") => text.extend(block["text"].as_str()),
                    Some("tool_use")
                        if EDITS.contains(&block["name"].as_str().unwrap_or_default()) =>
                    {
                        let input = &block["input"];
                        files.extend(
                            input["file_path"]
                                .as_str()
                                .or_else(|| input["notebook_path"].as_str())
                                .map(str::to_owned),
                        );
                    }
                    _ => {}
                }
            }
            Turn::push(&mut turns, true, &text.join("\n"), files);
        }
        Ok(turns)
    }

    fn transcript(&self, id: &str) -> Result<Vec<(String, String)>, String> {
        let mut messages: Vec<(String, Vec<Value>)> = Vec::new();
        for line in Self::lines(&self.path_of(id)?)? {
            let role = line["type"].as_str().unwrap_or_default().to_owned();
            let blocks: Vec<Value> = match &line["message"]["content"] {
                Value::String(text) => vec![json!({"type": "text", "text": text})],
                Value::Array(blocks) => blocks
                    .iter()
                    .filter(|block| {
                        matches!(
                            block["type"].as_str(),
                            Some("text" | "tool_use" | "tool_result")
                        )
                    })
                    .cloned()
                    .collect(),
                _ => Vec::new(),
            };
            if blocks.is_empty() {
                continue;
            }
            match messages.last_mut() {
                Some((last, held)) if *last == role => held.extend(blocks),
                _ => messages.push((role, blocks)),
            }
        }
        // It ends on an answer of the assistant that waits for no tool.
        while let Some((role, blocks)) = messages.last() {
            let done =
                role == "assistant" && !blocks.iter().any(|block| block["type"] == "tool_use");
            if done {
                break;
            }
            messages.pop();
        }
        if messages.is_empty() {
            return Err("the session has no finished answer to go on from".to_owned());
        }
        let messages: Vec<(String, String)> = messages
            .into_iter()
            .map(|(role, blocks)| (role, Value::Array(blocks).to_string()))
            .collect();
        let weight: usize = messages.iter().map(|(_, content)| content.len()).sum();
        if weight > WHOLE {
            return Err(format!(
                "the session weighs {} kB, more than {} kB to take whole: take its recap",
                weight / 1000,
                WHOLE / 1000
            ));
        }
        Ok(messages)
    }
}
