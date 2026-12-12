//! The control channel of a session to the daemon: it publishes what the session does (works,
//! waits and for what, idle) with a beat, and brings back the list of the other sessions that
//! wait. It connects in the background: with no daemon it costs nothing, not even to the first
//! keystroke. The events and prompts of the session go to the daemon too, for the web pages, and
//! the commands of a web client come back.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use tmrw_core::{Command, Event, SessionId, Topic, WaitingSession};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;
use tokio::sync::{Mutex, mpsc, watch};

use super::jobs::{BEAT_EVERY, JobState};
use super::protocol::{self, Request};

/// How long a worker waits before it connects again to a daemon that went.
const RECONNECT: Duration = Duration::from_secs(1);
/// How long a terminal session waits between two tries: a daemon may start, or start again, at
/// any time, and the web must see the session then.
const RECONNECT_TERMINAL: Duration = Duration::from_secs(5);

/// What the session says of itself.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Published {
    /// The session the screen shows: a terminal's changes with `/clear` and `/resume`, a
    /// worker's stays the job's.
    id: String,
    state: JobState,
    waiting_for: Option<String>,
}

/// What the session tells the daemon besides its state.
enum News {
    Event(Box<Event>),
    Prompt(String),
}

/// The session's end of the channel. It relays the conversation on the screen, and the next one
/// after `/model`, `/clear` or `/resume`: one relay at a time hears the daemon.
pub struct Control {
    state: Arc<watch::Sender<Published>>,
    news: mpsc::UnboundedSender<News>,
    waiting: Arc<Mutex<mpsc::UnboundedReceiver<Vec<WaitingSession>>>>,
    orders: Arc<Mutex<mpsc::UnboundedReceiver<Command>>>,
}

impl Control {
    /// Opens the channel to the daemon's `socket` in the background.
    pub fn start(socket: PathBuf, id: String, cwd: PathBuf) -> Self {
        let (state, changes) = watch::channel(Published {
            id,
            state: JobState::Idle,
            waiting_for: None,
        });
        let (waiting, listed) = mpsc::unbounded_channel();
        let (news, told) = mpsc::unbounded_channel();
        let (ordered, orders) = mpsc::unbounded_channel();
        let link = Link {
            changes,
            told,
            waiting,
            ordered,
        };
        tokio::spawn(Self::run(socket, cwd, link));
        Self {
            state: Arc::new(state),
            news,
            waiting: Arc::new(Mutex::new(listed)),
            orders: Arc::new(Mutex::new(orders)),
        }
    }

    /// Before the session starts, a screen puts a question to the person (the trust of the
    /// folder): the session waits for them, and says what for, so that nobody leaves it starting.
    /// `None` once answered: the session is at rest until its first turn.
    pub fn asks(&self, what: Option<&str>) {
        match what {
            Some(what) => Self::report(&self.state, JobState::Waiting, Some(what.to_owned())),
            None => Self::report(&self.state, JobState::Idle, None),
        }
    }

    /// A worker still starting says which step of its preparation it is at, shown with its
    /// state until it reports something else.
    pub fn prepares(&self, step: &str) {
        Self::report(&self.state, JobState::Starting, Some(step.to_owned()));
    }

    /// A worker run with `-p` has no screen and no turn events here: it works from its start to
    /// its end, and says so at once instead of staying "starting" for the whole run.
    pub fn works(&self) {
        Self::report(&self.state, JobState::Working, None);
    }

    fn report(published: &watch::Sender<Published>, state: JobState, waiting_for: Option<String>) {
        published.send_if_modified(|published| {
            let changed = published.state != state || published.waiting_for != waiting_for;
            published.state = state;
            published.waiting_for = waiting_for;
            changed
        });
    }

    /// Talks to the daemon as long as the session lives, and connects again to the next daemon
    /// when one went or none ran yet: a worker (its guardian kept it through a restart) at once,
    /// a terminal session every few seconds, one `connect` on a socket each time.
    async fn run(socket: PathBuf, cwd: PathBuf, mut link: Link) {
        let pause = if std::env::var_os("TMRW_JOB_ID").is_some() {
            RECONNECT
        } else {
            RECONNECT_TERMINAL
        };
        let mut stream = UnixStream::connect(&socket).await.ok();
        loop {
            if let Some(stream) = stream.take()
                && Self::serve(stream, &cwd, &mut link).await
            {
                return;
            }
            let retry = tokio::time::sleep(pause);
            tokio::pin!(retry);
            loop {
                tokio::select! {
                    () = &mut retry => break,
                    // The session ended while no daemon listened.
                    changed = link.changes.changed() => if changed.is_err() {
                        return;
                    },
                    // What happens meanwhile is for nobody: the page of the next daemon starts
                    // from the journal.
                    Some(_) = link.told.recv() => {}
                }
            }
            stream = UnixStream::connect(&socket).await.ok();
        }
    }

