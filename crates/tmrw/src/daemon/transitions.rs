//! What the engine writes into the tracked backlog of a project: the status of an item, its
//! criteria and their proofs, the link of its pull request. The writes of a beat go to the files
//! together and stay in the working tree: no commit on the default branch for a change of state.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use tmrw_work::{Criterion, Item, Link, LinkKind, Status, TrackedStore};

/// One change of an item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Change {
    /// The item moves to this status.
    Status(Status),
    /// The item in progress or in test goes back to `todo`, with why in its `why` field.
    Abandoned(String),
    /// The item is put aside as blocked, with why in its `blocked` field: the supervisor cannot go on.
    Blocked(String),
    /// Its delivery was reverted: back to `todo`, with why in its `why` field.
    Undone(String),
    /// The link of its pull request.
    Link(String),
    /// The criteria the agent wrote, kept when the item has none yet.
    Criteria(Vec<String>),
    /// The proof (a command that passed) of the criteria, by their text.
    Proofs(Vec<(String, String)>),
    /// Dependencies (`name version`) a person accepted in a merge of the item.
    DecidedDependencies(Vec<String>),
}

impl Change {
    fn apply(&self, item: &mut Item) {
        match self {
            Self::Status(status) => {
                item.status = *status;
                if *status != Status::Blocked {
                    unblock(item);
                }
            }
            Self::Abandoned(reason) => {
                // In progress or to review: an item taken back from `test` that stayed there was
                // found again by the next audit, every beat, for ever.
                if !matches!(item.status, Status::Doing | Status::Test) {
                    return;
                }
                item.status = Status::Todo;
                unblock(item);
                item.fields.insert(WHY.to_owned(), reason.trim().to_owned());
            }
            Self::Undone(reason) => {
                item.status = Status::Todo;
                unblock(item);
                item.fields.insert(WHY.to_owned(), reason.trim().to_owned());
            }
            Self::Blocked(reason) => {
                unblock(item);
                item.status = Status::Blocked;
                item.fields
                    .insert(BLOCKED.to_owned(), reason.trim().to_owned());
            }
            Self::Link(url) => {
                if !item.links.iter().any(|link| link.url == *url) {
                    item.links.push(Link {
                        kind: LinkKind::Pr,
                        url: url.clone(),
                    });
                }
            }
            Self::Criteria(texts) => {
                if item.criteria.is_empty() {
                    item.criteria = texts
                        .iter()
                        .map(|text| Criterion {
                            text: text.clone(),
                            proof: None,
                        })
                        .collect();
                }
            }
            Self::Proofs(proofs) => {
                for criterion in &mut item.criteria {
                    if let Some((_, proof)) =
                        proofs.iter().find(|(text, _)| *text == criterion.text)
                    {
                        criterion.proof = Some(proof.clone());
                    }
                }
            }
            Self::DecidedDependencies(deps) => {
                for dep in deps {
                    item.sheet.decide_dependency(dep);
                }
            }
        }
    }
}

/// The field of an item that says why it is blocked, while it is.
pub(super) const BLOCKED: &str = "blocked";

/// The field of an item that says why it went back to `todo`, until it moves again.
pub(super) const WHY: &str = "why";

/// The lines older versions left in the body of an item to say why it stopped.
const STALE: [&str; 3] = ["Blocked: ", "Not delivered: ", "Undone: "];

/// Takes away why the item stopped: its fields, and the lines older versions left in its body.
fn unblock(item: &mut Item) {
    item.fields.remove(BLOCKED);
    item.fields.remove(WHY);
    let stale = |line: &str| STALE.iter().any(|prefix| line.starts_with(prefix));
    if item.body.lines().any(stale) {
        let kept: Vec<&str> = item.body.lines().filter(|line| !stale(line)).collect();
        let mut body = kept.join("\n").trim_end().to_owned();
        if !body.is_empty() {
            body.push('\n');
        }
        item.body = body;
    }
}

/// The changes waiting for the end of the beat.
#[derive(Default)]
pub(super) struct Transitions {
    pending: Vec<(PathBuf, String, Change)>,
}

impl Transitions {
    /// Queues `change` for the item `ticket` names; a ticket of another source changes nothing.
    pub(super) fn record(&mut self, ticket: &str, change: Change) {
        if let Some((root, id)) = super::pilot::tracked_item(ticket) {
            self.pending
                .push((PathBuf::from(root), id.to_owned(), change));
        }
    }

    /// Writes the queued changes, project by project. Returns the projects whose files
    /// could not be written, with why.
    pub(super) fn flush(&mut self) -> Vec<(PathBuf, String)> {
        let mut by_project: BTreeMap<PathBuf, Vec<(String, Change)>> = BTreeMap::new();
        for (root, id, change) in std::mem::take(&mut self.pending) {
            by_project.entry(root).or_default().push((id, change));
        }
        let mut failed = Vec::new();
        for (root, changes) in by_project {
            if let Err(why) = write(&root, &changes) {
                failed.push((root, why));
            }
        }
        failed
    }
}

/// Writes one change of item `id` at once.
pub(super) fn apply_now(root: &Path, id: &str, change: Change) -> Result<(), String> {
    write(root, &[(id.to_owned(), change)])
}

