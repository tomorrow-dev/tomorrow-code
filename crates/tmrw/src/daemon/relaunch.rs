//! How an item whose work ended without a delivery goes on: started again after a growing pause
//! (1, 5, then 15 minutes), blocked only after [`ATTEMPTS`] real failures in a row without any
//! progress. A session the person stopped, or one the service interrupted, is no failure; a
//! delivered PR is progress and starts the count again.

use std::time::Duration;

use tmrw_store::{NodeKind, NodeState, TaskGraph};

use super::review::ATTEMPTS;

/// The pauses before an item starts again: after its first ending, its second, then each later one.
const PAUSES: [Duration; 3] = [
    Duration::from_secs(60),
    Duration::from_secs(5 * 60),
    Duration::from_secs(15 * 60),
];

/// An end of a node's session that is nobody's failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Interruption {
    /// The person stopped the session.
    Person,
}

impl Interruption {
    /// The issue its run is filed with.
    pub(super) fn issue(self) -> &'static str {
        match self {
            Self::Person => "stopped by the person",
        }
    }

    fn of(issue: &str) -> Option<Self> {
        (issue == Self::Person.issue()).then_some(Self::Person)
    }
}

/// How the run of a node that gave way to an undelivered dependency begins: no failure.
pub(super) const WAITS_FOR: &str = "waits for ";

/// The endings of an item since its last delivered PR.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) struct Streak {
    /// The real failures: a dead process, a fatal error, a red proof without progress.
    failures: u32,
    /// Every ending, the interruptions with them.
    endings: u32,
    /// When the last one ended, in Unix milliseconds.
    last_ms: Option<i64>,
}

impl Streak {
    /// The streak of `ticket` in `graph`: its plan and PR nodes in the order they were filed.
    pub(super) fn of(graph: &TaskGraph, ticket: &str) -> Self {
        let mut streak = Self::default();
        for node in graph.nodes().filter(|node| {
            node.ticket.as_deref() == Some(ticket)
                && matches!(node.kind, NodeKind::Plan | NodeKind::Pr)
        }) {
            match node.state {
                NodeState::Done if node.kind == NodeKind::Pr => streak = Self::default(),
                NodeState::Failed => {
                    let issue = graph
                        .runs(node.id)
                        .ok()
                        .and_then(|runs| runs.last().map(|run| run.issue.clone()))
                        .unwrap_or_default();
                    streak.end(
                        Interruption::of(&issue).is_none() && !issue.starts_with(WAITS_FOR),
                        graph.ended_at(node.id).ok().flatten(),
                    );
                }
                _ => {}
            }
        }
        streak
    }

    fn end(&mut self, failure: bool, at_ms: Option<i64>) {
        self.endings += 1;
        self.failures += u32::from(failure);
        self.last_ms = at_ms.or(self.last_ms);
    }

    /// The real failures in a row without progress.
    pub(super) fn failures(&self) -> u32 {
        self.failures
    }

    /// Whether the item stops here and waits for the person.
    pub(super) fn blocks(&self) -> bool {
        self.failures >= ATTEMPTS
    }

    /// The pause before the item starts again; none when nothing ended.
    pub(super) fn pause(&self) -> Option<Duration> {
        let index = usize::try_from(self.endings).ok()?.checked_sub(1)?;
        Some(PAUSES[index.min(PAUSES.len() - 1)])
    }

    /// Whether the item still waits at `now_ms` before it starts again.
    pub(super) fn waits(&self, now_ms: i64) -> bool {
        let (Some(pause), Some(last)) = (self.pause(), self.last_ms) else {
            return false;
        };
        let pause = i64::try_from(pause.as_millis()).unwrap_or(i64::MAX);
        now_ms < last.saturating_add(pause)
    }
}

#[cfg(test)]
mod tests {
    use tmrw_store::{NewNode, NodeId, TaskRun};

    use super::*;

    const TICKET: &str = "tracked:/p#item:k7m2";

    fn node(graph: &mut TaskGraph, kind: NodeKind) -> NodeId {
        graph
            .add(NewNode {
                kind,
                title: "x".into(),
                ticket: Some(TICKET.into()),
                depends_on: vec![],
                branch: None,
                worktree: None,
            })
            .unwrap()
    }

    fn end(graph: &mut TaskGraph, kind: NodeKind, success: bool, issue: &str) {
        let id = node(graph, kind);
        let run = TaskRun {
            node: id,
            session_id: "s".into(),
            issue: issue.into(),
            cost_micro_usd: None,
            proofs: vec![],
        };
        graph.finish(id, success, run).unwrap();
    }

    fn graph() -> (tempfile::TempDir, TaskGraph) {
        let dir = tempfile::tempdir().unwrap();
        let graph = TaskGraph::open(dir.path().join("journal.db")).unwrap();
        (dir, graph)
    }

    #[test]
    fn three_real_failures_in_a_row_without_progress_block() {
        let (_dir, mut graph) = graph();
        for _ in 0..2 {
            end(&mut graph, NodeKind::Plan, true, "exited");
            end(&mut graph, NodeKind::Pr, false, "crash loop");
            assert!(!Streak::of(&graph, TICKET).blocks());
        }
        end(&mut graph, NodeKind::Pr, false, "attempts exhausted");
        let streak = Streak::of(&graph, TICKET);
        assert_eq!(streak.failures(), 3);
        assert!(streak.blocks());
    }

    #[test]
    fn a_session_the_person_stopped_never_counts() {
        let (_dir, mut graph) = graph();
        for _ in 0..5 {
            end(
                &mut graph,
                NodeKind::Pr,
                false,
                Interruption::Person.issue(),
            );
        }
        let streak = Streak::of(&graph, TICKET);
        assert_eq!(streak.failures(), 0);
        assert!(!streak.blocks());
        assert_eq!(
            streak.pause(),
            Some(PAUSES[2]),
            "it still waits to start again"
        );
    }

    #[test]
    fn a_delivered_pr_starts_the_count_again() {
        let (_dir, mut graph) = graph();
        end(&mut graph, NodeKind::Pr, false, "crash loop");
        end(&mut graph, NodeKind::Pr, false, "crash loop");
        end(&mut graph, NodeKind::Pr, true, "merged");
        end(&mut graph, NodeKind::Pr, false, "crash loop");
        let streak = Streak::of(&graph, TICKET);
        assert_eq!(streak.failures(), 1);
        assert_eq!(streak.pause(), Some(PAUSES[0]));
    }

    #[test]
    fn an_item_starts_again_after_1_then_5_then_15_minutes() {
        let mut streak = Streak::default();
        assert_eq!(streak.pause(), None);
        assert!(!streak.waits(0), "nothing ended");
        let minute = 60_000;
        for (pause, minutes) in [
            (PAUSES[0], 1),
            (PAUSES[1], 5),
            (PAUSES[2], 15),
            (PAUSES[2], 15),
        ] {
            streak.end(true, Some(0));
            assert_eq!(streak.pause(), Some(pause));
            assert!(streak.waits(minutes * minute - 1));
            assert!(!streak.waits(minutes * minute));
        }
    }

    #[test]
    fn a_failure_the_graph_files_is_dated() {
        let (_dir, mut graph) = graph();
        end(&mut graph, NodeKind::Pr, false, "crash loop");
        let streak = Streak::of(&graph, TICKET);
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as i64;
        assert!(streak.waits(now), "a minute has not passed");
        assert!(!streak.waits(now + 61_000));
    }
}
