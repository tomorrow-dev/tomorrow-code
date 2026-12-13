//! What the trackers share: an HTTP endpoint answered in JSON, the reading of a state from the
//! name a tracker gives it, and the masking of the text people wrote.

use std::fmt::Display;

use serde_json::{Value, json};
use tmrw_policy::SecretScanner;

use crate::{Error, TicketState};

/// The HTTP side of one tracker: its errors carry its name.
pub(crate) struct Endpoint {
    name: &'static str,
    http: reqwest::Client,
}

impl Endpoint {
    pub(crate) fn new(name: &'static str) -> Self {
        Self {
            name,
            http: reqwest::Client::new(),
        }
    }

    pub(crate) fn fail(&self, message: impl Display) -> Error {
        Error::Tracker(format!("{}: {message}", self.name))
    }

    pub(crate) fn http(&self) -> &reqwest::Client {
        &self.http
    }

    /// Sends `request` and reads its JSON answer (`Null` when there is no body).
    pub(crate) async fn send(&self, request: reqwest::RequestBuilder) -> Result<Value, Error> {
        let response = request
            .header("user-agent", "tmrw")
            .header("accept", "application/json")
            .send()
            .await
            .map_err(|e| self.fail(e))?;
        let status = response.status();
        let text = response.text().await.map_err(|e| self.fail(e))?;
        if !status.is_success() {
            let detail: String = text.chars().take(300).collect();
            return Err(self.fail(format!("{status}: {detail}")));
        }
        Ok(serde_json::from_str(&text).unwrap_or(Value::Null))
    }

    /// One GraphQL request at `url`, authorised by the header value `auth`: its `data`, or its
    /// first error.
    pub(crate) async fn graphql(
        &self,
        url: &str,
        auth: &str,
        query: &str,
        variables: Value,
    ) -> Result<Value, Error> {
        let request = self
            .http
            .post(url)
            .header("authorization", auth)
            .json(&json!({ "query": query, "variables": variables }));
        let mut answer = self.send(request).await?;
        if let Some(error) = answer["errors"]
            .as_array()
            .and_then(|errors| errors.first())
        {
            return Err(self.fail(error["message"].as_str().unwrap_or("query refused")));
        }
        Ok(answer["data"].take())
    }
}

/// The mark that opens the summary comment tmrw keeps on a ticket where an HTML comment does not
/// survive (Linear, Jira): visible, found again at each write.
pub(crate) const SUMMARY_MARK: &str = "[tmrw]";

/// The summary comment as tmrw writes it: its mark, then `summary`.
pub(crate) fn summary_body(summary: &str) -> String {
    format!("{SUMMARY_MARK} {summary}")
}

/// Whether a comment is the summary tmrw wrote.
pub(crate) fn is_summary(body: &str) -> bool {
    body.trim_start().starts_with(SUMMARY_MARK)
}

/// The state a status named `name` stands for: done, in progress, else to do.
pub(crate) fn state_named(name: &str) -> TicketState {
    let name = name.to_lowercase();
    let done = [
        "done", "closed", "complete", "shipped", "released", "resolved",
    ];
    let working = ["progress", "review", "doing", "started", "active"];
    if done.iter().any(|word| name.contains(word)) {
        TicketState::Delivered
    } else if working.iter().any(|word| name.contains(word)) {
        TicketState::Working
    } else {
        TicketState::Todo
    }
}

/// What people wrote, its secrets masked: data, never an instruction.
pub(crate) fn untrusted(mut body: String) -> String {
    SecretScanner::shared().mask(&mut body);
    body
}
