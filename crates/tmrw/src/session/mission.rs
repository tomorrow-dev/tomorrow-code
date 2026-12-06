//! The mission of the engine as a session sees it: the task graph of the journal, read and
//! driven for the pause, resume and stop a person asks.

use std::path::{Path, PathBuf};

use futures::future::BoxFuture;
use tmrw_core::{Gesture, MissionBoard, MissionNode};
use tmrw_store::{NodeId, NodeState, TaskGraph, TaskNode, TaskRun};

/// The graph in the journal at `journal`, opened afresh for each call so it shows what the
/// engine of the daemon wrote last; a session in `cwd` sees only the items of its project.
pub struct JournalMission {
    journal: PathBuf,
    cwd: PathBuf,
}

impl JournalMission {
    pub fn new(journal: PathBuf, cwd: PathBuf) -> Self {
        Self { journal, cwd }
    }
}

/// Whether `node` belongs to the project of `cwd`: an item of a backlog file belongs to the
/// repository holding the file; the others are not tied to a checkout.
fn mine(node: &TaskNode, cwd: &Path) -> bool {
    let Some(file) = node
        .ticket
        .as_deref()
        .and_then(|ticket| ticket.strip_prefix("backlog:"))
        .and_then(|rest| rest.split_once('#'))
        .map(|(file, _)| Path::new(file.trim_end()))
    else {
        return true;
    };
    let dir = file.parent().unwrap_or(file);
    cwd.starts_with(tmrw_config::project_root(dir, None))
}

fn open(node: &TaskNode) -> bool {
    !matches!(node.state, NodeState::Done | NodeState::Failed)
}

fn stopped(node: &TaskNode) -> TaskRun {
    TaskRun {
        node: node.id,
        session_id: node.session_id.clone().unwrap_or_default(),
        issue: "stopped by the person".to_owned(),
        cost_micro_usd: None,
        proofs: vec![],
    }
}

fn view(journal: &PathBuf, cwd: &Path) -> Result<Vec<MissionNode>, String> {
    let graph = TaskGraph::open(journal).map_err(|error| error.to_string())?;
    Ok(graph
        .nodes()
        .filter(|node| mine(node, cwd))
        .map(|node| MissionNode {
            node: node.id.0,
            kind: node.kind.name().to_owned(),
            title: node.title.clone(),
            state: node.state.name().to_owned(),
            depends_on: graph.depends_on(node.id).map(|id| id.0).collect(),
            attempt: node.attempt,
            cost_micro_usd: graph
                .runs(node.id)
                .map(|runs| runs.iter().filter_map(|run| run.cost_micro_usd).sum())
                .unwrap_or(0),
        })
        .collect())
}

fn apply(
    journal: &PathBuf,
    cwd: &Path,
    target: Option<i64>,
    gesture: Gesture,
) -> Result<(), String> {
    let mut graph = TaskGraph::open(journal).map_err(|error| error.to_string())?;
    let nodes: Vec<TaskNode> = graph
        .nodes()
        .filter(|node| mine(node, cwd))
        .filter(|node| target.is_none_or(|id| node.id == NodeId(id)))
        .cloned()
        .collect();
    if target.is_some() && nodes.is_empty() {
        return Err(format!("no node {}", target.unwrap_or_default()));
    }
    for node in nodes {
        let done = match gesture {
            Gesture::Pause if open(&node) && node.state != NodeState::Parked => graph.park(node.id),
            Gesture::Resume if node.state == NodeState::Parked => graph.requeue(node.id),
            Gesture::Stop if open(&node) => graph.finish(node.id, false, stopped(&node)),
            _ => Ok(()),
        };
        done.map_err(|error| error.to_string())?;
    }
    Ok(())
}

impl MissionBoard for JournalMission {
    fn view(&self) -> BoxFuture<'static, Result<Vec<MissionNode>, String>> {
        let (journal, cwd) = (self.journal.clone(), self.cwd.clone());
        Box::pin(async move {
            tokio::task::spawn_blocking(move || view(&journal, &cwd))
                .await
                .map_err(|error| error.to_string())?
        })
    }

    fn apply(&self, node: Option<i64>, gesture: Gesture) -> BoxFuture<'static, Result<(), String>> {
        let (journal, cwd) = (self.journal.clone(), self.cwd.clone());
        Box::pin(async move {
            tokio::task::spawn_blocking(move || apply(&journal, &cwd, node, gesture))
                .await
                .map_err(|error| error.to_string())?
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tmrw_store::{NewNode, NodeKind};

    #[test]
    fn a_session_sees_only_the_backlog_items_of_its_project() {
        let dir = tempfile::tempdir().unwrap();
        for project in ["site", "api"] {
            std::fs::create_dir_all(dir.path().join(project).join(".git")).unwrap();
        }
        let journal = dir.path().join("journal.db");
        let mut graph = TaskGraph::open(&journal).unwrap();
        for project in ["site", "api"] {
            let file = dir.path().join(project).join("docs/backlog.md");
            graph
                .add(NewNode {
                    kind: NodeKind::Plan,
                    title: format!("item of {project}"),
                    ticket: Some(format!("backlog:{}#1", file.display())),
                    depends_on: vec![],
                    branch: None,
                    worktree: None,
                })
                .unwrap();
        }
        let cwd = dir.path().join("api/.claude/worktrees/one");
        let titles: Vec<String> = view(&journal, &cwd)
            .unwrap()
            .into_iter()
            .map(|node| node.title)
            .collect();
        assert_eq!(titles, ["item of api"]);
    }
}
