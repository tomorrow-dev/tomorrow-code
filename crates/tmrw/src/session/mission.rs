//! The mission of the engine as a session sees it: the task graph of the journal, read and
//! driven for the pause, resume and stop a person asks.

use std::path::{Path, PathBuf};

use futures::future::BoxFuture;
use tmrw_core::{Gesture, MissionBoard, MissionCriterion, MissionNode, MissionStep};
use tmrw_store::{NodeId, NodeKind, NodeState, TaskGraph, TaskNode, TaskRun};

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

/// The items of section `name` of an instruction card (`## name`, then `- item` lines).
fn section<'a>(card: &'a str, name: &str) -> Vec<&'a str> {
    card.lines()
        .skip_while(|line| line.trim() != format!("## {name}"))
        .skip(1)
        .take_while(|line| !line.starts_with("## "))
        .filter_map(|line| line.trim().strip_prefix("- "))
        .collect()
}

/// The card of `node` when it is a step of the pilot, read from its instruction: a person never
/// reads the raw instruction as its title.
fn step(graph: &TaskGraph, node: &TaskNode) -> Option<MissionStep> {
    let body = node.title.strip_prefix("# Task\n")?;
    if node.kind != NodeKind::Pr {
        return None;
    }
    let title = body
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())?
        .to_owned();
    let siblings: Vec<NodeId> = graph
        .nodes()
        .filter(|other| other.kind == NodeKind::Pr && other.ticket == node.ticket)
        .map(|other| other.id)
        .collect();
    let ticket = graph
        .nodes()
        .find(|other| {
            other.kind == NodeKind::Plan && node.ticket.is_some() && other.ticket == node.ticket
        })
        .and_then(|plan| plan.title.lines().next())
        .map(|line| {
            line.trim_start_matches(crate::daemon::pilot::FRAME_ONLY)
                .trim()
                .to_owned()
        })
        .filter(|line| !line.is_empty())
        .or_else(|| node.ticket.clone())
        .unwrap_or_default();
    let proofs: Vec<String> = graph
        .runs(node.id)
        .map(|runs| runs.into_iter().flat_map(|run| run.proofs).collect())
        .unwrap_or_default();
    let done = node.state == NodeState::Done;
    let criteria = section(body, "Proofs")
        .into_iter()
        .map(|item| {
            let (text, command) = match item.split_once(" (`") {
                Some((text, rest)) => (text, rest.strip_suffix("`)")),
                None => (item, None),
            };
            let shown = |proof: &String| proof.contains(command.unwrap_or(text));
            MissionCriterion {
                text: text.to_owned(),
                proved: done || proofs.iter().any(shown),
            }
        })
        .collect();
    Some(MissionStep {
        ticket,
        index: siblings
            .iter()
            .position(|id| *id == node.id)
            .map_or(1, |at| at + 1) as u32,
        count: siblings.len().max(1) as u32,
        title,
        criteria,
        files: section(body, "Files")
            .into_iter()
            .map(str::to_owned)
            .collect(),
    })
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
            session_id: node.session_id.clone(),
            step: step(&graph, node),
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

    #[test]
    fn a_step_of_the_pilot_reads_as_a_card() {
        let dir = tempfile::tempdir().unwrap();
        let journal = dir.path().join("journal.db");
        let mut graph = TaskGraph::open(&journal).unwrap();
        let mut add = |kind, title: &str| {
            graph
                .add(NewNode {
                    kind,
                    title: title.into(),
                    ticket: Some("x#item:a".into()),
                    depends_on: vec![],
                    branch: None,
                    worktree: None,
                })
                .unwrap()
        };
        add(NodeKind::Plan, "Login page\n\nObjective: sign in");
        add(NodeKind::Pr, "# Task\napi\n");
        add(
            NodeKind::Pr,
            "# Task\nfeat: the form\nscope\n\n## Files\n- src/app.ts\n\n## Proofs\n- it builds (`pnpm check`)\n- it looks right\n",
        );
        let nodes = view(&journal, dir.path()).unwrap();
        assert_eq!(nodes[0].step, None);
        let step = nodes[2].step.clone().unwrap();
        assert_eq!((step.index, step.count), (2, 2));
        assert_eq!(step.ticket, "Login page");
        assert_eq!(step.title, "feat: the form");
        assert_eq!(step.files, ["src/app.ts"]);
        assert_eq!(
            step.criteria
                .iter()
                .map(|c| c.text.as_str())
                .collect::<Vec<_>>(),
            ["it builds", "it looks right"]
        );
        assert!(step.criteria.iter().all(|c| !c.proved));
    }
}
