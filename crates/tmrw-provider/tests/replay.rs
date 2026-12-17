//! Replay of histories the API refused, or would: each one, sent through [`CheckedProvider`],
//! leaves as a request [`check::violations`] finds nothing in, and the repairs are told first.
//! The same histories go through the Anthropic adapter against a test server, with the message
//! threads on: a conversation that grows continues its thread, a refused continuation, beta or
//! pause starts again once, and a refusal of the request is classified and sent at most once.

mod common;

use std::sync::{Arc, Mutex};

use common::{Reply, TempDir, TestServer};
use futures::StreamExt;
use futures::stream::{self, BoxStream};
use serde_json::{Value, json};
use tmrw_provider::check::{self, violations};
use tmrw_provider::{
    AnthropicProvider, CheckedProvider, ContentBlock, ErrorKind, Message, Provider, ProviderError,
    Request, Role, Secret, SharedMessage, StopReason, StreamEvent, Transcript, Usage,
};

/// Answers every request, and keeps the messages of the last one.
#[derive(Default)]
struct Recorder(Mutex<Vec<Message>>);

impl Provider for Recorder {
    fn stream(&self, request: Request) -> BoxStream<'static, Result<StreamEvent, ProviderError>> {
        *self.0.lock().unwrap() = request
            .messages
            .iter()
            .map(SharedMessage::message)
            .collect();
        stream::iter([Ok(StreamEvent::MessageDone {
            message: Message {
                role: tmrw_provider::Role::Assistant,
                content: vec![tmrw_provider::ContentBlock::text("ok")],
            },
            usage: Usage::default(),
            stop_reason: StopReason::EndTurn,
        })])
        .boxed()
    }
}

fn user(text: &str) -> Value {
    json!({ "role": "user", "content": [{ "type": "text", "text": text }] })
}

fn system(text: &str) -> Value {
    json!({ "role": "system", "content": [{ "type": "text", "text": text }] })
}

fn assistant(text: &str) -> Value {
    json!({ "role": "assistant", "content": [{ "type": "text", "text": text }] })
}

fn call(id: &str) -> Value {
    json!({ "role": "assistant", "content": [
        { "type": "tool_use", "id": id, "name": "Read", "input": {} }
    ] })
}

fn result(id: &str) -> Value {
    json!({ "role": "user", "content": [
        { "type": "tool_result", "tool_use_id": id, "content": "done", "is_error": false }
    ] })
}

/// The histories, by name.
fn fixtures() -> Vec<(&'static str, Vec<Value>)> {
    vec![
        (
            "system texts around a prompt after a tool result",
            vec![
                user("hi"),
                call("a"),
                result("a"),
                system("note"),
                user("go on"),
                system("late"),
            ],
        ),
        (
            "system text before the results of a call",
            vec![user("hi"), call("a"), system("note"), result("a")],
        ),
        ("call cut at the end", vec![user("hi"), call("a")]),
        (
            "call answered by a prompt",
            vec![user("hi"), call("a"), user("stop"), assistant("ok")],
        ),
        (
            "stray result",
            vec![
                user("hi"),
                assistant("ok"),
                result("ghost"),
                assistant("ok"),
            ],
        ),
        (
            "two prompts and two answers in a row",
            vec![user("one"), user("two"), assistant("a"), assistant("b")],
        ),
        (
            "blank text and empty message",
            vec![user("hi"), assistant("  "), user("again")],
        ),
        (
            "two system texts in a row before a prompt",
            vec![
                user("hi"),
                assistant("ok"),
                system("one"),
                system("two"),
                user("next"),
            ],
        ),
    ]
}

#[tokio::test]
async fn every_pathological_history_leaves_as_a_valid_request() {
    for (name, history) in fixtures() {
        let messages: Vec<Message> = history
            .into_iter()
            .map(|message| serde_json::from_value(message).unwrap())
            .collect();
        assert!(
            !violations(&messages).is_empty(),
            "{name}: the fixture is valid already"
        );
        let transcript: Transcript = messages.iter().map(SharedMessage::new).collect();
        let recorder = Arc::new(Recorder::default());
        let provider = CheckedProvider::new(recorder.clone());
        let events: Vec<_> = provider
            .stream(Request {
                messages: transcript,
                ..Request::default()
            })
            .collect()
            .await;
        let sent = recorder.0.lock().unwrap().clone();
        assert_eq!(violations(&sent), [], "{name}: {sent:#?}");
        assert!(
            matches!(events.first(), Some(Ok(StreamEvent::Repaired { repairs })) if !repairs.is_empty()),
            "{name}: {events:?}"
        );
    }
}

