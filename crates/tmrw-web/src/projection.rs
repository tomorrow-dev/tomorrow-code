//! The events of a session, as the web page of the session reads them: a pure projection, without
//! daemon or clock of its own (`now` comes with each event). It keeps the window of the last turns
//! only; the older ones are read again from the journal by pages ([`SessionProjection::dropped`]).

use std::collections::{BTreeMap, VecDeque};

use tmrw_config::Lang;
use tmrw_core::{
    Activity, EditDiff, Event, Interruption, ModelRefusal, PlanStep, Proposal, Refusal, SessionId,
    StepState, TestReport, ToolTitle, TurnRecap, WindowPace,
};
use tmrw_provider::{ContentBlock, ResultBlock, ToolContent, Usage};
use tmrw_web_types::{
    Block, BodyPart, CacheMissCount, ChangedFile, CheckoutInfo, ContextCache, ContextGroup,
    ContextItem, ContextMap, DetailChange, DetailDelta, DiffKind, DiffLine, Heading, Mate,
    PermissionMode, Phrase, QueuedItem, QuotaPace, Recap, ReviewSummary, Session, SessionDetail,
    SessionHead, SessionState, Step, StepKind, StepStatus, TermKind, TermLine, Timestamp, Todo,
    Turn, UserMessage, Waiting,
};

/// Turns kept in memory.
const WINDOW: usize = 24;
/// Lines of output kept on a step.
const OUTPUT_LINES: usize = 40;

/// What identifies a session and does not come from its events.
pub struct SessionIdentity {
    pub id: SessionId,
    pub title: String,
    pub project: String,
    pub account: String,
    pub model: String,
    pub host: String,
    pub worktree: String,
    pub journal: String,
    pub permission: PermissionMode,
    pub started_at: Timestamp,
    /// Why the auto mode has no classifier for this session, as its host's settings say.
    pub classifier: Option<tmrw_core::AutoUnavailable>,
    /// The version of the `tmrw` build that serves the session.
    pub version: String,
}

/// The text block a page holds at its index of a turn.
/// The text of a block that streams: an answer, or the reasoning still running.
fn streamed_text(block: &Block) -> Option<&str> {
    match block {
        Block::Text { text } => Some(text),
        Block::Step { step } if step.id == "thinking" => match step.body.as_slice() {
            [BodyPart::Text { text }] => Some(text),
            _ => None,
        },
        _ => None,
    }
}

struct SentText {
    turn: String,
    index: u32,
    text: String,
}

/// The state of one session, fed one event at a time.
pub struct SessionProjection {
    identity: SessionIdentity,
    seq: u64,
    state: SessionState,
    status: String,
    branch: String,
    turns: VecDeque<Turn>,
    dropped: u64,
    pending_prompt: Option<(String, Timestamp)>,
    turn_started: u64,
    turn_cost: f64,
    streaming_text: Option<String>,
    thinking: Option<String>,
    /// The last state of the block that streams, not sent yet: the caller sends it with the next
    /// change or on its beat ([`SessionProjection::flush`]), not at every piece.
    held: Option<DetailChange>,
    /// The text block the pages hold, as the last delta left it: what a streaming block goes on from.
    sent: Option<SentText>,
    /// The answers go out whole, when their message ends: the pieces of text are not shown.
    whole_answers: bool,
    recap: TurnRecap,
    edits: BTreeMap<String, EditDiff>,
    /// The heading of a running call once it is done, in the past.
    done: BTreeMap<String, Heading>,
    calls: BTreeMap<String, usize>,
    plan: Vec<PlanStep>,
    subagents: BTreeMap<String, u64>,
    files: BTreeMap<String, (u32, u32)>,
    /// The changed files before "Undo all", back on the redo that follows it.
    undone_files: BTreeMap<String, (u32, u32)>,
    context: ContextMap,
    context_pct: u8,
    cache_pct: u8,
    cost: String,
    budget_pct: Option<u16>,
    standing: Option<tmrw_web_types::AccountStanding>,
    models: Vec<tmrw_web_types::ModelChoice>,
    queued: Vec<QueuedItem>,
    waiting: Option<Waiting>,
    /// What the turn that runs did so far, while it runs.
    pulse: Option<TurnPulse>,
    /// What the line that waits said before a hook put its `statusMessage` there, and that message.
    hook_wait: Option<(String, String)>,
    quota: Option<Vec<QuotaPace>>,
    checkout: Option<CheckoutInfo>,
    review: Option<ReviewSummary>,
    diff: Option<tmrw_web_types::DiffSheet>,
    asks: Vec<tmrw_web_types::Ask>,
    /// The calls that ask the person, by call id, until their result gives the answers.
    asking: BTreeMap<String, (String, serde_json::Value)>,
    answered: Vec<tmrw_web_types::AnsweredQuestion>,
    permissions: Vec<tmrw_web_types::Permission>,
    /// What the `Edit` and `Write` calls without a result propose, by call id.
    proposed: BTreeMap<String, Proposal>,
    /// What the calls that wait for a permission propose, by request id: what `e` rewrites.
    proposals: BTreeMap<String, Proposal>,
    mission: Vec<tmrw_web_types::MissionNode>,
    /// The calls that may launch a background task, by call id, until their result names it.
    launching: BTreeMap<String, tmrw_web_types::BackgroundTask>,
    tasks: Vec<tmrw_web_types::BackgroundTask>,
    commands: Vec<tmrw_core::CommandEntry>,
    history: Vec<String>,
    story: Option<tmrw_web_types::AgentStory>,
    /// The state the session last pushed.
    progress: Option<tmrw_web_types::ProgressLine>,
    /// The fast tier is on, which keeps the auto mode out of reach.
    fast: bool,
    /// The messages of other sessions held for the user, by id.
    inbound: Vec<String>,
    /// The effort and the sandbox mode the session last told.
    effort: Option<String>,
    sandbox: Option<String>,
    /// The state and status the session had before it waited for the user: what it goes back to
    /// once nothing waits any more.
    resume: Option<(SessionState, String)>,
}

impl SessionProjection {
    pub fn new(identity: SessionIdentity) -> Self {
        Self {
            identity,
            seq: 0,
            state: SessionState::Waiting,
            status: String::new(),
            branch: String::new(),
            turns: VecDeque::new(),
            dropped: 0,
            pending_prompt: None,
            turn_started: 0,
            turn_cost: 0.0,
            streaming_text: None,
            thinking: None,
            held: None,
            sent: None,
            whole_answers: false,
            recap: TurnRecap::default(),
            edits: BTreeMap::new(),
            done: BTreeMap::new(),
            calls: BTreeMap::new(),
            plan: Vec::new(),
            subagents: BTreeMap::new(),
            files: BTreeMap::new(),
            undone_files: BTreeMap::new(),
            context: ContextMap {
                total_k: 0,
                free_k: 0,
                compaction_k: 0,
                groups: Vec::new(),
                pins: Vec::new(),
                cache: None,
                detail: None,
            },
            context_pct: 0,
            cache_pct: 0,
            cost: money(0.0),
            budget_pct: None,
            standing: None,
            models: Vec::new(),
            queued: Vec::new(),
            waiting: None,
            pulse: None,
            hook_wait: None,
            quota: None,
            checkout: None,
            review: None,
            diff: None,
            asks: Vec::new(),
            asking: BTreeMap::new(),
            answered: Vec::new(),
            permissions: Vec::new(),
            proposed: BTreeMap::new(),
            proposals: BTreeMap::new(),
            mission: Vec::new(),
            launching: BTreeMap::new(),
            tasks: Vec::new(),
            commands: Vec::new(),
            history: Vec::new(),
            story: None,
            progress: None,
            fast: false,
            inbound: Vec::new(),
            effort: None,
            sandbox: None,
            resume: None,
        }
    }

    /// The questions of the model that wait for an answer.
    pub fn asks(&self) -> &[tmrw_web_types::Ask] {
        &self.asks
    }

    /// The permissions that wait for an answer.
    pub fn permissions(&self) -> &[tmrw_web_types::Permission] {
        &self.permissions
    }

    /// What the call behind the permission `request` proposes to write, when it is an edit.
    pub fn proposal(&self, request: &str) -> Option<&Proposal> {
        self.proposals.get(request)
    }

    /// The number of the last delta.
    pub fn seq(&self) -> u64 {
        self.seq
    }

    /// Numbers the next deltas after `base`: a page built again must not reuse the numbers its
    /// clients already hold, or they would resume on deltas of another history.
    pub fn number_from(&mut self, base: u64) {
        self.seq = self.seq.max(base);
    }

    /// Turns that left the window since the start: the journal holds them.
    pub fn dropped(&self) -> u64 {
        self.dropped
    }

    /// The prompt the next turn answers, which no event carries.
    /// A read-only page of a subagent from its journaled `messages`: each prompt it got opens a
    /// turn that its answers and calls fill; `ended` closes the last one.
    pub fn replay(
        identity: SessionIdentity,
        messages: &[tmrw_provider::Message],
        ended: bool,
    ) -> Self {
        Self::replay_noticing(identity, messages, ended, &[])
    }

    /// `replay`, with an advice under the turn of the message that ends the run it follows:
    /// each `(count, cause)` of `stops` says that the run whose messages end at the `count`th
    /// stopped without a result for `cause`; the page tells it, the session does not fail.
    pub fn replay_noticing(
        identity: SessionIdentity,
        messages: &[tmrw_provider::Message],
        ended: bool,
        stops: &[(usize, String)],
    ) -> Self {
        let at = identity.started_at.max(0) as u64;
        let session_id = identity.id.clone();
        let mut page = Self::new(identity);
        let end = Event::TurnEnd {
            session_id: session_id.clone(),
            stop_reason: tmrw_provider::StopReason::EndTurn,
            usage: Usage::default(),
        };
        let start = Event::TurnStarted {
            session_id: session_id.clone(),
            at,
        };
        let mut open = false;
        for (seen, message) in messages.iter().enumerate() {
            page.stops_at(seen, stops);
            if message.role == tmrw_provider::Role::Assistant {
                if !open {
                    page.apply(&start, at);
                    open = true;
                }
                page.apply(
                    &Event::AssistantMessage {
                        session_id: session_id.clone(),
                        message: message.clone(),
                        usage: Usage::default(),
                        stop_reason: tmrw_provider::StopReason::EndTurn,
                        api_ms: 0,
                        effort: None,
                    },
                    at,
                );
                for block in &message.content {
                    if let ContentBlock::ToolUse { id, name, input } = block {
                        let call = Event::ToolCall {
                            session_id: session_id.clone(),
                            id: id.clone(),
                            name: name.clone(),
                            input: input.clone(),
                        };
                        page.apply(&call, at);
                    }
                }
                continue;
            }
            let text: String = message
                .content
                .iter()
                .filter_map(|block| match block {
                    ContentBlock::Text { text, .. } => Some(text.as_str()),
                    _ => None,
                })
                .collect();
            if !text.is_empty() {
                if open {
                    page.apply(&end, at);
                }
                page.submitted(text.clone(), at as Timestamp);
                page.apply(&start, at);
                open = true;
            }
            for (id, is_error, summary) in notified(&text) {
                let ended = Event::BackgroundResult {
                    session_id: session_id.clone(),
                    id: id.to_owned(),
                    content: summary.to_owned().into(),
                    is_error,
                };
                page.apply(&ended, at);
            }
            for block in &message.content {
                if let ContentBlock::ToolResult {
                    tool_use_id,
                    content,
                    is_error,
                } = block
                {
                    let result = Event::ToolResult {
                        session_id: session_id.clone(),
                        id: tool_use_id.clone(),
                        content: content.clone(),
                        is_error: *is_error,
                        refusal: None,
                        masked: 0,
                    };
                    page.apply(&result, at);
                }
            }
        }
        page.stops_at(messages.len(), stops);
        if open && ended {
            page.apply(&end, at);
        }
        page
    }

