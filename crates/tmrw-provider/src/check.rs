//! The last check of a request before it leaves, common to every adapter: a conversation the API
//! would refuse is repaired in place, and each repair is told ([`StreamEvent::Repaired`]), so
//! that a session never stops on a request it built wrong.
//!
//! The rules ([`violations`]) are those of the Messages API, which the other APIs accept too:
//! - a `system` message that says something precedes an `assistant` one or ends the conversation;
//! - each `tool_use` is answered by a `tool_result` of the next message, which is a user one, and
//!   each `tool_result` answers a `tool_use` of the message before it, once;
//! - two messages of one role do not follow each other (`system` aside);
//! - no message is empty, and no text block is blank;
//! - no image is over [`ImageSource::MAX_BASE64_BYTES`].
//!
//! The check costs nothing on a conversation every message of which was valid where it was added
//! ([`Transcript::is_suspect`]); only a suspect one is read in full.
//!
//! When the API refuses a request all the same (HTTP 400, `invalid_request_error`), its message is
//! classified ([`Refusal`]), the repair it calls for is made, and the request is sent again, once.
//! What still fails goes to the session, which compacts the conversation and tries again.

use std::collections::HashSet;
use std::fmt;
use std::sync::Arc;

use futures::StreamExt;
use futures::future::BoxFuture;
use futures::stream::{self, BoxStream};
use serde::{Deserialize, Serialize};

use crate::{
    Capabilities, Compacted, ContentBlock, Effort, ErrorKind, ImageSource, Message, Provider,
    ProviderError, Request, ResultBlock, Role, SharedMessage, StreamEvent, SystemNotice,
    ToolContent,
};

/// The text Claude Code puts in the error `tool_result` of a tool call that never finished.
const INTERRUPTED: &str = "[Request interrupted by user for tool use]";

/// What a repair changed in the conversation of a request.
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RepairKind {
    /// A system message that was not followed by the assistant moved after the user messages
    /// that followed it.
    SystemMoved,
    /// A tool call with no result got one that says it was interrupted.
    InterruptedResult,
    /// A tool result that answered no call went.
    OrphanResult,
    /// Two messages of one role became one.
    RolesMerged,
    /// A blank text block or an empty message went.
    EmptyRemoved,
    /// An image over the size limit, or one the API refused, became a line of text.
    ImageReplaced,
    /// A cache breakpoint over the four the API takes went.
    BreakpointDropped,
}

/// One repair: what changed, and the index of the message, in the conversation as it was sent.
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Repair {
    pub kind: RepairKind,
    pub index: usize,
}

impl fmt::Display for Repair {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let what = match self.kind {
            RepairKind::SystemMoved => "a system message moved before the next answer",
            RepairKind::InterruptedResult => "a tool call without result marked interrupted",
            RepairKind::OrphanResult => "a tool result that answered no call removed",
            RepairKind::RolesMerged => "two messages of one role merged",
            RepairKind::EmptyRemoved => "an empty block or message removed",
            RepairKind::ImageReplaced => "an image the API cannot take replaced by a note",
            RepairKind::BreakpointDropped => "a cache breakpoint over the limit dropped",
        };
        write!(f, "{what} (message {})", self.index)
    }
}

/// A rule of the API a conversation breaks, and the index of the message that breaks it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Violation {
    /// A system message that says something, followed by another message than the assistant's
    /// or a system one.
    SystemNotBeforeAssistant(usize),
    /// A message of the same role as the one before it.
    SameRole(usize),
    /// An assistant message whose calls the next message does not all answer.
    Unanswered(usize),
    /// A message with a result that answers no call of the message before it, or answers twice.
    Orphan(usize),
    /// A message with no block, or a blank text block.
    Empty(usize),
    /// A message with an image over the limit.
    Oversized(usize),
}

