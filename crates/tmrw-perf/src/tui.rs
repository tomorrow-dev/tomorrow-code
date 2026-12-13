//! The memory of the terminal screen on a long session: the conversation of [`TURNS`] turns
//! replayed into a screen that has a host, which keeps the visible window and a margin and drops
//! the entries of the folded turns behind, to re-read them from the journal.
//!
//! Measured in a process of its own (the hidden `tui-point` command), like the web server, so that
//! no earlier heap blurs `RssAnon`. The messages are built and replayed [`CHUNK`] turns at a time,
//! so that the replayed history is not what the figure holds.

use std::time::{Duration, Instant};

use futures::future::BoxFuture;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tmrw_core::{Event, SessionId};
use tmrw_provider::{ContentBlock, Message, Role, ToolContent};
use tmrw_tui::{App, Header, Opened, SessionEntry, SessionHost, Switch, render};

use crate::load::{median, rss_anon_kib};

/// Turns of the scenario: the history length the targets speak of.
pub const TURNS: usize = 10_000;
/// Turns replayed at a time.
const CHUNK: usize = 100;

/// The screen's memory after [`TURNS`] turns, in KiB of `RssAnon`.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct TuiFootprint {
    /// Growth from an empty screen to one that holds the whole history.
    pub growth_kib: f64,
}

/// A host that opens nothing: it only lets the screen drop what the journal could give back.
#[derive(Debug)]
struct Quiet;

impl SessionHost for Quiet {
    fn models(&self) -> Vec<String> {
        Vec::new()
    }

    fn sessions(&self) -> Result<Vec<SessionEntry>, String> {
        Ok(Vec::new())
    }

    fn open(&self, _switch: Switch) -> BoxFuture<'static, Result<Opened, String>> {
        Box::pin(async { Err("the perf host opens nothing".to_owned()) })
    }
}

fn turn(n: usize) -> [Message; 4] {
    let call = format!("call-{n}");
    [
        Message {
            role: Role::User,
            content: vec![ContentBlock::text(format!(
                "Prompt {n}: read the file and tell me what the function does, in a few lines."
            ))],
        },
        Message {
            role: Role::Assistant,
            content: vec![
                ContentBlock::text("I read the file first."),
                ContentBlock::ToolUse {
                    id: call.clone(),
                    name: "Read".into(),
                    input: json!({ "file_path": format!("/work/src/file_{n}.rs") }),
                },
            ],
        },
        Message {
            role: Role::User,
            content: vec![ContentBlock::ToolResult {
                tool_use_id: call,
                content: ToolContent::Text("fn main() {}\n".repeat(20)),
                is_error: false,
            }],
        },
        Message {
            role: Role::Assistant,
            content: vec![ContentBlock::text(format!(
                "The function of file {n} does nothing but start, then return. {}",
                "It is a placeholder. ".repeat(10)
            ))],
        },
    ]
}

/// One measure, in this process.
pub fn run_point() -> TuiFootprint {
    let mut app = App::new(Header {
        model: "perf".into(),
        session_id: "perf".into(),
        permission_mode: "default".into(),
        cwd: "/work".into(),
        effort: None,
    })
    .with_host(std::sync::Arc::new(Quiet));
    let before = rss_anon_kib().unwrap_or(0) as f64;
    for first in (0..TURNS).step_by(CHUNK) {
        let messages = (first..first + CHUNK).flat_map(turn).collect::<Vec<_>>();
        app.replay(&messages);
    }
    let after = rss_anon_kib().unwrap_or(0) as f64;
    TuiFootprint {
        growth_kib: after - before,
    }
}

