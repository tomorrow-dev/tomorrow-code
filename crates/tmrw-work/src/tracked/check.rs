//! `tmrw backlog check`: what is wrong in the files of `.tmrw/backlog` and `.tmrw/roadmap`.

use std::collections::HashMap;
use std::fmt;
use std::path::Path;

use crate::Error;

use super::item::{Item, Status};
use super::milestone::Milestone;
use super::store::{TrackedStore, markdown_files, read};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProblemKind {
    /// The frontmatter cannot be read.
    Unreadable(String),
    InvalidStatus(String),
    DuplicateId {
        id: String,
        other: String,
    },
    UnknownMilestone(String),
    /// `after` names an id no item has.
    UnknownAfter(String),
    /// The items of this cycle wait for each other.
    Cycle(Vec<String>),
    DuplicateRank {
        rank: String,
        other: String,
    },
    /// `parent` names an id no item has.
    UnknownParent(String),
    /// The parent is a sub-item itself: only one level exists.
    NestedParent(String),
    /// `ready` without a goal, criteria and a verify command.
    UnframedReady,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// The file, relative to the project.
    pub file: String,
    pub kind: ProblemKind,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: ", self.file)?;
        match &self.kind {
            ProblemKind::Unreadable(why) => write!(f, "unreadable frontmatter ({why})"),
            ProblemKind::InvalidStatus(status) => write!(f, "invalid status `{status}`"),
            ProblemKind::DuplicateId { id, other } => write!(f, "id `{id}` is also in {other}"),
            ProblemKind::UnknownMilestone(id) => write!(f, "unknown milestone `{id}`"),
            ProblemKind::UnknownAfter(id) => write!(f, "`after` names the unknown item `{id}`"),
            ProblemKind::Cycle(ids) => write!(f, "items wait for each other: {}", ids.join(" -> ")),
            ProblemKind::DuplicateRank { rank, other } => {
                write!(f, "rank `{rank}` is also in {other}")
            }
            ProblemKind::UnknownParent(id) => write!(f, "`parent` names the unknown item `{id}`"),
            ProblemKind::NestedParent(id) => {
                write!(f, "the parent `{id}` is a sub-item itself: one level only")
            }
            ProblemKind::UnframedReady => write!(
                f,
                "`ready` without a goal, criteria and a verify command: back to framing"
            ),
        }
    }
}

