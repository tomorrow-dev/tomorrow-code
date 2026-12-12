//! What the engine writes into the tracked backlog of a project: the status of an item, its
//! criteria and their proofs, the link of its pull request. The writes of a beat go to the files
//! together, then into one commit on the default branch that holds nothing else, pushed at once:
//! never in the diff of the work of an agent.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use tmrw_work::{Criterion, Item, Link, LinkKind, Status, TrackedStore};

/// One change of an item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Change {
    /// The item moves to this status.
    Status(Status),
    /// The item goes back to `todo`, with why in its `why` field.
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
}

impl Change {
    fn label(&self) -> String {
        match self {
            Self::Status(status) => status.to_string(),
            Self::Abandoned(_) => "todo".to_owned(),
            Self::Blocked(_) => "blocked".to_owned(),
            Self::Undone(_) => "undone".to_owned(),
            Self::Link(_) => "link".to_owned(),
            Self::Criteria(_) => "criteria".to_owned(),
            Self::Proofs(_) => "proofs".to_owned(),
        }
    }

    fn apply(&self, item: &mut Item) {
        match self {
            Self::Status(status) => {
                item.status = *status;
                if *status != Status::Blocked {
                    unblock(item);
                }
            }
            Self::Abandoned(reason) => {
                if item.status != Status::Doing {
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

    /// Writes the queued changes, one commit per project. Returns the projects whose files
    /// could not be written or committed, with why.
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

/// Writes one change of item `id` at once, in its own commit.
pub(super) fn apply_now(root: &Path, id: &str, change: Change) -> Result<(), String> {
    write(root, &[(id.to_owned(), change)])
}

fn write(root: &Path, changes: &[(String, Change)]) -> Result<(), String> {
    let store = TrackedStore::open(root);
    let mut paths: Vec<PathBuf> = Vec::new();
    let mut summary: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    let mut error = None;
    for (id, change) in changes {
        let applied = store
            .update_item(id, |item| change.apply(item))
            .and_then(|_| store.path_of(id));
        match applied {
            Ok(path) => {
                if !paths.contains(&path) {
                    paths.push(path);
                }
                let labels = summary.entry(id).or_default();
                let label = change.label();
                if !labels.contains(&label) {
                    labels.push(label);
                }
            }
            Err(e) => error = Some(e.to_string()),
        }
    }
    if !paths.is_empty() {
        let lines: Vec<String> = summary
            .iter()
            .map(|(id, labels)| format!("{id}: {}", labels.join(", ")))
            .collect();
        let message = format!(
            "chore(backlog): update {}\n\n{}",
            summary.keys().copied().collect::<Vec<_>>().join(", "),
            lines.join("\n")
        );
        commit(root, &paths, &message)?;
    }
    error.map_or(Ok(()), Err)
}

fn git(root: &Path, args: &[&str]) -> Result<String, String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .map_err(|error| error.to_string())?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
    }
}

/// Commits `paths` alone on the default branch of the checkout `root` and pushes it.
fn commit(root: &Path, paths: &[PathBuf], message: &str) -> Result<(), String> {
    let branch = git(root, &["symbolic-ref", "--short", "HEAD"]).map_err(|_| {
        "the checkout is not on a branch: the backlog files changed but were not committed"
            .to_owned()
    })?;
    let default = git(
        root,
        &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"],
    )
    .ok()
    .and_then(|name| name.strip_prefix("origin/").map(str::to_owned))
    .unwrap_or_else(|| "main".to_owned());
    let remote = crate::projects::ready::has_origin(root);
    let default = if remote { default } else { branch.clone() };
    if branch != default {
        return Err(format!(
            "the checkout is on {branch}, not {default}: the backlog files changed but were not committed"
        ));
    }
    let files: Vec<String> = paths
        .iter()
        .map(|path| {
            path.strip_prefix(root)
                .unwrap_or(path)
                .display()
                .to_string()
        })
        .collect();
    let with_files = |head: &[&str]| -> Vec<String> {
        head.iter()
            .map(|word| (*word).to_owned())
            .chain(std::iter::once("--".to_owned()))
            .chain(files.iter().cloned())
            .collect()
    };
    let run = |args: Vec<String>| {
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        git(root, &args)
    };
    run(with_files(&["add"]))?;
    if run(with_files(&["diff", "--cached", "--quiet"])).is_ok() {
        return Ok(());
    }
    run(with_files(&["commit", "-q", "--only", "-m", message]))?;
    if !remote {
        return Ok(());
    }
    if git(root, &["push", "-q", "origin", "HEAD"]).is_err() {
        git(
            root,
            &["pull", "--rebase", "--autostash", "-q", "origin", &default],
        )?;
        git(root, &["push", "-q", "origin", "HEAD"])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tmrw_work::NewItem;

    fn run(dir: &Path, args: &[&str]) -> String {
        git(dir, args).unwrap_or_else(|why| panic!("git {args:?}: {why}"))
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
    fn the_changes_of_a_beat_make_one_commit_of_the_item_files_alone() {
        let dir = tempfile::tempdir().unwrap();
        let (work, id) = project(dir.path());
        std::fs::write(work.join("code.rs"), "fn main() {}\n").unwrap();
        run(&work, &["add", "code.rs"]);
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
        let before = run(&work, &["rev-list", "--count", "HEAD"]);

        assert!(transitions.flush().is_empty());

        let after = run(&work, &["rev-list", "--count", "HEAD"]);
        assert_eq!(
            after.parse::<u32>().unwrap(),
            before.parse::<u32>().unwrap() + 1
        );
        let files = run(&work, &["show", "--name-only", "--format=%s", "HEAD"]);
        assert!(files.starts_with("chore(backlog): update"), "{files}");
        assert!(
            files.contains(".tmrw/backlog/") && !files.contains("code.rs"),
            "{files}"
        );
        let item = TrackedStore::open(&work).items().unwrap().remove(0);
        assert_eq!(item.status, Status::Doing);
        assert_eq!(item.links[0].url, "https://github.com/me/app/pull/9");
        assert_eq!(
            run(&work, &["rev-parse", "HEAD"]),
            run(&work.join("../origin"), &["rev-parse", "main"]),
            "pushed"
        );
        assert!(
            run(&work, &["diff", "--cached", "--name-only"]).contains("code.rs"),
            "the staged work stays staged"
        );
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

    #[test]
    fn a_checkout_off_the_default_branch_is_written_but_not_committed() {
        let dir = tempfile::tempdir().unwrap();
        let (work, id) = project(dir.path());
        run(&work, &["checkout", "-q", "-b", "feature"]);
        let ticket = format!("tracked:{}#item:{id}", work.display());
        let mut transitions = Transitions::default();
        transitions.record(&ticket, Change::Status(Status::Doing));
        let failed = transitions.flush();
        assert_eq!(failed.len(), 1);
        assert!(failed[0].1.contains("not main"), "{failed:?}");
    }
}