    /// The advices of `stops` for the runs that ended after `seen` messages.
    fn stops_at(&mut self, seen: usize, stops: &[(usize, String)]) {
        for (_, cause) in stops.iter().filter(|(count, _)| *count == seen) {
            let text: String = Phrase::new("daemon.agent_stopped")
                .with(cause.as_str())
                .into();
            self.notice("warn", text, &mut Vec::new());
        }
    }

    /// The branch the session starts on, until a checkout tells another.
    pub fn on_branch(mut self, branch: String) -> Self {
        if self.branch.is_empty() {
            self.branch = branch;
        }
        self
    }

    pub fn submitted(&mut self, text: String, at: Timestamp) {
        self.pending_prompt = Some((text, at));
    }

    pub fn head(&self) -> SessionHead {
        let id = &self.identity;
        SessionHead {
            id: id.id.0.clone(),
            title: id.title.clone(),
            state: self.state,
            branch: self.branch.clone(),
            project: id.project.clone(),
            ticket: None,
            context_pct: self.context_pct,
            cache_pct: self.cache_pct,
            cost: self.cost.clone(),
            budget_pct: self.budget_pct,
            model: id.model.clone(),
            account: id.account.clone(),
            permission: id.permission,
            worktree: id.worktree.clone(),
            journal: id.journal.clone(),
            host: id.host.clone(),
            version: id.version.clone(),
            auto_unavailable: match self.fast {
                true => Some(tmrw_core::AutoUnavailable::FastMode),
                false => id.classifier,
            },
            standing: self.standing.clone(),
            effort: self.effort.clone(),
            sandbox: self.sandbox.clone(),
        }
    }

    /// The line of the session in the Vue and in Sessions.
    pub fn row(&self) -> Session {
        let ended = matches!(self.state, SessionState::Done | SessionState::Failed);
        Session {
            id: self.identity.id.0.clone(),
            title: self.identity.title.clone(),
            project: self.identity.project.clone(),
            branch: self.branch.clone(),
            state: self.state,
            status: self.status.clone(),
            account: self.identity.account.clone(),
            started_at: self.identity.started_at,
            ended_at: ended.then_some(self.identity.started_at.max(self.turn_started as i64)),
            objective: None,
            ticket: None,
            segments: Vec::new(),
            host: None,
            progress: self.progress.clone(),
            resumes_at: None,
            running: Vec::new(),
            doing: None,
            model: None,
            step: None,
        }
    }

    /// The account of the session and what its windows leave, as the host reads them now.
    pub fn stand(&mut self, standing: Option<tmrw_web_types::AccountStanding>) {
        self.standing = standing;
    }

    /// The state the host gives a session whose worker is gone (`Done`, `Failed`): a turn the
    /// journal left open is over, so the page no longer says it thinks.
    pub fn ended(&mut self, state: SessionState) {
        if matches!(state, SessionState::Done | SessionState::Failed)
            && matches!(self.state, SessionState::Working | SessionState::Waiting)
        {
            self.state = state;
            self.waiting = None;
            self.pulse = None;
        }
    }

    /// The models `/model` offers, as the host lists them now.
    pub fn offer(&mut self, models: Vec<tmrw_web_types::ModelChoice>) {
        self.models = models;
    }

    pub fn detail(&self) -> SessionDetail {
        SessionDetail {
            seq: self.seq,
            head: self.head(),
            turns: self.turns.iter().cloned().collect(),
            team: self.team(),
            todos: self.todos(),
            files: self.changed_files(),
            context: self.context.clone(),
            queued: self.queued.clone(),
            waiting: self.waiting.clone(),
            pulse: self.pulse.as_ref().map(TurnPulse::wire),
            quota: self.quota.clone(),
            checkout: self.checkout.clone(),
            review: self.review.clone(),
            diff: self.diff.clone(),
            asks: self.asks.clone(),
            permissions: self.permissions.clone(),
            mission: self.mission.clone(),
            tasks: self.tasks.clone(),
            commands: self.commands.clone(),
            history: self.history.clone(),
            models: self.models.clone(),
            story: self.story.clone(),
            progress: self.progress.clone(),
            answered: self.answered.clone(),
        }
    }

    /// Takes one event of the session, at `now` (Unix seconds); the changes it makes, numbered.
    pub fn apply(&mut self, event: &Event, now: u64) -> Vec<DetailDelta> {
        let mut changes = Vec::new();
        if event_session(event) == Some(&self.identity.id) {
            self.project(event, now, &mut changes);
        }
        if !changes.is_empty()
            && let Some(held) = self.held.take()
        {
            changes.insert(0, self.release(held));
        }
        self.number(changes)
    }

    /// From now on the pieces of an answer are not shown: the block comes whole with its message.
    pub fn whole_answers(&mut self, on: bool) {
        self.whole_answers = on;
    }

    /// Whether a piece of the block that streams waits for [`SessionProjection::flush`].
    pub fn holding(&self) -> bool {
        self.held.is_some()
    }

    /// The last state of the block that streams, when some pieces were not sent yet.
    pub fn flush(&mut self) -> Vec<DetailDelta> {
        let held = self.held.take().map(|held| self.release(held));
        self.number(held.into_iter().collect())
    }

    /// The held change as the pages get it: a text block that grew since the last delta goes out as
    /// what it added (the whole block each time would make the stream grow with the square of the answer).
    fn release(&mut self, change: DetailChange) -> DetailChange {
        let DetailChange::BlockSet { turn, index, block } = &change else {
            return change;
        };
        let Some(text) = streamed_text(block) else {
            return change;
        };
        let known = self.sent.replace(SentText {
            turn: turn.clone(),
            index: *index,
            text: text.to_owned(),
        });
        match known {
            Some(known)
                if known.turn == *turn
                    && known.index == *index
                    && text.starts_with(&known.text) =>
            {
                DetailChange::BlockAppend {
                    turn: turn.clone(),
                    index: *index,
                    from: known.text.encode_utf16().count() as u32,
                    text: text[known.text.len()..].to_owned(),
                }
            }
            _ => change,
        }
    }

    fn number(&mut self, changes: Vec<DetailChange>) -> Vec<DetailDelta> {
        changes
            .into_iter()
            .map(|change| {
                self.seq += 1;
                DetailDelta {
                    seq: self.seq,
                    change,
                }
            })
            .collect()
    }

