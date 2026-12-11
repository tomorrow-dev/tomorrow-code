//! The supervisor of the autonomy engine, called on an event only: attempts spent, stagnation, a
//! budget at 80 %, a question of an executor, a merge conflict. A fresh session reads a bounded
//! brief and answers under [`SupervisorDecision::schema`] with one action among a closed set; the engine
//! reads it with [`SupervisorDecision::parse`], then journals it and writes it to the ledger.

use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tmrw_config::Lang;

use crate::Stuck;

/// What the brief keeps of the ledger, of the attempts and of the failed proofs.
const BRIEF_LINES: usize = 12;
/// The models of the escalation ladder, the weakest first.
const LADDER: [&str; 3] = ["haiku", "sonnet", "opus"];

/// The moment that calls the supervisor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum SupervisorEvent {
    AttemptsExhausted {
        attempts: u32,
    },
    Stagnation {
        stuck: Stuck,
    },
    BudgetAt80 {
        spent_usd: String,
        limit_usd: String,
    },
    /// The node spent more than twice what its plan estimated for a PR.
    NodeOverBudget {
        spent_usd: String,
        estimate_usd: String,
    },
    ExecutorQuestion {
        question: String,
    },
    MergeConflict {
        files: Vec<String>,
    },
}

impl fmt::Display for SupervisorEvent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AttemptsExhausted { attempts } => write!(f, "{attempts} attempts spent"),
            Self::Stagnation { stuck } => write!(f, "stuck: {}", stuck.reason()),
            Self::BudgetAt80 {
                spent_usd,
                limit_usd,
            } => {
                write!(f, "budget at 80 %: ${spent_usd} of ${limit_usd}")
            }
            Self::NodeOverBudget {
                spent_usd,
                estimate_usd,
            } => write!(
                f,
                "the node spent ${spent_usd} against an estimate of ${estimate_usd}"
            ),
            Self::ExecutorQuestion { question } => write!(f, "the executor asks: {question}"),
            Self::MergeConflict { files } => write!(f, "merge conflict in {}", files.join(", ")),
        }
    }
}

/// What the supervisor is told about a node, bounded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SupervisorBrief {
    pub event: SupervisorEvent,
    /// The state of the node, in a line.
    pub node: String,
    pub model: String,
    /// One line per attempt, the latest last.
    pub attempts: Vec<String>,
    /// The criteria whose proof fails.
    pub failed_proofs: Vec<String>,
    /// The ledger lines of the mission, the latest last.
    pub ledger: Vec<String>,
    /// The language of the person, the one `reason` is written in.
    pub lang: Lang,
}

impl SupervisorBrief {
    /// The message the fresh session receives.
    pub fn render(&self) -> String {
        let mut text = format!(
            "Event: {}\nNode: {}\nModel: {}\n",
            self.event, self.node, self.model
        );
        for (title, lines) in [
            ("Attempts", &self.attempts),
            ("Proofs in failure", &self.failed_proofs),
            ("Ledger", &self.ledger),
        ] {
            let start = lines.len().saturating_sub(BRIEF_LINES);
            text.push_str(&format!("\n{title}:\n"));
            for line in &lines[start..] {
                text.push_str(&format!("- {line}\n"));
            }
        }
        text.push_str(&format!(
            "\nAnswer with one action, and in `reason` one short sentence for the person, in {}, \
             that says what blocks, without jargon.",
            self.lang.pick("French", "English")
        ));
        text
    }
}

/// The closed set of actions. Each says in `reason` what blocks, in a sentence for the person; an
/// answer from before `reason` reads with it empty.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum SupervisorDecision {
    /// Run the node again with an instruction.
    Retry {
        instruction: String,
        #[serde(default)]
        reason: String,
    },
    /// The next session of the node runs on the model above on the ladder.
    RaiseModel {
        #[serde(default)]
        reason: String,
    },
    /// The node is cut: the planner adds a subgraph for `reason`.
    Split { reason: String },
    /// The node is parked and the person decides in the inbox.
    Park {
        question: String,
        recommendation: String,
        /// The other plausible answers.
        #[serde(default)]
        options: Vec<String>,
        #[serde(default)]
        reason: String,
    },
}

/// Why an answer is not a decision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SupervisorDecisionError(String);