pub fn check(root: &Path) -> Vec<Problem> {
    let store = TrackedStore::open(root);
    let file = |path: &Path| {
        path.strip_prefix(root)
            .unwrap_or(path)
            .display()
            .to_string()
    };
    let mut problems = Vec::new();

    let mut milestones = Vec::new();
    for path in markdown_files(&store.roadmap_dir()).unwrap_or_default() {
        match read(&path).and_then(|text| Milestone::parse(&text)) {
            Ok(milestone) => milestones.push(milestone.id),
            Err(e) => problems.push(Problem {
                file: file(&path),
                kind: ProblemKind::Unreadable(e.to_string()),
            }),
        }
    }

    let mut ids: HashMap<String, String> = HashMap::new();
    let mut ranks: HashMap<String, String> = HashMap::new();
    let mut waits: Vec<(String, String, Vec<String>)> = Vec::new();
    let mut parents: Vec<(String, String, Option<String>)> = Vec::new();
    for path in markdown_files(&store.backlog_dir()).unwrap_or_default() {
        let name = file(&path);
        let mut problem = |kind| {
            problems.push(Problem {
                file: name.clone(),
                kind,
            })
        };
        let item = match read(&path).and_then(|text| Item::parse(&text)) {
            Ok(item) => item,
            Err(Error::Invalid(why)) if why.starts_with("invalid status `") => {
                let status = why
                    .trim_start_matches("invalid status `")
                    .trim_end_matches('`');
                problem(ProblemKind::InvalidStatus(status.to_owned()));
                continue;
            }
            Err(e) => {
                problem(ProblemKind::Unreadable(e.to_string()));
                continue;
            }
        };
        if let Some(other) = ids.insert(item.id.clone(), name.clone()) {
            problem(ProblemKind::DuplicateId {
                id: item.id.clone(),
                other,
            });
        }
        if let Some(other) = ranks.insert(item.rank.clone(), name.clone()) {
            problem(ProblemKind::DuplicateRank {
                rank: item.rank.clone(),
                other,
            });
        }
        if item.status == Status::Ready && !item.is_framed() {
            problem(ProblemKind::UnframedReady);
        }
        waits.push((item.id.clone(), name.clone(), item.after.clone()));
        parents.push((item.id.clone(), name.clone(), item.parent.clone()));
        if let Some(id) = item.milestone.filter(|id| !milestones.contains(id)) {
            problem(ProblemKind::UnknownMilestone(id));
        }
    }
    for (_, name, after) in &waits {
        for id in after {
            if !waits.iter().any(|(other, _, _)| other == id) {
                problems.push(Problem {
                    file: name.clone(),
                    kind: ProblemKind::UnknownAfter(id.clone()),
                });
            }
        }
    }
    for (_, name, parent) in &parents {
        let Some(parent) = parent else {
            continue;
        };
        let kind = match parents.iter().find(|(id, _, _)| id == parent) {
            None => ProblemKind::UnknownParent(parent.clone()),
            Some((_, _, Some(_))) => ProblemKind::NestedParent(parent.clone()),
            Some(_) => continue,
        };
        problems.push(Problem {
            file: name.clone(),
            kind,
        });
    }
    problems.extend(cycles(&waits));
    problems
}

