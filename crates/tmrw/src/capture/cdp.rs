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

/// What Chromium says when it refuses to start because this host gives it no sandbox: run as
/// root, or without unprivileged user namespaces (AppArmor on Ubuntu 23.10+, a container).
const SANDBOX_REFUSED: [&str; 2] = ["No usable sandbox", "without --no-sandbox"];

/// Whether the renderers of the browser run in Chromium's sandbox.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Sandbox {
    On,
    /// The fallback when the host refuses the sandbox: said on every capture, never silent.
    Off,
}

impl Sandbox {
    /// The switches of the browser for this mode.
    fn args(self) -> &'static [&'static str] {
        match self {
            Self::On => &[],
            Self::Off => &["--no-sandbox"],
        }
    }

    /// Whether the last lines of a browser that did not start say the host refuses the sandbox.
    fn refused(said: &[String]) -> bool {
        said.iter()
            .any(|line| SANDBOX_REFUSED.iter().any(|refusal| line.contains(refusal)))
    }
}

/// Why the browser did not start.
struct Failure {
    message: String,
    sandbox_refused: bool,
}

/// A headless browser started for the captures, stopped when dropped.
pub(crate) struct Cdp {
    socket: WebSocketStream<MaybeTlsStream<TcpStream>>,
    next: u64,
    events: VecDeque<Value>,
    sandbox: Sandbox,
    _child: tokio::process::Child,
    _profile: tempfile::TempDir,
}

impl Cdp {
    /// Starts `browser` headless on a fresh profile and connects to it, in Chromium's sandbox;
    /// without it only when the browser itself says this host cannot give it one.
    pub(crate) async fn launch(browser: &Browser) -> Result<Self, String> {
        match Self::start(browser, Sandbox::On).await {
            Ok(cdp) => Ok(cdp),
            Err(failure) if failure.sandbox_refused => {
                tracing::warn!(
                    "the capture browser runs without its sandbox: {}",
                    failure.message
                );
                Self::start(browser, Sandbox::Off)
                    .await
                    .map_err(|failure| failure.message)
            }
            Err(failure) => Err(failure.message),
        }
    }

    /// Whether the browser runs in its sandbox.
    pub(crate) fn sandbox(&self) -> Sandbox {
        self.sandbox
    }

    async fn start(browser: &Browser, sandbox: Sandbox) -> Result<Self, Failure> {
        let failed = |message: String| Failure {
            message,
            sandbox_refused: false,
        };
        let profile = tempfile::Builder::new()
            .prefix("tmrw-capture-")
            .tempdir()
            .map_err(|error| failed(format!("cannot create the browser profile: {error}")))?;
        let mut child = browser
            .command()
            .args(sandbox.args())
            .args([
                "--headless",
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
            .map_err(|error| {
                failed(format!("cannot start {}: {error}", browser.exe().display()))
            })?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| failed("the browser has no stderr".into()))?;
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
            Failure {
                message: format!(
                    "the browser did not start: {}",
                    tail.iter()
                        .map(|line| line.as_str())
                        .collect::<Vec<_>>()
                        .join(" | ")
                ),
                sandbox_refused: Sandbox::refused(&said),
            }
        })?;
        // The browser blocks once its stderr pipe is full: it is read until it closes.
        tokio::spawn(async move { while let Ok(Some(_)) = lines.next_line().await {} });
        let config = WebSocketConfig::default()
            .max_message_size(None)
            .max_frame_size(None);
        let (socket, _) =
            tokio_tungstenite::connect_async_with_config(endpoint.as_str(), Some(config), false)
                .await
                .map_err(|error| {
                    failed(format!("cannot reach the browser at {endpoint}: {error}"))
                })?;
        Ok(Self {
            socket,
            next: 0,
            events: VecDeque::new(),
            sandbox,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sandbox_is_dropped_only_when_the_browser_refuses_it() {
        assert!(Sandbox::On.args().is_empty());
        assert_eq!(Sandbox::Off.args(), ["--no-sandbox"]);
        let root = ["[1:1:FATAL:zygote_host_impl_linux.cc(132)] Running as root without --no-sandbox is not supported. See https://crbug.com/638180.".to_owned()];
        assert!(Sandbox::refused(&root));
        let userns = ["[1:1:FATAL:zygote_host_impl_linux.cc(128)] No usable sandbox! If you are running on Ubuntu 23.10+ or another Linux distro that has disabled unprivileged user namespaces with AppArmor, see https://chromium.googlesource.com/chromium/src/+/main/docs/security/apparmor-userns-restrictions.md.".to_owned()];
        assert!(Sandbox::refused(&userns));
        let other = ["error while loading shared libraries: libnss3.so".to_owned()];
        assert!(!Sandbox::refused(&other));
    }
}
