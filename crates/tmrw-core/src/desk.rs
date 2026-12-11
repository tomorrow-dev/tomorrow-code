//! Where the questions of a session wait for their answers.
//!
//! The session of the conversation owns one [`Desk`]. Its calls, and those of its subagents, ask
//! through it: the question leaves as an `Event::PermissionRequest` and the call resumes when
//! `Command::Permission` brings the answer back.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use futures::future::BoxFuture;
use tmrw_tools::{Answer, Answered, Approver, CALLER, Question, Topic};
use tokio::sync::{mpsc, oneshot};

use crate::parking::Parking;
use crate::{Event, SessionId};

/// A question that waits for its answer.
struct Waiter {
    question: Question,
    reply: oneshot::Sender<Answer>,
}

#[derive(Clone)]
pub(crate) struct Desk {
    shared: Arc<Shared>,
    /// Where the questions go when nobody attends the session.
    parking: Option<Parking>,
    /// How long a question with a recommendation waits for a person before it takes it;
    /// [`Duration::ZERO`] waits for ever.
    delay: Duration,
}

struct Shared {
    session: SessionId,
    events: mpsc::Sender<Event>,
    /// The questions waiting, with what each can take for an answer.
    pending: Mutex<HashMap<String, Waiter>>,
    next: AtomicU64,
}

impl Desk {
    pub(crate) fn new(session: SessionId, events: mpsc::Sender<Event>) -> Self {
        Self {
            shared: Arc::new(Shared {
                session,
                events,
                pending: Mutex::default(),
                next: AtomicU64::new(1),
            }),
            parking: None,
            delay: crate::inbox::DEFAULT_DELAY,
        }
    }

    /// How long a question with a recommendation waits for a person (`askTimeoutMinutes`).
    pub(crate) fn with_delay(mut self, delay: Duration) -> Self {
        self.delay = delay;
        self
    }

    /// The questions of a session nobody attends go to the inbox.
    pub(crate) fn unattended(mut self, parking: Parking) -> Self {
        self.parking = Some(parking);
        self
    }

    /// Gives `answer` to the call that waits for `id`, and tells the hosts with
    /// `Event::PermissionResolved`. Nothing happens when none waits. An
    /// answer the question does not take (a mode to work in, for a call) is a refusal: no client
    /// changes what the question does not offer.
    pub(crate) fn answer(&self, id: &str, answer: Answer) {
        self.shared.answer(id, answer);
    }
}

impl Shared {
    fn pending(&self) -> std::sync::MutexGuard<'_, HashMap<String, Waiter>> {
        self.pending.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// See [`Desk::answer`]; `false` when no question waited for `id`.
    fn answer(&self, id: &str, answer: Answer) -> bool {
        let waiting = self.pending().remove(id);
        let Some(Waiter { question, reply }) = waiting else {
            return false;
        };
        let answer = match question.accepts(&answer) {
            true => answer,
            false => refused(),
        };
        // Before the call resumes: the hosts let the question go ahead of what follows.
        self.tell(Event::PermissionResolved {
            session_id: self.session.clone(),
            id: id.to_owned(),
        });
        // The call was cancelled meanwhile: nobody needs the answer.
        let _ = reply.send(answer);
        true
    }

    /// Sends `event` to the hosts without waiting, and without losing it: a client slow to read
    /// would otherwise keep showing a question settled elsewhere.
    fn tell(&self, event: Event) {
        if let Err(mpsc::error::TrySendError::Full(event)) = self.events.try_send(event)
            && let Ok(runtime) = tokio::runtime::Handle::try_current()
        {
            let events = self.events.clone();
            runtime.spawn(async move { events.send(event).await });
        }
    }
}

/// Forgets a question when its call is dropped, answered or not. One that goes unanswered (its
/// call settled it otherwise, or went away) is withdrawn from the hosts that show it.
struct Waiting {
    shared: Arc<Shared>,
    id: String,
}

impl Drop for Waiting {
    fn drop(&mut self) {
        if self.shared.pending().remove(&self.id).is_some() {
            self.shared.tell(Event::PermissionWithdrawn {
                session_id: self.shared.session.clone(),
                id: self.id.clone(),
            });
        }
    }
}

