//! The plan of a goal becomes nodes: one PR node per planned PR with its edges, a gate node per
//! question that waits in the inbox, and the criteria of each PR in the registry of the mission.
//! A PR that waits for no question starts without them; the answer of a question finishes its
//! gate, which makes the dependents ready. A question the delay decided and the person put back
//! is asked again with a gate of its own; its answer goes to the ledger of the mission.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

use tmrw_core::{GoalPlan, InboxEntry, InboxKind, InboxState, SessionId};
use tmrw_store::{
    Criterion, Journal, LedgerEntry, LedgerKind, MissionLedger, NewNode, NodeId, NodeKind,
    NodeState, TaskGraph, TaskNode, TaskRun,
};

/// The ticket of a gate node: `question:<inbox id>`.
const GATE: &str = "question:";

/// In the question of an entry asked again, the id of the entry the delay had settled.
const REASKED: &str = "reasked";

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
            let mut own = Vec::with_capacity(pr.criteria.len());
            for (n, criterion) in pr.criteria.iter().enumerate() {
                let criterion = Criterion {
                    id: format!("{}-{}", pr.key, n + 1),
                    text: criterion.text.clone(),
                    proof_command: criterion.proof_command.clone(),
                    passes: false,
                };
                ledger.set_criterion(mission, &criterion)?;
                own.push(criterion.id);
            }
            PrCriteria::keep(self.journal, id, &own)?;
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

    /// Settles the decisions that no longer wait for anybody: their ticket is delivered or gone,
    /// their project is gone, a newer decision of the same kind asks the same thing (a new
    /// attempt replaces it), or a later attempt of the step a notice tells about succeeded.
    pub(super) fn settle_moot(&self, now: i64) -> Result<usize, tmrw_store::Error> {
        let journal = Journal::open(self.journal)?;
        let mut waiting = Vec::new();
        let mut after = 0;
        loop {
            let page = journal.inbox_pending(after, 500)?;
            waiting.extend(page.entries);
            match page.next {
                Some(next) => after = next,
                None => break,
            }
        }
        let mut items = std::collections::HashMap::<String, Vec<(String, bool)>>::new();
        let mut latest = std::collections::HashMap::<String, i64>::new();
        for entry in &waiting {
            let at = latest.entry(Moot::key(entry)).or_insert(entry.created_at);
            *at = (*at).max(entry.created_at);
        }
        let mut settled = 0;
        for entry in waiting {
            let moot = !Path::new(&entry.project).is_dir()
                || latest
                    .get(&Moot::key(&entry))
                    .is_some_and(|at| *at > entry.created_at)
                || Moot::delivered(&entry, &mut items)
                || Moot::retried(&entry, self.graph);
            if !moot {
                continue;
            }
            // A framing question takes its recommendation, which opens its gate; anything else
            // (a merge, a notice) is put away without acting on it.
            let framing = entry.kind == InboxKind::Framing && entry.recommendation.is_some();
            journal.record_inbox(&InboxEntry {
                state: match framing {
                    true => InboxState::Settled,
                    false => InboxState::Cancelled,
                },
                answer: entry.recommendation.clone().filter(|_| framing),
                // Nobody decided it: it stays out of what the bell says was decided for you.
                settled_by: None,
                updated_at: now,
                ..entry
            })?;
            settled += 1;
        }
        Ok(settled)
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

    /// Asks again the question `settled` the delay decided, which the person put back: the same
    /// question, options and recommendation, which applies by itself after `delay` like a fresh
    /// one (`None` at « Je valide tout » or `askTimeoutMinutes: 0`). A question of a mission gets
    /// a gate that holds nothing: the plan already went on with the first answer, so the gate
    /// writes the new one to the ledger of the mission, which every fresh executor reads.
    pub(super) fn reask(
        &mut self,
        settled: InboxEntry,
        delay: Option<Duration>,
        now: i64,
    ) -> Result<InboxEntry, tmrw_store::Error> {
        let mut question = settled.question.clone();
        question[REASKED] = serde_json::json!(settled.id);
        let entry = InboxEntry {
            id: crate::session::uuid(),
            question,
            due_at: settled.recommendation.as_ref().and(delay).map(|delay| {
                now.saturating_add(i64::try_from(delay.as_millis()).unwrap_or(i64::MAX))
            }),
            state: InboxState::Pending,
            answer: None,
            settled_by: None,
            created_at: now,
            updated_at: now,
            ..settled
        };
        Journal::open(self.journal)?.record_inbox(&entry)?;
        if entry.question["mission"].is_string() {
            let gate = self.graph.add(NewNode {
                kind: NodeKind::Plan,
                title: entry.question["text"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned(),
                ticket: Some(format!("{GATE}{}", entry.id)),
                depends_on: vec![],
                branch: None,
                worktree: None,
            })?;
            self.graph.wait_for_decision(gate)?;
        }
        Ok(entry)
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
            let Some(entry) = journal
                .inbox_entry(&question)?
                .filter(|entry| matches!(entry.state, InboxState::Settled | InboxState::Applied))
            else {
                continue;
            };
            if let Some((mission, decision)) = reanswered(&journal, &entry)? {
                MissionLedger::open(self.journal)?.append(&mission, &decision)?;
            }
            answer_sheet(&entry);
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
        Ok(())
    }
}

/// Why a waiting decision has no object any more.
struct Moot;

impl Moot {
    /// What a newer attempt asks again: the project, the kind, the mission and the text; and the
    /// step a decision is about, since the steps of a ticket ask the same words each for itself.
    fn key(entry: &InboxEntry) -> String {
        let question = &entry.question;
        let text = [&question["mission"], &question["text"], &question["notice"]]
            .into_iter()
            .filter_map(serde_json::Value::as_str)
            .collect::<Vec<_>>()
            .join("\u{1f}");
        let step = match entry.kind {
            InboxKind::Notice => None,
            _ => question["node"].as_i64(),
        };
        format!(
            "{}\u{1f}{}\u{1f}{text}\u{1f}{step:?}",
            entry.kind.as_str(),
            entry.project
        )
    }

    /// Whether `entry` is a notice about an attempt of a step that a later attempt delivered.
    fn retried(entry: &InboxEntry, graph: &TaskGraph) -> bool {
        let question = &entry.question;
        let (Some(node), Some(attempt)) = (question["node"].as_i64(), question["attempt"].as_u64())
        else {
            return false;
        };
        entry.kind == InboxKind::Notice
            && graph.node(NodeId(node)).is_some_and(|node| {
                node.state == NodeState::Done && u64::from(node.attempt) > attempt
            })
    }

    /// Whether the ticket of `entry` is done or gone from its backlog; `items` keeps each backlog
    /// read once.
    fn delivered(
        entry: &InboxEntry,
        items: &mut std::collections::HashMap<String, Vec<(String, bool)>>,
    ) -> bool {
        let Some((root, id)) = entry.question["mission"]
            .as_str()
            .and_then(super::pilot::tracked_item)
        else {
            return false;
        };
        let known = items.entry(root.to_owned()).or_insert_with(|| {
            tmrw_work::TrackedStore::open(Path::new(root))
                .items()
                .map(|items| {
                    items
                        .into_iter()
                        .map(|item| (item.id, item.status == tmrw_work::Status::Done))
                        .collect()
                })
                .unwrap_or_default()
        });
        !known.is_empty()
            && known
                .iter()
                .find(|(item, _)| item == id)
                .is_none_or(|(_, done)| *done)
    }
}

/// The decision of the person, for the ledger of its mission, when `entry` is a question asked
/// again and the person answered it (the delay takes the same recommendation as the first time):
/// it takes the place of what the delay had chosen.
fn reanswered(
    journal: &Journal,
    entry: &InboxEntry,
) -> Result<Option<(String, LedgerEntry)>, tmrw_store::Error> {
    let (Some(mission), Some(before)) = (
        entry.question["mission"].as_str(),
        entry.question[REASKED].as_str(),
    ) else {
        return Ok(None);
    };
    if entry.settled_by != Some(tmrw_core::SettledBy::Person) {
        return Ok(None);
    }
    let before = journal
        .inbox_entry(before)?
        .map(|before| said(before.answer.as_ref(), &before))
        .unwrap_or_default();
    let text = format!(
        "The person answered again « {} »: {} (in place of {before}, which the delay had chosen).",
        entry.question["text"].as_str().unwrap_or_default(),
        said(entry.answer.as_ref(), entry),
    );
    Ok(Some((
        mission.to_owned(),
        LedgerEntry {
            kind: LedgerKind::Decision,
            text,
            source: "person".to_owned(),
        },
    )))
}

/// Writes what settled `entry`, a framing question of a tracked item, as the answer of the same
/// decision of the item's sheet: the sheet shows what was decided, and the brief of the sessions
/// that serve the item carries it instead of the recommendation.
fn answer_sheet(entry: &InboxEntry) {
    let (Some(mission), Some(text)) = (
        entry.question["mission"].as_str(),
        entry.question["text"].as_str(),
    ) else {
        return;
    };
    let Some((root, id)) = super::pilot::tracked_item(mission) else {
        return;
    };
    let answer = said(entry.answer.as_ref(), entry);
    let store = tmrw_work::TrackedStore::open(Path::new(root));
    let asks = store.items().is_ok_and(|items| {
        items.iter().any(|item| {
            item.id == id
                && item.sheet.decisions.iter().any(|decision| {
                    decision.question == text && decision.answer.as_deref() != Some(&answer)
                })
        })
    });
    if answer.is_empty() || !asks {
        return;
    }
    let written = store.update_item(id, |item| {
        for decision in &mut item.sheet.decisions {
            if decision.question == text {
                decision.answer = Some(answer.clone());
            }
        }
    });
    if let Err(error) = written {
        tracing::warn!(item = id, "the answer did not reach the sheet: {error}");
    }
}

/// What `answer` says: the option picked and the note written, else the recommendation of
/// `entry`, which an answer without either takes.
fn said(answer: Option<&serde_json::Value>, entry: &InboxEntry) -> String {
    let words = |value: &serde_json::Value| match value {
        serde_json::Value::String(text) => text.clone(),
        value => [&value["choice"], &value["text"]]
            .into_iter()
            .filter_map(serde_json::Value::as_str)
            .collect::<Vec<_>>()
            .join(" — "),
    };
    answer
        .map(words)
        .filter(|text| !text.is_empty())
        .or_else(|| entry.recommendation.as_ref().map(words))
        .unwrap_or_default()
}

/// The criteria a PR node is judged on. A plan cut in several PRs gives each its own, kept next
/// to the journal when the plan becomes nodes; the last PR of the ticket left to deliver also
/// takes those no other live PR of the ticket holds (those of a PR that failed, those set outside
/// the plan). A node with none kept, made before or outside a plan, is judged on them all.
pub(super) struct PrCriteria<'a> {
    journal: &'a Path,
    graph: &'a TaskGraph,
}