/// The rules of the API that `messages` break, first to last. Empty when the API takes them.
pub fn violations(messages: &[Message]) -> Vec<Violation> {
    let mut found = Vec::new();
    for (at, message) in messages.iter().enumerate() {
        let prev = at.checked_sub(1).map(|before| &messages[before]);
        if message.content.is_empty() || message.content.iter().any(blank) {
            found.push(Violation::Empty(at));
        }
        if message.content.iter().any(oversized) {
            found.push(Violation::Oversized(at));
        }
        if let Some(prev) = prev {
            if prev.role == message.role && message.role != Role::System {
                found.push(Violation::SameRole(at));
            }
            if prev.role == Role::System
                && says_something(prev)
                && !matches!(message.role, Role::Assistant | Role::System)
            {
                found.push(Violation::SystemNotBeforeAssistant(at - 1));
            }
        }
        let calls = prev.map(calls).unwrap_or_default();
        let mut answered = HashSet::new();
        for id in results(message) {
            if !calls.contains(&id) || !answered.insert(id) {
                found.push(Violation::Orphan(at));
                break;
            }
        }
        let next = messages.get(at + 1);
        let mine = self::calls(message);
        if !mine.is_empty() {
            let answers: HashSet<&str> = next
                .filter(|next| next.role == Role::User)
                .map(results)
                .unwrap_or_default()
                .into_iter()
                .collect();
            if mine.iter().any(|id| !answers.contains(id)) {
                found.push(Violation::Unanswered(at));
            }
        }
    }
    found
}

/// `messages` made valid for the API, and what was changed to make them so. Valid messages come
/// back as they are, with no repair.
pub fn repair(messages: Vec<Message>) -> (Vec<Message>, Vec<Repair>) {
    let mut repairs = Vec::new();
    let mut messages = replace_images(messages, |source| source.check().is_err(), &mut repairs);
    remove_empty(&mut messages, &mut repairs);
    move_systems(&mut messages, &mut repairs);
    merge_roles(&mut messages, &mut repairs);
    pair_tools(&mut messages, &mut repairs);
    // Removing a result may empty a message, which brings two of one role together.
    remove_empty(&mut messages, &mut repairs);
    merge_roles(&mut messages, &mut repairs);
    (messages, repairs)
}

fn blank(block: &ContentBlock) -> bool {
    matches!(block, ContentBlock::Text { text, .. } if text.trim().is_empty())
}

fn too_big(source: &ImageSource) -> bool {
    source.data().len() > ImageSource::MAX_BASE64_BYTES
}

fn oversized(block: &ContentBlock) -> bool {
    match block {
        ContentBlock::Image { source } => too_big(source),
        ContentBlock::ToolResult {
            content: ToolContent::Blocks(blocks),
            ..
        } => blocks
            .iter()
            .any(|block| matches!(block, ResultBlock::Image { source } if too_big(source))),
        _ => false,
    }
}

/// Whether a system message has more than options: the API takes those anywhere.
fn says_something(message: &Message) -> bool {
    message
        .content
        .iter()
        .any(|block| !matches!(block, ContentBlock::MessageOptions { .. }))
}

fn calls(message: &Message) -> Vec<&str> {
    message
        .content
        .iter()
        .filter_map(|block| match block {
            ContentBlock::ToolUse { id, .. } => Some(id.as_str()),
            _ => None,
        })
        .collect()
}

fn results(message: &Message) -> Vec<&str> {
    message
        .content
        .iter()
        .filter_map(|block| match block {
            ContentBlock::ToolResult { tool_use_id, .. } => Some(tool_use_id.as_str()),
            _ => None,
        })
        .collect()
}

fn image_note(source: &ImageSource) -> String {
    format!(
        "[image removed: {} the API cannot take ({} bytes once encoded)]",
        source.media_type(),
        source.data().len()
    )
}

/// The images `refused` picks, each in place of a line that says so.
fn replace_images(
    messages: Vec<Message>,
    refused: impl Fn(&ImageSource) -> bool,
    repairs: &mut Vec<Repair>,
) -> Vec<Message> {
    let mut messages = messages;
    for (at, message) in messages.iter_mut().enumerate() {
        let mut replaced = false;
        for block in &mut message.content {
            match block {
                ContentBlock::Image { source } if refused(source) => {
                    *block = ContentBlock::text(image_note(source));
                    replaced = true;
                }
                ContentBlock::ToolResult {
                    content: ToolContent::Blocks(blocks),
                    ..
                } => {
                    for block in blocks {
                        if let ResultBlock::Image { source } = block
                            && refused(source)
                        {
                            *block = ResultBlock::Text {
                                text: image_note(source),
                            };
                            replaced = true;
                        }
                    }
                }
                _ => {}
            }
        }
        if replaced {
            repairs.push(Repair {
                kind: RepairKind::ImageReplaced,
                index: at,
            });
        }
    }
    messages
}

fn remove_empty(messages: &mut Vec<Message>, repairs: &mut Vec<Repair>) {
    let mut index = 0;
    messages.retain_mut(|message| {
        let before = message.content.len();
        message.content.retain(|block| !blank(block));
        let kept = !message.content.is_empty();
        if before != message.content.len() || !kept {
            repairs.push(Repair {
                kind: RepairKind::EmptyRemoved,
                index,
            });
        }
        index += 1;
        kept
    });
}

