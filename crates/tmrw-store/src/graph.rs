//! The durable graph of tasks (P4-1): the nodes the engine plans, runs and reviews, their
//! dependencies and their runs. Rows are only inserted: a node is the rows of its changes, the last
//! of which is where it stands. [`TaskGraph`] keeps the projection in memory and rebuilds it from
//! the journal at start, which is how a run survives a cut. No model is called here.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use rusqlite::{Connection, params};

use crate::{Error, connect, now_ms};

/// Created with the rest of the schema, version 19.
pub(crate) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS task_node_events (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    node_id INTEGER NOT NULL,
    kind TEXT NOT NULL,
    title TEXT NOT NULL,
    ticket TEXT,
    state TEXT NOT NULL,
    attempt INTEGER NOT NULL,
    worktree TEXT,
    branch TEXT,
    session_id TEXT,
    created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS task_node_events_by_node ON task_node_events(node_id, seq);
CREATE TRIGGER IF NOT EXISTS task_node_events_no_update BEFORE UPDATE ON task_node_events
    BEGIN SELECT RAISE(ABORT, 'the journal is append-only'); END;
CREATE TRIGGER IF NOT EXISTS task_node_events_no_delete BEFORE DELETE ON task_node_events
    BEGIN SELECT RAISE(ABORT, 'the journal is append-only'); END;
CREATE TABLE IF NOT EXISTS task_edges (
    node_id INTEGER NOT NULL,
    depends_on INTEGER NOT NULL,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (node_id, depends_on)
);
CREATE TRIGGER IF NOT EXISTS task_edges_no_update BEFORE UPDATE ON task_edges
    BEGIN SELECT RAISE(ABORT, 'the journal is append-only'); END;
CREATE TRIGGER IF NOT EXISTS task_edges_no_delete BEFORE DELETE ON task_edges
    BEGIN SELECT RAISE(ABORT, 'the journal is append-only'); END;
CREATE TABLE IF NOT EXISTS task_runs (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    node_id INTEGER NOT NULL,
    session_id TEXT NOT NULL,
    issue TEXT NOT NULL,
    cost_micro_usd INTEGER,
    proofs TEXT NOT NULL,
    created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS task_runs_by_node ON task_runs(node_id, seq);
CREATE TRIGGER IF NOT EXISTS task_runs_no_update BEFORE UPDATE ON task_runs
    BEGIN SELECT RAISE(ABORT, 'the journal is append-only'); END;
CREATE TRIGGER IF NOT EXISTS task_runs_no_delete BEFORE DELETE ON task_runs
    BEGIN SELECT RAISE(ABORT, 'the journal is append-only'); END;
CREATE TABLE IF NOT EXISTS task_cards (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    node_id INTEGER NOT NULL,
    card TEXT NOT NULL,
    created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS task_cards_by_node ON task_cards(node_id, seq);
CREATE TRIGGER IF NOT EXISTS task_cards_no_update BEFORE UPDATE ON task_cards
    BEGIN SELECT RAISE(ABORT, 'the journal is append-only'); END;
CREATE TRIGGER IF NOT EXISTS task_cards_no_delete BEFORE DELETE ON task_cards
    BEGIN SELECT RAISE(ABORT, 'the journal is append-only'); END;
";

/// The nodes one rebuild reads, at most: the projection stays bounded.
const MAX_NODES: i64 = 10_000;

/// The identity of a node: the place of its first row in the journal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeId(pub i64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeKind {
    Plan,
    Pr,
    Review,
    Supervision,
    /// A routine of the scheduler that came due: one run of it.
    Routine,
    /// A workflow started by hand (`tmrw workflow --bg`): it runs on its own session, with no
    /// PR, and counts against the places of the engine.
    Adhoc,
}

impl NodeKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Plan => "plan",
            Self::Pr => "pr",
            Self::Review => "review",
            Self::Supervision => "supervision",
            Self::Routine => "routine",
            Self::Adhoc => "adhoc",
        }
    }

    fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "plan" => Self::Plan,
            "pr" => Self::Pr,
            "review" => Self::Review,
            "supervision" => Self::Supervision,
            "routine" => Self::Routine,
            "adhoc" => Self::Adhoc,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeState {
    Pending,
    Ready,
    Running,
    WaitingDecision,
    Done,
    Failed,
    Parked,
}

