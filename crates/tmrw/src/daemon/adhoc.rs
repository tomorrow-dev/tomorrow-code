//! The workflows started by hand (`tmrw workflow --bg`) as nodes of the task graph: no PR, one
//! session each, running from its start to its exit. The executor settles them with the others.

use std::path::Path;

use tmrw_store::{NewNode, NodeKind, TaskGraph};

use super::jobs::Card;

/// The script of a worker command line that runs a workflow: `workflow <script> ...`.
pub(super) fn script_of(args: &[String]) -> Option<&str> {
    match args {
        [first, script, ..] if first == "workflow" => Some(script),
        _ => None,
    }
}

/// Files the session of `card`, which runs `script`, as a running node of the graph.
pub(super) fn register(journal: &Path, card: &Card, script: &str) -> Result<(), tmrw_store::Error> {
    let mut graph = TaskGraph::open(journal)?;
    let node = graph.add(NewNode {
        kind: NodeKind::Adhoc,
        title: format!("workflow {script}").chars().take(80).collect(),
        ticket: None,
        depends_on: Vec::new(),
        worktree: None,
        branch: None,
    })?;
    graph.start(node, &card.id, None, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_workflow_command_line_names_a_script() {
        let args = |list: &[&str]| list.iter().map(|a| (*a).to_owned()).collect::<Vec<_>>();
        assert_eq!(
            script_of(&args(&["workflow", "a.js", "--args", "{}"])),
            Some("a.js")
        );
        assert_eq!(script_of(&args(&["workflow"])), None);
        assert_eq!(script_of(&args(&["-p", "workflow"])), None);
    }
}
