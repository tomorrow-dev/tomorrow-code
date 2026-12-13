//! A client of the Chrome DevTools Protocol over the browser's WebSocket: calls get their answer,
//! the events met meanwhile wait in order for whoever reads them.

use std::collections::VecDeque;
use std::process::Stdio;
use std::time::Duration;

use futures::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::net::TcpStream;
use tokio::time::Instant;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

use super::browser::Browser;

/// How long the browser may take to open its DevTools endpoint.
const START: Duration = Duration::from_secs(30);

/// A headless browser started for the captures, stopped when dropped.
pub(crate) struct Cdp {
    socket: WebSocketStream<MaybeTlsStream<TcpStream>>,
    next: u64,
    events: VecDeque<Value>,
    _child: tokio::process::Child,
    _profile: tempfile::TempDir,
}

impl Cdp {
    /// Starts `browser` headless on a fresh profile and connects to it.
    pub(crate) async fn launch(browser: &Browser) -> Result<Self, String> {
        let profile = tempfile::Builder::new()
            .prefix("tmrw-capture-")
            .tempdir()
            .map_err(|error| format!("cannot create the browser profile: {error}"))?;
        let mut child = browser
            .command()
            .args([
                "--headless",
                "--no-sandbox",
                "--disable-gpu",
                "--disable-dev-shm-usage",
                "--disable-extensions",
                "--no-first-run",
                "--no-default-browser-check",
                "--hide-scrollbars",
                "--mute-audio",
                "--remote-debugging-address=127.0.0.1",
                "--remote-debugging-port=0",
            ])
            .arg(format!("--user-data-dir={}", profile.path().display()))
            .arg("about:blank")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(|error| format!("cannot start {}: {error}", browser.exe().display()))?;
        let stderr = child.stderr.take().ok_or("the browser has no stderr")?;
        let mut lines = BufReader::new(stderr).lines();
        let mut said = Vec::new();
        let endpoint = tokio::time::timeout(START, async {
            while let Ok(Some(line)) = lines.next_line().await {
                if let Some(url) = line.split("DevTools listening on ").nth(1) {
                    return Some(url.trim().to_owned());
                }
                said.push(line);
            }
            None
        })
        .await
        .ok()
        .flatten()
        .ok_or_else(|| {
            let tail: Vec<&String> = said.iter().rev().take(5).rev().collect();
            format!(
                "the browser did not start: {}",
                tail.iter()
                    .map(|line| line.as_str())
                    .collect::<Vec<_>>()
                    .join(" | ")
            )
        })?;
        // The browser blocks once its stderr pipe is full: it is read until it closes.
        tokio::spawn(async move { while let Ok(Some(_)) = lines.next_line().await {} });
        let config = WebSocketConfig::default()
            .max_message_size(None)
            .max_frame_size(None);
        let (socket, _) =
            tokio_tungstenite::connect_async_with_config(endpoint.as_str(), Some(config), false)
                .await
                .map_err(|error| format!("cannot reach the browser at {endpoint}: {error}"))?;
        Ok(Self {
            socket,
            next: 0,
            events: VecDeque::new(),
            _child: child,
            _profile: profile,
        })
    }

    /// Calls `method` on the browser, or on the page of `session`, and gives its result.
    pub(crate) async fn call(
        &mut self,
        session: Option<&str>,
        method: &str,
        params: Value,
    ) -> Result<Value, String> {
        self.next += 1;
        let id = self.next;
        let mut message = json!({ "id": id, "method": method, "params": params });
        if let Some(session) = session {
            message["sessionId"] = json!(session);
        }
        self.socket
            .send(Message::text(message.to_string()))
            .await
            .map_err(|error| format!("{method}: {error}"))?;
        loop {
            let message = self
                .read()
                .await
                .map_err(|error| format!("{method}: {error}"))?;
            if message["id"].as_u64() == Some(id) {
                return match message.get("error") {
                    Some(error) => Err(format!("{method}: {}", error["message"])),
                    None => Ok(message["result"].clone()),
                };
            }
            if message.get("method").is_some() {
                self.events.push_back(message);
            }
        }
    }

    /// The next event, the oldest first, or `None` once `until` is past.
    pub(crate) async fn event(&mut self, until: Instant) -> Option<Value> {
        if let Some(event) = self.events.pop_front() {
            return Some(event);
        }
        loop {
            let message = tokio::time::timeout_at(until, self.read())
                .await
                .ok()?
                .ok()?;
            if message.get("method").is_some() {
                return Some(message);
            }
        }
    }

    async fn read(&mut self) -> Result<Value, String> {
        loop {
            match self.socket.next().await {
                Some(Ok(Message::Text(text))) => {
                    return serde_json::from_str(text.as_str()).map_err(|error| error.to_string());
                }
                Some(Ok(Message::Close(_))) | None => {
                    return Err("the browser closed the connection".into());
                }
                Some(Ok(_)) => {}
                Some(Err(error)) => return Err(error.to_string()),
            }
        }
    }
}