    fn project(&mut self, event: &Event, now: u64, out: &mut Vec<DetailChange>) {
        match event {
            Event::TurnStarted { at, .. } => self.begin_turn(*at, out),
            Event::FastModeChanged { on, .. } => {
                self.fast = *on;
                out.push(DetailChange::HeadSet {
                    head: Box::new(self.head()),
                });
            }
            Event::TextDelta { text, .. } => {
                self.pulse_with(out, |pulse| pulse.stream(text, false, now));
                if !self.whole_answers {
                    self.text_delta(text, out);
                }
            }
            Event::ThinkingDelta { text, .. } => {
                self.pulse_with(out, |pulse| pulse.stream(text, true, now));
                self.thinking_delta(text, out);
            }
            Event::AssistantMessage { message, usage, .. } => {
                self.pulse_with(out, |pulse| pulse.message(usage.output_tokens, now));
                self.assistant_message(message.content.iter(), usage, out)
            }
            Event::ToolCall {
                id, name, input, ..
            } => {
                self.pulse_with(out, |pulse| pulse.tool(now));
                if let Some(task) = launched_task(name, input, now) {
                    self.launching.insert(id.clone(), task);
                }
                if let Some(proposal) = Proposal::of(name, input) {
                    self.proposed.insert(id.clone(), proposal);
                }
                if name == "AskUserQuestion" {
                    self.asking
                        .insert(id.clone(), (name.clone(), input.clone()));
                }
                self.tool_call(id, name, input, now, out)
            }
            Event::ToolProgress { id, lines, .. } => self.tool_progress(id, lines, out),
            Event::BashEditDiff { id, diff, .. } => self.bash_diff(id, diff, out),
            Event::Security { id, event, .. } => {
                if let Some(reason) = event.accord() {
                    self.update_step(id, out, |step| {
                        step.body.push(BodyPart::Allowed {
                            reason: reason.to_owned(),
                        })
                    });
                }
            }
            Event::ToolResult {
                id,
                content,
                is_error,
                refusal,
                ..
            } => {
                self.proposed.remove(id);
                if let Some((tool, input)) = self.asking.remove(id) {
                    let answers = tmrw_tools::answers_of(&tool, &input, &content.text());
                    if !answers.is_empty() && !*is_error {
                        self.answered
                            .extend(answers.into_iter().map(|(question, answer)| {
                                tmrw_web_types::AnsweredQuestion { question, answer }
                            }));
                        out.push(DetailChange::AnsweredSet {
                            answered: self.answered.clone(),
                        });
                    }
                }
                if let Some(mut task) = self.launching.remove(id)
                    && !*is_error
                    && let Some(launched) = launched_id(&content.text())
                {
                    task.id = launched;
                    task.output = launched_output(&content.text());
                    self.tasks.push(task);
                    out.push(DetailChange::TasksSet {
                        tasks: self.tasks.clone(),
                    });
                }
                self.tool_result(id, content, *is_error, refusal.as_ref(), out)
            }
            Event::BackgroundResult {
                id,
                content,
                is_error,
                ..
            } => {
                if let Some(task) = self
                    .tasks
                    .iter_mut()
                    .find(|task| task.ended_at.is_none() && task.id == *id)
                {
                    task.ended_at = Some(now as i64);
                    task.state = if *is_error {
                        SessionState::Failed
                    } else {
                        SessionState::Done
                    };
                    task.report = content.text();
                    out.push(DetailChange::TasksSet {
                        tasks: self.tasks.clone(),
                    });
                }
            }
            Event::SubagentActivity {
                id, title, tool, ..
            } => {
                if let Some(task) = self
                    .tasks
                    .iter_mut()
                    .find(|task| task.ended_at.is_none() && task.id == *id)
                {
                    task.doing = Some(title.clone());
                    task.tool = Some(tool.clone());
                    task.seen_at = Some(now as i64);
                    task.asking = None;
                    out.push(DetailChange::TasksSet {
                        tasks: self.tasks.clone(),
                    });
                }
            }
            Event::AgentTranscript {
                id, lines, running, ..
            } => {
                let story = tmrw_web_types::AgentStory {
                    id: id.clone(),
                    lines: lines
                        .iter()
                        .map(|line| tmrw_web_types::StoryLine {
                            role: line.role.clone(),
                            text: line.text.clone(),
                        })
                        .collect(),
                    running: *running,
                };
                self.story = Some(story.clone());
                out.push(DetailChange::StorySet { story });
            }
            Event::BackgroundStopped { .. } => {
                for task in self.tasks.iter_mut().filter(|task| task.ended_at.is_none()) {
                    task.ended_at = Some(now as i64);
                    task.state = SessionState::Paused;
                }
                out.push(DetailChange::TasksSet {
                    tasks: self.tasks.clone(),
                });
            }
            Event::TurnEnd { usage, .. } => self.end_turn(usage, now, out),
            Event::ExecutorTurn { model, .. } => {
                self.identity.model = model.clone();
                out.push(DetailChange::HeadSet {
                    head: Box::new(self.head()),
                });
            }
            Event::Context { report, .. } => self.context_report(report, out),
            Event::ContextChanged {
                change: tmrw_core::ContextChange::Pinned { text },
                ..
            } => {
                if !self.context.pins.contains(text) {
                    self.context.pins.push(text.clone());
                }
                out.push(DetailChange::ContextSet {
                    context: self.context.clone(),
                });
            }
            Event::Compacted {
                tokens_before,
                tokens_after,
                ..
            } => {
                let text = Phrase::new("daemon.compacted")
                    .with(tokens_before / 1000)
                    .with(tokens_after / 1000)
                    .into();
                // `compact`: shown as an info notice with the way back to the full history.
                self.notice("compact", text, out);
            }
            Event::CompactionFailed { message, .. } => {
                let text = Phrase::new("daemon.compaction_failed").with(message);
                self.notice("warn", text.into(), out);
            }
            Event::PermissionRequest {
                id,
                question,
                call,
                agent,
                ..
            } => {
                if let Some(proposal) = call.as_ref().and_then(|call| self.proposed.remove(call)) {
                    self.proposals.insert(id.clone(), proposal);
                }
                if let Some(task) = agent.as_ref().and_then(|agent| {
                    self.tasks
                        .iter_mut()
                        .find(|task| task.ended_at.is_none() && task.id == *agent)
                }) {
                    task.asking = Some(id.clone());
                    out.push(DetailChange::TasksSet {
                        tasks: self.tasks.clone(),
                    });
                }
                if let tmrw_tools::Topic::Inquiry(inquiry) = &question.topic {
                    self.asks.push(tmrw_web_types::Ask {
                        id: id.clone(),
                        agent: question.agent.clone(),
                        questions: inquiry
                            .questions()
                            .iter()
                            .map(|q| tmrw_web_types::AskQuestion {
                                question: q.question.clone(),
                                header: q.header.clone(),
                                multi_select: q.multi_select,
                                options: q
                                    .options
                                    .iter()
                                    .map(|o| tmrw_web_types::AskOption {
                                        label: o.label.clone(),
                                        description: o.description.clone(),
                                        preview: o.preview.clone(),
                                    })
                                    .collect(),
                            })
                            .collect(),
                    });
                    out.push(DetailChange::AsksSet {
                        asks: self.asks.clone(),
                    });
                } else {
                    let mut asked = permission(id, question);
                    asked.proposal = self.proposals.get(id).map(|p| p.text().to_owned());
                    self.permissions.push(asked);
                    out.push(DetailChange::PermissionsSet {
                        permissions: self.permissions.clone(),
                    });
                }
                self.wait();
                self.status = Phrase::new("daemon.waits_answer")
                    .with(&question.tool)
                    .into();
                self.waiting = Some(Waiting {
                    what: self.status.clone(),
                    since: now as i64,
                });
                out.push(DetailChange::WaitingSet {
                    waiting: self.waiting.clone(),
                });
                out.push(DetailChange::HeadSet {
                    head: Box::new(self.head()),
                });
            }
            Event::PermissionWithdrawn { id, .. } | Event::PermissionResolved { id, .. } => {
                self.settle(id, out);
            }
            Event::ModeChanged { mode, .. } => {
                self.identity.permission = PermissionMode::of(mode);
                out.push(DetailChange::HeadSet {
                    head: Box::new(self.head()),
                });
            }
            // The hook that runs says what it does on the line that waits, until it ends.
            Event::HookStatus { message, .. } => {
                self.pulse_with(out, |pulse| pulse.hook(message.clone()));
                let held = self.hook_wait.take();
                if let Some(waiting) = &mut self.waiting {
                    match (message, held) {
                        (Some(text), held) => {
                            // The line kept what it said before the first hook of a run.
                            let before = match held {
                                Some((before, said)) if said == waiting.what => before,
                                _ => waiting.what.clone(),
                            };
                            self.hook_wait = Some((before, text.clone()));
                            waiting.what.clone_from(text);
                        }
                        (None, Some((before, said))) if said == waiting.what => {
                            waiting.what = before;
                        }
                        (None, _) => {}
                    }
                    out.push(DetailChange::WaitingSet {
                        waiting: self.waiting.clone(),
                    });
                }
            }
            Event::ModelChanged { model, .. } => {
                self.identity.model = model.clone();
                out.push(DetailChange::HeadSet {
                    head: Box::new(self.head()),
                });
            }
            // The terminal kept its model: the pickers go back to it, and the page says why.
            Event::ModelRefused { model, reason, .. } => {
                let text = match reason {
                    ModelRefusal::Turn => Phrase::new("daemon.model_refused_turn").with(model),
                    ModelRefusal::Busy { task } => Phrase::new("daemon.model_refused_busy")
                        .with(model)
                        .with(task),
                    ModelRefusal::Shell => Phrase::new("daemon.model_refused_shell").with(model),
                    ModelRefusal::Unavailable => {
                        Phrase::new("daemon.model_refused_unavailable").with(model)
                    }
                };
                let text: String = text.into();
                let block = Block::Notice {
                    level: "warn".into(),
                    text: text.clone(),
                };
                // Before the first prompt there is no turn to hold it: the page still says it.
                if self.add_block(block, out).is_none() {
                    out.push(DetailChange::Notice {
                        level: "warn".into(),
                        text,
                    });
                }
                out.push(DetailChange::HeadSet {
                    head: Box::new(self.head()),
                });
            }
            Event::EffortChanged { effort, .. } => {
                self.effort = Some(effort.map_or("auto", |e| e.as_str()).to_owned());
                out.push(DetailChange::HeadSet {
                    head: Box::new(self.head()),
                });
            }
            Event::SandboxChanged { mode, .. } => {
                self.sandbox = Some(mode.clone());
                out.push(DetailChange::HeadSet {
                    head: Box::new(self.head()),
                });
            }
            Event::Rewound {
                head_moved: Some(moved),
                conversation,
                code,
                ..
            } => {
                self.notice_kept(code.as_ref(), out);
                self.notice("warn", head_moved_notice(moved), out);
                if let Ok(Some(prompt)) = conversation {
                    self.rewind_cut(prompt, out);
                }
            }
            Event::Rewound {
                conversation: Ok(Some(prompt)),
                code,
                ..
            } => {
                self.notice_kept(code.as_ref(), out);
                self.rewind_cut(prompt, out);
            }
            Event::Rewound { code, .. } => self.notice_kept(code.as_ref(), out),
            Event::SessionUndone {
                undo: Ok(tmrw_core::UndoAll::Restored { paths }),
                ..
            } if !paths.is_empty() => {
                self.notice(
                    "info",
                    Phrase::new("daemon.undone_all")
                        .with(paths.len().to_string())
                        .into(),
                    out,
                );
                self.undone_files = std::mem::take(&mut self.files);
                out.push(DetailChange::FilesSet { files: Vec::new() });
            }
            Event::Undone {
                undo: Ok(tmrw_core::Undo::Restored { paths, .. }),
                ..
            } if !paths.is_empty() && !self.undone_files.is_empty() => {
                self.files = std::mem::take(&mut self.undone_files);
                out.push(DetailChange::FilesSet {
                    files: self.changed_files(),
                });
            }
            Event::SessionUndone {
                undo: Ok(tmrw_core::UndoAll::Published { commits }),
                ..
            } => self.notice(
                "warn",
                Phrase::new("daemon.undo_published")
                    .with(commits.to_string())
                    .into(),
                out,
            ),
            Event::InboundHeld { id, from, .. } => {
                self.inbound.push(id.clone());
                self.wait();
                self.status = Phrase::new("daemon.waits_message").with(from).into();
                self.waiting = Some(Waiting {
                    what: self.status.clone(),
                    since: now as i64,
                });
                out.push(DetailChange::WaitingSet {
                    waiting: self.waiting.clone(),
                });
                out.push(DetailChange::HeadSet {
                    head: Box::new(self.head()),
                });
            }
            Event::SubagentUsage { model, usage, .. } => {
                *self.subagents.entry(model.clone()).or_default() +=
                    usage.context_tokens() + usage.output_tokens;
                out.push(DetailChange::TeamSet { team: self.team() });
            }
            Event::Cost { cost, .. } => {
                self.cost = money(cost.spent_usd());
                self.budget_pct = cost.percent();
                out.push(DetailChange::HeadSet {
                    head: Box::new(self.head()),
                });
            }
            Event::Quota { windows, .. } => {
                self.quota = Some(windows.iter().map(quota_pace).collect());
                out.push(DetailChange::QuotaSet {
                    quota: self.quota.clone().unwrap_or_default(),
                });
            }
            Event::Plan { steps, .. } => {
                self.plan = steps.clone();
                out.push(DetailChange::TodosSet {
                    todos: self.todos(),
                });
                out.push(DetailChange::TeamSet { team: self.team() });
            }
            Event::Progress { progress, .. } => {
                let line = tmrw_web_types::ProgressLine::of(progress);
                self.progress = Some(line.clone());
                out.push(DetailChange::ProgressSet { progress: line });
                let done = progress
                    .done()
                    .iter()
                    .map(|item| match item.proof() {
                        Some(proof) => format!("{} ({proof})", item.text()),
                        None => item.text().to_owned(),
                    })
                    .collect();
                let unverified = progress
                    .done()
                    .iter()
                    .filter(|item| item.unverified())
                    .map(|item| item.text().to_owned())
                    .collect();
                let block = Block::Progress {
                    done,
                    unverified,
                    doing: progress.doing().to_vec(),
                    next: progress.next().map(str::to_owned),
                };
                self.add_block(block, out);
            }
            Event::Proof { proof, .. } => self.recap.proved(proof),
            Event::Findings { findings, .. } => {
                let findings = findings
                    .findings()
                    .iter()
                    .map(|finding| tmrw_web_types::Finding {
                        file: finding.file().to_owned(),
                        line: finding.line().map(|line| line as u32),
                        summary: finding.summary().to_owned(),
                        failure_scenario: finding.failure_scenario().to_owned(),
                        label: finding.label().to_owned(),
                        severity: finding.severity().map(|s| s.as_str().to_owned()),
                        verdict: finding.verdict().map(|v| v.as_str().to_owned()),
                        outcome: finding.outcome().map(|o| o.as_str().to_owned()),
                    })
                    .collect();
                self.add_block(Block::Findings { findings }, out);
            }
            Event::Checkout { checkout, .. } => {
                self.branch = checkout.branch().unwrap_or_default().to_owned();
                self.checkout = Some(CheckoutInfo {
                    worktree: checkout.worktree().to_owned(),
                    branch: checkout.branch().map(str::to_owned),
                    ahead: checkout.ahead(),
                    changed: checkout.changed(),
                });
                if let Some(checkout) = self.checkout.clone() {
                    out.push(DetailChange::CheckoutSet { checkout });
                }
                out.push(DetailChange::HeadSet {
                    head: Box::new(self.head()),
                });
            }
            // The prompts held for the end of the turn, merged, open the next one as one message.
            Event::Delivered {
                text,
                delivery: tmrw_core::Delivery::Turn,
                ..
            } => self.pending_prompt = Some((text.clone(), now as i64)),
            Event::Queue { prompts, .. } => {
                self.queued = prompts
                    .iter()
                    .map(|p| QueuedItem {
                        id: p.id(),
                        text: p.text().to_owned(),
                        after_turn: p.after_turn(),
                    })
                    .collect();
                out.push(DetailChange::QueuedSet {
                    queued: self.queued.clone(),
                });
            }
            Event::MissionView { nodes, .. } => {
                // A session shows only the node it runs: a conversation shows none.
                let me = &self.identity.id.0;
                self.mission = nodes
                    .iter()
                    .filter(|node| node.session_id.as_ref() == Some(me))
                    .map(|node| tmrw_web_types::MissionNode {
                        node: node.node as u32,
                        kind: node.kind.clone(),
                        title: node.title.clone(),
                        state: node.state.clone(),
                        depends_on: node.depends_on.iter().map(|id| *id as u32).collect(),
                        attempt: node.attempt,
                        cost_micro_usd: node.cost_micro_usd.clamp(0, i64::from(u32::MAX)) as u32,
                        step: node.step.as_ref().map(|step| tmrw_web_types::MissionStep {
                            ticket: step.ticket.clone(),
                            index: step.index,
                            count: step.count,
                            title: step.title.clone(),
                            criteria: step
                                .criteria
                                .iter()
                                .map(|c| tmrw_web_types::MissionCriterion {
                                    text: c.text.clone(),
                                    proved: c.proved,
                                })
                                .collect(),
                            files: step.files.clone(),
                        }),
                    })
                    .collect();
                out.push(DetailChange::MissionSet {
                    mission: self.mission.clone(),
                });
            }
            Event::Review {
                review: Ok(review), ..
            } => {
                self.review = Some(ReviewSummary {
                    files: review.files().len() as u32,
                    added: review.added() as u32,
                    removed: review.removed() as u32,
                    undone: review.undone() as u32,
                    earlier: review.earlier(),
                });
                if let Some(review) = self.review.clone() {
                    out.push(DetailChange::ReviewSet { review });
                }
            }
            Event::Diff { scope, patch, .. } => {
                let (patch, error) = match patch {
                    Ok(patch) => (patch.clone(), None),
                    Err(tmrw_core::SnapshotError::Failed { message }) => {
                        (String::new(), Some(message.clone()))
                    }
                    Err(tmrw_core::SnapshotError::Unavailable) => {
                        (String::new(), Some("snapshots unavailable".to_owned()))
                    }
                };
                let diff = tmrw_web_types::DiffSheet {
                    scope: *scope,
                    patch,
                    error,
                };
                self.diff = Some(diff.clone());
                out.push(DetailChange::DiffSet { diff });
            }
            Event::Interrupted { interruption, .. } => self.interrupted(interruption, out),
            Event::RequestRepaired { repairs, .. } => {
                for repair in repairs {
                    self.notice("info", format!("Request repaired: {repair}"), out);
                }
            }
            Event::AccountSwitch { switch, .. } => self.notice(
                "info",
                format!(
                    "Account {}: {} → {} ({})",
                    switch.provider, switch.from, switch.to, switch.reason
                ),
                out,
            ),
            Event::StreamRestarted { reason, .. } => {
                let text = Phrase::new("daemon.stream_restarted").with(reason);
                self.notice("info", text.into(), out);
            }
            Event::ModelFallback { fallback, .. } => self.notice(
                "info",
                format!(
                    "Model fallback: {} → {} ({})",
                    fallback.from, fallback.to, fallback.reason
                ),
                out,
            ),
            Event::HookWarning { message, .. } => self.notice("warn", message.clone(), out),
            Event::SkillsChanged { added, removed, .. } => {
                let sides = [
                    (added, "daemon.skills_added"),
                    (removed, "daemon.skills_removed"),
                ];
                for (names, key) in sides {
                    if !names.is_empty() {
                        let text = Phrase::new(key).with(names.join(", "));
                        self.notice("info", text.into(), out);
                    }
                }
            }
            Event::PromptStopped { message, .. } => self.notice("warn", message.clone(), out),
            Event::WorkspaceFallback { reason, .. } => self.notice(
                "info",
                Phrase::new("daemon.workspace_fallback").with(reason).into(),
                out,
            ),
            Event::WorktreeConflict {
                file,
                first,
                second,
                ..
            } => self.notice(
                "warn",
                Phrase::new("daemon.worktree_conflict")
                    .with(file)
                    .with(first)
                    .with(second)
                    .into(),
                out,
            ),
            Event::TaskEstimated {
                announcement,
                over_budget,
                ..
            } => self.notice(
                if *over_budget { "warn" } else { "info" },
                announcement.clone(),
                out,
            ),
            Event::WorktreesCleaned { count, .. } => {
                let text = Phrase::new("daemon.worktrees_cleaned").with(count);
                self.notice("info", text.into(), out)
            }
            Event::Commands { entries, error, .. } => {
                self.commands = entries.clone();
                out.push(DetailChange::CommandsSet {
                    commands: entries.clone(),
                });
                if let Some(error) = error {
                    self.notice("error", format!("/skills : {error}"), out);
                }
            }
            Event::Title { title, .. } => {
                if let Some(title) = title
                    && *title != self.identity.title
                {
                    self.identity.title = title.clone();
                    out.push(DetailChange::HeadSet {
                        head: Box::new(self.head()),
                    });
                }
            }
            Event::History { prompts, .. } => {
                self.history = prompts.clone();
                out.push(DetailChange::HistorySet {
                    history: prompts.clone(),
                });
            }
            Event::Insights { path, error, .. } => {
                let (level, text) = match (path, error) {
                    (_, Some(error)) => ("error", format!("/insights : {error}")),
                    (Some(path), None) => ("info", format!("Report written: {path}")),
                    (None, None) => ("info", "No session to report".to_owned()),
                };
                self.notice(level, text, out)
            }
            Event::Error { message, .. } => {
                self.notice("error", message.clone(), out);
                self.state = SessionState::Failed;
                self.status = message.clone();
                self.fail_running(out);
                out.push(DetailChange::HeadSet {
                    head: Box::new(self.head()),
                });
            }
            _ => {}
        }
    }

