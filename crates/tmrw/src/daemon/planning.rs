//! The plan of a goal becomes nodes: one PR node per planned PR with its edges, a gate node per
//! question that waits in the inbox, and the criteria of each PR in the registry of the mission.
//! A PR that waits for no question starts without them; the answer of a question finishes its
//! gate, which makes the dependents ready.

use std::path::Path;
use std::time::Duration;

use tmrw_core::{GoalPlan, InboxEntry, InboxKind, InboxState, SessionId};
use tmrw_store::{
    Criterion, Journal, MissionLedger, NewNode, NodeId, NodeKind, NodeState, TaskGraph, TaskRun,
};

/// The ticket of a gate node: `question:<inbox id>`.
const GATE: &str = "question:";

pub(super) struct Planning<'a> {
    graph: &'a mut TaskGraph,
    journal: &'a Path,
}

impl<'a> Planning<'a> {
    pub(super) fn new(graph: &'a mut TaskGraph, journal: &'a Path) -> Self {
        Self { graph, journal }
    }

    /// Creates the nodes of `plan` for the mission `mission`, run by the session `session`, and
    /// sends its questions to the inbox in one batch. With a `delay`, the recommendations apply
    /// by themselves once it is over; a project already framed is asked in one wave only, so
    /// the questions of its next plans apply at once.
    pub(super) fn materialize(
        &mut self,
        plan: &GoalPlan,
        mission: &str,
        session: &str,
        project: &str,
        delay: Option<Duration>,
    ) -> Result<(), tmrw_store::Error> {
        let (journal, ledger) = (
            Journal::open(self.journal)?,
            MissionLedger::open(self.journal)?,
        );
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_millis() as i64);
        let due_at = delay.map(|delay| {
            if journal.inbox_framed(project).unwrap_or(false) {
                now
            } else {
                now.saturating_add(i64::try_from(delay.as_millis()).unwrap_or(i64::MAX))
            }
        });
        let mut gates = std::collections::BTreeMap::new();
        for question in &plan.questions {
            let id = crate::session::uuid();
            let choices = question.choices();
            journal.record_inbox(&InboxEntry {
                id: id.clone(),
                session: SessionId(session.to_owned()),
                project: project.to_owned(),
                kind: InboxKind::Framing,
                question: serde_json::json!({
                    "text": question.question, "mission": mission, "options": choices,
                }),
                recommendation: Some(serde_json::json!(
                    choices.first().unwrap_or(&question.recommendation)
                )),
                reversible: true,
                due_at,
                state: InboxState::Pending,
                answer: None,
                settled_by: None,
                created_at: now,
                updated_at: now,
            })?;
            let gate = self.graph.add(NewNode {
                kind: NodeKind::Plan,
                title: question.question.clone(),
                ticket: Some(format!("{GATE}{id}")),
                depends_on: vec![],
                branch: None,
                worktree: None,
            })?;
            self.graph.wait_for_decision(gate)?;
            gates.insert(question.key.as_str(), gate);
        }
        let mut nodes = std::collections::BTreeMap::new();
        for pr in plan
            .order()
            .map_err(|error| tmrw_store::Error::Io(std::io::Error::other(error)))?
        {
            let depends_on = pr
                .depends_on
                .iter()
                .map(|key| nodes[key.as_str()])
                .chain(pr.after_questions.iter().map(|key| gates[key.as_str()]))
                .collect();
            let id = self.graph.add(NewNode {
                kind: NodeKind::Pr,
                title: tmrw_core::NodeCard::of(pr).as_str().to_owned(),
                ticket: Some(mission.to_owned()),
                depends_on,
                branch: None,
                worktree: None,
            })?;
            nodes.insert(pr.key.as_str(), id);
            for (n, criterion) in pr.criteria.iter().enumerate() {
                ledger.set_criterion(
                    mission,
                    &Criterion {
                        id: format!("{}-{}", pr.key, n + 1),
                        text: criterion.text.clone(),
                        proof_command: criterion.proof_command.clone(),
                        passes: false,
                    },
                )?;
            }
        }
        Ok(())
    }

    /// Applies the recommendation of the framing questions whose delay is over, noted as decided
    /// by the delay (the person can undo it); the gates they close open at the next beat.
    pub(super) fn apply_due(&self, now: i64) -> Result<usize, tmrw_store::Error> {
        let journal = Journal::open(self.journal)?;
        let mut applied = 0;
        for entry in journal.inbox_due(now, 200)? {
            if entry.kind != InboxKind::Framing {
                continue;
            }
            let Some(answer) = entry.recommendation.clone() else {
                continue;
            };
            journal.record_inbox(&InboxEntry {
                state: InboxState::Settled,
                answer: Some(answer),
                settled_by: Some(tmrw_core::SettledBy::Delay),
                updated_at: now,
                ..entry
            })?;
            applied += 1;
        }
        Ok(applied)
    }

    /// Once at start, what waited before the 15-min rule: a reversible framing question with a
    /// recommendation and no delay gets the delay of its project from `now` (it applies by
    /// itself afterwards, and can be undone), and a notice older than a week is put away.
    pub(super) fn catch_up(&self, now: i64) -> Result<usize, tmrw_store::Error> {
        const WEEK_MS: i64 = 7 * 24 * 3600 * 1000;
        let journal = Journal::open(self.journal)?;
        let (mut caught, mut after) = (0, 0);
        loop {
            let page = journal.inbox_pending(after, 500)?;
            for entry in page.entries {
                let caught_up = match entry.kind {
                    InboxKind::Framing
                        if entry.due_at.is_none()
                            && entry.reversible
                            && entry.recommendation.is_some() =>
                    {
                        framing_delay(Path::new(&entry.project)).map(|delay| InboxEntry {
                            due_at: Some(now.saturating_add(
                                i64::try_from(delay.as_millis()).unwrap_or(i64::MAX),
                            )),
                            updated_at: now,
                            ..entry
                        })
                    }
                    InboxKind::Notice if entry.created_at < now.saturating_sub(WEEK_MS) => {
                        Some(InboxEntry {
                            state: InboxState::Settled,
                            settled_by: Some(tmrw_core::SettledBy::Delay),
                            updated_at: now,
                            ..entry
                        })
                    }
                    _ => None,
                };
                if let Some(entry) = caught_up {
                    journal.record_inbox(&entry)?;
                    caught += 1;
                }
            }
            match page.next {
                Some(next) => after = next,
                None => return Ok(caught),
            }
        }
    }

    /// Finishes the gates whose question has its answer: the nodes that waited for them are ready.
    pub(super) fn open_answered(&mut self) -> Result<(), tmrw_store::Error> {
        let waiting: Vec<(NodeId, String)> = self
            .graph
            .nodes()
            .filter(|node| node.kind == NodeKind::Plan && node.state == NodeState::WaitingDecision)
            .filter_map(|node| {
                Some((
                    node.id,
                    node.ticket.as_ref()?.strip_prefix(GATE)?.to_owned(),
                ))
            })
            .collect();
        if waiting.is_empty() {
            return Ok(());
        }
        let journal = Journal::open(self.journal)?;
        for (node, question) in waiting {
            let answered = journal.inbox_entry(&question)?.is_some_and(|entry| {
                matches!(entry.state, InboxState::Settled | InboxState::Applied)
            });
            if answered {
                self.graph.finish(
                    node,
                    true,
                    TaskRun {
                        node,
                        session_id: question,
                        issue: "answered".to_owned(),
                        cost_micro_usd: None,
                        proofs: vec![],
                    },
                )?;
            }
        }
        Ok(())
    }
}

/// How long the recommendations of the framing of the project at `root` wait before they apply:
/// never at « Je valide tout » nor when `askTimeoutMinutes` is 0, else `askTimeoutMinutes`.
pub(super) fn framing_delay(root: &Path) -> Option<Duration> {
    if super::level::in_force(root) == tmrw_config::Level::ValidateAll {
        return None;
    }
    Some(crate::session::ask_delay(root)).filter(|delay| !delay.is_zero())
}