    /// One connection to the daemon: `true` when the session ended, `false` when the daemon
    /// went.
    async fn serve(stream: UnixStream, cwd: &Path, link: &mut Link) -> bool {
        let Link {
            changes,
            told,
            waiting,
            ordered,
        } = link;
        let (read, mut write) = stream.into_split();
        let mut lines = BufReader::new(read).lines();
        let mut beat = tokio::time::interval(BEAT_EVERY);
        let mut next_id = 1u64;
        let mut send = |method: &str, params: Value| {
            next_id += 1;
            let mut line =
                serde_json::to_vec(&Request::new(next_id, method, params)).unwrap_or_default();
            line.push(b'\n');
            line
        };
        let state_line = |published: &Published| {
            json!({
                "id": published.id,
                "state": published.state,
                "waiting_for": published.waiting_for,
                "cwd": cwd,
                "pid": std::process::id(),
            })
        };
        let first = send(
            protocol::JOB_STATE,
            state_line(&changes.borrow_and_update()),
        );
        if write.write_all(&first).await.is_err() {
            return false;
        }
        loop {
            let line = tokio::select! {
                changed = changes.changed() => {
                    if changed.is_err() {
                        return true;
                    }
                    let params = state_line(&changes.borrow_and_update());
                    send(protocol::JOB_STATE, params)
                }
                _ = beat.tick() => {
                    let id = changes.borrow().id.clone();
                    send(protocol::JOB_BEAT, json!({ "id": id }))
                }
                Some(news) = told.recv() => {
                    let id = changes.borrow().id.clone();
                    let params = match news {
                        News::Event(event) => json!({ "id": id, "event": event }),
                        News::Prompt(text) => json!({ "id": id, "prompt": text }),
                    };
                    send(protocol::JOB_NEWS, params)
                }
                incoming = lines.next_line() => match incoming {
                    Ok(Some(text)) => {
                        if let Some(list) = Self::waiting_list(&text) {
                            let _ = waiting.send(list);
                        } else if let Some(command) = Self::order(&text) {
                            let _ = ordered.send(command);
                        }
                        continue;
                    }
                    _ => return false,
                },
            };
            if write.write_all(&line).await.is_err() {
                return false;
            }
        }
    }

    fn waiting_list(text: &str) -> Option<Vec<WaitingSession>> {
        let message: Value = serde_json::from_str(text).ok()?;
        (message["method"] == "waiting")
            .then(|| serde_json::from_value(message["params"]["sessions"].clone()).ok())?
    }

    /// A command of a web client for the session.
    fn order(text: &str) -> Option<Command> {
        let message: Value = serde_json::from_str(text).ok()?;
        (message["method"] == "command")
            .then(|| serde_json::from_value(message["params"]["command"].clone()).ok())?
    }

    /// What `event` makes of the state, with what the session waits for.
    fn state_after(event: &Event) -> Option<(JobState, Option<String>)> {
        match event {
            Event::TurnStarted { .. }
            | Event::ToolResult { .. }
            | Event::PermissionResolved { .. }
            | Event::PermissionWithdrawn { .. } => Some((JobState::Working, None)),
            Event::PermissionRequest { question, .. } => {
                let what = match &question.topic {
                    Topic::Inquiry(_) => "a question".to_owned(),
                    Topic::ExitPlan { .. } => "a plan to approve".to_owned(),
                    Topic::Delegation { .. } => "a choice: hand off or continue here".to_owned(),
                    _ => format!("permission for {}", question.tool),
                };
                Some((JobState::Waiting, Some(what)))
            }
            Event::TurnEnd { .. } | Event::Interrupted { .. } | Event::Error { .. } => {
                Some((JobState::Idle, None))
            }
            _ => None,
        }
    }