/// Each system message that says something and that a message other than the assistant's
/// follows goes after the messages that follow it, up to the next assistant one or the end.
fn move_systems(messages: &mut Vec<Message>, repairs: &mut Vec<Repair>) {
    let mut at = 0;
    while at < messages.len() {
        let misplaced = messages[at].role == Role::System
            && says_something(&messages[at])
            && messages[at + 1..]
                .iter()
                .find(|next| next.role != Role::System)
                .is_some_and(|next| next.role != Role::Assistant);
        if !misplaced {
            at += 1;
            continue;
        }
        let mut to = at + 1;
        while to < messages.len() && messages[to].role != Role::Assistant {
            to += 1;
        }
        let system = messages.remove(at);
        messages.insert(to - 1, system);
        repairs.push(Repair {
            kind: RepairKind::SystemMoved,
            index: at,
        });
        // The messages that slid back are looked at from where they now are.
    }
}

fn merge_roles(messages: &mut Vec<Message>, repairs: &mut Vec<Repair>) {
    let mut at = 1;
    while at < messages.len() {
        let role = messages[at].role;
        if role == Role::System || messages[at - 1].role != role {
            at += 1;
            continue;
        }
        let next = messages.remove(at);
        let prev = &mut messages[at - 1];
        prev.content.extend(next.content);
        if role == Role::User {
            // The results of a user message come first.
            prev.content
                .sort_by_key(|block| !matches!(block, ContentBlock::ToolResult { .. }));
        }
        repairs.push(Repair {
            kind: RepairKind::RolesMerged,
            index: at,
        });
    }
}

/// Each call gets its result in the next message, an interrupted one when it has none, and
/// each result that answers no call of the message before it, or answers twice, goes.
fn pair_tools(messages: &mut Vec<Message>, repairs: &mut Vec<Repair>) {
    let mut at = 0;
    while at < messages.len() {
        let asked: Vec<String> = match at.checked_sub(1) {
            Some(before) => calls(&messages[before])
                .into_iter()
                .map(str::to_owned)
                .collect(),
            None => Vec::new(),
        };
        let message = &mut messages[at];
        let mut answered = HashSet::new();
        let before = message.content.len();
        message.content.retain(|block| match block {
            ContentBlock::ToolResult { tool_use_id, .. } => {
                asked.contains(tool_use_id) && answered.insert(tool_use_id.clone())
            }
            _ => true,
        });
        if message.content.len() != before {
            repairs.push(Repair {
                kind: RepairKind::OrphanResult,
                index: at,
            });
        }
        let mine: Vec<String> = calls(message).into_iter().map(str::to_owned).collect();
        if !mine.is_empty() {
            if messages
                .get(at + 1)
                .is_none_or(|next| next.role != Role::User)
            {
                messages.insert(
                    at + 1,
                    Message {
                        role: Role::User,
                        content: Vec::new(),
                    },
                );
            }
            let next = &mut messages[at + 1];
            let have: HashSet<String> = results(next).into_iter().map(str::to_owned).collect();
            let missing: Vec<ContentBlock> = mine
                .iter()
                .filter(|id| !have.contains(*id))
                .map(|id| ContentBlock::ToolResult {
                    tool_use_id: id.clone(),
                    content: INTERRUPTED.into(),
                    is_error: true,
                })
                .collect();
            if !missing.is_empty() {
                let results = next
                    .content
                    .iter()
                    .take_while(|block| matches!(block, ContentBlock::ToolResult { .. }))
                    .count();
                next.content.splice(results..results, missing);
                repairs.push(Repair {
                    kind: RepairKind::InterruptedResult,
                    index: at,
                });
            }
        }
        at += 1;
    }
}

/// Why the API refused a request, read from its message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// The messages break a rule of the API: their order, their roles, the calls and results.
    Order,
    /// The conversation does not fit the context window: only a compaction helps.
    TooLong,
    /// An image the API cannot read.
    Image,
    /// A beta the API refused: the adapter sends the request again without it by itself.
    Beta,
    /// Something else the API refused.
    Other,
}