impl<'a> PrCriteria<'a> {
    pub(super) fn new(journal: &'a Path, graph: &'a TaskGraph) -> Self {
        Self { journal, graph }
    }

    fn file(journal: &Path, node: NodeId) -> PathBuf {
        super::review::side_file(journal, "criteria", node.0)
    }

    fn keep(journal: &Path, node: NodeId, ids: &[String]) -> std::io::Result<()> {
        std::fs::write(Self::file(journal, node), ids.join("\n"))
    }

    fn kept(&self, node: NodeId) -> Option<BTreeSet<String>> {
        let text = std::fs::read_to_string(Self::file(self.journal, node)).ok()?;
        Some(text.lines().map(str::to_owned).collect())
    }

    /// Among `criteria`, those of the mission of `pr` that `pr` is judged on.
    pub(super) fn of(&self, pr: &TaskNode, criteria: Vec<Criterion>) -> Vec<Criterion> {
        let Some(own) = self.kept(pr.id) else {
            return criteria;
        };
        let siblings: Vec<&TaskNode> = self
            .graph
            .nodes()
            .filter(|other| {
                other.id != pr.id
                    && other.kind == NodeKind::Pr
                    && other.ticket == pr.ticket
                    && other.state != NodeState::Failed
            })
            .collect();
        let last = siblings.iter().all(|other| other.state == NodeState::Done);
        let held: BTreeSet<String> = siblings
            .iter()
            .filter_map(|other| self.kept(other.id))
            .flatten()
            .collect();
        criteria
            .into_iter()
            .filter(|criterion| {
                own.contains(&criterion.id) || (last && !held.contains(&criterion.id))
            })
            .collect()
    }
}