    /// `/rewind` cut the conversation before `prompt`: the turns from there go.
    fn rewind_cut(&mut self, prompt: &str, out: &mut Vec<DetailChange>) {
        if let Some(at) = self.turns.iter().rposition(|turn| turn.user.text == prompt) {
            let from = self.turns[at].id.clone();
            self.turns.truncate(at);
            out.push(DetailChange::TurnsCut { from });
        }
    }

    /// Names the files a rewind kept because the agent did not change them.
    fn notice_kept(
        &mut self,
        code: Option<&Result<tmrw_core::Undo, tmrw_core::SnapshotError>>,
        out: &mut Vec<DetailChange>,
    ) {
        if let Some(Ok(tmrw_core::Undo::Restored { kept, .. })) = code
            && !kept.is_empty()
        {
            let text = Phrase::new("daemon.rewind_kept")
                .with(kept.len().to_string())
                .with(kept.join(", "))
                .into();
            self.notice("info", text, out);
        }
    }

    fn notice(&mut self, level: &str, text: String, out: &mut Vec<DetailChange>) {
        self.add_block(
            Block::Notice {
                level: level.into(),
                text,
            },
            out,
        );
    }

    /// The session waits for the user: what it did before is kept for when nothing waits.
    fn wait(&mut self) {
        if self.state != SessionState::Waiting {
            self.resume = Some((self.state, self.status.clone()));
        }
        self.state = SessionState::Waiting;
    }

    /// The question `id` needs no answer any more, answered or withdrawn: only it goes, and the
    /// session goes back to what it did once nothing else waits.
    fn settle(&mut self, id: &str, out: &mut Vec<DetailChange>) {
        let mut settled = false;
        for task in &mut self.tasks {
            if task.asking.as_deref() == Some(id) {
                task.asking = None;
                settled = true;
            }
        }
        if settled {
            out.push(DetailChange::TasksSet {
                tasks: self.tasks.clone(),
            });
        }
        self.proposals.remove(id);
        let before = self.permissions.len();
        self.permissions.retain(|permission| permission.id != id);
        if self.permissions.len() != before {
            out.push(DetailChange::PermissionsSet {
                permissions: self.permissions.clone(),
            });
        }
        let before = self.asks.len();
        self.asks.retain(|ask| ask.id != id);
        if self.asks.len() != before {
            out.push(DetailChange::AsksSet {
                asks: self.asks.clone(),
            });
        }
        self.inbound.retain(|held| held != id);
        if self.state == SessionState::Waiting && self.nothing_waits() {
            let (state, status) = self
                .resume
                .take()
                .unwrap_or((SessionState::Working, "working".into()));
            self.state = state;
            self.status = status;
            self.waiting = None;
            out.push(DetailChange::WaitingSet { waiting: None });
            out.push(DetailChange::HeadSet {
                head: Box::new(self.head()),
            });
        }
    }

    fn nothing_waits(&self) -> bool {
        self.permissions.is_empty() && self.asks.is_empty() && self.inbound.is_empty()
    }

    fn clear_asks(&mut self, out: &mut Vec<DetailChange>) {
        self.resume = None;
        if !self.asks.is_empty() {
            self.asks.clear();
            out.push(DetailChange::AsksSet { asks: Vec::new() });
        }
        self.proposals.clear();
        if !self.permissions.is_empty() {
            self.permissions.clear();
            out.push(DetailChange::PermissionsSet {
                permissions: Vec::new(),
            });
        }
    }

    fn begin_turn(&mut self, at: u64, out: &mut Vec<DetailChange>) {
        let (text, sent) = self
            .pending_prompt
            .take()
            .unwrap_or((String::new(), at as i64));
        self.turn_started = at;
        self.turn_cost = 0.0;
        self.recap = TurnRecap::default();
        self.streaming_text = None;
        self.thinking = None;
        self.state = SessionState::Working;
        self.status = "working".into();
        self.waiting = Some(Waiting {
            what: "reads your request".into(),
            since: at as i64,
        });
        self.pulse = Some(TurnPulse::new(at));
        out.push(DetailChange::PulseSet {
            pulse: self.pulse.as_ref().map(TurnPulse::wire),
        });
        let turn = Turn {
            id: format!("t{}", self.dropped + self.turns.len() as u64 + 1),
            user: UserMessage {
                text,
                at: sent,
                attachments: Vec::new(),
            },
            blocks: Vec::new(),
            recap: None,
        };
        self.turns.push_back(turn.clone());
        while self.turns.len() > WINDOW {
            self.turns.pop_front();
            self.dropped += 1;
        }
        out.push(DetailChange::TurnAdd { turn });
        out.push(DetailChange::WaitingSet {
            waiting: self.waiting.clone(),
        });
        out.push(DetailChange::HeadSet {
            head: Box::new(self.head()),
        });
    }

    /// The engine runs the pass `phase` on the session since `since` (seconds): the line over
    /// the input says it and counts from its start, a turn closed or not.
    pub fn phase(&mut self, phase: tmrw_web_types::PulsePhase, since: u64) -> Vec<DetailDelta> {
        let current = self.pulse.as_ref().and_then(|pulse| pulse.phase.as_ref());
        if current == Some(&phase) {
            return Vec::new();
        }
        let mut pulse = TurnPulse::new(since);
        pulse.phase = Some(phase);
        let wire = pulse.wire();
        self.pulse = Some(pulse);
        self.number(vec![DetailChange::PulseSet { pulse: Some(wire) }])
    }

    /// Changes the pulse of the turn that runs, and sends it when what the page shows changed.
    fn pulse_with(&mut self, out: &mut Vec<DetailChange>, change: impl FnOnce(&mut TurnPulse)) {
        let Some(pulse) = &mut self.pulse else {
            return;
        };
        let before = pulse.wire();
        change(pulse);
        let after = pulse.wire();
        if after != before {
            out.push(DetailChange::PulseSet { pulse: Some(after) });
        }
    }

    fn text_delta(&mut self, text: &str, out: &mut Vec<DetailChange>) {
        self.close_thinking(out);
        let all = self.streaming_text.get_or_insert_with(String::new);
        all.push_str(text);
        let block = Block::Text { text: all.clone() };
        self.set_streaming(block, out);
    }