#[tokio::test]
async fn a_valid_history_leaves_untouched_and_unannounced() {
    let messages: Vec<Message> = [
        user("hi"),
        call("a"),
        result("a"),
        system("note"),
        assistant("ok"),
    ]
    .into_iter()
    .map(|message| serde_json::from_value(message).unwrap())
    .collect();
    let transcript: Transcript = messages.iter().map(SharedMessage::new).collect();
    let recorder = Arc::new(Recorder::default());
    let events: Vec<_> = CheckedProvider::new(recorder.clone())
        .stream(Request {
            messages: transcript,
            ..Request::default()
        })
        .collect()
        .await;
    assert_eq!(*recorder.0.lock().unwrap(), messages);
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, Ok(StreamEvent::Repaired { .. })))
    );
    assert_eq!(check::repair(messages.clone()).1, []);
}

/// Refuses the first request for its image, and answers the next ones.
#[derive(Default)]
struct RefusesImages(Recorder, Mutex<u32>);

impl Provider for RefusesImages {
    fn stream(&self, request: Request) -> BoxStream<'static, Result<StreamEvent, ProviderError>> {
        let mut calls = self.1.lock().unwrap();
        *calls += 1;
        if *calls == 1 {
            return stream::iter([Err(ProviderError {
                kind: tmrw_provider::ErrorKind::InvalidRequest,
                message: "messages.0.content.1.image.source: could not process image".into(),
            })])
            .boxed();
        }
        self.0.stream(request)
    }
}

#[tokio::test]
async fn a_refused_image_is_replaced_and_the_request_sent_again_once() {
    let image = tmrw_provider::ImageSource::base64("image/png", b"png");
    let messages = [Message {
        role: tmrw_provider::Role::User,
        content: vec![
            tmrw_provider::ContentBlock::text("look"),
            tmrw_provider::ContentBlock::Image { source: image },
        ],
    }];
    let transcript: Transcript = messages.iter().map(SharedMessage::new).collect();
    let inner = Arc::new(RefusesImages::default());
    let events: Vec<_> = CheckedProvider::new(inner.clone())
        .stream(Request {
            messages: transcript,
            ..Request::default()
        })
        .collect()
        .await;
    assert!(events.iter().all(Result::is_ok), "{events:?}");
    assert!(matches!(
        events.first(),
        Some(Ok(StreamEvent::Repaired { .. }))
    ));
    let sent = inner.0.0.lock().unwrap().clone();
    assert!(
        !sent[0]
            .content
            .iter()
            .any(|block| matches!(block, tmrw_provider::ContentBlock::Image { .. }))
    );
    assert_eq!(*inner.1.lock().unwrap(), 2);
}

fn sse(id: &str, stop_reason: &str) -> Reply {
    let events = [
        json!({"type":"message_start","message":{"id":id,"type":"message","role":"assistant",
            "model":"claude-sonnet-4-5","content":[],"stop_reason":null,"stop_sequence":null,
            "usage":{"input_tokens":1,"output_tokens":1}}}),
        json!({"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}),
        json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"ok"}}),
        json!({"type":"content_block_stop","index":0}),
        json!({"type":"message_delta","delta":{"stop_reason":stop_reason,"stop_sequence":null},
            "usage":{"output_tokens":2}}),
        json!({"type":"message_stop"}),
    ];
    let body: String = events
        .iter()
        .map(|event| {
            format!(
                "event: {}\ndata: {event}\n\n",
                event["type"].as_str().unwrap()
            )
        })
        .collect();
    Reply::sse(&body)
}

fn turn(role: Role, block: ContentBlock) -> SharedMessage {
    SharedMessage::new(&Message {
        role,
        content: vec![block],
    })
}

fn text(role: Role, text: &str) -> SharedMessage {
    turn(role, ContentBlock::text(text))
}

fn tool_call(id: &str) -> SharedMessage {
    turn(
        Role::Assistant,
        ContentBlock::ToolUse {
            id: id.into(),
            name: "Read".into(),
            input: json!({}),
        },
    )
}

fn tool_result(id: &str) -> SharedMessage {
    serde_json::from_value::<Message>(result(id))
        .map(|message| SharedMessage::new(&message))
        .unwrap()
}

fn threaded(server: &TestServer, dir: &TempDir) -> Arc<dyn Provider> {
    let mut config = common::config(server, dir);
    config.message_threads = true;
    config
        .tmrw_auth
        .save_api_key(&Secret::new("sk-ant-api03-REPLAY"))
        .unwrap();
    Arc::new(CheckedProvider::new(Arc::new(
        AnthropicProvider::with_config(config),
    )))
}