impl NodeState {
    pub fn name(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Ready => "ready",
            Self::Running => "running",
            Self::WaitingDecision => "waiting_decision",
            Self::Done => "done",
            Self::Failed => "failed",
            Self::Parked => "parked",
        }
    }

    fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "pending" => Self::Pending,
            "ready" => Self::Ready,
            "running" => Self::Running,
            "waiting_decision" => Self::WaitingDecision,
            "done" => Self::Done,
            "failed" => Self::Failed,
            "parked" => Self::Parked,
            _ => return None,
        })
    }
}

/// A node as the last of its rows says it stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskNode {
    pub id: NodeId,
    pub kind: NodeKind,
    pub title: String,
    /// The ticket it works for, `source#reference`.
    pub ticket: Option<String>,
    pub state: NodeState,
    /// How many times it was started.
    pub attempt: u32,
    pub worktree: Option<String>,
    pub branch: Option<String>,
    /// The session that runs it now, or ran it last.
    pub session_id: Option<String>,
}

/// How a run of a node ended, with its cost and the proofs it left.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskRun {
    pub node: NodeId,
    pub session_id: String,
    pub issue: String,
    pub cost_micro_usd: Option<i64>,
    pub proofs: Vec<String>,
}

/// Where a node starts: its kind, title, ticket and the nodes it waits for.
#[derive(Debug, Clone)]
pub struct NewNode {
    pub kind: NodeKind,
    pub title: String,
    pub ticket: Option<String>,
    pub depends_on: Vec<NodeId>,
    /// The worktree and branch the node runs in, when they are made before it starts.
    pub worktree: Option<String>,
    pub branch: Option<String>,
}

/// The graph of tasks, written to the journal and projected in memory.
pub struct TaskGraph {
    conn: Connection,
    nodes: BTreeMap<NodeId, TaskNode>,
    deps: BTreeMap<NodeId, BTreeSet<NodeId>>,
}

/// A PR node of a ticket as a page shows it: where it stands and when it ran, in Unix milliseconds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TicketStep {
    /// The id of the task node.
    pub node: i64,
    pub title: String,
    pub state: NodeState,
    pub session_id: Option<String>,
    pub started_at: Option<i64>,
    pub ended_at: Option<i64>,
    /// What its runs cost so far, in millionths of a dollar.
    pub cost_micro_usd: i64,
    /// The tokens its runs read and wrote, input and output, subagents included; 0 when the
    /// journal holds no usage.
    pub tokens: i64,
}

/// The batch of every ticket the pilot started with neighbours (ADR 0023, lots de tickets voisins):
/// the tickets its plan node names on its « Traité avec … » line; none when there is no journal yet.
pub fn ticket_batches(path: impl AsRef<Path>) -> Result<BTreeMap<String, Vec<String>>, Error> {
    if !path.as_ref().is_file() {
        return Ok(BTreeMap::new());
    }
    let conn = connect(path.as_ref())?;
    let mut statement = conn.prepare(
        "WITH last AS (SELECT node_id, MAX(seq) AS seq FROM task_node_events
                       WHERE node_id > 0 GROUP BY node_id)
         SELECT e.ticket, e.title
         FROM last JOIN task_node_events e ON e.seq = last.seq
         WHERE e.kind = 'plan' AND e.ticket IS NOT NULL AND e.title LIKE '%Traité avec %'
         ORDER BY e.node_id",
    )?;
    let rows = statement.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    })?;
    let mut batches = BTreeMap::new();
    for row in rows {
        let (ticket, title) = row?;
        let Some((_, with)) = title.rsplit_once("\n\nTraité avec ") else {
            continue;
        };
        let with: Vec<String> = with
            .lines()
            .next()
            .unwrap_or_default()
            .split(", ")
            .filter(|other| !other.is_empty())
            .map(str::to_owned)
            .collect();
        batches.insert(ticket, with);
    }
    Ok(batches)
}