    fn thinking_delta(&mut self, text: &str, out: &mut Vec<DetailChange>) {
        let all = self.thinking.get_or_insert_with(String::new);
        all.push_str(text);
        let step = Step {
            id: "thinking".into(),
            kind: StepKind::Reasoning,
            title: "Thinking".into(),
            heading: None,
            summary: None,
            added: None,
            removed: None,
            status: StepStatus::Running,
            body: vec![BodyPart::Text { text: all.clone() }],
        };
        self.set_streaming(Block::Step { step }, out);
    }

    /// Replaces the last block when it is the one that streams, else appends. A replacement is
    /// held: the pieces of one block go out together ([`SessionProjection::flush`]).
    fn set_streaming(&mut self, block: Block, out: &mut Vec<DetailChange>) {
        let Some(turn) = self.turns.back_mut() else {
            return;
        };
        let streaming = match (turn.blocks.last(), &block) {
            (Some(Block::Text { .. }), Block::Text { .. }) => true,
            (Some(Block::Step { step }), Block::Step { .. }) => step.id == "thinking",
            _ => false,
        };
        let index = turn.blocks.len() - usize::from(streaming);
        if streaming {
            turn.blocks[index] = block.clone();
        } else {
            turn.blocks.push(block.clone());
        }
        let change = DetailChange::BlockSet {
            turn: turn.id.clone(),
            index: index as u32,
            block,
        };
        if streaming {
            self.held = Some(change);
        } else {
            if let DetailChange::BlockSet { turn, index, block } = &change
                && let Some(text) = streamed_text(block)
            {
                self.sent = Some(SentText {
                    turn: turn.clone(),
                    index: *index,
                    text: text.to_owned(),
                });
            }
            out.push(change);
        }
    }

    fn close_thinking(&mut self, out: &mut Vec<DetailChange>) {
        if self.thinking.take().is_none() {
            return;
        }
        let Some(turn) = self.turns.back_mut() else {
            return;
        };
        let last = turn.blocks.len() - 1;
        if let Some(Block::Step { step }) = turn.blocks.last_mut()
            && step.id == "thinking"
        {
            step.status = StepStatus::Done;
            step.id = format!("thought-{last}");
            out.push(DetailChange::BlockSet {
                turn: turn.id.clone(),
                index: last as u32,
                block: Block::Step { step: step.clone() },
            });
        }
    }

    fn assistant_message<'a>(
        &mut self,
        blocks: impl Iterator<Item = &'a ContentBlock>,
        usage: &Usage,
        out: &mut Vec<DetailChange>,
    ) {
        self.close_thinking(out);
        let text: String = blocks
            .filter_map(|block| match block {
                ContentBlock::Text { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        // What streamed stays, as in the terminal: a `MessageDisplay` hook may have replaced it.
        if !text.is_empty() && self.streaming_text.is_none() {
            self.streaming_text = Some(text.clone());
            self.set_streaming(Block::Text { text }, out);
        }
        self.streaming_text = None;
        self.turn_cost += usage.cost_usd(&self.identity.model).unwrap_or(0.0);
        let window = self.context.total_k as u64 * 1000;
        if let Some(pct) = (usage.context_tokens() * 100).checked_div(window) {
            self.context_pct = pct.min(100) as u8;
        }
        let total = usage.context_tokens();
        if let Some(pct) = (usage.cache_read_input_tokens * 100).checked_div(total) {
            self.cache_pct = pct as u8;
        }
        out.push(DetailChange::HeadSet {
            head: Box::new(self.head()),
        });
    }

    fn tool_call(
        &mut self,
        id: &str,
        name: &str,
        input: &serde_json::Value,
        now: u64,
        out: &mut Vec<DetailChange>,
    ) {
        self.streaming_text = None;
        let activity = Activity::of(name, input);
        let (kind, title) = describe(&activity);
        let words = ToolTitle::of(name, input);
        let heading = Some(Heading {
            fr: words.title(Lang::Fr),
            en: words.title(Lang::En),
        });
        self.done.insert(
            id.to_owned(),
            Heading {
                fr: words.done_title(Lang::Fr),
                en: words.done_title(Lang::En),
            },
        );
        let mut body = Vec::new();
        let diff = EditDiff::of(name, input);
        let (mut added, mut removed) = (None, None);
        if let Some(diff) = diff {
            added = Some(diff.added() as u32);
            removed = Some(diff.removed() as u32);
            body.push(BodyPart::Diff {
                hunk: diff.path().to_owned(),
                lines: diff
                    .lines()
                    .iter()
                    .map(|line| DiffLine {
                        kind: match line.change {
                            tmrw_core::Change::Added => DiffKind::Added,
                            tmrw_core::Change::Removed => DiffKind::Removed,
                        },
                        text: line.text.clone(),
                    })
                    .collect(),
            });
            self.edits.insert(id.to_owned(), diff);
        }
        let step = Step {
            id: id.to_owned(),
            kind,
            title,
            heading,
            summary: None,
            added,
            removed,
            status: StepStatus::Running,
            body,
        };
        self.waiting = Some(Waiting {
            what: self.status.clone(),
            since: now as i64,
        });
        if let Some(index) = self.add_block(Block::Step { step }, out) {
            self.calls.insert(id.to_owned(), index);
        }
        out.push(DetailChange::WaitingSet { waiting: None });
        self.waiting = None;
    }

    fn tool_progress(&mut self, id: &str, lines: &[String], out: &mut Vec<DetailChange>) {
        self.update_step(id, out, |step| {
            step.body = vec![BodyPart::Terminal {
                lines: terminal(lines.iter().map(String::as_str)),
            }];
        });
    }

    fn bash_diff(&mut self, id: &str, diff: &tmrw_core::BashEditDiff, out: &mut Vec<DetailChange>) {
        // A command that edits files changed them as much as an edit does.
        for path in diff.changed_files() {
            let (added, removed) = diff
                .files()
                .iter()
                .filter(|file| file.path() == path)
                .flat_map(|file| file.hunks())
                .map(|hunk| hunk.counts())
                .fold((0, 0), |(a, r), (added, removed)| (a + added, r + removed));
            self.recap.changed(path, added, removed);
            let counted = self.files.entry(path.clone()).or_default();
            counted.0 += added as u32;
            counted.1 += removed as u32;
        }
        if !diff.changed_files().is_empty() {
            out.push(DetailChange::FilesSet {
                files: self.changed_files(),
            });
        }
        self.update_step(id, out, |step| {
            for file in diff.files() {
                let lines = file
                    .hunks()
                    .iter()
                    .flat_map(|hunk| hunk.lines())
                    .filter_map(|line| {
                        let kind = match line.chars().next()? {
                            '+' => DiffKind::Added,
                            '-' => DiffKind::Removed,
                            _ => return None,
                        };
                        Some(DiffLine {
                            kind,
                            text: line[1..].to_owned(),
                        })
                    })
                    .collect();
                step.body.push(BodyPart::Diff {
                    hunk: file.path().to_owned(),
                    lines,
                });
            }
        });
    }

    fn tool_result(
        &mut self,
        id: &str,
        content: &ToolContent,
        is_error: bool,
        refusal: Option<&Refusal>,
        out: &mut Vec<DetailChange>,
    ) {
        let text = content_text(content);
        let edit = self.edits.remove(id);
        let done = self.done.remove(id);
        let report = (!is_error).then(|| TestReport::read(&text)).flatten();
        if !is_error {
            if let Some(diff) = &edit {
                self.recap.edited(diff);
                let file = self.files.entry(diff.path().to_owned()).or_default();
                file.0 += diff.added() as u32;
                file.1 += diff.removed() as u32;
                out.push(DetailChange::FilesSet {
                    files: self.changed_files(),
                });
            }
            if let Some(report) = &report {
                self.recap.tested(report);
            }
        }
        let summary = report
            .as_ref()
            .map(|r| format!("{} passed, {} failed", r.passed(), r.failed()))
            .or_else(|| match text.lines().count() {
                0 => None,
                1 => Some("1 line".to_owned()),
                n => Some(format!("{n} lines")),
            });
        self.update_step(id, out, |step| {
            step.status = if is_error {
                StepStatus::Failed
            } else {
                StepStatus::Done
            };
            step.summary = summary;
            if done.is_some() {
                step.heading = done;
            }
            if let Some(refusal) = refusal {
                step.body.push(BodyPart::Refused {
                    by: refusal_source(refusal).into(),
                    detail: refusal_detail(refusal),
                });
            } else if step.kind == StepKind::Bash || is_error {
                step.body
                    .retain(|part| !matches!(part, BodyPart::Terminal { .. }));
                step.body.push(BodyPart::Terminal {
                    lines: terminal(text.lines()),
                });
            }
        });
        // A call that ran while others wait for an answer does not settle them.
        if self.state == SessionState::Waiting && self.nothing_waits() {
            self.state = SessionState::Working;
            self.status = "working".into();
            self.waiting = None;
            self.resume = None;
            out.push(DetailChange::WaitingSet { waiting: None });
            out.push(DetailChange::HeadSet {
                head: Box::new(self.head()),
            });
        }
    }

    fn end_turn(&mut self, usage: &Usage, now: u64, out: &mut Vec<DetailChange>) {
        self.close_thinking(out);
        let cost = usage
            .cost_usd(&self.identity.model)
            .unwrap_or(self.turn_cost);
        let recap = Recap {
            files: self.recap.file_count() as u32,
            tests: self.recap.tests().map(|(passed, failed)| {
                if failed == 0 {
                    format!("{passed} tests pass")
                } else {
                    format!("{failed} tests fail out of {}", passed + failed)
                }
            }),
            secs: now.saturating_sub(self.turn_started) as u32,
            cost: money(cost),
            proofs: self.recap.proofs().to_vec(),
        };
        if let Some(turn) = self.turns.back_mut() {
            turn.recap = Some(recap.clone());
            out.push(DetailChange::RecapSet {
                turn: turn.id.clone(),
                recap,
            });
        }
        self.fail_running(out);
        self.state = SessionState::Done;
        self.status = "done".into();
        self.waiting = None;
        self.pulse = None;
        self.clear_asks(out);
        out.push(DetailChange::WaitingSet { waiting: None });
        out.push(DetailChange::PulseSet { pulse: None });
        out.push(DetailChange::HeadSet {
            head: Box::new(self.head()),
        });
    }

    fn interrupted(&mut self, interruption: &Interruption, out: &mut Vec<DetailChange>) {
        self.fail_running(out);
        self.add_block(
            Block::Interrupted {
                kept_results: interruption.results(),
                cut_calls: interruption.cut().len() as u32,
                edited: interruption.edits().to_vec(),
                background: interruption.background(),
            },
            out,
        );
        self.state = SessionState::Paused;
        self.status = Phrase::new("daemon.interrupted").into();
        self.waiting = None;
        self.clear_asks(out);
        out.push(DetailChange::WaitingSet { waiting: None });
        out.push(DetailChange::HeadSet {
            head: Box::new(self.head()),
        });
    }

    fn context_report(&mut self, report: &tmrw_core::ContextReport, out: &mut Vec<DetailChange>) {
        let k = |tokens: u64| (tokens / 1000) as u32;
        let parts = &report.parts;
        let used = report.measured.unwrap_or_else(|| parts.total());
        let pins = std::mem::take(&mut self.context.pins);
        self.context = ContextMap {
            pins,
            total_k: k(report.window),
            free_k: k(report.window.saturating_sub(used)),
            compaction_k: k(report.quality),
            groups: std::iter::once(ContextGroup {
                name: "Contexte".into(),
                class: 0,
                items: [
                    ("System", parts.system),
                    ("Instructions", parts.instructions),
                    ("Tools", parts.tools),
                    ("History", parts.history),
                    ("Tool results", parts.tool_outputs),
                ]
                .into_iter()
                .map(|(name, tokens)| ContextItem {
                    name: name.into(),
                    k: k(tokens),
                })
                .collect(),
            })
            .chain((!report.plugins.is_empty()).then(|| {
                ContextGroup {
                    name: "Extensions".into(),
                    class: 1,
                    items: report
                        .plugins
                        .iter()
                        .map(|entry| ContextItem {
                            name: entry.plugin.clone(),
                            k: k(entry.tokens),
                        })
                        .collect(),
                }
            }))
            .collect(),
            cache: Some(ContextCache {
                turns: u32::try_from(report.cache.turns).unwrap_or(u32::MAX),
                read_k: k(report.cache.read),
                written_k: k(report.cache.written),
                input_k: k(report.cache.input),
                misses: report
                    .cache
                    .misses
                    .iter()
                    .map(|(cause, count)| CacheMissCount {
                        cause: cause.to_string(),
                        count: u32::try_from(*count).unwrap_or(u32::MAX),
                    })
                    .collect(),
            }),
            detail: Some(context_detail(report)),
        };
        if let Some(pct) = (used * 100).checked_div(report.window) {
            self.context_pct = pct.min(100) as u8;
        }
        let cache = &report.cache;
        let total = cache.read + cache.written + cache.input;
        if let Some(pct) = (cache.read * 100).checked_div(total) {
            self.cache_pct = pct as u8;
        }
        out.push(DetailChange::ContextSet {
            context: self.context.clone(),
        });
        out.push(DetailChange::HeadSet {
            head: Box::new(self.head()),
        });
    }

    /// Appends a block to the current turn; its index.
    fn add_block(&mut self, block: Block, out: &mut Vec<DetailChange>) -> Option<usize> {
        let turn = self.turns.back_mut()?;
        turn.blocks.push(block.clone());
        let index = turn.blocks.len() - 1;
        out.push(DetailChange::BlockSet {
            turn: turn.id.clone(),
            index: index as u32,
            block,
        });
        Some(index)
    }

    fn update_step(&mut self, id: &str, out: &mut Vec<DetailChange>, edit: impl FnOnce(&mut Step)) {
        let Some(&index) = self.calls.get(id) else {
            return;
        };
        let Some(turn) = self.turns.back_mut() else {
            return;
        };
        if let Some(Block::Step { step }) = turn.blocks.get_mut(index) {
            edit(step);
            out.push(DetailChange::BlockSet {
                turn: turn.id.clone(),
                index: index as u32,
                block: Block::Step { step: step.clone() },
            });
        }
    }

    fn fail_running(&mut self, out: &mut Vec<DetailChange>) {
        let Some(turn) = self.turns.back_mut() else {
            return;
        };
        for (index, block) in turn.blocks.iter_mut().enumerate() {
            if let Block::Step { step } = block
                && step.status == StepStatus::Running
            {
                step.status = StepStatus::Failed;
                out.push(DetailChange::BlockSet {
                    turn: turn.id.clone(),
                    index: index as u32,
                    block: block.clone(),
                });
            }
        }
        self.calls.clear();
    }

    fn todos(&self) -> Vec<Todo> {
        self.plan
            .iter()
            .map(|step| Todo {
                text: step.text().to_owned(),
                state: match step.state() {
                    StepState::Done => SessionState::Done,
                    StepState::Running => SessionState::Working,
                    StepState::Pending => SessionState::Queued,
                },
                proofs: step.proofs().to_vec(),
            })
            .collect()
    }

    fn team(&self) -> Vec<Mate> {
        let delegated = self.plan.iter().filter_map(|step| {
            let agent = step.agent()?;
            Some(Mate {
                id: format!("step:{}", step.text()),
                name: agent.to_owned(),
                what: step.text().to_owned(),
                state: match step.state() {
                    StepState::Done => SessionState::Done,
                    StepState::Running => SessionState::Working,
                    StepState::Pending => SessionState::Queued,
                },
                time: step.took().map(|secs| format!("{secs} s")),
                role: "subagent".into(),
                parent: None,
            })
        });
        let spent = self.subagents.iter().map(|(model, tokens)| Mate {
            id: format!("model:{model}"),
            name: model.clone(),
            what: format!("{} k jetons", tokens / 1000),
            state: SessionState::Done,
            time: None,
            role: model.clone(),
            parent: None,
        });
        // A teammate's id is its session in the journal: the page opens it, read only.
        let teammates = self
            .tasks
            .iter()
            .filter(|task| task.kind == "teammate")
            .map(|task| Mate {
                id: task.id.clone(),
                name: task.name.clone(),
                what: task.label.clone(),
                state: task.state,
                time: None,
                role: "teammate".into(),
                parent: None,
            });
        delegated.chain(teammates).chain(spent).collect()
    }

    fn changed_files(&self) -> Vec<ChangedFile> {
        self.files
            .iter()
            .map(|(path, (added, removed))| ChangedFile {
                path: path.clone(),
                added: *added,
                removed: *removed,
            })
            .collect()
    }
}

/// The task a call launches in the background, before its result names it.
fn launched_task(
    name: &str,
    input: &serde_json::Value,
    now: u64,
) -> Option<tmrw_web_types::BackgroundTask> {
    let text = |key: &str| input.get(key).and_then(|v| v.as_str()).map(str::to_owned);
    let flag = input.get("run_in_background").and_then(|v| v.as_bool());
    let (kind, name, label) = match name {
        "Task" | "Agent" if text("team_name").is_some() && text("name").is_some() => (
            "teammate",
            text("name").unwrap_or_default(),
            text("description").unwrap_or_default(),
        ),
        "Task" | "Agent" if flag != Some(false) => (
            "agent",
            text("subagent_type")
                .filter(|agent| !agent.is_empty())
                .unwrap_or_else(|| "general-purpose".to_owned()),
            text("description").unwrap_or_default(),
        ),
        // A foreground command may move to the background too: its result says so.
        "Bash" => {
            let command = text("command").unwrap_or_default();
            let label = text("description").unwrap_or_else(|| command.clone());
            ("command", command, label)
        }
        _ => return None,
    };
    Some(tmrw_web_types::BackgroundTask {
        id: String::new(),
        kind: kind.into(),
        name,
        label,
        state: SessionState::Working,
        started_at: now as i64,
        ended_at: None,
        report: String::new(),
        doing: None,
        tool: None,
        seen_at: Some(now as i64),
        asking: None,
        output: None,
    })
}

/// The file a background command writes its output to, as its launch result names it.
fn launched_output(text: &str) -> Option<String> {
    let marker = "Output is being written to: ";
    let rest = &text[text.find(marker)? + marker.len()..];
    let path = rest.lines().next()?.trim();
    (!path.is_empty()).then(|| path.to_owned())
}

/// The background tasks the `<task-notification>` blocks of a prompt say ended: their id, whether
/// they failed, and their summary.
fn notified(text: &str) -> Vec<(&str, bool, &str)> {
    fn tag<'a>(within: &'a str, name: &str) -> Option<&'a str> {
        let start = within.find(&format!("<{name}>"))? + name.len() + 2;
        let end = start + within[start..].find(&format!("</{name}>"))?;
        Some(&within[start..end])
    }
    text.split("<task-notification>")
        .skip(1)
        .filter_map(|block| {
            let block = &block[..block.find("</task-notification>")?];
            let failed = tag(block, "status").is_some_and(|status| status != "completed");
            Some((
                tag(block, "task-id")?,
                failed,
                tag(block, "summary").unwrap_or_default(),
            ))
        })
        .collect()
}

