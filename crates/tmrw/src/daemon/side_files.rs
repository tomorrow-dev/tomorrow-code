//! The files a node keeps beside the journal (`plan-N.json`, `criteria-N.txt`, `report-N.txt`,
//! `cause-N.txt`…): they go with their node once it is over, at the start of the daemon and every
//! hour after, so that the data folder does not fill up with those of nodes finished long ago.

use std::path::{Path, PathBuf};
use std::time::Duration;

use tmrw_store::{NodeId, NodeState, TaskGraph};

/// How long the files of a delivered node stay: its end still reads them (notice, report).
const DONE_FOR: Duration = Duration::from_secs(60 * 60);
/// How long the files of a failed node stay: the person may start it again.
const FAILED_FOR: Duration = Duration::from_secs(7 * 24 * 60 * 60);
/// How often the sweep runs.
const EVERY: Duration = Duration::from_secs(60 * 60);
/// Files of the same shape that belong to an item, not to a node.
const OF_ITEMS: [&str; 2] = ["delivered-", "plan-rejected-"];

/// Sweeps the files of the nodes over beside `journal` now, then every hour.
pub(super) async fn run(journal: PathBuf) {
    loop {
        let at = journal.clone();
        let _ = tokio::task::spawn_blocking(move || sweep(&at, now_ms())).await;
        tokio::time::sleep(EVERY).await;
    }
}

/// Removes the files of the nodes of the graph of `journal` delivered more than an hour before
/// `now` (Unix milliseconds), or failed more than a week before; returns how many went.
pub(super) fn sweep(journal: &Path, now: i64) -> usize {
    let Some(data) = journal.parent() else {
        return 0;
    };
    let Ok(graph) = TaskGraph::open(journal) else {
        return 0;
    };
    let over = |id: i64| {
        let Some(node) = graph.node(NodeId(id)) else {
            return false;
        };
        let kept = match node.state {
            NodeState::Done => DONE_FOR,
            NodeState::Failed => FAILED_FOR,
            _ => return false,
        };
        graph
            .ended_at(node.id)
            .ok()
            .flatten()
            .is_some_and(|end| now.saturating_sub(end) >= kept.as_millis() as i64)
    };
    std::fs::read_dir(data)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| {
            entry
                .file_name()
                .to_str()
                .and_then(node_of)
                .is_some_and(&over)
        })
        .filter(|entry| std::fs::remove_file(entry.path()).is_ok())
        .count()
}

/// The node a file of node is named after: `plan-N.json`, or `<what>-N.txt` with `<what>` in
/// lowercase words joined by dashes.
fn node_of(name: &str) -> Option<i64> {
    if OF_ITEMS.iter().any(|prefix| name.starts_with(prefix)) {
        return None;
    }
    let (what, node) = match name.strip_prefix("plan-") {
        Some(rest) => ("plan", rest.strip_suffix(".json")?),
        None => name.strip_suffix(".txt")?.rsplit_once('-')?,
    };
    let word = |word: &str| !word.is_empty() && word.bytes().all(|b| b.is_ascii_lowercase());
    if !what.split('-').all(word) || node.is_empty() || !node.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    node.parse().ok()
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_files_of_a_node_are_named_after_one() {
        assert_eq!(node_of("plan-12.json"), Some(12));
        assert_eq!(node_of("criteria-3.txt"), Some(3));
        assert_eq!(node_of("supervisor-says-40.txt"), Some(40));
        assert_eq!(node_of("delivered-1234.txt"), None);
        assert_eq!(node_of("plan-rejected-55.txt"), None);
        assert_eq!(node_of("plan-x.json"), None);
        assert_eq!(node_of("journal.db"), None);
        assert_eq!(node_of("update.json"), None);
        assert_eq!(node_of("Report-1.txt"), None);
    }

    #[test]
    fn the_files_of_a_node_go_once_it_is_over_those_of_a_running_one_stay() {
        use tmrw_store::{NewNode, NodeKind, TaskRun};
        let dir = tempfile::tempdir().unwrap();
        let journal = dir.path().join("journal.db");
        let mut graph = TaskGraph::open(&journal).unwrap();
        let mut node = || {
            graph
                .add(NewNode {
                    kind: NodeKind::Pr,
                    title: "x".into(),
                    ticket: None,
                    depends_on: vec![],
                    worktree: None,
                    branch: None,
                })
                .unwrap()
        };
        let (done, failed, running) = (node(), node(), node());
        for (id, success) in [(done, true), (failed, false)] {
            let run = TaskRun {
                node: id,
                session_id: "s".into(),
                issue: "exited".into(),
                cost_micro_usd: None,
                proofs: vec![],
            };
            graph.finish(id, success, run).unwrap();
        }
        let files = |id: NodeId| {
            [
                format!("plan-{}.json", id.0),
                format!("criteria-{}.txt", id.0),
                format!("supervisor-says-{}.txt", id.0),
            ]
            .map(|name| dir.path().join(name))
        };
        for id in [done, failed, running] {
            for file in files(id) {
                std::fs::write(file, "x").unwrap();
            }
        }
        let item = dir.path().join(format!("delivered-{}.txt", done.0));
        std::fs::write(&item, "sha").unwrap();
        let hour = DONE_FOR.as_millis() as i64;

        assert_eq!(
            sweep(&journal, now_ms()),
            0,
            "just finished: its end reads them"
        );
        assert_eq!(sweep(&journal, now_ms() + hour), 3);
        assert!(files(done).iter().all(|file| !file.exists()));
        assert!(
            files(failed).iter().all(|file| file.exists()),
            "may start again"
        );
        assert_eq!(sweep(&journal, now_ms() + FAILED_FOR.as_millis() as i64), 3);
        assert!(files(running).iter().all(|file| file.exists()));
        assert!(
            item.exists(),
            "the delivery of an item is no file of a node"
        );
    }
}
