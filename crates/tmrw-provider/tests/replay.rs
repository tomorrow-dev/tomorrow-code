//! Replay of histories the API refused, or would: each one, sent through [`CheckedProvider`],
//! leaves as a request [`check::violations`] finds nothing in, and the repairs are told first.

use std::sync::{Arc, Mutex};

use futures::StreamExt;
use futures::stream::{self, BoxStream};
use serde_json::{Value, json};
use tmrw_provider::check::{self, violations};
use tmrw_provider::{
    CheckedProvider, Message, Provider, ProviderError, Request, SharedMessage, StopReason,
    StreamEvent, Transcript, Usage,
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
    let messages = vec![Message {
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