/// The id a background launch names in its result.
fn launched_id(text: &str) -> Option<String> {
    // Only Bash's own note names a command's id: the output of a command never does.
    let marker = match text.starts_with("Command ") {
        true => "background with ID: ",
        false => "agentId: ",
    };
    let rest = &text[text.find(marker)? + marker.len()..];
    let id: String = rest
        .chars()
        .take_while(|ch| !ch.is_whitespace() && !matches!(ch, '.' | ',' | ')'))
        .collect();
    (!id.is_empty()).then_some(id)
}

fn permission(id: &str, question: &tmrw_tools::Question) -> tmrw_web_types::Permission {
    use tmrw_tools::Topic;
    let mut p = tmrw_web_types::Permission {
        id: id.to_owned(),
        agent: question.agent.clone(),
        tool: question.tool.clone(),
        kind: String::new(),
        summary: String::new(),
        reason: String::new(),
        rule: None,
        caution: None,
        irreversible: false,
        plan: None,
        file: None,
        proposal: None,
        intention: None,
    };
    match &question.topic {
        Topic::Call {
            summary,
            reason,
            rule,
            caution,
        } => {
            p.kind = "call".into();
            p.summary = summary.clone();
            p.reason = reason.clone();
            p.rule = rule.clone();
            p.irreversible = caution.as_ref().is_some_and(|c| c.irreversible);
            p.caution = caution.as_ref().map(|c| c.note.clone());
        }
        Topic::EnterPlan => p.kind = "enter_plan".into(),
        Topic::ExitPlan { plan, file } => {
            p.kind = "exit_plan".into();
            p.plan = plan.clone();
            p.file = file.clone();
        }
        Topic::Delegation {
            title,
            reason,
            intention,
        } => {
            p.kind = "delegation".into();
            p.summary = title.clone();
            p.reason = reason.clone();
            p.intention = Some(intention.clone());
        }
        Topic::Inquiry(_) => {}
    }
    p
}

fn event_session(event: &Event) -> Option<&SessionId> {
    // Every variant carries its session first, and serde names it the same way; the nodes of the
    // task graph belong to the engine, not to a session.
    macro_rules! session {
        ($($variant:ident),* $(,)?) => {
            match event {
                $(Event::$variant { session_id, .. } => Some(session_id),)*
                Event::BackgroundResult { session_id, .. }
                | Event::BackgroundStopped { session_id, .. }
                | Event::WorktreesCleaned { session_id, .. }
                | Event::Insights { session_id, .. }
                | Event::Title { session_id, .. }
                | Event::History { session_id, .. }
                | Event::Commands { session_id, .. }
                | Event::TaskEstimated { session_id, .. } => Some(session_id),
                Event::TaskCreated { .. }
                | Event::TaskStarted { .. }
                | Event::TaskFinished { .. }
                | Event::TaskParked { .. } => None,
            }
        };
    }
    session!(
        TextDelta,
        ThinkingDelta,
        FastModeChanged,
        ActiveGoal,
        Goal,
        TurnStarted,
        MessageStart,
        BlockDone,
        AssistantMessage,
        ToolCall,
        ToolProgress,
        ToolResult,
        BashEditDiff,
        Security,
        TurnEnd,
        ExecutorTurn,
        CacheTurn,
        Context,
        ContextChanged,
        ContextDecision,
        PermissionRequest,
        PermissionWithdrawn,
        PermissionResolved,
        ModeChanged,
        ModelChanged,
        HookStatus,
        EffortChanged,
        SandboxChanged,
        RemoteModel,
        ModelRefused,
        InboundHeld,
        DecisionParked,
        DecisionSettled,
        RequestRepaired,
        AccountSwitch,
        StreamRestarted,
        ModelFallback,
        Compacted,
        Chapter,
        ChapterAbandoned,
        CompactionFailed,
        PromptStopped,
        SkillForked,
        Subtask,
        HookWarning,
        SkillsChanged,
        SubagentUsage,
        SubagentActivity,
        AgentTranscript,
        AgentWritten,
        Cost,
        Quota,
        Stagnation,
        WorktreeConflict,
        WorkspaceFallback,
        Plan,
        Proof,
        Progress,
        Findings,
        Checkout,
        Waiting,
        Queue,
        Delivered,
        Undone,
        SessionUndone,
        Rewound,
        Diff,
        Review,
        TurnSnapshot,
        Interrupted,
        MissionView,
        AsideAnswer,
        Recap,
        RemotePrompt,
        Error,
    )
}