/// How long the recommendations of the framing of the project at `root` wait before they apply:
/// never at « Je valide tout » nor when `askTimeoutMinutes` is 0, at once on « Autopilote », else
/// `askTimeoutMinutes`.
pub(super) fn framing_delay(root: &Path) -> Option<Duration> {
    delay_at(super::level::in_force(root), || {
        crate::session::ask_delay(root)
    })
}

/// [`framing_delay`] at `level`, `ask` giving the `askTimeoutMinutes` of the project.
fn delay_at(level: tmrw_config::Level, ask: impl FnOnce() -> Duration) -> Option<Duration> {
    match level {
        tmrw_config::Level::ValidateAll => None,
        // On autopilot a reversible question takes its recommendation at once: the person can
        // still undo it.
        tmrw_config::Level::Autopilot => Some(Duration::ZERO),
        tmrw_config::Level::ValidateDeliveries => Some(ask()).filter(|delay| !delay.is_zero()),
    }
}

/// `plan` without the questions the sheet of its item already decided or assumed (the same text):
/// a framing answered once is not asked again when the work of the item is planned, and no PR
/// waits for it.
pub(super) fn undecided(mut plan: GoalPlan, sheet: &tmrw_work::Sheet) -> GoalPlan {
    let decided: BTreeSet<String> = plan
        .questions
        .iter()
        .filter(|question| {
            sheet
                .decisions
                .iter()
                .any(|decision| !decision.is_open() && decision.question == question.question)
                || sheet.assumptions.iter().any(|assumption| {
                    assumption
                        .split_once(" → ")
                        .is_some_and(|(asked, _)| asked == question.question.trim())
                })
        })
        .map(|question| question.key.clone())
        .collect();
    plan.questions
        .retain(|question| !decided.contains(&question.key));
    for pr in &mut plan.prs {
        pr.after_questions.retain(|key| !decided.contains(key));
    }
    plan
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_question_put_back_keeps_its_recommendation_gets_the_delay_and_its_answer_reaches_the_ledger()
     {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("journal.db");
        let journal = Journal::open(&path).unwrap();
        let mission = "tracked:/p#item:psew";
        let decided = InboxEntry {
            id: "first".to_owned(),
            session: SessionId("planner".to_owned()),
            project: "/p".to_owned(),
            kind: InboxKind::Framing,
            question: json!({ "text": "SQLite ?", "mission": mission, "options": ["Oui", "Non"] }),
            recommendation: Some(json!("Oui")),
            reversible: true,
            due_at: Some(1_000),
            state: InboxState::Settled,
            answer: Some(json!("Oui")),
            settled_by: Some(tmrw_core::SettledBy::Delay),
            created_at: 0,
            updated_at: 1_000,
        };
        journal.record_inbox(&decided).unwrap();
        let mut graph = TaskGraph::open(&path).unwrap();
        let asked = Planning::new(&mut graph, &path)
            .reask(decided, Some(Duration::from_secs(60)), 5_000)
            .unwrap();
        let stored = journal.inbox_entry(&asked.id).unwrap().unwrap();
        assert_ne!(stored.id, "first");
        assert_eq!(stored.state, InboxState::Pending);
        assert_eq!(stored.recommendation, Some(json!("Oui")));
        assert_eq!(stored.question["options"], json!(["Oui", "Non"]));
        assert_eq!(
            stored.due_at,
            Some(65_000),
            "the delay of the project, from now"
        );
        let gate = graph
            .nodes()
            .find(|node| node.ticket == Some(format!("{GATE}{}", asked.id)))
            .map(|node| node.state);
        assert_eq!(gate, Some(NodeState::WaitingDecision));

        journal
            .record_inbox(&InboxEntry {
                state: InboxState::Settled,
                answer: Some(json!({ "choice": "Non" })),
                settled_by: Some(tmrw_core::SettledBy::Person),
                ..stored
            })
            .unwrap();
        Planning::new(&mut graph, &path).open_answered().unwrap();
        let ledger = MissionLedger::open(&path)
            .unwrap()
            .markdown(mission, &[])
            .unwrap();
        assert!(
            ledger.contains("« SQLite ? »: Non (in place of Oui"),
            "{ledger}"
        );

        let without = Planning::new(&mut graph, &path)
            .reask(
                InboxEntry {
                    id: "other".to_owned(),
                    ..asked
                },
                None,
                5_000,
            )
            .unwrap();
        assert_eq!(
            without.due_at, None,
            "« Je valide tout » waits for the person"
        );
    }

    #[test]
    fn on_autopilot_a_framing_question_takes_its_recommendation_at_once() {
        use tmrw_config::Level;
        let ask = || Duration::from_secs(900);
        assert_eq!(delay_at(Level::Autopilot, ask), Some(Duration::ZERO));
        assert_eq!(
            delay_at(Level::ValidateDeliveries, ask),
            Some(Duration::from_secs(900))
        );
        assert_eq!(delay_at(Level::ValidateDeliveries, || Duration::ZERO), None);
        assert_eq!(delay_at(Level::ValidateAll, ask), None);
    }

    #[test]
    fn the_answer_of_a_framing_question_reaches_the_sheet_of_its_item() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("journal.db");
        let root = dir.path().join("project");
        std::fs::create_dir_all(&root).unwrap();
        let store = tmrw_work::TrackedStore::open(&root);
        let item = store
            .create_item(tmrw_work::NewItem {
                title: "Notes".into(),
                ..tmrw_work::NewItem::default()
            })
            .unwrap();
        let plan = GoalPlan::parse(
            &json!({
                "prs": [{ "key": "a", "title": "A", "scope": "s", "criteria": [{ "text": "c" }],
                          "after_questions": ["store", "sync"] }],
                "questions": [
                    { "key": "store", "question": "Où ranger les notes ?",
                      "recommendation": "Fichier JSON", "options": ["SQLite"] },
                    { "key": "sync", "question": "Synchroniser ?",
                      "recommendation": "Non", "options": ["Oui"] },
                ],
            })
            .to_string(),
        )
        .unwrap();
        store
            .set_sheet(
                &item.id,
                tmrw_work::Sheet {
                    goal: Some("Notes".into()),
                    decisions: plan
                        .questions
                        .iter()
                        .map(|question| tmrw_work::Decision {
                            question: question.question.clone(),
                            options: question.choices(),
                            recommended: Some(question.recommendation.clone()),
                            reversible: true,
                            why: None,
                            answer: None,
                            due_at: None,
                            asked_by: None,
                        })
                        .collect(),
                    ..tmrw_work::Sheet::default()
                },
            )
            .unwrap();
        let mission = format!("tracked:{}#item:{}", root.display(), item.id);
        let mut graph = TaskGraph::open(&path).unwrap();
        Planning::new(&mut graph, &path)
            .materialize(
                &plan,
                &mission,
                "planner",
                &root.display().to_string(),
                None,
            )
            .unwrap();
        let journal = Journal::open(&path).unwrap();
        for entry in journal.inbox_pending(0, 10).unwrap().entries {
            let person = entry.question["text"] == "Où ranger les notes ?";
            journal
                .record_inbox(&InboxEntry {
                    state: InboxState::Settled,
                    answer: Some(match person {
                        true => json!({ "choice": "SQLite" }),
                        false => entry.recommendation.clone().unwrap(),
                    }),
                    settled_by: Some(match person {
                        true => tmrw_core::SettledBy::Person,
                        false => tmrw_core::SettledBy::Delay,
                    }),
                    ..entry
                })
                .unwrap();
        }
        Planning::new(&mut graph, &path).open_answered().unwrap();

        let sheet = store
            .items()
            .unwrap()
            .into_iter()
            .find(|other| other.id == item.id)
            .unwrap()
            .sheet;
        let answers: Vec<Option<&str>> = sheet
            .decisions
            .iter()
            .map(|decision| decision.answer.as_deref())
            .collect();
        assert_eq!(answers, [Some("SQLite"), Some("Non")]);
        assert!(
            sheet
                .brief()
                .contains("Decided: Où ranger les notes ? → SQLite")
        );
    }

    #[test]
    fn a_notice_about_an_attempt_goes_once_a_later_attempt_of_the_step_succeeds() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("journal.db");
        let journal = Journal::open(&path).unwrap();
        let mut graph = TaskGraph::open(&path).unwrap();
        let node = graph
            .add(NewNode {
                kind: NodeKind::Pr,
                title: "Step".to_owned(),
                ticket: None,
                depends_on: Vec::new(),
                worktree: None,
                branch: None,
            })
            .unwrap();
        graph.start(node, "s1", None, None).unwrap();
        let notice = |id: &str, attempt: u32| InboxEntry {
            id: id.to_owned(),
            session: SessionId("s1".to_owned()),
            project: dir.path().to_string_lossy().into_owned(),
            kind: InboxKind::Notice,
            question: json!({ "notice": id, "node": node.0, "attempt": attempt }),
            recommendation: None,
            reversible: true,
            due_at: None,
            state: InboxState::Pending,
            answer: None,
            settled_by: None,
            created_at: 0,
            updated_at: 0,
        };
        journal.record_inbox(&notice("failed", 1)).unwrap();
        assert_eq!(Planning::new(&mut graph, &path).settle_moot(1).unwrap(), 0);
        graph.start(node, "s2", None, None).unwrap();
        let run = |session: &str| TaskRun {
            node,
            session_id: session.to_owned(),
            issue: String::new(),
            cost_micro_usd: None,
            proofs: Vec::new(),
        };
        graph.finish(node, true, run("s2")).unwrap();
        journal.record_inbox(&notice("after merge", 2)).unwrap();
        assert_eq!(Planning::new(&mut graph, &path).settle_moot(2).unwrap(), 1);
        let state = |id: &str| journal.inbox_entry(id).unwrap().unwrap().state;
        assert_eq!(state("failed"), InboxState::Cancelled);
        assert_eq!(
            state("after merge"),
            InboxState::Pending,
            "a notice of the attempt that succeeded stays"
        );
    }

    fn ids(criteria: &[Criterion]) -> Vec<&str> {
        criteria
            .iter()
            .map(|criterion| criterion.id.as_str())
            .collect()
    }

    #[test]
    fn each_pr_of_a_cut_item_is_judged_on_its_own_criteria_and_the_last_takes_the_rest() {
        let dir = tempfile::tempdir().unwrap();
        let journal = dir.path().join("journal.db");
        let mut graph = TaskGraph::open(&journal).unwrap();
        let criterion = |text: &str| serde_json::json!({ "text": text, "proof_command": "true" });
        let plan = GoalPlan::parse(
            &serde_json::json!({ "prs": [
                { "key": "api", "title": "api", "scope": "no web page",
                  "criteria": [criterion("API tests pass")] },
                { "key": "web", "title": "web", "scope": "the page", "depends_on": ["api"],
                  "criteria": [criterion("GET / serves the page"), criterion("no innerHTML")] },
            ] })
            .to_string(),
        )
        .unwrap();
        let mission = "tracked:/p#item:psew";
        Planning::new(&mut graph, &journal)
            .materialize(&plan, mission, "s", "/p", None)
            .unwrap();
        let ledger = MissionLedger::open(&journal).unwrap();
        ledger
            .set_criterion(
                mission,
                &Criterion {
                    id: "item-1".into(),
                    text: "the README says how to start".into(),
                    proof_command: None,
                    passes: false,
                },
            )
            .unwrap();
        let prs: Vec<TaskNode> = graph
            .nodes()
            .filter(|node| node.kind == NodeKind::Pr)
            .cloned()
            .collect();
        let (api, web) = (&prs[0], &prs[1]);
        let judged = |graph: &TaskGraph, pr: &TaskNode| {
            PrCriteria::new(&journal, graph).of(pr, ledger.criteria(mission).unwrap())
        };
        assert_eq!(
            ids(&judged(&graph, api)),
            ["api-1"],
            "the API PR is never judged on the page"
        );
        assert_eq!(ids(&judged(&graph, web)), ["web-1", "web-2"]);
        let run = TaskRun {
            node: api.id,
            session_id: "s".into(),
            issue: "merged".into(),
            cost_micro_usd: None,
            proofs: vec![],
        };
        graph.finish(api.id, true, run).unwrap();
        assert_eq!(
            ids(&judged(&graph, web)),
            ["web-1", "web-2", "item-1"],
            "the last PR takes the criteria no PR holds"
        );
        let unplanned = graph
            .add(NewNode {
                kind: NodeKind::Pr,
                title: "by hand".into(),
                ticket: Some(mission.into()),
                depends_on: vec![],
                branch: None,
                worktree: None,
            })
            .unwrap();
        let unplanned = graph.node(unplanned).unwrap().clone();
        assert_eq!(
            judged(&graph, &unplanned).len(),
            4,
            "a node outside a plan is judged on all"
        );
    }
}