impl Refusal {
    /// What `error` says the API refused, when it is a refusal of the request.
    pub fn of(error: &ProviderError) -> Option<Self> {
        if error.kind != ErrorKind::InvalidRequest {
            return None;
        }
        let message = error.message.to_ascii_lowercase();
        let has = |words: &[&str]| words.iter().any(|word| message.contains(word));
        Some(
            if has(&[
                "prompt is too long",
                "too many tokens",
                "context window",
                "context length",
                "exceed context limit",
                "exceeds the maximum number of tokens",
            ]) {
                Self::TooLong
            } else if has(&["anthropic-beta", "beta"]) {
                Self::Beta
            } else if has(&["image"]) {
                Self::Image
            } else if has(&[
                "messages.",
                "role",
                "tool_use",
                "tool_result",
                "must precede",
                "alternate",
                "non-empty",
                "empty",
            ]) {
                Self::Order
            } else {
                Self::Other
            },
        )
    }
}

/// `request` with its conversation repaired: `None` when the check finds nothing to change.
/// `all_images` also replaces every image: the API refused one.
fn repaired(request: &Request, all_images: bool) -> Option<(Request, Vec<Repair>)> {
    let messages: Vec<Message> = request
        .messages
        .messages()
        .iter()
        .map(SharedMessage::message)
        .collect();
    let mut repairs = Vec::new();
    let messages = match all_images {
        true => replace_images(messages, |_| true, &mut repairs),
        false => messages,
    };
    let (messages, more) = repair(messages);
    repairs.extend(more);
    if repairs.is_empty() {
        return None;
    }
    let shared = messages.iter().map(SharedMessage::new).collect();
    Some((
        Request {
            messages: request.messages.rewritten(shared),
            ..request.clone()
        },
        repairs,
    ))
}

/// A provider whose requests are checked, and repaired, before they leave, and sent again once,
/// repaired, when the API refuses one.
pub struct CheckedProvider {
    inner: Arc<dyn Provider>,
}

impl CheckedProvider {
    pub fn new(inner: Arc<dyn Provider>) -> Self {
        Self { inner }
    }
}

/// Where the stream of a checked request is.
struct Sending {
    inner: Arc<dyn Provider>,
    request: Request,
    events: BoxStream<'static, Result<StreamEvent, ProviderError>>,
    /// The repairs to tell before what follows.
    told: Option<Vec<Repair>>,
    answered: bool,
    resent: bool,
}

impl Sending {
    async fn next(mut self) -> Option<(Result<StreamEvent, ProviderError>, Self)> {
        if let Some(repairs) = self.told.take() {
            return Some((Ok(StreamEvent::Repaired { repairs }), self));
        }
        let item = self.events.next().await?;
        match item {
            Ok(event) => {
                self.answered |= event.answers();
                Some((Ok(event), self))
            }
            Err(error) if !self.answered && !self.resent => {
                self.resent = true;
                let again = match Refusal::of(&error) {
                    Some(Refusal::Order | Refusal::Other) => repaired(&self.request, false),
                    Some(Refusal::Image) => repaired(&self.request, true),
                    _ => None,
                };
                let Some((request, repairs)) = again else {
                    return Some((Err(error), self));
                };
                tracing::warn!(
                    target: "tmrw_provider::context",
                    %error,
                    repairs = repairs.len(),
                    "the API refused the request: repaired and sent again"
                );
                self.events = self.inner.stream(request.clone());
                self.request = request;
                Some((Ok(StreamEvent::Repaired { repairs }), self))
            }
            Err(error) => Some((Err(error), self)),
        }
    }
}

