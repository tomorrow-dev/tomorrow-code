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
    /// When the recommendation of a reversible decision applies by itself, in seconds since the
    /// epoch: set by the gate the first time it sees the decision open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due_at: Option<u64>,
    /// The session that asked it while it served a step: two steps of one ticket that run
    /// together each find their own decisions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asked_by: Option<String>,
}

impl Decision {
    pub fn is_open(&self) -> bool {
        self.answer.is_none()
    }

    /// Silence (spec 5 § 3): an open reversible decision with a recommendation takes it once
    /// `silence` seconds have passed since the gate first saw it; when it still waits, until when.
    /// An irreversible one, or one with nothing recommended, waits for a person (`None`).
    fn keep_silence(&mut self, now: u64, silence: u64) -> Option<u64> {
        if !self.is_open() || !self.reversible || silence == 0 {
            return None;
        }
        let recommended = self.recommended.clone()?;
        let due = *self.due_at.get_or_insert(now.saturating_add(silence));
        if now >= due {
            self.answer = Some(recommended);
            return None;
        }
        Some(due)
    }
}

/// What the gate of a framed item says (spec 5 § 3), applied by the harness without judging size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gate {
    /// No sheet written yet: the framing is still to do.
    Unframed,
    /// No open decision and no review asked: the item becomes `ready`.
    Pass,
    /// It stays in framing for the person; `until` is when the next silent recommendation
    /// applies, if one does.
    Waits { until: Option<u64> },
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
    /// How many subtasks the sheet had when it passed the gate: the scope the framing agreed on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub framed_subtasks: Option<u32>,
    /// The goal the sheet had when it passed the gate, to show how it moved since.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub framed_goal: Option<String>,
    /// The goal the framing agent wrote: when the person changes the goal, the item is framed
    /// again (spec 5 § 3). `None` for a sheet written by hand.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub planned_goal: Option<String>,
    /// The dependencies (`name major`) a person accepted in a merge of the item: the next merges
    /// of the item do not ask again for them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub decided_dependencies: Vec<String>,
}

impl Sheet {
    /// The keys of the frontmatter that are lists.
    pub(super) const LISTS: [&'static str; 6] = [
        "out_of_scope",
        "assumptions",
        "subtasks",
        "decisions",
        "skills_used",
        "decided_dependencies",
    ];

    /// `name major` of a dependency a delivery adds (`axe-core 4.14.1` → `axe-core 4`).
    fn dependency_key(dependency: &str) -> String {
        let (name, version) = dependency.split_once(' ').unwrap_or((dependency, ""));
        let major = version
            .trim_start_matches(|c: char| !c.is_ascii_digit())
            .split(|c: char| !c.is_ascii_digit())
            .next()
            .unwrap_or_default();
        format!("{} {major}", name.to_lowercase())
    }

    /// Records that a person accepted `dependency` (`name version`) for the item.
    pub fn decide_dependency(&mut self, dependency: &str) {
        let key = Self::dependency_key(dependency);
        if !self.decided_dependencies.contains(&key) {
            self.decided_dependencies.push(key);
        }
    }

    /// Whether a person already accepted `dependency` (`name version`), same major, for the item.
    pub fn dependency_decided(&self, dependency: &str) -> bool {
        self.decided_dependencies
            .contains(&Self::dependency_key(dependency))
    }

    /// Whether the framing agent has to frame the item: no goal yet, or a goal the person
    /// changed since the agent wrote it.
    pub fn needs_framing(&self) -> bool {
        self.goal.is_none() || self.reframes()
    }

    /// Whether the person changed the goal the framing agent wrote.
    pub fn reframes(&self) -> bool {
        self.planned_goal.is_some() && self.planned_goal != self.goal
    }

    /// Whether a decision still waits for its answer.
    pub fn has_open_decision(&self) -> bool {
        self.decisions.iter().any(Decision::is_open)
    }

    /// Passes the gate at `now` (seconds since the epoch), the recommendations of reversible
    /// decisions applying after `silence` seconds (0: never).
    pub fn gate(&mut self, now: u64, silence: u64) -> Gate {
        if self.goal.is_none() {
            return Gate::Unframed;
        }
        let until = self
            .decisions
            .iter_mut()
            .filter_map(|decision| decision.keep_silence(now, silence))
            .min();
        if !self.has_open_decision() && self.review != Some(true) {
            self.framed_subtasks
                .get_or_insert(u32::try_from(self.subtasks.len()).unwrap_or(u32::MAX));
            if self.framed_goal.is_none() {
                self.framed_goal = self.goal.clone();
            }
            return Gate::Pass;
        }
        Gate::Waits { until }
    }

    /// Subtasks added since the sheet passed the gate (spec 5 § 7, scope drift); 0 before it.
    pub fn scope_drift(&self) -> u32 {
        self.framed_subtasks.map_or(0, |framed| {
            u32::try_from(self.subtasks.len())
                .unwrap_or(u32::MAX)
                .saturating_sub(framed)
        })
    }

    /// The goal agreed at the gate, when it changed since (spec 5 § 7, sheet diff).
    pub fn goal_drift(&self) -> Option<&str> {
        self.framed_goal
            .as_deref()
            .filter(|framed| Some(*framed) != self.goal.as_deref())
    }

    /// What is already settled for the item: each decision answered (`question → answer`), then
    /// each assumption the framing took instead of asking.
    pub fn decided(&self) -> Vec<String> {
        self.decisions
            .iter()
            .filter_map(|decision| {
                decision
                    .answer
                    .as_ref()
                    .map(|answer| format!("{} → {answer}", decision.question))
            })
            .chain(self.assumptions.iter().cloned())
            .collect()
    }

