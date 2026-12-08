//! The tracked backlogs of the web: the items of `.tmrw/backlog` and the milestones of
//! `.tmrw/roadmap` of each project, read again at each request (the files are the truth).

use std::path::{Path, PathBuf};

use tmrw_web_types::{
    Backlog, BacklogAssignee, BacklogCriterion, BacklogHorizon, BacklogItem, BacklogLink,
    BacklogMilestone, BacklogStatus,
};
use tmrw_work::{Horizon, Item, LinkKind, Milestone, NewItem, Placement, Status, TrackedStore};

/// The backlogs of `roots`; a project with no tracked files, or unreadable ones, adds nothing.
pub(super) fn read(roots: &[PathBuf]) -> Backlog {
    let mut backlog = Backlog::default();
    for root in roots {
        let store = TrackedStore::open(root);
        let (Ok(items), Ok(milestones)) = (store.items(), store.milestones()) else {
            continue;
        };
        let project = root.display().to_string();
        backlog
            .milestones
            .extend(milestones.iter().map(|milestone| {
                let mine = items
                    .iter()
                    .filter(|item| item.milestone.as_deref() == Some(&milestone.id));
                let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
                BacklogMilestone {
                    id: milestone.id.clone(),
                    project: project.clone(),
                    title: milestone.title.clone(),
                    horizon: horizon(milestone),
                    appetite_days: milestone.appetite,
                    due: milestone.due.clone(),
                    done: count(
                        mine.clone()
                            .filter(|item| item.status == Status::Done)
                            .count(),
                    ),
                    total: count(mine.count()),
                }
            }));
        backlog
            .items
            .extend(items.iter().map(|item| web_item(&store, item, &project)));
    }
    backlog
}

/// The inverted dependencies of the backlogs of `roots`, each with its proposal.
pub(super) fn conflicts(
    roots: &[PathBuf],
    taken: impl Fn(&str) -> Option<i64>,
    now: i64,
) -> Vec<tmrw_web_types::SummaryConflict> {
    let mut found = Vec::new();
    for root in roots {
        let store = TrackedStore::open(root);
        let Ok(items) = store.items() else {
            continue;
        };
        if let Ok(milestones) = store.milestones() {
            let ticket = |id: &str| taken(&format!("tracked:{}#item:{id}", root.display()));
            found.extend(
                tmrw_work::AppetiteConflict::scan(&milestones, &items, ticket, now)
                    .into_iter()
                    .map(|conflict| tmrw_web_types::SummaryConflict {
                        project: root.display().to_string(),
                        proposal: conflict.proposal(),
                        item: conflict.milestone,
                        title: conflict.title,
                    }),
            );
        }
        found.extend(
            tmrw_work::PriorityConflict::scan(&items)
                .into_iter()
                .map(|conflict| tmrw_web_types::SummaryConflict {
                    project: root.display().to_string(),
                    proposal: conflict.proposal(),
                    item: conflict.item,
                    title: conflict.title,
                }),
        );
    }
    found
}

fn horizon(milestone: &Milestone) -> BacklogHorizon {
    match milestone.horizon {
        Horizon::Now => BacklogHorizon::Now,
        Horizon::Next => BacklogHorizon::Next,
        Horizon::Later => BacklogHorizon::Later,
    }
}

fn web_status(status: Status) -> BacklogStatus {
    match status {
        Status::Proposed => BacklogStatus::Proposed,
        Status::Todo => BacklogStatus::Todo,
        Status::Doing => BacklogStatus::Doing,
        Status::Test => BacklogStatus::Test,
        Status::Done => BacklogStatus::Done,
        Status::Blocked => BacklogStatus::Blocked,
    }
}

fn status(status: BacklogStatus) -> Status {
    match status {
        BacklogStatus::Proposed => Status::Proposed,
        BacklogStatus::Todo => Status::Todo,
        BacklogStatus::Doing => Status::Doing,
        BacklogStatus::Test => Status::Test,
        BacklogStatus::Done => Status::Done,
        BacklogStatus::Blocked => Status::Blocked,
    }
}

/// The person has the ball when an item waits for a try or for an unblocking.
fn web_item(store: &TrackedStore, item: &Item, project: &str) -> BacklogItem {
    BacklogItem {
        id: item.id.clone(),
        project: project.to_owned(),
        title: item.title.clone(),
        status: web_status(item.status),
        milestone: item.milestone.clone(),
        rank: item.rank.clone(),
        criteria: item
            .criteria
            .iter()
            .map(|criterion| BacklogCriterion {
                text: criterion.text.clone(),
                proof: criterion.proof.clone(),
            })
            .collect(),
        links: item
            .links
            .iter()
            .map(|link| BacklogLink {
                kind: match link.kind {
                    LinkKind::Pr => "pr",
                    LinkKind::Issue => "issue",
                    LinkKind::Preview => "preview",
                }
                .to_owned(),
                url: link.url.clone(),
            })
            .collect(),
        assignee: match item.status {
            Status::Test | Status::Blocked => BacklogAssignee::You,
            _ => BacklogAssignee::Agent,
        },
        updated_at: updated_at(store, &item.id),
    }
}

