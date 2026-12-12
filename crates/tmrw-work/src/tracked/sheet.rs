//! The sheet of an item (spec 5 § 4): what framing writes in the frontmatter and the harness
//! reads. Every field is optional; a file without them reads as an empty sheet.

use serde::{Deserialize, Serialize};

use crate::Error;

use super::frontmatter::Frontmatter;

/// A part of the item to file as a sub-item; `after` names other sub-tasks by title, or items by id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Subtask {
    pub title: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub after: Vec<String>,
}

/// A question the framing asks, with its recommendation; `answer` once decided.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Decision {
    pub question: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recommended: Option<String>,
    #[serde(default)]
    pub reversible: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<String>,
}

impl Decision {
    pub fn is_open(&self) -> bool {
        self.answer.is_none()
    }
}

/// A skill an agent invoked for the item, and what it cost.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillUse {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tokens: Option<u64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sheet {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub goal: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub out_of_scope: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub assumptions: Vec<String>,
    /// The command that proves the item is done.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verify: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub subtasks: Vec<Subtask>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub decisions: Vec<Decision>,
    /// Whether the framing asks a person to validate the sheet.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub review: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub review_reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub budget_tokens: Option<u64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub skills_used: Vec<SkillUse>,
}

impl Sheet {
    /// The keys of the frontmatter that are lists.
    pub(super) const LISTS: [&'static str; 5] = [
        "out_of_scope",
        "assumptions",
        "subtasks",
        "decisions",
        "skills_used",
    ];

    /// Whether a decision still waits for its answer.
    pub fn has_open_decision(&self) -> bool {
        self.decisions.iter().any(Decision::is_open)
    }

    /// What a session that serves the item reads once, at its start (5 lines at most): the goal,
    /// when it is done, the open decisions, the budget, and where a question goes. Empty for a
    /// sheet with none of them. It depends on the sheet alone, so a session's first message,
    /// which carries it, stays the same bytes for the cache; a later change reaches the
    /// session as a message added at the end.
    pub fn brief(&self) -> String {
        let open: Vec<String> = self
            .decisions
            .iter()
            .filter(|decision| decision.is_open())
            .map(|decision| match &decision.recommended {
                Some(recommended) => format!("{} (recommended: {recommended})", decision.question),
                None => decision.question.clone(),
            })
            .collect();
        let settled: Vec<String> = self
            .decisions
            .iter()
            .filter_map(|decision| {
                decision
                    .answer
                    .as_ref()
                    .map(|answer| format!("{} → {answer}", decision.question))
            })
            .collect();
        let lines: Vec<String> = [
            self.goal.as_ref().map(|goal| format!("Goal: {goal}")),
            self.verify.as_ref().map(|verify| format!("Done when: `{verify}` passes")),
            (!settled.is_empty()).then(|| format!("Decided: {}", settled.join("; "))),
            (!open.is_empty()).then(|| format!("Open decisions: {}", open.join("; "))),
            self.budget_tokens.map(|budget| format!("Budget: {budget} tokens")),
        ]
        .into_iter()
        .flatten()
        .collect();
        if lines.is_empty() {
            return String::new();
        }
        format!(
            "{}\nA question goes to the ticket (the `Ticket` tool) and never blocks the session: \
             take the recommended option and go on; only one that cannot be taken back \
             (`reversible: false`) waits for the person.",
            lines.join("\n")
        )
    }

    pub(super) fn read(front: &Frontmatter) -> Result<Self, Error> {
        let text = |key: &str| front.scalar(key).map(str::to_owned);
        let review = front
            .scalar("review")
            .map(|value| match value {
                "true" => Ok(true),
                "false" => Ok(false),
                _ => Err(Error::Invalid(format!("invalid review `{value}`"))),
            })
            .transpose()?;
        let budget_tokens = front
            .scalar("budget_tokens")
            .map(|value| {
                value
                    .parse()
                    .map_err(|_| Error::Invalid(format!("invalid budget_tokens `{value}`")))
            })
            .transpose()?;
        Ok(Self {
            goal: text("goal"),
            out_of_scope: text_list(front, "out_of_scope")?,
            assumptions: text_list(front, "assumptions")?,
            verify: text("verify"),
            subtasks: super::item::json_list(front, "subtasks")?,
            decisions: super::item::json_list(front, "decisions")?,
            review,
            review_reason: text("review_reason"),
            budget_tokens,
            skills_used: super::item::json_list(front, "skills_used")?,
        })
    }

    pub(super) fn write(&self, front: &mut Frontmatter) {
        use super::item::json_items;
        let texts = |list: &[String]| list.iter().map(|t| json_text(t)).collect();
        front.set_opt("goal", self.goal.as_deref());
        front.set_list_opt("out_of_scope", texts(&self.out_of_scope));
        front.set_list_opt("assumptions", texts(&self.assumptions));
        front.set_opt("verify", self.verify.as_deref());
        front.set_list_opt("subtasks", json_items(&self.subtasks));
        front.set_list_opt("decisions", json_items(&self.decisions));
        front.set_opt("review", self.review.map(|r| if r { "true" } else { "false" }));
        front.set_opt("review_reason", self.review_reason.as_deref());
        front.set_opt(
            "budget_tokens",
            self.budget_tokens.map(|b| b.to_string()).as_deref(),
        );
        front.set_list_opt("skills_used", json_items(&self.skills_used));
    }
}

/// A list of texts: each entry a JSON string, or plain.
fn text_list(front: &Frontmatter, key: &str) -> Result<Vec<String>, Error> {
    front
        .list(key)
        .iter()
        .map(|line| {
            if line.starts_with('"') {
                serde_json::from_str(line)
                    .map_err(|e| Error::Invalid(format!("bad `{key}` entry: {e}")))
            } else {
                Ok(line.clone())
            }
        })
        .collect()
}

fn json_text(text: &str) -> String {
    serde_json::to_string(text).expect("a string serializes")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_frontmatter_is_an_empty_sheet_and_a_bad_value_is_refused() {
        let (front, _) = Frontmatter::split("---\nid: a\n---\n").unwrap();
        assert_eq!(Sheet::read(&front).unwrap(), Sheet::default());
        for bad in ["review: maybe", "budget_tokens: lots"] {
            let (front, _) = Frontmatter::split(&format!("---\n{bad}\n---\n")).unwrap();
            assert!(Sheet::read(&front).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_brief_holds_settled_and_open_decisions() {
        assert_eq!(Sheet::default().brief(), "");
        let decision = |question: &str, answer: Option<&str>| Decision {
            question: question.into(),
            options: vec![],
            recommended: Some("a".into()),
            reversible: true,
            why: None,
            answer: answer.map(Into::into),
        };
        let sheet = Sheet {
            goal: Some("ship it".into()),
            verify: Some("cargo test".into()),
            decisions: vec![decision("which?", None), decision("done?", Some("yes"))],
            budget_tokens: Some(40_000),
            ..Sheet::default()
        };
        let brief = sheet.brief();
        assert_eq!(brief.lines().count(), 6);
        assert!(brief.contains("Open decisions: which? (recommended: a)"));
        assert!(brief.contains("Decided: done? → yes"));
        assert_eq!(brief, sheet.clone().brief());
    }
}
