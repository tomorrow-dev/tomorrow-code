//! Message threads (beta `message-threads-2026-08-12`): the API keeps a conversation a few
//! minutes, and a later request of the session sends only the messages added since its previous
//! response. Opt-in (the `messageThreads` setting or `TMRW_MESSAGE_THREADS=1`), and only for a session whose requests ask neither
//! the API's compaction nor its clearing, which threads refuse: tmrw compacts by itself. A thread
//! is best-effort: any refusal of one sends the whole conversation again, in a new thread, or
//! without one for the rest of the session when the API cannot thread it.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Instant;

use serde_json::{Value, json};

use crate::{Compaction, Request, SharedMessage, StopReason, Transcript};

use super::{Feature, Prepared, prepare_with};

pub(crate) const BETA: &str = "message-threads-2026-08-12";

/// The threads of the sessions of one provider, keyed by [`Request::cache_key`].
#[derive(Debug)]
pub(crate) struct Threads {
    enabled: bool,
    /// The API refused the beta of the threads itself: no session threads any more.
    refused_beta: AtomicBool,
    sessions: Mutex<HashMap<String, Session>>,
}

#[derive(Debug, Default)]
struct Session {
    /// The response the next request continues from, and what the thread holds by then.
    head: Option<Head>,
    /// The API cannot thread this conversation: it goes without.
    off: bool,
}

#[derive(Debug)]
struct Head {
    previous_id: String,
    /// The messages of the thread: those of the request and the reply.
    held: usize,
    /// The last message the request sent, to tell a history rewritten since (a compaction, a
    /// rewind) from one that only grew.
    last_sent: SharedMessage,
    /// The betas the thread was created with: a thread keeps them, a continue carries the same.
    betas: Vec<&'static str>,
}

/// How a request goes out.
#[derive(Debug, Clone)]
pub(crate) enum Step {
    Create,
    Continue {
        previous_id: String,
        from: usize,
        /// The betas of the create the thread started from.
        betas: Vec<&'static str>,
    },
}

impl Step {
    pub(crate) fn name(&self) -> &'static str {
        match self {
            Self::Create => "create",
            Self::Continue { .. } => "continue",
        }
    }

    /// The body: the whole request with `thread.create`, or, to continue, only the new messages,
    /// without `system` and `tools`, which the thread keeps.
    pub(crate) fn prepare(&self, request: &Request, oauth: bool, refused: &[Feature]) -> Prepared {
        match self {
            Self::Create => {
                prepare_with(request, oauth, refused, Some(json!({ "type": "create" })))
            }
            Self::Continue {
                previous_id,
                from,
                betas,
            } => {
                // The cache reads the whole conversation the thread holds: the tracker compares
                // it, and the features come from it, not from the slice sent.
                let whole = prepare_with(request, oauth, refused, None);
                if sorted(whole.betas()) != sorted(betas.clone()) {
                    tracing::info!(
                        target: "tmrw_provider::threads",
                        "beta set changed: the thread starts over"
                    );
                    return Self::Create.prepare(request, oauth, refused);
                }
                let new: Transcript = request
                    .messages
                    .messages()
                    .into_iter()
                    .skip(*from)
                    .collect();
                let tail = Request {
                    messages: new,
                    system: "".into(),
                    tools: Default::default(),
                    frozen_head: false,
                    ..request.clone()
                };
                let thread = json!({ "type": "continue", "previous_message_id": previous_id });
                // `oauth` only moves the system prompt into the first message: none here.
                let mut prepared = prepare_with(&tail, false, refused, Some(thread));
                prepared.turn = whole.turn;
                prepared.features = whole.features;
                prepared
            }
        }
    }
}