/// One problem per cycle of the `after` links, on the file of its first item.
fn cycles(waits: &[(String, String, Vec<String>)]) -> Vec<Problem> {
    let after = |id: &str| -> &[String] {
        waits
            .iter()
            .find(|(other, _, _)| other == id)
            .map_or(&[], |(_, _, after)| after.as_slice())
    };
    let mut found: Vec<Vec<String>> = Vec::new();
    let mut problems = Vec::new();
    for (start, file, _) in waits {
        // A depth-first walk from `start` looking for a way back to it.
        let mut stack = vec![(start.clone(), 0usize)];
        let mut path = vec![start.clone()];
        while let Some((id, next)) = stack.pop() {
            let Some(to) = after(&id).get(next) else {
                path.pop();
                continue;
            };
            stack.push((id, next + 1));
            if to == start {
                let mut cycle = path.clone();
                let first = cycle.iter().min().cloned().unwrap_or_default();
                let at = cycle.iter().position(|id| *id == first).unwrap_or(0);
                cycle.rotate_left(at);
                if !found.contains(&cycle) {
                    found.push(cycle.clone());
                    cycle.push(first);
                    problems.push(Problem {
                        file: file.clone(),
                        kind: ProblemKind::Cycle(cycle),
                    });
                }
            } else if !path.contains(to) {
                path.push(to.clone());
                stack.push((to.clone(), 0));
            }
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn put(root: &Path, path: &str, text: &str) {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn item(id: &str, status: &str, rank: &str, milestone: &str) -> String {
        format!(
            "---\nid: {id}\ntitle: t\nstatus: {status}\nmilestone: {milestone}\nrank: {rank}\n---\n"
        )
    }

    #[test]
    fn reports_a_ready_item_without_a_frame() {
        let dir = tempfile::tempdir().unwrap();
        put(
            dir.path(),
            ".tmrw/backlog/a-x.md",
            &item("aaaa", "ready", "n", "m1"),
        );
        let kinds: Vec<_> = check(dir.path()).into_iter().map(|p| p.kind).collect();
        assert!(kinds.contains(&ProblemKind::UnframedReady));
    }

    #[test]
    fn a_clean_project_has_no_problem() {
        let dir = tempfile::tempdir().unwrap();
        assert!(check(dir.path()).is_empty());
        put(
            dir.path(),
            ".tmrw/roadmap/m1.md",
            "---\nid: m1\ntitle: M\nhorizon: now\n---\n",
        );
        put(
            dir.path(),
            ".tmrw/backlog/a-x.md",
            &item("aaaa", "todo", "n", "m1"),
        );
        assert!(check(dir.path()).is_empty());
    }

    #[test]
    fn reports_an_unknown_after_and_a_cycle() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let with_after = |id: &str, rank: &str, after: &str| {
            format!(
                "---\nid: {id}\ntitle: t\nstatus: todo\nrank: {rank}\nafter:\n  - {after}\n---\n"
            )
        };
        put(root, ".tmrw/backlog/1.md", &with_after("aaaa", "a", "bbbb"));
        put(root, ".tmrw/backlog/2.md", &with_after("bbbb", "b", "cccc"));
        put(root, ".tmrw/backlog/3.md", &with_after("cccc", "c", "aaaa"));
        put(root, ".tmrw/backlog/4.md", &with_after("dddd", "d", "zzzz"));
        let kinds = check(root).into_iter().map(|p| p.kind).collect::<Vec<_>>();
        assert_eq!(
            kinds,
            [
                ProblemKind::UnknownAfter("zzzz".into()),
                ProblemKind::Cycle(vec![
                    "aaaa".into(),
                    "bbbb".into(),
                    "cccc".into(),
                    "aaaa".into()
                ]),
            ]
        );
    }

    #[test]
    fn reports_a_sub_item_of_a_sub_item_and_an_unknown_parent() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let child = |id: &str, rank: &str, parent: &str| {
            format!("---\nid: {id}\ntitle: t\nstatus: todo\nrank: {rank}\nparent: {parent}\n---\n")
        };
        put(root, ".tmrw/backlog/1.md", &item("aaaa", "todo", "a", "x"));
        put(root, ".tmrw/backlog/2.md", &child("bbbb", "b", "aaaa"));
        put(root, ".tmrw/backlog/3.md", &child("cccc", "c", "bbbb"));
        put(root, ".tmrw/backlog/4.md", &child("dddd", "d", "zzzz"));
        let kinds = check(root).into_iter().map(|p| p.kind).collect::<Vec<_>>();
        assert!(
            kinds.contains(&ProblemKind::NestedParent("bbbb".into())),
            "{kinds:?}"
        );
        assert!(
            kinds.contains(&ProblemKind::UnknownParent("zzzz".into())),
            "{kinds:?}"
        );
    }

    #[test]
    fn reports_each_kind_of_problem() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        put(
            root,
            ".tmrw/roadmap/m1.md",
            "---\nid: m1\ntitle: M\nhorizon: now\n---\n",
        );
        put(root, ".tmrw/backlog/1.md", &item("aaaa", "todo", "n", "m1"));
        put(root, ".tmrw/backlog/2.md", &item("aaaa", "todo", "n", "m1"));
        put(
            root,
            ".tmrw/backlog/3.md",
            &item("bbbb", "weird", "p", "m1"),
        );
        put(
            root,
            ".tmrw/backlog/4.md",
            &item("cccc", "todo", "q", "gone"),
        );
        put(root, ".tmrw/backlog/5.md", "no frontmatter");
        let kinds = check(root).into_iter().map(|p| p.kind).collect::<Vec<_>>();
        assert_eq!(kinds.len(), 5, "{kinds:?}");
        assert!(
            kinds
                .iter()
                .any(|k| matches!(k, ProblemKind::DuplicateId { .. }))
        );
        assert!(
            kinds
                .iter()
                .any(|k| matches!(k, ProblemKind::DuplicateRank { .. }))
        );
        assert!(kinds.contains(&ProblemKind::InvalidStatus("weird".into())));
        assert!(kinds.contains(&ProblemKind::UnknownMilestone("gone".into())));
        assert!(
            kinds
                .iter()
                .any(|k| matches!(k, ProblemKind::Unreadable(_)))
        );
    }
}