/// The PR nodes of every ticket of the journal at `path`, in the order they were planned, read in
/// one query without rebuilding the graph; none when there is no journal yet.
pub fn ticket_steps(path: impl AsRef<Path>) -> Result<BTreeMap<String, Vec<TicketStep>>, Error> {
    if !path.as_ref().is_file() {
        return Ok(BTreeMap::new());
    }
    let conn = connect(path.as_ref())?;
    let mut statement = conn.prepare(
        "WITH last AS (SELECT node_id, MAX(seq) AS seq FROM task_node_events
                       WHERE node_id > 0 GROUP BY node_id)
         SELECT e.ticket, e.title, e.state, e.session_id,
                (SELECT MIN(s.created_at) FROM task_node_events s
                 WHERE s.node_id = e.node_id AND s.state = 'running'),
                (SELECT MAX(r.created_at) FROM task_runs r WHERE r.node_id = e.node_id),
                0,
                e.node_id
         FROM last JOIN task_node_events e ON e.seq = last.seq
         WHERE e.kind = 'pr' AND e.ticket IS NOT NULL
         ORDER BY e.node_id",
    )?;
    let rows = statement.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(2)?,
            TicketStep {
                node: row.get(7)?,
                title: row.get(1)?,
                state: NodeState::Pending,
                session_id: row.get(3)?,
                started_at: row.get(4)?,
                ended_at: row.get(5)?,
                cost_micro_usd: row.get(6)?,
                tokens: 0,
            },
            row.get::<_, i64>(7)?,
        ))
    })?;
    let mut usage = node_usage(&conn);
    let mut steps: BTreeMap<String, Vec<TicketStep>> = BTreeMap::new();
    for row in rows {
        let (ticket, state, mut step, node) = row?;
        (step.tokens, step.cost_micro_usd) = usage.remove(&node).unwrap_or((0, 0));
        let Some(state) = NodeState::parse(&state) else {
            continue;
        };
        step.state = state;
        steps.entry(ticket).or_default().push(step);
    }
    Ok(steps)
}

/// The input and output tokens and the cost of the sessions that ran each node, with every
/// subagent they started at any depth; none when the journal holds no usage table.
fn node_usage(conn: &Connection) -> BTreeMap<i64, (i64, i64)> {
    let query = "WITH RECURSIVE tree(node_id, id) AS (
                     SELECT DISTINCT node_id, session_id FROM task_runs
                     UNION
                     SELECT t.node_id, s.id FROM sessions s JOIN tree t ON s.parent_id = t.id
                 )
                 SELECT t.node_id, COALESCE(SUM(u.input_tokens + u.output_tokens), 0),
                        COALESCE(SUM(u.cost_micro_usd), 0)
                 FROM tree t JOIN turn_usage u ON u.session_id = t.id
                 GROUP BY t.node_id";
    let Ok(mut statement) = conn.prepare(query) else {
        return BTreeMap::new();
    };
    statement
        .query_map([], |row| Ok((row.get(0)?, (row.get(1)?, row.get(2)?))))
        .map(|rows| rows.filter_map(Result::ok).collect())
        .unwrap_or_default()
}