impl fmt::Display for SupervisorDecisionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the decision does not read: {}", self.0)
    }
}

impl std::error::Error for SupervisorDecisionError {}

impl SupervisorDecision {
    /// The JSON Schema the supervisor answers under.
    pub fn schema() -> Value {
        let text = json!({ "type": "string" });
        json!({
            "type": "object",
            "required": ["action", "reason"],
            "properties": {
                "action": { "enum": ["retry", "raise_model", "split", "park"] },
                "instruction": text, "question": text, "recommendation": text,
                "reason": {
                    "type": "string",
                    "description": "One short sentence for the person, in their language: what blocks"
                },
                "options": { "type": "array", "items": text }
            }
        })
    }

    pub fn parse(text: &str) -> Result<Self, SupervisorDecisionError> {
        serde_json::from_str(text).map_err(|error| SupervisorDecisionError(error.to_string()))
    }

    /// The word the journal and the ledger keep.
    pub fn action(&self) -> &'static str {
        match self {
            Self::Retry { .. } => "retry",
            Self::RaiseModel { .. } => "raise_model",
            Self::Split { .. } => "split",
            Self::Park { .. } => "park",
        }
    }

    /// The line of the ledger.
    pub fn ledger_line(&self, event: &SupervisorEvent) -> String {
        let detail = match self {
            Self::Retry { instruction, .. } => format!(": {instruction}"),
            Self::RaiseModel { .. } => String::new(),
            Self::Split { reason } => format!(": {reason}"),
            Self::Park { question, .. } => format!(": {question}"),
        };
        format!("supervisor, {event}: {}{detail}", self.action())
    }

    /// What blocks, in a sentence for the person: `reason`, else the first sentence of the
    /// instruction or of the question of an answer from before it.
    pub fn reason(&self) -> &str {
        let (reason, fallback) = match self {
            Self::Retry {
                instruction,
                reason,
            } => (reason, instruction.as_str()),
            Self::RaiseModel { reason } => (reason, ""),
            Self::Split { reason } => (reason, ""),
            Self::Park {
                question, reason, ..
            } => (reason, question.as_str()),
        };
        match reason.trim() {
            "" => first_sentence(fallback),
            reason => reason,
        }
    }

    /// The model the next session runs on after `RaiseModel`; the top of the ladder stays.
    pub fn raised(model: &str) -> &'static str {
        let rung = LADDER
            .iter()
            .position(|name| model.contains(name))
            .unwrap_or(0);
        LADDER[(rung + 1).min(LADDER.len() - 1)]
    }
}

/// The first sentence of `text`, on one line.
fn first_sentence(text: &str) -> &str {
    let text = text.trim();
    let line = text.lines().next().unwrap_or_default();
    line.find(". ").map_or(line, |end| &line[..=end])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_reason_is_the_sentence_for_the_person_and_an_older_answer_falls_back() {
        let decision = SupervisorDecision::parse(
            r#"{"action":"retry","instruction":"Drop the web page. Keep the API.","reason":"Les critères de la page web étaient demandés à la PR de l'API"}"#,
        )
        .unwrap();
        assert_eq!(
            decision.reason(),
            "Les critères de la page web étaient demandés à la PR de l'API"
        );
        let older = SupervisorDecision::parse(
            r#"{"action":"retry","instruction":"Drop the web page. Keep the API."}"#,
        )
        .unwrap();
        assert_eq!(older.reason(), "Drop the web page.");
        let raised = SupervisorDecision::parse(r#"{"action":"raise_model"}"#).unwrap();
        assert_eq!(raised.reason(), "");
        assert_eq!(
            SupervisorDecision::schema()["required"],
            json!(["action", "reason"])
        );
    }

    #[test]
    fn the_brief_asks_the_reason_in_the_language_of_the_person() {
        let brief = SupervisorBrief {
            event: SupervisorEvent::AttemptsExhausted { attempts: 3 },
            node: "PR 4 (running)".to_owned(),
            model: "sonnet".to_owned(),
            attempts: vec![],
            failed_proofs: vec![],
            ledger: vec![],
            lang: Lang::Fr,
        };
        assert!(
            brief
                .render()
                .contains("in `reason` one short sentence for the person, in French")
        );
    }
}