    /// Passes the events of the session on, publishing its state as they say it and the events
    /// themselves, and adds the [`Event::Waiting`] that the daemon's list makes. The commands go
    /// through the returned sender, which tells the daemon the prompts; those of a web client
    /// join them. A relay of the next conversation takes over from this one once the screen
    /// lets this one go.
    pub fn relay(
        &self,
        session: SessionId,
        mut events: mpsc::Receiver<Event>,
        commands: mpsc::Sender<Command>,
    ) -> (mpsc::Receiver<Event>, mpsc::Sender<Command>) {
        // A terminal goes on with the session `/clear` or `/resume` opened: the daemon lists that
        // one. A worker stays the job the daemon launched.
        if std::env::var_os("TMRW_JOB_ID").is_none() {
            self.state.send_if_modified(|published| {
                let changed = published.id != session.0;
                published.id.clone_from(&session.0);
                changed
            });
        }
        let state = self.state.clone();
        let news = self.news.clone();
        let waiting = self.waiting.clone();
        let orders = self.orders.clone();
        let (sender, relayed) = mpsc::channel(events.max_capacity());
        let (typed, mut heard) = mpsc::channel(commands.max_capacity());
        let prompts = news.clone();
        // The orders hold the session only weakly: it ends when its own senders go.
        let ordered = commands.downgrade();
        tokio::spawn(async move {
            while let Some(command) = heard.recv().await {
                if let Command::Prompt { text, .. } = &command
                    && !prompts.is_closed()
                {
                    let _ = prompts.send(News::Prompt(text.clone()));
                }
                if commands.send(command).await.is_err() {
                    break;
                }
            }
        });
        tokio::spawn(async move {
            let mut waiting = waiting.lock_owned().await;
            let mut orders = orders.lock_owned().await;
            let mut ordering = true;
            loop {
                let event = tokio::select! {
                    // The screen went on with another conversation: its relay hears the daemon.
                    () = sender.closed() => return,
                    event = events.recv() => match event {
                        Some(event) => {
                            if let Some((now, waiting_for)) = Self::state_after(&event) {
                                Self::report(&state, now, waiting_for);
                            }
                            if !news.is_closed() {
                                let _ = news.send(News::Event(Box::new(event.clone())));
                            }
                            event
                        }
                        None => return,
                    },
                    Some(sessions) = waiting.recv() => Event::Waiting {
                        session_id: session.clone(),
                        sessions,
                    },
                    order = orders.recv(), if ordering => {
                        let Some(command) = order else {
                            ordering = false;
                            continue;
                        };
                        let Some(commands) = ordered.upgrade() else {
                            return;
                        };
                        let shown = match &command {
                            Command::Prompt { text, .. } => {
                                if !news.is_closed() {
                                    let _ = news.send(News::Prompt(text.clone()));
                                }
                                Some(Event::RemotePrompt {
                                    session_id: session.clone(),
                                    text: text.clone(),
                                })
                            }
                            _ => None,
                        };
                        if commands.send(command).await.is_err() {
                            return;
                        }
                        match shown {
                            Some(event) => event,
                            None => continue,
                        }
                    }
                };
                if sender.send(event).await.is_err() {
                    return;
                }
            }
        });
        (relayed, typed)
    }
}

/// The channel's side in the background task.
struct Link {
    changes: watch::Receiver<Published>,
    told: mpsc::UnboundedReceiver<News>,
    waiting: mpsc::UnboundedSender<Vec<WaitingSession>>,
    ordered: mpsc::UnboundedSender<Command>,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The next `job.state` line the daemon hears.
    async fn next_state(lines: &mut tokio::io::Lines<BufReader<UnixStream>>) -> Value {
        loop {
            let line = lines.next_line().await.unwrap().unwrap();
            let message: Value = serde_json::from_str(&line).unwrap();
            if message["method"] == protocol::JOB_STATE {
                return message["params"].clone();
            }
        }
    }

    #[tokio::test]
    async fn a_session_that_asks_before_it_starts_says_it_waits_for_the_person() {
        let dir = tempfile::tempdir().unwrap();
        let socket = dir.path().join("daemon.sock");
        let listener = tokio::net::UnixListener::bind(&socket).unwrap();
        let control = Control::start(socket, "job-1".to_owned(), dir.path().to_owned());
        control.asks(Some("the trust of this folder"));
        let (stream, _) = listener.accept().await.unwrap();
        let mut lines = BufReader::new(stream).lines();
        let first = next_state(&mut lines).await;
        assert_eq!(first["id"], "job-1");
        assert_eq!(first["state"], "waiting");
        assert_eq!(first["waiting_for"], "the trust of this folder");
        control.asks(None);
        let answered = next_state(&mut lines).await;
        assert_eq!(answered["state"], "idle");
        assert!(answered["waiting_for"].is_null());
    }
}