/// The kind of a call and its raw detail, which shows in grey under its title.
/// What an event says the session is doing: a tool it calls, or its own thinking and writing.
pub fn doing_of(event: &Event, now: u64) -> Option<tmrw_web_types::Doing> {
    let (kind, target) = match event {
        Event::ToolCall { name, input, .. } => match Activity::of(name, input) {
            Activity::Running { command, .. } => (StepKind::Bash, command),
            Activity::Reading { path } => (StepKind::Read, path),
            Activity::Searching { pattern } => (StepKind::Grep, pattern),
            Activity::Editing { path } => (StepKind::Edit, path),
            Activity::Fetching { url } => (StepKind::Other, url),
            Activity::Delegating { agent, task } => (StepKind::Other, format!("{agent}: {task}")),
            Activity::Using { tool } => (StepKind::Other, tool),
        },
        Event::TurnStarted { .. } | Event::ThinkingDelta { .. } | Event::TextDelta { .. } => {
            (StepKind::Reasoning, String::new())
        }
        _ => return None,
    };
    Some(tmrw_web_types::Doing {
        kind,
        target,
        at: now as i64,
    })
}

fn describe(activity: &Activity) -> (StepKind, String) {
    match activity {
        Activity::Running { command, .. } => (StepKind::Bash, format!("`{command}`")),
        Activity::Reading { path } => (StepKind::Read, format!("`{path}`")),
        Activity::Searching { pattern } => (StepKind::Grep, format!("`{pattern}`")),
        Activity::Editing { path } => (StepKind::Edit, format!("`{path}`")),
        Activity::Fetching { url } => (StepKind::Other, format!("`{url}`")),
        Activity::Delegating { agent, task } => (StepKind::Other, format!("{agent}: {task}")),
        Activity::Using { .. } => (StepKind::Other, String::new()),
    }
}

