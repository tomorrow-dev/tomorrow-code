//! `SuggestDelegation`: the model offers, in the conversation, to hand a big task to autonomous
//! work. The client files it when the person accepts; going on here is the recommendation, so that
//! the delay never hands anything off by itself (decision « Direct par défaut », 2026-12-11).

use futures::future::BoxFuture;
use serde::Deserialize;
use serde_json::{Value, json};
use tmrw_provider::ToolSpec;

use crate::approval::{Answer, Answered, Question, Topic, ask_or_recommend};
use crate::{CALLER, Tool, parse_input};

pub const NAME: &str = "SuggestDelegation";

const DESCRIPTION: &str = "Offer the user to hand the current task to autonomous work: it is \
    framed with its open questions, then carried out on its own in a worktree, while this \
    conversation stays free. Call it once, before starting, when the task spans several files or \
    steps and would gain from being framed then carried out alone. Do not call it for a small \
    task, a question, or a change you can make in a few edits. The user picks \"Hand off\" or \
    \"Continue here\"; nobody answering means continue here.";

const HANDED_OFF: &str = "The user handed the task to autonomous work: it is filed and will be \
    framed and carried out on its own. Do not carry on with it in this conversation; say in one \
    sentence that it was handed off, and wait for the user.";

const KEPT: &str = "The user keeps the task in this conversation: go on with it here, and do not \
    suggest delegating it again.";

const KEPT_SAYING: &str = "The user keeps the task in this conversation and said:\n";

const NOBODY: &str = "No one answered in time: the task stays in this conversation. Go on with it \
    here.";

/// Offered to the main conversation of a session with a person and a daemon to file the work.
#[derive(Default)]
pub struct SuggestDelegation;

impl SuggestDelegation {
    pub fn new() -> Self {
        Self
    }
}

#[derive(Deserialize)]
struct Input {
    title: String,
    reason: String,
    intention: String,
}

impl Tool for SuggestDelegation {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            defer_loading: false,
            name: NAME.to_owned(),
            description: DESCRIPTION.to_owned(),
            input_schema: json!({
                "$schema": "https://json-schema.org/draft/2020-12/schema",
                "type": "object",
                "properties": {
                    "title": {
                        "type": "string",
                        "description": "The task in a few words, as the user would name it."
                    },
                    "reason": {
                        "type": "string",
                        "description": "One short sentence for the user: why it would gain from autonomous work."
                    },
                    "intention": {
                        "type": "string",
                        "description": "The whole task as it is filed, readable without this conversation: what to do, where, and what the user already said."
                    }
                },
                "required": ["title", "reason", "intention"],
                "additionalProperties": false,
            }),
        }
    }

    fn call(&self, input: Value) -> BoxFuture<'_, Result<String, String>> {
        Box::pin(async move {
            if CALLER.try_with(|caller| caller.depth > 0).unwrap_or(false) {
                return Err(format!("{NAME} tool cannot be used in agent contexts"));
            }
            let Input {
                title,
                reason,
                intention,
            } = parse_input(NAME, input)?;
            let question = Question {
                tool: NAME.to_owned(),
                agent: None,
                topic: Topic::Delegation {
                    title,
                    reason,
                    intention,
                },
            };
            match ask_or_recommend(question).await {
                Some(Answered {
                    answer: Answer::Allow,
                    ..
                }) => Ok(HANDED_OFF.to_owned()),
                Some(Answered { by_delay: true, .. }) => Ok(NOBODY.to_owned()),
                Some(Answered {
                    answer:
                        Answer::Deny {
                            instruction: Some(said),
                        },
                    ..
                }) if !said.trim().is_empty() => Ok(format!("{KEPT_SAYING}{said}")),
                _ => Ok(KEPT.to_owned()),
            }
        })
    }
}