fn write(root: &Path, changes: &[(String, Change)]) -> Result<(), String> {
    let store = TrackedStore::open(root);
    let mut error = None;
    for (id, change) in changes {
        if let Err(e) = store.update_item(id, |item| change.apply(item)) {
            error = Some(e.to_string());
        }
    }
    error.map_or(Ok(()), Err)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tmrw_work::NewItem;

    fn run(dir: &Path, args: &[&str]) -> String {
        let output = std::process::Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "git {args:?}");
        String::from_utf8_lossy(&output.stdout).trim().to_owned()
    }

    /// A clone of a bare `origin` holding a tracked item, and the id of that item.
    fn project(dir: &Path) -> (PathBuf, String) {
        run(dir, &["init", "-q", "--bare", "-b", "main", "origin"]);
        run(dir, &["clone", "-q", "origin", "work"]);
        let work = dir.join("work");
        run(&work, &["config", "user.name", "t"]);
        run(&work, &["config", "user.email", "t@t"]);
        let item = TrackedStore::open(&work)
            .create_item(NewItem {
                title: "Add the login page".into(),
                status: Some(Status::Todo),
                ..NewItem::default()
            })
            .unwrap();
        run(&work, &["add", "."]);
        run(&work, &["commit", "-q", "-m", "start"]);
        run(&work, &["push", "-q", "origin", "HEAD:main"]);
        run(&work, &["remote", "set-head", "origin", "--auto"]);
        (work, item.id)
    }

    #[test]
    fn the_changes_of_a_beat_are_written_without_any_commit() {
        let dir = tempfile::tempdir().unwrap();
        let (work, id) = project(dir.path());
        let ticket = format!("tracked:{}#item:{id}", work.display());
        let mut transitions = Transitions::default();
        transitions.record(&ticket, Change::Status(Status::Doing));
        transitions.record(
            &ticket,
            Change::Link("https://github.com/me/app/pull/9".into()),
        );
        transitions.record(
            "backlog:/x/docs/backlog.md#fp:1",
            Change::Status(Status::Done),
        );
        let before = run(&work, &["rev-parse", "HEAD"]);

        assert!(transitions.flush().is_empty());

        assert_eq!(run(&work, &["rev-parse", "HEAD"]), before, "no commit");
        let item = TrackedStore::open(&work).items().unwrap().remove(0);
        assert_eq!(item.status, Status::Doing);
        assert_eq!(item.links[0].url, "https://github.com/me/app/pull/9");
    }

    #[test]
    fn an_abandoned_item_goes_back_to_todo_with_why_in_a_field() {
        let dir = tempfile::tempdir().unwrap();
        let (work, id) = project(dir.path());
        let ticket = format!("tracked:{}#item:{id}", work.display());
        let mut transitions = Transitions::default();
        transitions.record(&ticket, Change::Status(Status::Doing));
        transitions.record(&ticket, Change::Abandoned("attempts exhausted".into()));
        assert!(transitions.flush().is_empty());
        let item = TrackedStore::open(&work).items().unwrap().remove(0);
        assert_eq!(item.status, Status::Todo);
        assert_eq!(
            item.fields.get(WHY).map(String::as_str),
            Some("attempts exhausted")
        );
        assert!(!item.body.contains("Not delivered"), "{}", item.body);
    }

    #[test]
    fn an_item_to_review_taken_back_leaves_test() {
        let dir = tempfile::tempdir().unwrap();
        let (work, id) = project(dir.path());
        let ticket = format!("tracked:{}#item:{id}", work.display());
        let mut transitions = Transitions::default();
        transitions.record(&ticket, Change::Status(Status::Test));
        transitions.record(
            &ticket,
            Change::Abandoned("to review with no decision waiting for the person".into()),
        );
        assert!(transitions.flush().is_empty());
        let item = TrackedStore::open(&work).items().unwrap().remove(0);
        assert_eq!(item.status, Status::Todo);
    }

    #[test]
    fn a_done_item_is_never_abandoned() {
        let dir = tempfile::tempdir().unwrap();
        let (work, id) = project(dir.path());
        let ticket = format!("tracked:{}#item:{id}", work.display());
        let mut transitions = Transitions::default();
        transitions.record(&ticket, Change::Status(Status::Done));
        transitions.record(&ticket, Change::Abandoned("late".into()));
        assert!(transitions.flush().is_empty());
        let item = TrackedStore::open(&work).items().unwrap().remove(0);
        assert_eq!(item.status, Status::Done);
    }

    #[test]
    fn a_blocked_item_keeps_its_reason_in_its_body() {
        let dir = tempfile::tempdir().unwrap();
        let (work, id) = project(dir.path());
        let ticket = format!("tracked:{}#item:{id}", work.display());
        let mut transitions = Transitions::default();
        transitions.record(&ticket, Change::Blocked("needs a production key".into()));
        assert!(transitions.flush().is_empty());
        let item = TrackedStore::open(&work).items().unwrap().remove(0);
        assert_eq!(item.status, Status::Blocked);
        assert_eq!(
            item.fields.get(BLOCKED).map(String::as_str),
            Some("needs a production key")
        );
        assert!(!item.body.contains("Blocked:"), "{}", item.body);
    }

    #[test]
    fn a_new_status_takes_the_stale_block_away() {
        let mut item = Item::parse(
            "---\nid: k7m2\ntitle: T\nstatus: blocked\nrank: a0\nfield.blocked: old\n---\nGoal.\n\nBlocked: old\n",
        )
        .unwrap();
        Change::Status(Status::Doing).apply(&mut item);
        assert_eq!(item.status, Status::Doing);
        assert!(item.fields.is_empty());
        assert_eq!(item.body, "Goal.\n");
    }
}
