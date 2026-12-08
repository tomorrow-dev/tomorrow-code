//! Any program as a source (`tickets.source: cmd:<exe> [args]`): one JSON request on its standard
//! input per invocation, one JSON answer on its standard output. A script, or a bridge to an MCP
//! server, implements the five operations; the protocol is public
//! (`docs/internal/specs/3-tomorrow-fields.md`).
//!
//! | request | answer |
//! |---|---|
//! | `{"op":"list"}` | `{"tickets":[{"ref","title","state","goal"?,"parent"?,"labels"?,"assignee"?,"url"?,"body"?,"delivered_at"?}]}` |
//! | `{"op":"goals"}` | `{"goals":[{"name","due"?}]}` |
//! | `{"op":"create","title","goal","parent"}` | `{"ref"}` |
//! | `{"op":"update","ref","title"?,"state"?,"goal"?,"assignee"?}` | `{}` |
//! | `{"op":"reorder","refs":[…]}` | `{}` |
//!
//! A failure is a non-zero exit, or an answer `{"error":"…"}`.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde_json::{Value, json};
use tokio::io::AsyncWriteExt;

use crate::github::parse_time;
use crate::tracker::untrusted;
use crate::{
    Error, NewTicket, Objective, Snapshot, Ticket, TicketEdit, TicketRef, TicketSource, TicketState,
};

/// How long one invocation may take.
const TIMEOUT: Duration = Duration::from_secs(60);

/// A program that speaks the protocol, run in the folder of the project.
pub struct CommandSource {
    id: String,
    program: String,
    args: Vec<String>,
    dir: PathBuf,
}

impl CommandSource {
    /// The program of `line` (`<exe> [args]`, split on whitespace), run in `dir`.
    pub fn new(line: &str, dir: &Path) -> Self {
        let mut words = line.split_whitespace().map(str::to_owned);
        let program = words.next().unwrap_or_default();
        Self::with_args(program, words.collect(), dir)
    }

    pub fn with_args(program: impl Into<String>, args: Vec<String>, dir: &Path) -> Self {
        let program = program.into();
        let line = std::iter::once(program.as_str())
            .chain(args.iter().map(String::as_str))
            .collect::<Vec<_>>()
            .join(" ");
        Self {
            id: format!("cmd:{line}"),
            program,
            args,
            dir: dir.to_owned(),
        }
    }

    fn fail(&self, message: impl std::fmt::Display) -> Error {
        Error::Tracker(format!("{}: {message}", self.program))
    }

    /// Runs the program once with `request`, and reads its answer.
    async fn call(&self, request: Value) -> Result<Value, Error> {
        let mut child = tokio::process::Command::new(&self.program)
            .args(&self.args)
            .current_dir(&self.dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| self.fail(e))?;
        if let Some(mut stdin) = child.stdin.take() {
            let line = format!("{request}\n");
            // A program that answers without reading the request may close its input first.
            match stdin.write_all(line.as_bytes()).await {
                Err(e) if e.kind() != std::io::ErrorKind::BrokenPipe => return Err(self.fail(e)),
                _ => {}
            }
        }
        let output = tokio::time::timeout(TIMEOUT, child.wait_with_output())
            .await
            .map_err(|_| self.fail("no answer within 60 s"))?
            .map_err(|e| self.fail(e))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let detail: String = stderr.trim().chars().take(300).collect();
            return Err(self.fail(format!("{}: {detail}", output.status)));
        }
        let answer: Value = serde_json::from_slice(&output.stdout)
            .map_err(|e| self.fail(format!("the answer is not JSON: {e}")))?;
        if let Some(error) = answer["error"].as_str() {
            return Err(self.fail(error));
        }
        Ok(answer)
    }

    fn reference(&self, value: &Value) -> Result<TicketRef, Error> {
        value
            .as_str()
            .and_then(TicketRef::parse)
            .ok_or_else(|| self.fail(format!("{value} is not a ticket reference")))
    }
}

/// A ticket of a `list` answer.
fn ticket(json: &Value) -> Option<Ticket> {
    let text = |key: &str| json[key].as_str().map(str::to_owned);
    let reference = TicketRef::parse(json["ref"].as_str()?)?;
    let state = TicketState::parse(json["state"].as_str().unwrap_or("todo"))?;
    let mut ticket = Ticket::new(reference, json["title"].as_str()?, state)
        .assigned_to(text("assignee"))
        .labelled(
            json["labels"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|label| label.as_str().map(str::to_owned))
                .collect(),
        );
    if let Some(goal) = text("goal") {
        ticket = ticket.in_objective(goal);
    }
    if let Some(parent) = json["parent"].as_str().and_then(TicketRef::parse) {
        ticket = ticket.under(parent);
    }
    if let Some(url) = text("url") {
        ticket = ticket.at_url(url);
    }
    if let Some(at) = time(&json["delivered_at"]) {
        ticket = ticket.delivered_on(at);
    }
    if let Some(body) = text("body") {
        ticket = ticket.with_untrusted_body(untrusted(body));
    }
    Some(ticket)
}

/// A date as milliseconds since the epoch, or as ISO 8601 text.
fn time(value: &Value) -> Option<i64> {
    value
        .as_i64()
        .or_else(|| value.as_str().and_then(parse_time))
}

impl TicketSource for CommandSource {
    fn id(&self) -> &str {
        &self.id
    }

    async fn snapshot(&mut self) -> Result<Snapshot, Error> {
        let listed = self.call(json!({ "op": "list" })).await?;
        let goals = self.call(json!({ "op": "goals" })).await?;
        let objectives = goals["goals"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|goal| {
                let objective = Objective::new(goal["name"].as_str()?);
                Some(match time(&goal["due"]) {
                    Some(due) => objective.due_on(due),
                    None => objective,
                })
            })
            .collect();
        let tickets = listed["tickets"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(ticket)
            .collect();
        Ok(Snapshot::new(objectives, tickets))
    }

    async fn create(&mut self, ticket: NewTicket) -> Result<TicketRef, Error> {
        let request = json!({
            "op": "create",
            "title": ticket.title,
            "goal": ticket.objective,
            "parent": ticket.parent.as_ref().map(TicketRef::as_str),
        });
        let made = self.call(request).await?;
        self.reference(&made["ref"])
    }

    async fn set_state(&mut self, ticket: &TicketRef, state: TicketState) -> Result<(), Error> {
        let request = json!({ "op": "update", "ref": ticket.as_str(), "state": state.as_str() });
        self.call(request).await.map(drop)
    }

    async fn update(&mut self, ticket: &TicketRef, edit: TicketEdit) -> Result<(), Error> {
        let mut request = json!({ "op": "update", "ref": ticket.as_str() });
        if let Some(title) = edit.title {
            request["title"] = json!(title.trim());
        }
        if let Some(state) = edit.state {
            request["state"] = json!(state.as_str());
        }
        if let Some(goal) = edit.objective {
            request["goal"] = json!(goal);
        }
        self.call(request).await.map(drop)
    }

    async fn reorder(&mut self, order: &[TicketRef]) -> Result<(), Error> {
        let refs: Vec<&str> = order.iter().map(TicketRef::as_str).collect();
        self.call(json!({ "op": "reorder", "refs": refs }))
            .await
            .map(drop)
    }

    async fn assign(&mut self, ticket: &TicketRef, assignee: Option<&str>) -> Result<(), Error> {
        let request = json!({ "op": "update", "ref": ticket.as_str(), "assignee": assignee });
        self.call(request).await.map(drop)
    }
}
