//! `tmrw backlog check`: what is wrong in the files of `.tmrw/backlog` and `.tmrw/roadmap`.

use std::collections::HashMap;
use std::fmt;
use std::path::Path;

use crate::Error;

use super::item::Item;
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
    DuplicateRank {
        rank: String,
        other: String,
    },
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
            ProblemKind::DuplicateRank { rank, other } => {
                write!(f, "rank `{rank}` is also in {other}")
            }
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
        if let Some(id) = item.milestone.filter(|id| !milestones.contains(id)) {
            problem(ProblemKind::UnknownMilestone(id));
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