fn refused() -> Answer {
    Answer::Deny { instruction: None }
}

impl Approver for Desk {
    fn park(&self, question: Question) -> Option<BoxFuture<'static, Result<String, String>>> {
        let parking = self.parking.clone()?;
        Some(Box::pin(async move { parking.park(question).await }))
    }

    fn ask(&self, question: Question) -> BoxFuture<'static, Answer> {
        let asked = self.ask_or_recommend(question);
        Box::pin(async move { asked.await.answer })
    }

    /// A question of the model with a recommendation takes it once nobody answered within the
    /// delay, through [`Desk::answer`]: the hosts withdraw it as if a person had answered.
    fn ask_or_recommend(&self, question: Question) -> BoxFuture<'static, Answered> {
        let shared = self.shared.clone();
        let recommended = match &question.topic {
            Topic::Inquiry(inquiry) if !self.delay.is_zero() => {
                inquiry.recommended().map(|replies| Answer::Replied {
                    replies,
                    notes: Default::default(),
                })
            }
            // Going on here: the delay never hands a task off by itself.
            Topic::Delegation { .. } if !self.delay.is_zero() => Some(refused()),
            _ => None,
        };
        let delay = self.delay;
        let (call, agent) = CALLER
            .try_with(|caller| {
                let agent = (caller.depth > 0).then(|| caller.session.to_string());
                (
                    Some(caller.call.to_string()).filter(|call| !call.is_empty()),
                    agent,
                )
            })
            .unwrap_or_default();
        Box::pin(async move {
            let id = format!("perm-{}", shared.next.fetch_add(1, Ordering::Relaxed));
            let (answer, reply) = oneshot::channel();
            let waiter = Waiter {
                question: question.clone(),
                reply: answer,
            };
            shared.pending().insert(id.clone(), waiter);
            let waiting = Waiting {
                shared: shared.clone(),
                id: id.clone(),
            };
            let request = Event::PermissionRequest {
                session_id: shared.session.clone(),
                id,
                question,
                call,
                agent,
            };
            let answered = |answer| Answered {
                answer,
                by_delay: false,
            };
            if shared.events.send(request).await.is_err() {
                return answered(refused());
            }
            let Some(recommended) = recommended else {
                return answered(reply.await.unwrap_or_else(|_| refused()));
            };
            let mut reply = reply;
            tokio::select! {
                given = &mut reply => answered(given.unwrap_or_else(|_| refused())),
                () = tokio::time::sleep(delay) => {
                    let by_delay = shared.answer(&waiting.id, recommended);
                    Answered {
                        answer: reply.await.unwrap_or_else(|_| refused()),
                        by_delay,
                    }
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use tmrw_tools::{ApprovedMode, Topic};

    use super::*;

    async fn answered(topic: Topic, answer: Answer) -> Answer {
        let (events, mut sent) = mpsc::channel(4);
        let desk = Desk::new(SessionId("s".into()), events);
        let question = Question {
            tool: "t".into(),
            agent: None,
            topic,
        };
        let asked = tokio::spawn(desk.ask(question));
        let Some(Event::PermissionRequest { id, .. }) = sent.recv().await else {
            panic!("a question is sent");
        };
        desk.answer(&id, answer);
        asked.await.unwrap()
    }

    /// Answered in the web while the screen is behind on its events: the screen still hears it.
    #[tokio::test]
    async fn an_answer_reaches_a_client_slow_to_read() {
        let (events, mut sent) = mpsc::channel(1);
        let desk = Desk::new(SessionId("s".into()), events.clone());
        let question = Question {
            tool: "t".into(),
            agent: None,
            topic: Topic::EnterPlan,
        };
        let asked = tokio::spawn(desk.ask(question));
        let Some(Event::PermissionRequest { id, .. }) = sent.recv().await else {
            panic!("a question is sent");
        };
        let behind = Event::TurnStarted {
            session_id: SessionId("s".into()),
            at: 0,
        };
        events.try_send(behind).unwrap();
        desk.answer(&id, Answer::Allow);
        asked.await.unwrap();
        assert!(matches!(sent.recv().await, Some(Event::TurnStarted { .. })));
        let resolved = tokio::time::timeout(Duration::from_secs(5), sent.recv()).await;
        assert!(
            matches!(&resolved, Ok(Some(Event::PermissionResolved { id: told, .. })) if *told == id),
            "{resolved:?}"
        );
    }

    #[tokio::test]
    async fn an_answer_the_question_does_not_take_is_a_refusal() {
        let mode = Answer::AllowIn {
            mode: ApprovedMode::AcceptEdits,
        };
        let call = Topic::Call {
            summary: "ls".into(),
            reason: "r".into(),
            rule: None,
            caution: None,
        };
        assert_eq!(answered(call.clone(), mode.clone()).await, refused());
        assert_eq!(answered(Topic::EnterPlan, mode.clone()).await, refused());
        assert_eq!(answered(call, Answer::Allow).await, Answer::Allow);
        let plan = Topic::ExitPlan {
            plan: None,
            file: None,
        };
        assert_eq!(answered(plan, mode.clone()).await, mode);
    }

    #[tokio::test]
    async fn a_call_that_asks_is_named_with_its_question() {
        let (events, mut sent) = mpsc::channel(4);
        let desk = Desk::new(SessionId("s".into()), events);
        let question = Question {
            tool: "Edit".into(),
            agent: None,
            topic: Topic::Call {
                summary: "a.rs".into(),
                reason: "r".into(),
                rule: None,
                caution: None,
            },
        };
        let caller = tmrw_tools::Caller {
            session: "s".into(),
            model: "m".into(),
            depth: 0,
            call: "toolu_1".into(),
            prompt_id: None,
            effort: None,
            agent_type: None,
        };
        let subagent = tmrw_tools::Caller {
            session: "agent-7".into(),
            depth: 1,
            ..caller.clone()
        };
        let asking = desk.clone();
        let call_question = question.clone();
        let asked =
            tokio::spawn(CALLER.scope(caller, async move { asking.ask(call_question).await }));
        let Some(Event::PermissionRequest {
            id, call, agent, ..
        }) = sent.recv().await
        else {
            panic!("a question is sent");
        };
        assert_eq!(call.as_deref(), Some("toolu_1"));
        assert_eq!(agent, None, "the session itself asks");
        desk.answer(&id, Answer::Allow);
        asked.await.unwrap();
        assert!(matches!(
            sent.recv().await,
            Some(Event::PermissionResolved { .. })
        ));

        let asking = desk.clone();
        let call_question = question.clone();
        let asked =
            tokio::spawn(CALLER.scope(subagent, async move { asking.ask(call_question).await }));
        let Some(Event::PermissionRequest { id, agent, .. }) = sent.recv().await else {
            panic!("a question is sent");
        };
        assert_eq!(agent.as_deref(), Some("agent-7"));
        desk.answer(&id, Answer::Allow);
        asked.await.unwrap();
        assert!(matches!(
            sent.recv().await,
            Some(Event::PermissionResolved { .. })
        ));

        let asked = tokio::spawn(desk.ask(question));
        let Some(Event::PermissionRequest { id, call, .. }) = sent.recv().await else {
            panic!("a question is sent");
        };
        assert_eq!(call, None, "outside a call");
        desk.answer(&id, Answer::Allow);
        asked.await.unwrap();
        assert!(matches!(
            sent.recv().await,
            Some(Event::PermissionResolved { .. })
        ));
    }

    #[tokio::test]
    async fn an_answer_is_told_to_every_host() {
        let (events, mut sent) = mpsc::channel(4);
        let desk = Desk::new(SessionId("s".into()), events);
        let call = Topic::Call {
            summary: "ls".into(),
            reason: "r".into(),
            rule: None,
            caution: None,
        };
        let question = |topic: Topic| Question {
            tool: "t".into(),
            agent: None,
            topic,
        };
        let first = tokio::spawn(desk.ask(question(call.clone())));
        let Some(Event::PermissionRequest { id: one, .. }) = sent.recv().await else {
            panic!("a question is sent");
        };
        let second = tokio::spawn(desk.ask(question(call)));
        let Some(Event::PermissionRequest { id: two, .. }) = sent.recv().await else {
            panic!("a question is sent");
        };
        desk.answer(&two, Answer::Allow);
        let Some(Event::PermissionResolved { id, .. }) = sent.recv().await else {
            panic!("the answer is told");
        };
        assert_eq!(id, two, "only the question answered goes");
        second.await.unwrap();
        desk.answer(&two, Answer::Allow);
        desk.answer(&one, Answer::Allow);
        first.await.unwrap();
        let Some(Event::PermissionResolved { id, .. }) = sent.recv().await else {
            panic!("the answer is told");
        };
        assert_eq!(id, one, "an answer given twice is told once");
    }

    #[tokio::test(start_paused = true)]
    async fn a_question_nobody_answers_takes_its_recommendation_and_is_withdrawn() {
        let option = |label: &str| tmrw_tools::InquiryOption {
            label: label.into(),
            description: "-".into(),
            preview: None,
            undo: None,
        };
        let question = Question {
            tool: "AskUserQuestion".into(),
            agent: None,
            topic: Topic::Inquiry(
                tmrw_tools::Inquiry::new(vec![tmrw_tools::InquiryQuestion {
                    question: "Which?".into(),
                    header: "H".into(),
                    options: vec![option("a (Recommended)"), option("b")],
                    multi_select: false,
                }])
                .unwrap(),
            ),
        };
        let (events, mut sent) = mpsc::channel(4);
        let desk = Desk::new(SessionId("s".into()), events).with_delay(Duration::from_secs(60));
        let asked = tokio::spawn(desk.ask_or_recommend(question.clone()));
        let Some(Event::PermissionRequest { id: asked_id, .. }) = sent.recv().await else {
            panic!("a question is sent");
        };
        let answered = asked.await.unwrap();
        assert!(answered.by_delay);
        assert_eq!(
            answered.answer,
            Answer::Replied {
                replies: [(
                    "Which?".to_owned(),
                    tmrw_tools::Reply::Picked(vec!["a (Recommended)".into()])
                )]
                .into(),
                notes: Default::default(),
            }
        );
        let Some(Event::PermissionResolved { id, .. }) = sent.recv().await else {
            panic!("the hosts withdraw the question");
        };
        assert_eq!(id, asked_id);

        let asked = tokio::spawn(desk.ask_or_recommend(question));
        let Some(Event::PermissionRequest { id, .. }) = sent.recv().await else {
            panic!("a question is sent");
        };
        desk.answer(&id, Answer::Deny { instruction: None });
        assert!(!asked.await.unwrap().by_delay, "a person answered first");
    }

    #[tokio::test]
    async fn replies_answer_an_inquiry_and_nothing_else() {
        let option = |label: &str| tmrw_tools::InquiryOption {
            label: label.into(),
            description: "-".into(),
            preview: None,
            undo: None,
        };
        let inquiry = Topic::Inquiry(
            tmrw_tools::Inquiry::new(vec![tmrw_tools::InquiryQuestion {
                question: "Which?".into(),
                header: "H".into(),
                options: vec![option("a"), option("b")],
                multi_select: false,
            }])
            .unwrap(),
        );
        let replied = Answer::Replied {
            replies: [("Which?".to_owned(), tmrw_tools::Reply::Wrote("c".into()))].into(),
            notes: [("Which?".to_owned(), "only on Linux".to_owned())].into(),
        };
        assert_eq!(answered(inquiry.clone(), replied.clone()).await, replied);
        assert_eq!(answered(inquiry.clone(), Answer::Allow).await, refused());
        let mode = Answer::AllowIn {
            mode: ApprovedMode::Default,
        };
        assert_eq!(answered(inquiry, mode).await, refused());
        let call = Topic::Call {
            summary: "ls".into(),
            reason: "r".into(),
            rule: None,
            caution: None,
        };
        let plan = Topic::ExitPlan {
            plan: None,
            file: None,
        };
        for other in [call, Topic::EnterPlan, plan] {
            assert_eq!(answered(other, replied.clone()).await, refused());
        }
    }
}