fn content_text(content: &ToolContent) -> String {
    match content {
        ToolContent::Text(text) => text.clone(),
        ToolContent::Blocks(blocks) => blocks
            .iter()
            .filter_map(|block| match block {
                ResultBlock::Text { text } => Some(text.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n"),
    }
}

/// The last lines of an output.
fn terminal<'a>(lines: impl Iterator<Item = &'a str>) -> Vec<TermLine> {
    let all: Vec<&str> = lines.collect();
    all[all.len().saturating_sub(OUTPUT_LINES)..]
        .iter()
        .map(|line| TermLine {
            kind: TermKind::Plain,
            text: (*line).to_owned(),
        })
        .collect()
}

fn refusal_source(refusal: &Refusal) -> &'static str {
    match refusal {
        Refusal::Rule { .. } => "rule",
        Refusal::Hook => "hook",
        Refusal::Sandbox => "sandbox",
        Refusal::Person => "person",
        Refusal::PromptTool => "prompt_tool",
        Refusal::Mode => "mode",
        Refusal::Unanswered => "unanswered",
        Refusal::Judge { .. } => "judge",
        Refusal::Policy => "policy",
    }
}

fn refusal_detail(refusal: &Refusal) -> Option<String> {
    match refusal {
        Refusal::Rule { rule, file } => Some(match file {
            Some(file) => format!("{rule} · {}", file.display()),
            None => rule.clone(),
        }),
        Refusal::Judge { reason } => Some(reason.clone()),
        _ => None,
    }
}

fn quota_pace(pace: &WindowPace) -> QuotaPace {
    QuotaPace {
        window: pace.window().label().to_owned(),
        used_pct: pace.used().percent(),
        expected_pct: pace.expected().percent(),
        reset: pace.reset() as i64,
        limit_at: pace.limit_before_reset().map(|at| at as i64),
        level: pace.level(),
    }
}

/// What the full page `/context` adds to the map, as the terminal prints it.
fn context_detail(report: &tmrw_core::ContextReport) -> tmrw_web_types::ContextDetail {
    let tokens = |n: u64| u32::try_from(n).unwrap_or(u32::MAX);
    let cache = &report.cache;
    let decisions = report
        .decisions
        .iter()
        .map(|decision| {
            let chosen = decision
                .option(decision.action)
                .filter(|_| decision.action != tmrw_core::Action::Continue);
            tmrw_web_types::ContextDecisionRow {
                action: decision.action.as_str().to_owned(),
                reason: decision.reason.as_str().to_owned(),
                prompt: tokens(decision.inputs.prompt),
                cold: decision.inputs.cold,
                odds_pct: decision
                    .relay
                    .map(|relay| (relay.p_return * 100.0).round() as u8),
                saves: decision
                    .relay
                    .and(chosen)
                    .map(|chosen| tokens(chosen.net.max(0.0) as u64)),
                pays_back: match decision.relay {
                    Some(_) => None,
                    None => chosen
                        .and_then(tmrw_core::Candidate::pays_back_after)
                        .map(|turns| turns.round() as u32),
                },
            }
        })
        .collect();
    tmrw_web_types::ContextDetail {
        window: tokens(report.window),
        measured: report.measured.map(tokens),
        hit_pct: cache.hit_rate().map(|rate| (rate * 100.0).round() as u8),
        saved_cents: cache.saved_usd.map(|usd| (usd * 100.0).round() as i32),
        reprocessed: tokens(cache.reprocessed),
        bounded: tokens(report.bounded.count),
        bounded_tokens: tokens(report.bounded.saved_tokens),
        relays_lost: tokens(cache.relays_lost.count),
        decisions,
    }
}

fn money(usd: f64) -> String {
    format!("${usd:.2}")
}

/// What the user is told when `/rewind` put the files back over another commit of their git.
fn head_moved_notice(moved: &tmrw_core::HeadMoved) -> String {
    format!(
        "Le HEAD git a changé depuis ce point ({} → {}) : les fichiers sont revenus quand même, à \
         vérifier avec `git status`.",
        short(&moved.from),
        short(&moved.to)
    )
}

fn short(commit: &str) -> &str {
    commit.get(..8).unwrap_or(commit)
}

/// What the turn that runs did so far: the tokens are estimated from what streams, then set from
/// the usage of each complete message.
#[derive(Debug, Clone)]
struct TurnPulse {
    since: u64,
    step: u32,
    counted: u64,
    streamed: usize,
    thought: u64,
    thinking_since: Option<u64>,
    hook: Option<String>,
    phase: Option<tmrw_web_types::PulsePhase>,
}

impl TurnPulse {
    /// About four characters to a token; the page sees the estimate move by this many tokens.
    const CHARS_PER_TOKEN: usize = 4;
    const TOKENS_PER_SEND: u64 = 20;

    fn new(since: u64) -> Self {
        Self {
            since,
            step: 0,
            counted: 0,
            streamed: 0,
            thought: 0,
            thinking_since: None,
            hook: None,
            phase: None,
        }
    }

    /// A piece of the message, a thought when `thinking`.
    fn stream(&mut self, text: &str, thinking: bool, now: u64) {
        self.streamed += text.chars().count();
        match (thinking, self.thinking_since) {
            (true, None) => self.thinking_since = Some(now),
            (false, Some(_)) => self.settle(now),
            _ => {}
        }
    }

    fn message(&mut self, output_tokens: u64, now: u64) {
        self.settle(now);
        self.counted += match output_tokens {
            0 => self.estimate(),
            tokens => tokens,
        };
        self.streamed = 0;
        self.step += 1;
    }

    fn tool(&mut self, now: u64) {
        self.settle(now);
        self.step += 1;
    }

    fn hook(&mut self, message: Option<String>) {
        self.hook = message;
    }

    fn settle(&mut self, now: u64) {
        if let Some(since) = self.thinking_since.take() {
            self.thought += now.saturating_sub(since);
        }
    }

    fn estimate(&self) -> u64 {
        (self.streamed / Self::CHARS_PER_TOKEN) as u64
    }

    /// The tokens rounded down to the step the page sees, so a delta does not send each time.
    fn wire(&self) -> tmrw_web_types::Pulse {
        let estimate = self.estimate() / Self::TOKENS_PER_SEND * Self::TOKENS_PER_SEND;
        tmrw_web_types::Pulse {
            since: self.since as i64,
            step: self.step,
            tokens: self.counted + estimate,
            thought: self.thought as u32,
            thinking_since: self.thinking_since.map(|since| since as i64),
            hook: self.hook.clone(),
            phase: self.phase.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use tmrw_provider::{Message, Role};

    fn identity(id: &str) -> SessionIdentity {
        SessionIdentity {
            id: SessionId(id.into()),
            title: "lead".into(),
            project: "/p".into(),
            account: String::new(),
            model: String::new(),
            host: String::new(),
            worktree: String::new(),
            journal: String::new(),
            permission: PermissionMode::Ask,
            started_at: 0,
            classifier: None,
            version: String::new(),
        }
    }

    #[test]
    fn a_phase_of_the_engine_is_said_and_counted_from_its_start() {
        let mut page = SessionProjection::new(identity("s"));
        let verify = tmrw_web_types::PulsePhase {
            name: "Verify".into(),
            session: "child".into(),
        };
        assert_eq!(page.phase(verify.clone(), 40).len(), 1);
        let pulse = page.detail().pulse.unwrap();
        assert_eq!((pulse.since, pulse.phase), (40, Some(verify.clone())));
        assert!(page.phase(verify, 50).is_empty());
    }

    #[test]
    fn a_model_the_terminal_refused_is_said_in_the_language_of_the_page_and_the_head_is_sent() {
        let mut page = SessionProjection::new(identity("s"));
        page.apply(
            &Event::TurnStarted {
                session_id: SessionId("s".into()),
                at: 1,
            },
            1,
        );
        let changes = page.apply(
            &Event::ModelRefused {
                session_id: SessionId("s".into()),
                model: "opus".into(),
                reason: ModelRefusal::Busy {
                    task: "/undo".into(),
                },
            },
            2,
        );
        let wire = serde_json::to_string(&changes).unwrap();
        assert!(
            wire.contains("daemon.model_refused_busy\\u001fopus\\u001f/undo"),
            "{wire}"
        );
        assert!(wire.contains("head_set"), "{wire}");
    }

    #[test]
    fn a_model_refused_before_the_first_turn_still_reaches_the_page() {
        let mut page = SessionProjection::new(identity("s"));
        let changes = page.apply(
            &Event::ModelRefused {
                session_id: SessionId("s".into()),
                model: "opus".into(),
                reason: ModelRefusal::Turn,
            },
            1,
        );
        let wire = serde_json::to_string(&changes).unwrap();
        assert!(wire.contains("\"op\":\"notice\""), "{wire}");
        assert!(
            wire.contains("daemon.model_refused_turn\\u001fopus"),
            "{wire}"
        );
    }

    #[test]
    fn the_permission_of_an_edit_keeps_what_the_call_proposes_until_it_is_settled() {
        let mut page = SessionProjection::new(identity("s"));
        let session_id = SessionId("s".into());
        page.apply(
            &Event::ToolCall {
                session_id: session_id.clone(),
                id: "c1".into(),
                name: "Write".into(),
                input: json!({"file_path": "a.rs", "content": "fn a() {}"}),
            },
            1,
        );
        let question = tmrw_tools::Question {
            tool: "Write".into(),
            agent: None,
            topic: tmrw_tools::Topic::Call {
                summary: "a.rs".into(),
                reason: String::new(),
                rule: None,
                caution: None,
            },
        };
        page.apply(
            &Event::PermissionRequest {
                session_id: session_id.clone(),
                id: "r1".into(),
                question,
                call: Some("c1".into()),
                agent: None,
            },
            2,
        );
        assert_eq!(page.proposal("r1").map(Proposal::text), Some("fn a() {}"));
        page.apply(
            &Event::PermissionWithdrawn {
                session_id,
                id: "r1".into(),
            },
            3,
        );
        assert_eq!(page.proposal("r1"), None);
    }

    #[test]
    fn an_answer_settles_only_its_request() {
        let mut page = SessionProjection::new(identity("s"));
        let session_id = SessionId("s".into());
        page.apply(
            &Event::TurnStarted {
                session_id: session_id.clone(),
                at: 1,
            },
            1,
        );
        let call = tmrw_tools::Question {
            tool: "Bash".into(),
            agent: None,
            topic: tmrw_tools::Topic::Call {
                summary: "ls".into(),
                reason: String::new(),
                rule: None,
                caution: None,
            },
        };
        let inquiry = tmrw_tools::Question {
            tool: "AskUserQuestion".into(),
            agent: None,
            topic: tmrw_tools::Topic::Inquiry(
                tmrw_tools::Inquiry::new(vec![tmrw_tools::InquiryQuestion {
                    question: "Which?".into(),
                    header: "H".into(),
                    options: ["a", "b"]
                        .map(|label| tmrw_tools::InquiryOption {
                            label: label.into(),
                            description: "-".into(),
                            preview: None,
                            undo: None,
                        })
                        .to_vec(),
                    multi_select: false,
                }])
                .unwrap(),
            ),
        };
        for (id, question) in [("r1", &call), ("r2", &call), ("r3", &inquiry)] {
            page.apply(
                &Event::PermissionRequest {
                    session_id: session_id.clone(),
                    id: id.into(),
                    question: question.clone(),
                    call: None,
                    agent: None,
                },
                2,
            );
        }
        let resolved = |id: &str| Event::PermissionResolved {
            session_id: session_id.clone(),
            id: id.into(),
        };
        let ids = |page: &SessionProjection| {
            page.permissions()
                .iter()
                .map(|p| p.id.clone())
                .collect::<Vec<_>>()
        };

        let deltas = page.apply(&resolved("r1"), 3);
        assert_eq!(ids(&page), ["r2"]);
        assert!(
            deltas
                .iter()
                .any(|d| matches!(&d.change, DetailChange::PermissionsSet { permissions } if permissions.len() == 1))
        );
        page.apply(
            &Event::ToolResult {
                session_id: session_id.clone(),
                id: "c1".into(),
                content: ToolContent::Text("ok".into()),
                is_error: false,
                refusal: None,
                masked: 0,
            },
            4,
        );
        assert_eq!(ids(&page), ["r2"], "a result settles nothing");
        assert_eq!(page.asks().len(), 1);
        assert_eq!(page.head().state, SessionState::Waiting);

        page.apply(&resolved("r3"), 5);
        assert!(page.asks().is_empty());
        assert_eq!(page.head().state, SessionState::Waiting);
        let deltas = page.apply(&resolved("r2"), 6);
        assert!(page.permissions().is_empty());
        assert_eq!(page.head().state, SessionState::Working);
        assert!(
            deltas
                .iter()
                .any(|d| matches!(d.change, DetailChange::WaitingSet { waiting: None }))
        );
    }

    #[test]
    fn context_shows_the_parts_and_the_cache() {
        let mut page = SessionProjection::new(identity("s"));
        let report = tmrw_core::ContextReport {
            window: 200_000,
            parts: tmrw_core::ContextParts {
                system: 4_000,
                history: 20_000,
                ..Default::default()
            },
            cache: tmrw_core::CacheSummary {
                turns: 3,
                read: 30_000,
                written: 8_000,
                input: 2_000,
                misses: vec![(tmrw_provider::MissCause::FirstTurn, 1)],
                ..Default::default()
            },
            ..Default::default()
        };
        page.apply(
            &Event::Context {
                session_id: SessionId("s".into()),
                report,
            },
            1,
        );
        let context = page.detail().context;
        let parts = &context.groups[0].items;
        assert_eq!(parts[0].k, 4);
        assert_eq!(parts[3].k, 20);
        let cache = context.cache.unwrap();
        assert_eq!(
            (cache.turns, cache.read_k, cache.written_k, cache.input_k),
            (3, 30, 8, 2)
        );
        assert_eq!(cache.misses[0].count, 1);
        assert_eq!(page.detail().head.cache_pct, 75);
    }

    #[test]
    fn a_teammate_is_named_in_the_team_and_its_page_reads_its_journal() {
        let mut lead = SessionProjection::new(identity("lead"));
        let session_id = SessionId("lead".into());
        lead.apply(
            &Event::TurnStarted {
                session_id: session_id.clone(),
                at: 1,
            },
            1,
        );
        lead.apply(
            &Event::ToolCall {
                session_id: session_id.clone(),
                id: "c1".into(),
                name: "Agent".into(),
                input: json!({"name": "helper", "team_name": "essai", "description": "relit", "prompt": "relis"}),
            },
            1,
        );
        lead.apply(
            &Event::ToolResult {
                session_id,
                id: "c1".into(),
                content: "Async agent launched successfully.\nagentId: a7 (internal ID)".into(),
                is_error: false,
                refusal: None,
                masked: 0,
            },
            2,
        );
        let team = lead.detail().team;
        let mate = team
            .iter()
            .find(|mate| mate.role == "teammate")
            .expect("teammate");
        assert_eq!((mate.id.as_str(), mate.name.as_str()), ("a7", "helper"));

        let messages = [
            Message {
                role: Role::User,
                content: vec![ContentBlock::Text {
                    text: "relis".into(),
                    citations: Default::default(),
                }],
            },
            Message {
                role: Role::Assistant,
                content: vec![ContentBlock::Text {
                    text: "relu".into(),
                    citations: Default::default(),
                }],
            },
        ];
        let page = SessionProjection::replay(identity("a7"), &messages, true).detail();
        assert_eq!(page.turns.len(), 1);
        assert_eq!(page.turns[0].user.text, "relis");
        assert!(
            page.turns[0]
                .blocks
                .iter()
                .any(|block| matches!(block, Block::Text { text } if text == "relu")),
            "{:?}",
            page.turns[0].blocks
        );
    }

    #[test]
    fn the_lines_a_message_display_hook_gave_stay_once_the_message_is_whole() {
        let mut page = SessionProjection::new(identity("s"));
        let session_id = SessionId("s".into());
        page.apply(
            &Event::TurnStarted {
                session_id: session_id.clone(),
                at: 1,
            },
            1,
        );
        page.apply(
            &Event::TextDelta {
                session_id: session_id.clone(),
                text: "SHOWN\n".into(),
            },
            1,
        );
        page.apply(
            &Event::AssistantMessage {
                session_id,
                message: Message {
                    role: Role::Assistant,
                    content: vec![ContentBlock::Text {
                        text: "stored\n".into(),
                        citations: Default::default(),
                    }],
                },
                usage: Usage::default(),
                stop_reason: tmrw_provider::StopReason::EndTurn,
                api_ms: 0,
                effort: None,
            },
            2,
        );
        let blocks = &page.detail().turns[0].blocks;
        assert!(
            blocks
                .iter()
                .any(|block| matches!(block, Block::Text { text } if text == "SHOWN\n")),
            "{blocks:?}"
        );
        assert!(
            !blocks
                .iter()
                .any(|block| matches!(block, Block::Text { text } if text.contains("stored"))),
            "{blocks:?}"
        );
    }

    #[test]
    fn the_prompts_merged_at_the_end_of_a_turn_open_the_next_as_one_message() {
        let mut page = SessionProjection::new(identity("s"));
        let session_id = SessionId("s".into());
        page.apply(
            &Event::Delivered {
                session_id: session_id.clone(),
                text: "then the docs\nread @a.rs".into(),
                delivery: tmrw_core::Delivery::Turn,
            },
            3,
        );
        page.apply(&Event::TurnStarted { session_id, at: 3 }, 3);
        let turns = page.detail().turns;
        assert_eq!(turns.len(), 1);
        assert_eq!(turns[0].user.text, "then the docs\nread @a.rs");
    }

    #[test]
    fn the_reasoning_that_streams_goes_out_as_what_it_added() {
        let mut page = SessionProjection::new(identity("s"));
        let session_id = SessionId("s".into());
        let piece = |text: &str| Event::ThinkingDelta {
            session_id: session_id.clone(),
            text: text.into(),
        };
        page.apply(
            &Event::TurnStarted {
                session_id: session_id.clone(),
                at: 1,
            },
            1,
        );
        assert!(!page.apply(&piece("a"), 1).is_empty());
        assert!(page.apply(&piece("b"), 1).is_empty());
        let flushed = page.flush();
        assert!(
            matches!(
                flushed.as_slice(),
                [DetailDelta { change: DetailChange::BlockAppend { index: 0, from: 1, text, .. }, .. }]
                    if text == "b"
            ),
            "{flushed:?}"
        );
        page.apply(&piece("c"), 1);
        assert!(matches!(
            page.flush().as_slice(),
            [DetailDelta { change: DetailChange::BlockAppend { from: 2, text, .. }, .. }]
                if text == "c"
        ));
    }

    #[test]
    fn the_pieces_of_a_streaming_block_go_out_together() {
        let mut page = SessionProjection::new(identity("s"));
        let session_id = SessionId("s".into());
        let piece = |text: &str| Event::TextDelta {
            session_id: session_id.clone(),
            text: text.into(),
        };
        page.apply(
            &Event::TurnStarted {
                session_id: session_id.clone(),
                at: 1,
            },
            1,
        );
        assert_eq!(
            page.apply(&piece("a"), 1).len(),
            1,
            "a new block shows at once"
        );
        assert!(page.apply(&piece("b"), 1).is_empty());
        assert!(page.apply(&piece("c"), 1).is_empty());
        let seq = page.seq();
        let flushed = page.flush();
        assert!(
            matches!(
                flushed.as_slice(),
                [DetailDelta { seq: next, change: DetailChange::BlockAppend { index: 0, from: 1, text, .. } }]
                    if *next == seq + 1 && text == "bc"
            ),
            "{flushed:?}"
        );
        assert!(page.flush().is_empty());
        assert!(page.apply(&piece("d"), 1).is_empty());
        let deltas = page.apply(
            &Event::ToolCall {
                session_id,
                id: "c1".into(),
                name: "Read".into(),
                input: json!({"file_path": "a.rs"}),
            },
            1,
        );
        assert!(
            matches!(
                deltas.first(),
                Some(DetailDelta { change: DetailChange::BlockAppend { from: 3, text, .. }, .. })
                    if text == "d"
            ),
            "the held piece goes out before the next change: {deltas:?}"
        );
        assert!(!page.holding());
    }

    #[test]
    fn a_whole_answer_shows_no_piece_of_text() {
        let mut page = SessionProjection::new(identity("s"));
        let session_id = SessionId("s".into());
        page.whole_answers(true);
        page.apply(
            &Event::TurnStarted {
                session_id: session_id.clone(),
                at: 1,
            },
            1,
        );
        let piece = Event::TextDelta {
            session_id,
            text: "a".into(),
        };
        assert!(page.apply(&piece, 1).is_empty());
        assert!(!page.holding());
    }
}