/// Runs [`run_point`] `runs` times, each in a fresh child process of this binary, and keeps the
/// median.
pub fn run_points(runs: usize) -> Result<TuiFootprint, String> {
    let exe = std::env::current_exe().map_err(|error| error.to_string())?;
    let samples = (0..runs.max(1))
        .map(|_| {
            let output = std::process::Command::new(&exe)
                .arg("tui-point")
                .stderr(std::process::Stdio::inherit())
                .output()
                .map_err(|error| format!("cannot start {}: {error}", exe.display()))?;
            if !output.status.success() {
                return Err(format!("tui point failed: {}", output.status));
            }
            serde_json::from_slice::<TuiFootprint>(&output.stdout)
                .map(|footprint| footprint.growth_kib)
                .map_err(|error| format!("tui point: {error}"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(TuiFootprint {
        growth_kib: median(&samples),
    })
}

/// Turns of the history the session-open and streaming figures are taken on.
const OPEN_TURNS: usize = 1_000;
/// Text deltas streamed into the screen, each followed by a frame.
const DELTAS: usize = 2_000;
/// Runs of the first-screen and session-open timings; the median is kept.
const TIMED_RUNS: usize = 9;

/// What the terminal screen costs in time, in-process: no process start, no pty, so the figures
/// are the screen's own share of what the user waits for.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct TuiLatency {
    /// A fresh screen, drawn once on 120 x 40 cells, ms (median).
    pub first_frame_ms: f64,
    /// A session of [`OPEN_TURNS`] turns restored and drawn, ms (median).
    pub open_ms: f64,
    /// While [`DELTAS`] text deltas stream in over that session, each applied then drawn: the
    /// 99th percentile of the time of one such step, ms.
    pub stream_p99_ms: f64,
    /// The slowest step, ms.
    pub stream_max_ms: f64,
}

fn header() -> Header {
    Header {
        model: "perf".into(),
        session_id: "perf".into(),
        permission_mode: "default".into(),
        cwd: "/work".into(),
        effort: None,
    }
}

fn draw(terminal: &mut Terminal<TestBackend>, app: &mut App) {
    let _ = terminal.draw(|frame| render(app, frame));
}

fn ms(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1e3
}

fn history(app: &mut App, turns: usize) {
    for first in (0..turns).step_by(CHUNK) {
        let messages = (first..(first + CHUNK).min(turns))
            .flat_map(turn)
            .collect::<Vec<_>>();
        app.replay(&messages);
    }
}

/// Measures [`TuiLatency`] in this process.
///
/// # Errors
/// When the test terminal cannot be made.
pub fn run_latency() -> Result<TuiLatency, String> {
    let new_terminal = || -> Result<Terminal<TestBackend>, String> {
        Terminal::new(TestBackend::new(120, 40)).map_err(|never| match never {})
    };
    let first = (0..TIMED_RUNS)
        .map(|_| {
            let started = Instant::now();
            let mut app = App::new(header());
            let mut terminal = new_terminal()?;
            draw(&mut terminal, &mut app);
            Ok(ms(started.elapsed()))
        })
        .collect::<Result<Vec<_>, String>>()?;
    let open = (0..TIMED_RUNS)
        .map(|_| {
            let started = Instant::now();
            let mut app = App::new(header()).with_host(std::sync::Arc::new(Quiet));
            let mut terminal = new_terminal()?;
            history(&mut app, OPEN_TURNS);
            draw(&mut terminal, &mut app);
            Ok(ms(started.elapsed()))
        })
        .collect::<Result<Vec<_>, String>>()?;

    let mut app = App::new(header()).with_host(std::sync::Arc::new(Quiet));
    let mut terminal = new_terminal()?;
    history(&mut app, OPEN_TURNS);
    draw(&mut terminal, &mut app);
    app.send("go".into());
    let session_id = SessionId("perf".into());
    let mut steps = (0..DELTAS)
        .map(|n| {
            let started = Instant::now();
            app.on_event(&Event::TextDelta {
                session_id: session_id.clone(),
                text: format!("word{n} of the answer, "),
            });
            draw(&mut terminal, &mut app);
            ms(started.elapsed())
        })
        .collect::<Vec<_>>();
    steps.sort_by(f64::total_cmp);
    Ok(TuiLatency {
        first_frame_ms: median(&first),
        open_ms: median(&open),
        stream_p99_ms: steps[steps.len() * 99 / 100],
        stream_max_ms: steps[steps.len() - 1],
    })
}

/// Runs [`run_latency`] `runs` times, each in a fresh child process, and keeps the median of every
/// figure.
pub fn run_latency_points(runs: usize) -> Result<TuiLatency, String> {
    let exe = std::env::current_exe().map_err(|error| error.to_string())?;
    let samples = (0..runs.max(1))
        .map(|_| {
            let output = std::process::Command::new(&exe)
                .arg("tui-latency")
                .stderr(std::process::Stdio::inherit())
                .output()
                .map_err(|error| format!("cannot start {}: {error}", exe.display()))?;
            if !output.status.success() {
                return Err(format!("tui latency failed: {}", output.status));
            }
            serde_json::from_slice::<TuiLatency>(&output.stdout)
                .map_err(|error| format!("tui latency: {error}"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let pick =
        |figure: fn(&TuiLatency) -> f64| median(&samples.iter().map(figure).collect::<Vec<_>>());
    Ok(TuiLatency {
        first_frame_ms: pick(|s| s.first_frame_ms),
        open_ms: pick(|s| s.open_ms),
        stream_p99_ms: pick(|s| s.stream_p99_ms),
        stream_max_ms: pick(|s| s.stream_max_ms),
    })
}
