//! The loop that turns an SSE response into [`StreamEvent`]s, shared by the adapters whose stream
//! has no terminal event of its own to wait for (Gemini ends with the body, Chat Completions with
//! `[DONE]` or the body).

use crate::anthropic::network_error;
use crate::sse::SseParser;
use crate::{ErrorKind, ProviderError, StreamEvent};
use futures::StreamExt;
use futures::stream::{self, BoxStream};
use std::collections::VecDeque;
use std::sync::OnceLock;
use std::time::Duration;

/// How long a response may go without a byte, pings included, before it is cut:
/// `CLAUDE_STREAM_IDLE_TIMEOUT_MS`, 90 s by default.
pub(crate) struct IdleLimit;

impl IdleLimit {
    const DEFAULT: Duration = Duration::from_secs(90);

    fn get() -> Duration {
        static LIMIT: OnceLock<Duration> = OnceLock::new();
        *LIMIT.get_or_init(|| {
            std::env::var("CLAUDE_STREAM_IDLE_TIMEOUT_MS")
                .ok()
                .and_then(|ms| ms.trim().parse::<u64>().ok())
                .filter(|ms| *ms > 0)
                .map_or(Self::DEFAULT, Duration::from_millis)
        })
    }

    /// The next chunk of `body`, or an [`ErrorKind::Stalled`] error when none comes in time.
    pub(crate) async fn next(
        body: &mut BoxStream<'static, Result<Vec<u8>, reqwest::Error>>,
    ) -> Option<Result<Vec<u8>, ProviderError>> {
        Self::next_within(body, Self::get()).await
    }

    async fn next_within(
        body: &mut BoxStream<'static, Result<Vec<u8>, reqwest::Error>>,
        limit: Duration,
    ) -> Option<Result<Vec<u8>, ProviderError>> {
        match tokio::time::timeout(limit, body.next()).await {
            Ok(chunk) => chunk.map(|chunk| chunk.map_err(network_error)),
            Err(_) => Some(Err(ProviderError {
                kind: ErrorKind::Stalled,
                message: format!(
                    "the API sent nothing for {} s: the stream was cut",
                    limit.as_secs()
                ),
            })),
        }
    }
}

pub(crate) trait Decode: Send + 'static {
    /// Decodes one SSE payload.
    fn feed(&mut self, data: &str) -> Result<Vec<StreamEvent>, ProviderError>;

    /// Called once when the body ends without the decoder having finished: the last events, or
    /// the error of a stream that was cut.
    fn end(&mut self) -> Result<Vec<StreamEvent>, ProviderError>;

    /// The decoder saw the end of the response and wants nothing more.
    fn done(&self) -> bool;
}

struct Decoding<D> {
    body: BoxStream<'static, Result<Vec<u8>, reqwest::Error>>,
    parser: SseParser,
    decoder: D,
    queue: VecDeque<Result<StreamEvent, ProviderError>>,
    finished: bool,
}

pub(crate) fn decode<D: Decode>(
    response: reqwest::Response,
    decoder: D,
) -> impl futures::Stream<Item = Result<StreamEvent, ProviderError>> {
    let state = Decoding {
        body: response
            .bytes_stream()
            .map(|chunk| {
                chunk.map(|bytes| {
                    crate::probe::mark(crate::probe::Stage::Provider, bytes.len());
                    bytes.to_vec()
                })
            })
            .boxed(),
        parser: SseParser::default(),
        decoder,
        queue: VecDeque::new(),
        finished: false,
    };
    stream::unfold(state, |mut state| async move {
        loop {
            if let Some(item) = state.queue.pop_front() {
                return Some((item, state));
            }
            if state.finished {
                return None;
            }
            match IdleLimit::next(&mut state.body).await {
                Some(Ok(chunk)) => {
                    let payloads = state.parser.push(&chunk);
                    state.feed(payloads);
                }
                Some(Err(error)) => {
                    state.queue.push_back(Err(error));
                    state.finished = true;
                }
                None => {
                    let payloads = state.parser.finish();
                    state.feed(payloads);
                    if !state.finished {
                        state.finished = true;
                        match state.decoder.end() {
                            Ok(events) => state.queue.extend(events.into_iter().map(Ok)),
                            Err(error) => state.queue.push_back(Err(error)),
                        }
                    }
                }
            }
        }
    })
}

impl<D: Decode> Decoding<D> {
    /// Decodes SSE payloads into the queue; the first decoding error ends the stream.
    fn feed(&mut self, payloads: Vec<String>) {
        for payload in payloads {
            match self.decoder.feed(&payload) {
                Ok(events) => self.queue.extend(events.into_iter().map(Ok)),
                Err(error) => {
                    self.queue.push_back(Err(error));
                    self.finished = true;
                    return;
                }
            }
            if self.decoder.done() {
                self.finished = true;
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_body_silent_past_the_idle_limit_is_cut_as_stalled() {
        let mut silent = stream::pending().boxed();
        let cut = IdleLimit::next_within(&mut silent, Duration::from_millis(20)).await;
        assert!(matches!(
            cut,
            Some(Err(ProviderError {
                kind: ErrorKind::Stalled,
                ..
            }))
        ));
        let mut talking = stream::iter([Ok(b"ping".to_vec())]).boxed();
        let chunk = IdleLimit::next_within(&mut talking, Duration::from_millis(20)).await;
        assert_eq!(chunk, Some(Ok(b"ping".to_vec())));
    }
}