/// The mtime of the file of item `id`, in Unix seconds; 0 when it cannot be read.
fn updated_at(store: &TrackedStore, id: &str) -> i64 {
    store
        .path_of(id)
        .ok()
        .and_then(|path| std::fs::metadata(path).ok()?.modified().ok())
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0))
}

pub(super) fn create(
    project: &Path,
    title: &str,
    milestone: Option<String>,
) -> Result<(), tmrw_work::Error> {
    TrackedStore::open(project)
        .create_item(NewItem {
            title: title.to_owned(),
            milestone: milestone.filter(|id| !id.trim().is_empty()),
            ..NewItem::default()
        })
        .map(drop)
}

/// Writes the roadmap the repository of `project` gives, or the goal told by the person when it
/// gives nothing; the question to answer when there is neither.
pub(super) fn propose(project: &Path, goal: Option<&str>) -> Result<(), String> {
    let mut proposal = tmrw_work::Proposal::scan(project, tmrw_work::open_issues(project));
    if proposal.is_empty() {
        let Some(goal) = goal.map(str::trim).filter(|goal| !goal.is_empty()) else {
            return Err(tmrw_work::Proposal::QUESTION.to_owned());
        };
        proposal = tmrw_work::Proposal::goal(goal);
    }
    TrackedStore::open(project)
        .propose(&proposal)
        .map(drop)
        .map_err(|e| e.to_string())
}

/// The project among `roots` whose backlog has the item `id`.
pub(super) fn owner(roots: &[PathBuf], id: &str) -> Option<PathBuf> {
    roots
        .iter()
        .find(|root| {
            TrackedStore::open(root)
                .items()
                .is_ok_and(|items| items.iter().any(|item| item.id == id))
        })
        .cloned()
}

pub(super) fn set_status(root: &Path, id: &str, to: BacklogStatus) -> Result<(), tmrw_work::Error> {
    TrackedStore::open(root)
        .set_status(id, status(to))
        .map(drop)
}

pub(super) fn remove(root: &Path, id: &str) -> Result<(), tmrw_work::Error> {
    TrackedStore::open(root).remove_item(id).map(drop)
}

pub(super) fn restore(root: &Path, id: &str) -> Result<(), tmrw_work::Error> {
    TrackedStore::open(root).restore_item(id).map(drop)
}

pub(super) fn rename(root: &Path, id: &str, title: &str) -> Result<(), tmrw_work::Error> {
    TrackedStore::open(root)
        .update_item(id, |item| item.title = title.to_owned())
        .map(drop)
}

pub(super) fn place(
    root: &Path,
    id: &str,
    before: Option<&str>,
    after: Option<&str>,
) -> Result<(), tmrw_work::Error> {
    let placement = match (before, after) {
        (Some(target), _) => Placement::Before(target),
        (None, Some(target)) => Placement::After(target),
        (None, None) => return Ok(()),
    };
    TrackedStore::open(root).move_item(id, placement).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_backlog_of_a_project_is_read_from_its_files_and_changed_through_the_store() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        std::fs::create_dir_all(root.join(".tmrw/roadmap")).unwrap();
        std::fs::write(
            root.join(".tmrw/roadmap/v1.md"),
            "---\nid: v1\ntitle: First\nhorizon: now\n---\n",
        )
        .unwrap();
        create(&root, "one", Some("v1".into())).unwrap();
        create(&root, "two", None).unwrap();
        let roots = [root.clone(), dir.path().join("elsewhere")];
        let other = tempfile::tempdir().unwrap();
        assert_eq!(
            propose(other.path(), None).unwrap_err(),
            tmrw_work::Proposal::QUESTION
        );
        propose(other.path(), Some("ship it")).unwrap();
        assert_eq!(
            read(&[other.path().to_path_buf()]).items[0].title,
            "ship it"
        );

        let backlog = read(&roots);
        assert_eq!(backlog.items.len(), 2);
        assert_eq!(backlog.items[0].title, "one");
        assert_eq!(backlog.items[0].project, root.display().to_string());
        assert_eq!(backlog.items[0].status, BacklogStatus::Proposed);
        assert_eq!(backlog.milestones.len(), 1);
        assert_eq!(
            (backlog.milestones[0].done, backlog.milestones[0].total),
            (0, 1)
        );

        let (one, two) = (backlog.items[0].id.clone(), backlog.items[1].id.clone());
        assert_eq!(owner(&roots, &two), Some(root.clone()));
        set_status(&root, &one, BacklogStatus::Done).unwrap();
        set_status(&root, &two, BacklogStatus::Test).unwrap();
        place(&root, &two, Some(&one), None).unwrap();
        rename(&root, &one, "uno").unwrap();
        remove(&root, &one).unwrap();
        assert_eq!(read(&roots).items.len(), 1);
        restore(&root, &one).unwrap();
        assert_eq!(read(&roots).items.len(), 2);

        let backlog = read(&roots);
        assert_eq!(backlog.items[0].id, two);
        assert_eq!(backlog.items[0].assignee, BacklogAssignee::You);
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        assert!((now - backlog.items[0].updated_at).abs() < 60);
        assert_eq!(backlog.milestones[0].done, 1);
    }
}