/// `betas` without the beta of the threads, in a fixed order.
fn sorted(mut betas: Vec<&'static str>) -> Vec<&'static str> {
    betas.retain(|beta| *beta != BETA);
    betas.sort_unstable();
    betas
}

/// What a sent request leaves to record once the response says its id.
#[derive(Debug)]
pub(crate) struct Pending {
    key: Option<String>,
    held: usize,
    last_sent: Option<SharedMessage>,
    step: Option<&'static str>,
    sent_at: Instant,
    betas: Vec<&'static str>,
}

impl Pending {
    /// The betas the request went out with.
    pub(crate) fn sent_with(mut self, betas: Vec<&'static str>) -> Self {
        self.betas = betas;
        self
    }

    /// Records the response as the head of the thread, and logs the time to its first event.
    /// Returns the session whose head it recorded.
    pub(crate) fn started(self, threads: &Threads, id: Option<&str>) -> Option<String> {
        tracing::info!(
            target: "tmrw_provider::threads",
            mode = self.step.unwrap_or("plain"),
            ttft_ms = self.sent_at.elapsed().as_millis() as u64,
            "first event of the response"
        );
        let (Some(key), Some(id), Some(last_sent), Some(_)) =
            (self.key, id, self.last_sent, self.step)
        else {
            return None;
        };
        threads.lock().entry(key.clone()).or_default().head = Some(Head {
            previous_id: id.to_owned(),
            held: self.held,
            last_sent,
            betas: self.betas,
        });
        Some(key)
    }
}

/// `TMRW_MESSAGE_THREADS=1` turns the threads on whatever the settings say.
pub(crate) fn from_env() -> bool {
    std::env::var("TMRW_MESSAGE_THREADS").is_ok_and(|value| value == "1")
}

impl Threads {
    pub(crate) fn new(enabled: bool) -> Self {
        Self {
            enabled,
            refused_beta: AtomicBool::new(false),
            sessions: Mutex::new(HashMap::new()),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Session>> {
        self.sessions.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// How `request` goes out: `None` without a thread.
    pub(crate) fn step(&self, request: &Request) -> Option<Step> {
        let key = self.key(request)?;
        let sessions = self.lock();
        let session = sessions.get(key);
        if session.is_some_and(|session| session.off) {
            return None;
        }
        let Some(head) = session.and_then(|session| session.head.as_ref()) else {
            return Some(Step::Create);
        };
        let messages = request.messages.messages();
        let grew = messages.len() > head.held
            && head.held >= 2
            && messages[head.held - 2] == head.last_sent;
        Some(match grew {
            true => Step::Continue {
                previous_id: head.previous_id.clone(),
                from: head.held,
                betas: head.betas.clone(),
            },
            false => Step::Create,
        })
    }

    /// What to record of `request` sent as `step`.
    pub(crate) fn pending(&self, request: &Request, step: Option<&Step>) -> Pending {
        Pending {
            key: step.and(request.cache_key.clone()),
            held: request.messages.len() + 1,
            last_sent: request.messages.last().cloned(),
            step: step.map(Step::name),
            sent_at: Instant::now(),
            betas: Vec::new(),
        }
    }

    /// A response that ended on `stop_reason` leaves no head to continue from when the API does
    /// not keep it whole: a refusal, or a pause whose turn the next request resumes.
    pub(crate) fn ended(&self, key: &str, stop_reason: &StopReason) {
        if matches!(stop_reason, StopReason::Refusal | StopReason::PauseTurn)
            && let Some(session) = self.lock().get_mut(key)
        {
            session.head = None;
        }
    }

    /// The step after the API refused `step` with `code`: a continue that failed starts a new
    /// thread; a create that failed goes without a thread for the rest of the session.
    pub(crate) fn refused(&self, request: &Request, step: &Step, code: &str) -> Option<Step> {
        let key = self.key(request)?;
        let mut sessions = self.lock();
        let session = sessions.entry(key.to_owned()).or_default();
        session.head = None;
        tracing::warn!(
            target: "tmrw_provider::threads",
            step = step.name(),
            code,
            "the API refused the thread"
        );
        match step {
            Step::Continue { .. } if code != "thread_unsupported_request" => Some(Step::Create),
            _ => {
                session.off = true;
                None
            }
        }
    }

    /// Whether `message`, a 400, refuses the beta of the threads. It does: the threads go off for
    /// every session, since the API will not take the header.
    pub(crate) fn beta_refused(&self, message: &str) -> bool {
        let refused = message.to_ascii_lowercase().contains(BETA);
        if refused && !self.refused_beta.swap(true, Ordering::Relaxed) {
            tracing::warn!(
                target: "tmrw_provider::threads",
                "the API refused the beta of the threads: off for every session"
            );
        }
        refused
    }

    fn key<'a>(&self, request: &'a Request) -> Option<&'a str> {
        let eligible = self.enabled
            && !self.refused_beta.load(Ordering::Relaxed)
            && !request.prewarm
            && matches!(request.compaction, Compaction::Off)
            && request.clearing.is_empty()
            // Its beta goes with the tools, which a continue does not send: the set of betas,
            // fixed for a thread, would change.
            && !request.tools.iter().any(super::is_advisor);
        eligible.then_some(request.cache_key.as_deref()).flatten()
    }
}

/// The `error_code` of a refusal of a thread, from the body of an error response.
pub(crate) fn error_code(body: &Value) -> Option<String> {
    body["error"]["details"]["error_code"]
        .as_str()
        .filter(|code| code.starts_with("thread_"))
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ContentBlock, Effort, Message, Role, SystemNotice, ToolSpec};

    fn message(role: Role, text: &str) -> SharedMessage {
        SharedMessage::new(&Message {
            role,
            content: vec![ContentBlock::text(text)],
        })
    }

    fn request(messages: Vec<SharedMessage>) -> Request {
        Request {
            model: "claude-opus-5-5".into(),
            system: "You are tmrw.".into(),
            messages: messages.into(),
            tools: vec![ToolSpec {
                name: "Read".into(),
                description: "Reads".into(),
                input_schema: json!({ "type": "object" }),
                defer_loading: false,
            }]
            .into(),
            max_tokens: 1024,
            cache_key: Some("session".into()),
            ..Request::default()
        }
    }

    fn body(prepared: Prepared) -> Value {
        serde_json::from_str(&prepared.body.text()).unwrap()
    }

    #[test]
    fn a_session_continues_with_only_its_new_messages() {
        let threads = Threads::new(true);
        let first = request(vec![message(Role::User, "hi")]);
        let step = threads.step(&first).unwrap();
        assert!(matches!(step, Step::Create));
        let prepared = step.prepare(&first, false, &[]);
        let betas = prepared.betas();
        let created = body(prepared);
        assert_eq!(created["thread"]["type"], "create");
        assert!(created["tools"].is_array());
        threads
            .pending(&first, Some(&step))
            .sent_with(betas)
            .started(&threads, Some("msg_1"));

        let second = request(vec![
            message(Role::User, "hi"),
            message(Role::Assistant, "hello"),
            message(Role::User, "fix it"),
        ]);
        let step = threads.step(&second).unwrap();
        let prepared = step.prepare(&second, true, &[]);
        assert!(prepared.betas().contains(&BETA));
        let continued = body(prepared);
        assert_eq!(continued["thread"]["previous_message_id"], "msg_1");
        assert_eq!(
            (continued.get("system"), continued.get("tools")),
            (None, None)
        );
        let sent = continued["messages"].as_array().unwrap();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0]["content"][0]["text"], "fix it");
        let whole = prepare_with(&second, true, &[], None).turn;
        assert_eq!(
            step.prepare(&second, true, &[]).turn.messages.len(),
            whole.messages.len()
        );
    }

    #[test]
    fn a_rewritten_history_or_a_refusal_starts_over() {
        let threads = Threads::new(true);
        let first = request(vec![message(Role::User, "hi")]);
        threads
            .pending(&first, Some(&Step::Create))
            .started(&threads, Some("msg_1"));
        let compacted = request(vec![
            message(Role::User, "summary"),
            message(Role::Assistant, "ok"),
            message(Role::User, "go on"),
        ]);
        assert!(matches!(threads.step(&compacted), Some(Step::Create)));
        let continued = Step::Continue {
            previous_id: "msg_1".into(),
            from: 2,
            betas: Vec::new(),
        };
        assert!(matches!(
            threads.refused(&compacted, &continued, "thread_not_found"),
            Some(Step::Create)
        ));
        assert!(
            threads
                .refused(&compacted, &Step::Create, "thread_unsupported_request")
                .is_none()
        );
        assert!(threads.step(&compacted).is_none());
    }

    #[test]
    fn a_refusal_or_a_pause_leaves_nothing_to_continue() {
        let threads = Threads::new(true);
        let first = request(vec![message(Role::User, "hi")]);
        let next = request(vec![
            message(Role::User, "hi"),
            message(Role::Assistant, "hello"),
            message(Role::User, "go on"),
        ]);
        for (stop_reason, continues) in [
            (StopReason::EndTurn, true),
            (StopReason::Refusal, false),
            (StopReason::PauseTurn, false),
        ] {
            let key = threads
                .pending(&first, Some(&Step::Create))
                .started(&threads, Some("msg_1"))
                .unwrap();
            threads.ended(&key, &stop_reason);
            assert_eq!(
                matches!(threads.step(&next), Some(Step::Continue { .. })),
                continues
            );
        }
    }

    #[test]
    fn off_by_default_and_with_the_api_compaction() {
        assert!(Threads::new(false).step(&request(vec![])).is_none());
        let compacting = Request {
            compaction: Compaction::Threshold(100_000),
            ..request(vec![])
        };
        assert!(Threads::new(true).step(&compacting).is_none());
    }

    #[test]
    fn a_refused_beta_turns_the_threads_off_for_every_session() {
        let threads = Threads::new(true);
        assert!(matches!(threads.step(&request(vec![])), Some(Step::Create)));
        assert!(!threads.beta_refused("Unexpected value(s) `compact-2026-01-12`"));
        assert!(threads.beta_refused(
            "Unexpected value(s) `message-threads-2026-08-12` for the `anthropic-beta` header"
        ));
        let other = Request {
            cache_key: Some("other".into()),
            ..request(vec![])
        };
        assert!(threads.step(&request(vec![])).is_none());
        assert!(threads.step(&other).is_none());
    }

    fn created(threads: &Threads, first: &Request) -> Vec<&'static str> {
        let step = threads.step(first).unwrap();
        let betas = step.prepare(first, true, &[]).betas();
        threads
            .pending(first, Some(&step))
            .sent_with(betas.clone())
            .started(threads, Some("msg_1"));
        betas
    }

    fn system(blocks: Vec<ContentBlock>) -> SharedMessage {
        SharedMessage::new(&Message {
            role: Role::System,
            content: blocks,
        })
    }

    fn grown(mut messages: Vec<SharedMessage>, next: SharedMessage) -> Vec<SharedMessage> {
        messages.push(message(Role::Assistant, "hello"));
        messages.push(next);
        messages
    }

    #[test]
    fn a_continue_keeps_the_betas_of_its_create_when_its_slice_lost_the_notice() {
        let threads = Threads::new(true);
        let base = vec![
            message(Role::User, "hi"),
            system(SystemNotice::effort(Effort::High).message().content),
            message(Role::User, "go"),
        ];
        let betas = created(&threads, &request(base.clone()));
        assert!(betas.contains(&crate::context_management::EFFORT_MESSAGES_BETA));

        let second = request(grown(base, message(Role::User, "more")));
        let step = threads.step(&second).unwrap();
        assert!(matches!(step, Step::Continue { .. }));
        let prepared = step.prepare(&second, true, &[]);
        assert_eq!(
            body(step.prepare(&second, true, &[]))["thread"]["type"],
            "continue"
        );
        assert_eq!(sorted(prepared.betas()), sorted(betas));
    }

    #[test]
    fn a_new_notice_that_changes_the_betas_starts_a_new_thread() {
        let threads = Threads::new(true);
        let base = vec![message(Role::User, "hi")];
        created(&threads, &request(base.clone()));

        let reminder = vec![
            ContentBlock::MessageOptions {
                clear_at: Some(crate::ClearAt::NextUserMessage),
                effort: None,
            },
            ContentBlock::text("Look at the diff first."),
        ];
        let mut messages = grown(base, system(reminder));
        messages.push(message(Role::User, "more"));
        let second = request(messages);
        let step = threads.step(&second).unwrap();
        assert!(matches!(step, Step::Continue { .. }));
        let prepared = step.prepare(&second, true, &[]);
        assert!(prepared.betas().contains(&BETA));
        assert_eq!(
            body(step.prepare(&second, true, &[]))["thread"]["type"],
            "create"
        );
    }
}
