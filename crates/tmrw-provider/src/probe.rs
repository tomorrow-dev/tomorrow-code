//! Timestamps of the chain that carries a streamed answer, from the start of the turn to the
//! terminal or the browser:
//! `TMRW_STREAM_PROBE=<file>` appends one line per piece and stage (`micros pid stage bytes`,
//! Unix microseconds, so that the daemon and its workers share a clock); `tmrw doctor stream
//! <file>` reads them. Without the variable a mark costs one atomic load.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

/// Where the chain is measured, in the order a piece goes through it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage {
    /// The core began a turn, before routing, hooks, context and compaction.
    Turn,
    /// The core built the request of a step (once per step: the first after a tool result too).
    Ready,
    /// The provider hands the request to the HTTP client.
    Sent,
    /// A chunk of the response body of the model, read from the network.
    Provider,
    /// A reasoning delta the core emitted.
    Thinking,
    /// A text delta the core emitted.
    Core,
    /// The TUI drew a frame that holds deltas it received (`bytes`: how many deltas).
    Render,
    /// The daemon read it and gave it to the projection of the page.
    Heard,
    /// The projection let the streaming block go out (after the hold).
    Flush,
    /// A frame handed to the connection of a browser.
    Write,
    /// A frame read by `tmrw doctor stream` at the other end of the connection.
    Client,
    /// The core emitted the result of a tool.
    Tool,
}

impl Stage {
    pub const ALL: [Stage; 12] = [
        Stage::Turn,
        Stage::Ready,
        Stage::Sent,
        Stage::Provider,
        Stage::Thinking,
        Stage::Core,
        Stage::Render,
        Stage::Heard,
        Stage::Flush,
        Stage::Write,
        Stage::Client,
        Stage::Tool,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Stage::Turn => "turn",
            Stage::Ready => "ready",
            Stage::Sent => "sent",
            Stage::Provider => "provider",
            Stage::Thinking => "thinking",
            Stage::Core => "core",
            Stage::Render => "render",
            Stage::Heard => "heard",
            Stage::Flush => "flush",
            Stage::Write => "write",
            Stage::Client => "client",
            Stage::Tool => "tool",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|stage| stage.name() == name)
    }
}

static SINK: OnceLock<Option<Mutex<File>>> = OnceLock::new();

fn sink() -> Option<&'static Mutex<File>> {
    SINK.get_or_init(|| {
        let path = std::env::var_os("TMRW_STREAM_PROBE").filter(|path| !path.is_empty())?;
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .ok()
            .map(Mutex::new)
    })
    .as_ref()
}

/// Notes that a piece of `bytes` went through `stage`, now.
pub fn mark(stage: Stage, bytes: usize) {
    let Some(sink) = sink() else {
        return;
    };
    let micros = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_micros());
    let line = format!("{micros} {} {} {bytes}\n", std::process::id(), stage.name());
    let mut file = sink.lock().unwrap_or_else(|held| held.into_inner());
    // One write per line: the daemon and the workers append to the same file.
    let _ = file.write_all(line.as_bytes());
}