    /// What a session that serves the item reads once, at its start (6 lines at most): the goal,
    /// when it is done, the decisions and assumptions taken, the open decisions, the budget, and
    /// where a question goes. Empty for a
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
            self.verify
                .as_ref()
                .map(|verify| format!("Done when: `{verify}` passes")),
            (!settled.is_empty()).then(|| format!("Decided: {}", settled.join("; "))),
            (!self.assumptions.is_empty())
                .then(|| format!("Assumed (decided): {}", self.assumptions.join("; "))),
            (!open.is_empty()).then(|| format!("Open decisions: {}", open.join("; "))),
            self.budget_tokens
                .map(|budget| format!("Budget: {budget} tokens")),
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
            framed_subtasks: front
                .scalar("framed_subtasks")
                .map(|value| {
                    value
                        .parse()
                        .map_err(|_| Error::Invalid(format!("invalid framed_subtasks `{value}`")))
                })
                .transpose()?,
            framed_goal: text("framed_goal"),
            planned_goal: text("planned_goal"),
            decided_dependencies: text_list(front, "decided_dependencies")?,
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
        front.set_opt(
            "review",
            self.review.map(|r| if r { "true" } else { "false" }),
        );
        front.set_opt("review_reason", self.review_reason.as_deref());
        front.set_opt(
            "budget_tokens",
            self.budget_tokens.map(|b| b.to_string()).as_deref(),
        );
        front.set_list_opt("skills_used", json_items(&self.skills_used));
        front.set_opt(
            "framed_subtasks",
            self.framed_subtasks.map(|n| n.to_string()).as_deref(),
        );
        front.set_opt("framed_goal", self.framed_goal.as_deref());
        front.set_opt("planned_goal", self.planned_goal.as_deref());
        front.set_list_opt("decided_dependencies", texts(&self.decided_dependencies));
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
    fn a_goal_changed_since_the_agent_wrote_it_is_framed_again() {
        let mut sheet = Sheet::default();
        assert!(sheet.needs_framing());
        sheet.goal = Some("a".into());
        assert!(!sheet.needs_framing());
        sheet.planned_goal = Some("a".into());
        assert!(!sheet.needs_framing());
        sheet.goal = Some("b".into());
        assert!(sheet.needs_framing() && sheet.reframes());
    }

    #[test]
    fn a_decided_dependency_holds_for_its_major_only() {
        let mut sheet = Sheet::default();
        sheet.decide_dependency("axe-core 4.14.1");
        sheet.decide_dependency("axe-core ^4.2");
        assert_eq!(sheet.decided_dependencies, ["axe-core 4"]);
        assert!(sheet.dependency_decided("axe-core 4.15.0"));
        assert!(!sheet.dependency_decided("axe-core 5.0.0"));
        assert!(!sheet.dependency_decided("left-pad 4.0.0"));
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
            due_at: None,
            asked_by: None,
        };
        let sheet = Sheet {
            goal: Some("ship it".into()),
            verify: Some("cargo test".into()),
            decisions: vec![decision("which?", None), decision("done?", Some("yes"))],
            assumptions: vec!["sync? → no".into()],
            budget_tokens: Some(40_000),
            ..Sheet::default()
        };
        let brief = sheet.brief();
        assert_eq!(brief.lines().count(), 7);
        assert!(brief.contains("Open decisions: which? (recommended: a)"));
        assert!(brief.contains("Decided: done? → yes"));
        assert!(brief.contains("Assumed (decided): sync? → no"));
        assert_eq!(sheet.decided(), ["done? → yes", "sync? → no"]);
        assert_eq!(brief, sheet.clone().brief());
    }

    fn decision(reversible: bool) -> Decision {
        Decision {
            question: "which?".into(),
            options: vec!["a".into(), "b".into()],
            recommended: Some("a".into()),
            reversible,
            why: None,
            answer: None,
            due_at: None,
            asked_by: None,
        }
    }

    #[test]
    fn the_gate_passes_a_framed_sheet_with_nothing_open_and_no_review() {
        assert_eq!(Sheet::default().gate(0, 60), Gate::Unframed);
        let framed = Sheet {
            goal: Some("ship it".into()),
            ..Sheet::default()
        };
        assert_eq!(framed.clone().gate(0, 60), Gate::Pass);
        let mut passed = framed.clone();
        passed.gate(0, 60);
        assert_eq!(passed.scope_drift(), 0);
        passed.subtasks.push(Subtask {
            title: "more".into(),
            after: vec![],
        });
        assert_eq!(passed.scope_drift(), 1);
        assert_eq!(passed.goal_drift(), None);
        let framed_goal = passed.goal.replace("moved".into());
        assert_eq!(passed.goal_drift(), framed_goal.as_deref());
        let reviewed = Sheet {
            review: Some(true),
            ..framed
        };
        assert_eq!(reviewed.clone().gate(0, 60), Gate::Waits { until: None });
    }

    #[test]
    fn a_reversible_decision_takes_its_recommendation_after_the_silence_only() {
        let mut sheet = Sheet {
            goal: Some("ship it".into()),
            decisions: vec![decision(true), decision(false)],
            ..Sheet::default()
        };
        assert_eq!(sheet.gate(100, 60), Gate::Waits { until: Some(160) });
        assert_eq!(sheet.gate(130, 60), Gate::Waits { until: Some(160) });
        assert_eq!(sheet.gate(160, 60), Gate::Waits { until: None });
        assert_eq!(sheet.decisions[0].answer.as_deref(), Some("a"));
        assert!(sheet.decisions[1].is_open());
        sheet.decisions[1].answer = Some("b".into());
        assert_eq!(sheet.gate(161, 60), Gate::Pass);
    }
}