impl TaskGraph {
    /// Opens the journal at `path` and rebuilds the graph from it.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, Error> {
        let mut graph = Self {
            conn: connect(path.as_ref())?,
            nodes: BTreeMap::new(),
            deps: BTreeMap::new(),
        };
        graph.rebuild()?;
        Ok(graph)
    }

    fn rebuild(&mut self) -> Result<(), Error> {
        self.nodes.clear();
        self.deps.clear();
        let mut statement = self.conn.prepare(
            "SELECT node_id, kind, title, ticket, state, attempt, worktree, branch, session_id
             FROM task_node_events WHERE node_id IN
                 (SELECT node_id FROM task_node_events WHERE node_id > 0 GROUP BY node_id
                  ORDER BY node_id DESC LIMIT ?1)
             ORDER BY seq",
        )?;
        let rows = statement.query_map([MAX_NODES], |row| {
            Ok((
                row.get::<_, String>(1)?,
                row.get::<_, String>(4)?,
                TaskNode {
                    id: NodeId(row.get(0)?),
                    kind: NodeKind::Plan,
                    title: row.get(2)?,
                    ticket: row.get(3)?,
                    state: NodeState::Pending,
                    attempt: row.get(5)?,
                    worktree: row.get(6)?,
                    branch: row.get(7)?,
                    session_id: row.get(8)?,
                },
            ))
        })?;
        for row in rows {
            let (kind, state, mut node) = row?;
            // A row of a later version (a kind or a state this one does not know) is left out.
            let (Some(kind), Some(state)) = (NodeKind::parse(&kind), NodeState::parse(&state))
            else {
                continue;
            };
            node.kind = kind;
            node.state = state;
            self.nodes.insert(node.id, node);
        }
        drop(statement);
        let mut statement = self
            .conn
            .prepare("SELECT node_id, depends_on FROM task_edges")?;
        let edges = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        for edge in edges {
            let (node, on): (i64, i64) = edge?;
            if self.nodes.contains_key(&NodeId(node)) {
                self.deps
                    .entry(NodeId(node))
                    .or_default()
                    .insert(NodeId(on));
            }
        }
        Ok(())
    }

    /// Adds a node, pending, with its dependencies.
    pub fn add(&mut self, new: NewNode) -> Result<NodeId, Error> {
        let tx = self.conn.transaction()?;
        let now = now_ms();
        tx.execute(
            "INSERT INTO task_node_events (node_id, kind, title, ticket, state, attempt, worktree, branch, created_at)
             VALUES (0, ?1, ?2, ?3, 'pending', 0, ?4, ?5, ?6)",
            params![new.kind.name(), new.title, new.ticket, new.worktree, new.branch, now],
        )?;
        let id = tx.last_insert_rowid();
        // The first row names the node by its own place.
        tx.execute(
            "INSERT INTO task_node_events (node_id, kind, title, ticket, state, attempt, worktree, branch, created_at)
             SELECT ?1, kind, title, ticket, state, attempt, worktree, branch, created_at
             FROM task_node_events WHERE seq = ?1",
            [id],
        )?;
        for on in &new.depends_on {
            tx.execute(
                "INSERT OR IGNORE INTO task_edges (node_id, depends_on, created_at)
                 VALUES (?1, ?2, ?3)",
                params![id, on.0, now],
            )?;
        }
        tx.commit()?;
        let id = NodeId(id);
        self.nodes.insert(
            id,
            TaskNode {
                id,
                kind: new.kind,
                title: new.title,
                ticket: new.ticket,
                state: NodeState::Pending,
                attempt: 0,
                worktree: new.worktree,
                branch: new.branch,
                session_id: None,
            },
        );
        self.deps.insert(id, new.depends_on.into_iter().collect());
        Ok(id)
    }

    pub fn node(&self, id: NodeId) -> Option<&TaskNode> {
        self.nodes.get(&id)
    }

    pub fn nodes(&self) -> impl Iterator<Item = &TaskNode> {
        self.nodes.values()
    }

    /// The nodes `id` waits for.
    pub fn depends_on(&self, id: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        self.deps.get(&id).into_iter().flatten().copied()
    }

    /// The nodes that can start: pending or ready, with every dependency done, oldest first.
    pub fn ready(&self) -> Vec<&TaskNode> {
        self.nodes
            .values()
            .filter(|node| matches!(node.state, NodeState::Pending | NodeState::Ready))
            .filter(|node| {
                self.deps.get(&node.id).is_none_or(|deps| {
                    deps.iter().all(|dep| {
                        self.nodes
                            .get(dep)
                            .is_some_and(|d| d.state == NodeState::Done)
                    })
                })
            })
            .collect()
    }

    /// Whether `id`, pending or ready, waits for a node that failed, directly or through
    /// another: it can never start.
    pub fn stranded(&self, id: NodeId) -> bool {
        self.nodes.get(&id).is_some_and(|node| {
            matches!(node.state, NodeState::Pending | NodeState::Ready)
                && self.depends_on(id).any(|dep| {
                    self.nodes
                        .get(&dep)
                        .is_some_and(|dep| dep.state == NodeState::Failed)
                        || self.stranded(dep)
                })
        })
    }

    /// The nodes a cut left running: the engine resumes or parks them at start.
    pub fn running(&self) -> Vec<&TaskNode> {
        self.nodes
            .values()
            .filter(|node| node.state == NodeState::Running)
            .collect()
    }

    /// Starts a node on `session_id`, in the worktree and on the branch given.
    pub fn start(
        &mut self,
        id: NodeId,
        session_id: &str,
        worktree: Option<&str>,
        branch: Option<&str>,
    ) -> Result<(), Error> {
        self.change(id, |node| {
            node.state = NodeState::Running;
            node.attempt += 1;
            node.session_id = Some(session_id.to_string());
            if worktree.is_some() {
                node.worktree = worktree.map(str::to_string);
            }
            if branch.is_some() {
                node.branch = branch.map(str::to_string);
            }
        })
    }

    /// Points a node at its worktree's new place, after the worktree moved.
    pub fn relocate(&mut self, id: NodeId, worktree: &str) -> Result<(), Error> {
        self.change(id, |node| node.worktree = Some(worktree.to_string()))
    }

    /// Ends a node: done, or failed, and files the run.
    pub fn finish(&mut self, id: NodeId, success: bool, run: TaskRun) -> Result<(), Error> {
        self.conn.execute(
            "INSERT INTO task_runs (node_id, session_id, issue, cost_micro_usd, proofs, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                id.0,
                run.session_id,
                run.issue,
                run.cost_micro_usd,
                serde_json::to_string(&run.proofs).expect("proofs are plain strings"),
                now_ms()
            ],
        )?;
        self.change(id, |node| {
            node.state = if success {
                NodeState::Done
            } else {
                NodeState::Failed
            };
        })
    }

    /// Sets a node aside, without ending it.
    pub fn park(&mut self, id: NodeId) -> Result<(), Error> {
        self.change(id, |node| node.state = NodeState::Parked)
    }

    /// A node that waits for a person's decision.
    pub fn wait_for_decision(&mut self, id: NodeId) -> Result<(), Error> {
        self.change(id, |node| node.state = NodeState::WaitingDecision)
    }

    /// Puts a node back in line, to start again.
    pub fn requeue(&mut self, id: NodeId) -> Result<(), Error> {
        self.change(id, |node| node.state = NodeState::Ready)
    }

    /// The runs of a node, oldest first.
    pub fn runs(&self, id: NodeId) -> Result<Vec<TaskRun>, Error> {
        let mut statement = self.conn.prepare_cached(
            "SELECT session_id, issue, cost_micro_usd, proofs FROM task_runs
             WHERE node_id = ?1 ORDER BY seq",
        )?;
        let rows = statement.query_map([id.0], |row| {
            Ok(TaskRun {
                node: id,
                session_id: row.get(0)?,
                issue: row.get(1)?,
                cost_micro_usd: row.get(2)?,
                proofs: serde_json::from_str(&row.get::<_, String>(3)?).unwrap_or_default(),
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// When the last run of a node ended, in Unix milliseconds; `None` before its first run.
    pub fn ended_at(&self, id: NodeId) -> Result<Option<i64>, Error> {
        Ok(self.conn.query_row(
            "SELECT MAX(created_at) FROM task_runs WHERE node_id = ?1",
            [id.0],
            |row| row.get(0),
        )?)
    }

    /// Stores the card of a node: its only task instruction. A later card replaces the earlier.
    pub fn set_card(&mut self, id: NodeId, card: &str) -> Result<(), Error> {
        self.conn.execute(
            "INSERT INTO task_cards (node_id, card, created_at) VALUES (?1, ?2, ?3)",
            params![id.0, card, now_ms()],
        )?;
        Ok(())
    }

    /// The last card stored for a node.
    pub fn card(&self, id: NodeId) -> Result<Option<String>, Error> {
        let mut statement = self.conn.prepare_cached(
            "SELECT card FROM task_cards WHERE node_id = ?1 ORDER BY seq DESC LIMIT 1",
        )?;
        let mut rows = statement.query_map([id.0], |row| row.get(0))?;
        Ok(rows.next().transpose()?)
    }

    /// What the runs of a node cost so far, in millionths of a dollar; runs without a figure
    /// count for nothing.
    pub fn cost_micro_usd(&self, id: NodeId) -> Result<i64, Error> {
        Ok(self.conn.query_row(
            "SELECT COALESCE(SUM(cost_micro_usd), 0) FROM task_runs WHERE node_id = ?1",
            [id.0],
            |row| row.get(0),
        )?)
    }

    /// Writes the node as `edit` leaves it, then keeps it in the projection.
    fn change(&mut self, id: NodeId, edit: impl FnOnce(&mut TaskNode)) -> Result<(), Error> {
        let Some(mut node) = self.nodes.get(&id).cloned() else {
            return Ok(());
        };
        edit(&mut node);
        self.conn.execute(
            "INSERT INTO task_node_events
                 (node_id, kind, title, ticket, state, attempt, worktree, branch, session_id, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                id.0,
                node.kind.name(),
                node.title,
                node.ticket,
                node.state.name(),
                node.attempt,
                node.worktree,
                node.branch,
                node.session_id,
                now_ms()
            ],
        )?;
        self.nodes.insert(id, node);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(title: &str, depends_on: Vec<NodeId>) -> NewNode {
        NewNode {
            kind: NodeKind::Pr,
            title: title.into(),
            ticket: None,
            depends_on,
            worktree: None,
            branch: None,
        }
    }

    #[test]
    fn the_steps_of_a_ticket_are_its_pr_nodes_in_order() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("journal.db");
        let mut graph = TaskGraph::open(&path).unwrap();
        let pr = |title: &str| NewNode {
            kind: NodeKind::Pr,
            ticket: Some("t#1".into()),
            ..node(title, vec![])
        };
        let first = graph.add(pr("a")).unwrap();
        graph.add(pr("b")).unwrap();
        graph.add(node("plan", vec![])).unwrap();
        graph.start(first, "s1", None, None).unwrap();
        let run = TaskRun {
            node: first,
            session_id: "s1".into(),
            issue: "merged".into(),
            cost_micro_usd: None,
            proofs: vec![],
        };
        graph.finish(first, true, run).unwrap();
        let steps = ticket_steps(&path).unwrap().remove("t#1").unwrap();
        assert_eq!(steps.len(), 2);
        assert_eq!(steps[0].title, "a");
        assert_eq!(steps[0].state, NodeState::Done);
        assert_eq!(steps[0].session_id.as_deref(), Some("s1"));
        assert!(steps[0].started_at.is_some() && steps[0].ended_at.is_some());
        assert_eq!(steps[1].state, NodeState::Pending);
        assert_eq!(steps[1].started_at, None);
    }

    #[test]
    fn a_running_node_is_found_again_after_a_cut() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("journal.db");
        let (first, second) = {
            let mut graph = TaskGraph::open(&path).unwrap();
            let first = graph.add(node("a", vec![])).unwrap();
            let second = graph.add(node("b", vec![first])).unwrap();
            assert_eq!(graph.ready().len(), 1);
            graph.start(first, "s1", Some("/w"), Some("b1")).unwrap();
            (first, second)
        };
        let mut graph = TaskGraph::open(&path).unwrap();
        assert_eq!(graph.running()[0].id, first);
        assert_eq!(graph.node(first).unwrap().attempt, 1);
        assert!(graph.ready().is_empty());
        let run = TaskRun {
            node: first,
            session_id: "s1".into(),
            issue: "merged".into(),
            cost_micro_usd: Some(5),
            proofs: vec!["cargo test".into()],
        };
        graph.finish(first, true, run.clone()).unwrap();
        assert_eq!(graph.ready()[0].id, second);
        assert_eq!(graph.runs(first).unwrap(), vec![run]);
    }
}
