//! Discord Rich Presence by an external process: the adapter named by `discordPresence` gets the
//! activity of the session as JSON lines on its stdin, and talks to Discord itself. Nothing of
//! Discord is compiled in; with no setting, nothing runs.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc as std_mpsc;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};
use tmrw_core::Event;
use tokio::sync::mpsc;

/// The adapter process and the lines it is fed.
pub struct Presence {
    lines: std_mpsc::Sender<String>,
    project: String,
    started: u64,
    state: &'static str,
    /// The number of the last conversation relayed: only its end ends the activity.
    latest: u64,
}

impl Presence {
    /// Starts `command` (through `sh -c`) for the project in `cwd`; `None` when it does not start.
    pub fn start(command: &str, cwd: &Path) -> Option<Self> {
        let mut adapter = Command::new("sh");
        adapter
            .arg("-c")
            .arg(command)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let mut child =
            tmrw_sandbox::MemoryCap::confined_std(tmrw_sandbox::ProcessClass::Helper, adapter)
                .spawn()
                .map_err(|error| tracing::debug!("the presence adapter does not start: {error}"))
                .ok()?;
        let mut stdin = child.stdin.take()?;
        let (lines, received) = std_mpsc::channel::<String>();
        std::thread::spawn(move || {
            for line in received {
                if writeln!(stdin, "{line}")
                    .and_then(|()| stdin.flush())
                    .is_err()
                {
                    break;
                }
            }
            drop(stdin);
            let _ = child.wait();
        });
        let project = cwd
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        let started = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs());
        let presence = Self {
            lines,
            project,
            started,
            state: "idle",
            latest: 0,
        };
        presence.send(None);
        Some(presence)
    }

    /// Passes the events of a conversation of the session on, telling the adapter when the
    /// activity changes. `/model`, `/clear` and `/resume` relay the next conversation through the
    /// same adapter; the activity ends with the events of the last one.
    pub fn relay(
        this: &Arc<Mutex<Self>>,
        mut events: mpsc::Receiver<Event>,
    ) -> mpsc::Receiver<Event> {
        fn lock<T>(this: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
            this.lock().unwrap_or_else(PoisonError::into_inner)
        }
        let generation = {
            let mut presence = lock(this);
            presence.latest += 1;
            presence.latest
        };
        let (sender, relayed) = mpsc::channel(events.max_capacity());
        let this = this.clone();
        tokio::spawn(async move {
            while let Some(event) = events.recv().await {
                lock(&this).observe(&event);
                if sender.send(event).await.is_err() {
                    break;
                }
            }
            let mut presence = lock(&this);
            if presence.latest == generation {
                presence.state = "ended";
                presence.send(None);
            }
        });
        relayed
    }

    fn observe(&mut self, event: &Event) {
        match event {
            Event::TurnStarted { .. } => self.change("working", None),
            Event::ToolCall { name, .. } => self.change("working", Some(name)),
            Event::TurnEnd { .. } | Event::Interrupted { .. } | Event::Error { .. } => {
                self.change("idle", None);
            }
            _ => {}
        }
    }

    fn change(&mut self, state: &'static str, tool: Option<&str>) {
        self.state = state;
        self.send(tool);
    }

    fn send(&self, tool: Option<&str>) {
        let mut line: Value = json!({
            "type": "activity",
            "state": self.state,
            "project": self.project,
            "since": self.started,
        });
        if let Some(tool) = tool {
            line["tool"] = Value::from(tool);
        }
        let _ = self.lines.send(line.to_string());
    }
}