fn threaded_request(messages: Vec<SharedMessage>) -> Request {
    Request {
        model: "claude-sonnet-4-5".into(),
        messages: messages.into(),
        max_tokens: 1024,
        cache_key: Some("replay".into()),
        compaction: tmrw_provider::Compaction::Off,
        ..Request::default()
    }
}

async fn send(
    provider: &Arc<dyn Provider>,
    messages: Vec<SharedMessage>,
) -> Vec<Result<StreamEvent, ProviderError>> {
    provider.stream(threaded_request(messages)).collect().await
}

fn body(request: &common::Recorded) -> Value {
    serde_json::from_str(&request.body).unwrap()
}

fn errors(events: &[Result<StreamEvent, ProviderError>]) -> Vec<&ProviderError> {
    events
        .iter()
        .filter_map(|event| event.as_ref().err())
        .collect()
}

#[tokio::test]
async fn a_growing_conversation_continues_its_thread_without_a_refusal() {
    let server = TestServer::start(vec![
        sse("msg_1", "tool_use"),
        sse("msg_2", "tool_use"),
        sse("msg_3", "end_turn"),
    ])
    .await;
    let dir = TempDir::new();
    let provider = threaded(&server, &dir);
    let mut history = vec![text(Role::User, "go")];
    for call in ["a", "b"] {
        assert!(errors(&send(&provider, history.clone()).await).is_empty());
        history.push(tool_call(call));
        history.push(tool_result(call));
    }
    assert!(errors(&send(&provider, history).await).is_empty());

    let requests = server.requests();
    assert_eq!(requests.len(), 3);
    let bodies: Vec<Value> = requests.iter().map(body).collect();
    assert_eq!(bodies[0]["thread"]["type"], "create");
    for (index, previous) in [(1, "msg_1"), (2, "msg_2")] {
        assert_eq!(bodies[index]["thread"]["type"], "continue");
        assert_eq!(bodies[index]["thread"]["previous_message_id"], previous);
        assert_eq!(bodies[index]["messages"].as_array().unwrap().len(), 1);
    }
    let betas = &requests[0].headers["anthropic-beta"];
    assert!(
        requests
            .iter()
            .all(|request| &request.headers["anthropic-beta"] == betas)
    );
}

#[tokio::test]
async fn a_refused_continuation_is_sent_again_once_as_a_new_thread() {
    let refused = r#"{"error":{"type":"invalid_request_error","message":"thread expired","details":{"error_code":"thread_expired"}}}"#;
    let server = TestServer::start(vec![
        sse("msg_1", "end_turn"),
        Reply::json(400, refused),
        sse("msg_2", "end_turn"),
        sse("msg_3", "end_turn"),
    ])
    .await;
    let dir = TempDir::new();
    let provider = threaded(&server, &dir);
    let mut history = vec![text(Role::User, "one")];
    send(&provider, history.clone()).await;
    history.extend([text(Role::Assistant, "ok"), text(Role::User, "two")]);
    let events = send(&provider, history.clone()).await;
    assert!(errors(&events).is_empty(), "{events:?}");
    history.extend([text(Role::Assistant, "ok"), text(Role::User, "three")]);
    assert!(errors(&send(&provider, history).await).is_empty());

    let bodies: Vec<Value> = server.requests().iter().map(body).collect();
    assert_eq!(bodies.len(), 4);
    assert_eq!(bodies[1]["thread"]["type"], "continue");
    assert_eq!(bodies[2]["thread"]["type"], "create");
    assert_eq!(bodies[2]["messages"].as_array().unwrap().len(), 3);
    assert_eq!(bodies[3]["thread"]["type"], "continue");
    assert_eq!(bodies[3]["thread"]["previous_message_id"], "msg_2");
}