impl Provider for CheckedProvider {
    fn stream(&self, request: Request) -> BoxStream<'static, Result<StreamEvent, ProviderError>> {
        let (request, told) = match request.messages.is_suspect() {
            false => (request, None),
            true => match repaired(&request, false) {
                Some((request, repairs)) => {
                    tracing::warn!(
                        target: "tmrw_provider::context",
                        repairs = repairs.len(),
                        "the request was repaired before it was sent"
                    );
                    (request, Some(repairs))
                }
                None => (request, None),
            },
        };
        let sending = Sending {
            inner: self.inner.clone(),
            events: self.inner.stream(request.clone()),
            request,
            told,
            answered: false,
            resent: false,
        };
        stream::unfold(sending, Sending::next).boxed()
    }

    fn capabilities(&self, model: &str) -> Capabilities {
        self.inner.capabilities(model)
    }

    fn effort_update(&self, model: &str, effort: Effort) -> Option<ContentBlock> {
        self.inner.effort_update(model, effort)
    }

    fn effort_notice(&self, model: &str, effort: Effort) -> Option<SystemNotice> {
        self.inner.effort_notice(model, effort)
    }

    fn fast_mode(&self, model: &str) -> bool {
        self.inner.fast_mode(model)
    }

    fn efforts(&self, model: &str) -> Vec<Effort> {
        self.inner.efforts(model)
    }

    fn compact(&self, request: Request) -> BoxFuture<'static, Result<Compacted, ProviderError>> {
        self.inner.compact(request)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(role: Role, text: &str) -> Message {
        Message {
            role,
            content: vec![ContentBlock::text(text)],
        }
    }

    fn call(id: &str) -> Message {
        Message {
            role: Role::Assistant,
            content: vec![ContentBlock::ToolUse {
                id: id.into(),
                name: "Read".into(),
                input: serde_json::json!({}),
            }],
        }
    }

    fn result(id: &str) -> Message {
        Message {
            role: Role::User,
            content: vec![ContentBlock::ToolResult {
                tool_use_id: id.into(),
                content: "done".into(),
                is_error: false,
            }],
        }
    }

    #[test]
    fn a_valid_conversation_is_left_as_it_is() {
        let messages = vec![
            text(Role::User, "hi"),
            call("a"),
            result("a"),
            text(Role::System, "note"),
            text(Role::Assistant, "ok"),
        ];
        assert_eq!(violations(&messages), []);
        let (repaired, repairs) = repair(messages.clone());
        assert_eq!(repaired, messages);
        assert_eq!(repairs, []);
    }

    #[test]
    fn a_system_message_before_a_user_one_moves_after_it() {
        let messages = vec![
            text(Role::User, "hi"),
            call("a"),
            result("a"),
            text(Role::System, "note"),
            text(Role::User, "go on"),
            text(Role::System, "late"),
        ];
        assert!(!violations(&messages).is_empty());
        let (repaired, repairs) = repair(messages);
        assert_eq!(violations(&repaired), [], "{repaired:#?}");
        assert!(repairs.iter().any(|r| r.kind == RepairKind::SystemMoved));
        assert_eq!(repaired.last().unwrap().role, Role::System);
    }

    #[test]
    fn calls_get_results_and_strays_go() {
        let messages = vec![
            text(Role::User, "hi"),
            call("a"),
            text(Role::User, "next"),
            result("ghost"),
            call("b"),
        ];
        let (repaired, repairs) = repair(messages);
        assert_eq!(violations(&repaired), [], "{repaired:#?}");
        let kinds: HashSet<_> = repairs.iter().map(|r| r.kind).collect();
        assert!(kinds.contains(&RepairKind::InterruptedResult));
        assert!(kinds.contains(&RepairKind::OrphanResult));
        assert!(kinds.contains(&RepairKind::RolesMerged));
    }

    #[test]
    fn blank_text_and_oversized_images_go() {
        let big = ImageSource::Base64 {
            media_type: "image/png".into(),
            data: "A".repeat(ImageSource::MAX_BASE64_BYTES + 4),
        };
        let messages = vec![
            Message {
                role: Role::User,
                content: vec![ContentBlock::text(" "), ContentBlock::Image { source: big }],
            },
            text(Role::Assistant, ""),
        ];
        let (repaired, repairs) = repair(messages);
        assert_eq!(violations(&repaired), [], "{repaired:#?}");
        assert_eq!(repaired.len(), 1);
        assert!(repairs.iter().any(|r| r.kind == RepairKind::ImageReplaced));
    }

    #[test]
    fn a_refusal_is_classified_by_its_message() {
        let refusal = |message: &str| {
            Refusal::of(&ProviderError {
                kind: ErrorKind::InvalidRequest,
                message: message.into(),
            })
        };
        assert_eq!(
            refusal(
                "messages.26: role 'system' must precede an 'assistant' message or end the array"
            ),
            Some(Refusal::Order)
        );
        assert_eq!(
            refusal("prompt is too long: 210000 tokens > 200000 maximum"),
            Some(Refusal::TooLong)
        );
        for message in [
            "input length and `max_tokens` exceed context limit: 197202 + 21333 > 200000, decrease input length or `max_tokens` and try again",
            "The input token count (1200000) exceeds the maximum number of tokens allowed (1048576).",
            "This model's maximum context length is 128000 tokens",
        ] {
            assert_eq!(refusal(message), Some(Refusal::TooLong), "{message}");
        }
        assert_eq!(
            refusal("messages.3.content.0.image.source: image exceeds 5 MB"),
            Some(Refusal::Image)
        );
        assert_eq!(
            Refusal::of(&ProviderError {
                kind: ErrorKind::Server,
                message: "boom".into(),
            }),
            None
        );
    }
}