#[tokio::test]
async fn a_refused_threads_beta_is_dropped_once_for_every_later_turn() {
    let refused =
        "Unexpected value(s) `message-threads-2026-08-12` for the `anthropic-beta` header";
    let server = TestServer::start(vec![
        Reply::api_error(400, "invalid_request_error", refused),
        sse("msg_1", "end_turn"),
        sse("msg_2", "end_turn"),
    ])
    .await;
    let dir = TempDir::new();
    let provider = threaded(&server, &dir);
    let mut history = vec![text(Role::User, "one")];
    let events = send(&provider, history.clone()).await;
    assert!(errors(&events).is_empty(), "{events:?}");
    history.extend([text(Role::Assistant, "ok"), text(Role::User, "two")]);
    assert!(errors(&send(&provider, history).await).is_empty());

    let requests = server.requests();
    assert_eq!(requests.len(), 3);
    assert_eq!(body(&requests[0])["thread"]["type"], "create");
    assert!(requests[0].headers["anthropic-beta"].contains("message-threads"));
    for request in &requests[1..] {
        assert!(body(request).get("thread").is_none());
        assert!(
            !request
                .headers
                .get("anthropic-beta")
                .is_some_and(|betas| betas.contains("message-threads"))
        );
    }
    let before = &requests[0].headers["anthropic-beta"];
    let after = requests[1].headers.get("anthropic-beta");
    if let Some(after) = after {
        for beta in after.split(',') {
            assert!(before.contains(beta.trim()), "{beta}");
        }
    }
}

#[tokio::test]
async fn a_paused_response_is_resumed_with_the_whole_conversation() {
    let server = TestServer::start(vec![
        sse("msg_1", "end_turn"),
        sse("msg_2", "pause_turn"),
        sse("msg_3", "end_turn"),
    ])
    .await;
    let dir = TempDir::new();
    let provider = threaded(&server, &dir);
    let mut history = vec![text(Role::User, "one")];
    send(&provider, history.clone()).await;
    history.extend([text(Role::Assistant, "ok"), text(Role::User, "two")]);
    send(&provider, history.clone()).await;
    history.push(text(Role::Assistant, "paused"));
    assert!(errors(&send(&provider, history).await).is_empty());

    let bodies: Vec<Value> = server.requests().iter().map(body).collect();
    assert_eq!(bodies.len(), 3);
    assert_eq!(bodies[1]["thread"]["type"], "continue");
    assert_eq!(bodies[2]["thread"]["type"], "create");
    assert_eq!(bodies[2]["messages"].as_array().unwrap().len(), 4);
}

#[tokio::test]
async fn a_refused_image_is_repaired_and_sent_again_once_through_the_adapter() {
    let server = TestServer::start(vec![
        Reply::api_error(
            400,
            "invalid_request_error",
            "messages.0.content.0.image.source: could not process image",
        ),
        sse("msg_1", "end_turn"),
    ])
    .await;
    let dir = TempDir::new();
    let provider = threaded(&server, &dir);
    let events: Vec<_> = provider
        .stream(Request {
            cache_key: Some("replay".into()),
            ..common::pasted("claude-sonnet-4-5")
        })
        .collect()
        .await;

    assert!(errors(&events).is_empty(), "{events:?}");
    assert!(
        events
            .iter()
            .any(|event| matches!(event, Ok(StreamEvent::Repaired { .. })))
    );
    let requests = server.requests();
    assert_eq!(requests.len(), 2);
    assert!(requests[0].body.contains("\"image\""));
    assert!(!requests[1].body.contains("\"type\":\"image\""));
}

#[tokio::test]
async fn an_order_refusal_of_a_valid_history_is_classified_and_not_sent_again() {
    let server = TestServer::start(vec![Reply::api_error(
        400,
        "invalid_request_error",
        "messages.1: roles must alternate",
    )])
    .await;
    let dir = TempDir::new();
    let provider = threaded(&server, &dir);
    let events = send(
        &provider,
        vec![
            text(Role::User, "one"),
            text(Role::Assistant, "ok"),
            text(Role::User, "two"),
        ],
    )
    .await;

    assert_eq!(server.requests().len(), 1);
    let errors = errors(&events);
    assert_eq!(errors.len(), 1, "{events:?}");
    assert_eq!(errors[0].kind, ErrorKind::InvalidRequest);
    assert_eq!(check::Refusal::of(errors[0]), Some(check::Refusal::Order));
}

#[tokio::test]
async fn a_context_overflow_is_classified_and_not_sent_again() {
    let server = TestServer::start(vec![Reply::api_error(
        400,
        "invalid_request_error",
        "input length and `max_tokens` exceed context limit: 190000 + 8192 > 200000",
    )])
    .await;
    let dir = TempDir::new();
    let provider = threaded(&server, &dir);
    let events = send(&provider, vec![text(Role::User, "one")]).await;

    assert_eq!(server.requests().len(), 1);
    let errors = errors(&events);
    assert_eq!(errors.len(), 1, "{events:?}");
    assert_eq!(check::Refusal::of(errors[0]), Some(check::Refusal::TooLong));
}
