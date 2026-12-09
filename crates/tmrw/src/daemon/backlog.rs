//! The tracked backlogs of the web: the items of `.tmrw/backlog` and the milestones of
//! `.tmrw/roadmap` of each project, read again at each request (the files are the truth).

use std::path::{Path, PathBuf};

use tmrw_web_types::{
    Backlog, BacklogAssignee, BacklogCriterion, BacklogHealth, BacklogHorizon, BacklogItem,
    BacklogLink, BacklogMilestone, BacklogPriority, BacklogStatus, BacklogVerdict, BacklogWip,
    ChartBy, ChartKind, FirstRunAt, ItemProof, ProjectView, ProposedSkill, SavedView, ViewChart,
    ViewGroup, ViewLayout, ViewSort,
};
use tmrw_work::{
    Effective, Health, Horizon, Item, LinkKind, Milestone, MilestonePatch, NewItem, Placement,
    Priority, Status, TrackedStore, Verdict,
};

/// Whether `root` is a linked worktree (its `.git` is a file): the session of an item runs in one,
/// and its copy of the backlog is the branch's, not the project's.
fn linked_worktree(root: &Path) -> bool {
    root.join(".git").is_file()
}

/// The project a session working in `cwd` belongs to: the folder holding `.tmrw/worktrees/` when
/// `cwd` is the worktree of an item, `cwd` itself otherwise.
pub(super) fn project_of(cwd: &Path) -> PathBuf {
    let parts: Vec<_> = cwd.components().collect();
    parts
        .windows(2)
        .position(|pair| pair[0].as_os_str() == ".tmrw" && pair[1].as_os_str() == "worktrees")
        .map_or_else(
            || cwd.to_path_buf(),
            |at| parts[..at].iter().collect::<PathBuf>(),
        )
}

/// The items the pilot delivered since `from` (seconds), newest first, read from its journal of
/// deliveries and the tracked backlog of their project.
pub(super) fn delivered(entries: Vec<(String, i64)>) -> Vec<tmrw_web_types::Delivered> {
    entries
        .into_iter()
        .filter_map(|(ticket, at)| {
            let (root, id) = super::pilot::tracked_item(&ticket)?;
            let item = TrackedStore::open(Path::new(root))
                .items()
                .ok()?
                .into_iter()
                .find(|item| item.id == id)?;
            Some(tmrw_web_types::Delivered {
                id: item.id,
                title: item.title,
                at,
                project: root.to_owned(),
                repaired: false,
                pr: item
                    .links
                    .iter()
                    .find(|link| link.kind == LinkKind::Pr)
                    .map(|link| link.url.clone()),
            })
        })
        .collect()
}

/// The backlogs of `roots`; a project with no tracked files, or unreadable ones, adds nothing, and a
/// worktree of a project is not a project. `parallel` gives the agents a project runs at once,
/// from which its limit of items in progress is deduced.
pub(super) fn read(roots: &[PathBuf], parallel: impl Fn(&Path) -> usize) -> Backlog {
    let mut backlog = Backlog::default();
    for root in roots.iter().filter(|root| !linked_worktree(root)) {
        let store = TrackedStore::open(root);
        let (Ok(items), Ok(milestones)) = (store.items(), store.milestones()) else {
            continue;
        };
        let project = root.display().to_string();
        if let Some(stage) = crate::first_run::stage(root) {
            backlog.first_run.push(FirstRunAt {
                project: project.clone(),
                stage: crate::first_run::web_stage(stage),
            });
        }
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
                    goal: milestone.goal.clone(),
                    start: milestone.start.clone(),
                    after: milestone.after.clone(),
                    health: milestone.health.map(web_health),
                    health_note: milestone.health_note.clone(),
                    forecast: None,
                }
            }));
        backlog.items.extend(
            items
                .iter()
                .map(|item| web_item(&store, item, &items, &project)),
        );
        if let (Ok(wip), Ok(board)) = (store.wip_limit(parallel(root)), store.board()) {
            backlog.wip.insert(
                project.clone(),
                BacklogWip {
                    limit: wip.limit,
                    inferred: wip.inferred,
                    lanes: board.lanes.map(web_group),
                },
            );
        }
        backlog
            .views
            .extend(
                store
                    .views()
                    .unwrap_or_default()
                    .into_iter()
                    .map(|view| ProjectView {
                        project: project.clone(),
                        slug: view.slug(),
                        view: web_view(view),
                    }),
            );
        backlog.skills.extend(
            crate::skills_proposed::proposed(root)
                .into_iter()
                .map(|skill| ProposedSkill {
                    project: project.clone(),
                    name: skill.name,
                    description: skill.description,
                }),
        );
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

fn web_health(health: Health) -> BacklogHealth {
    match health {
        Health::Green => BacklogHealth::Green,
        Health::Amber => BacklogHealth::Amber,
        Health::Red => BacklogHealth::Red,
    }
}

fn web_priority(priority: Priority) -> BacklogPriority {
    match priority {
        Priority::Urgent => BacklogPriority::Urgent,
        Priority::High => BacklogPriority::High,
        Priority::Normal => BacklogPriority::Normal,
        Priority::Low => BacklogPriority::Low,
    }
}

fn web_group(group: tmrw_work::ViewGroup) -> ViewGroup {
    match group {
        tmrw_work::ViewGroup::Status => ViewGroup::Status,
        tmrw_work::ViewGroup::Milestone => ViewGroup::Milestone,
        tmrw_work::ViewGroup::Lane => ViewGroup::Lane,
        tmrw_work::ViewGroup::Priority => ViewGroup::Priority,
        tmrw_work::ViewGroup::Label => ViewGroup::Label,
        tmrw_work::ViewGroup::None => ViewGroup::None,
    }
}

fn group(group: ViewGroup) -> tmrw_work::ViewGroup {
    match group {
        ViewGroup::Status => tmrw_work::ViewGroup::Status,
        ViewGroup::Milestone => tmrw_work::ViewGroup::Milestone,
        ViewGroup::Lane => tmrw_work::ViewGroup::Lane,
        ViewGroup::Priority => tmrw_work::ViewGroup::Priority,
        ViewGroup::Label => tmrw_work::ViewGroup::Label,
        ViewGroup::None => tmrw_work::ViewGroup::None,
    }
}

fn web_view(view: tmrw_work::SavedView) -> SavedView {
    SavedView {
        name: view.name,
        layout: match view.layout {
            tmrw_work::ViewLayout::List => ViewLayout::List,
            tmrw_work::ViewLayout::Board => ViewLayout::Board,
            tmrw_work::ViewLayout::Timeline => ViewLayout::Timeline,
        },
        filter: view.filter,
        group: web_group(view.group),
        sort: match view.sort {
            tmrw_work::ViewSort::Rank => ViewSort::Rank,
            tmrw_work::ViewSort::Priority => ViewSort::Priority,
            tmrw_work::ViewSort::Due => ViewSort::Due,
            tmrw_work::ViewSort::Updated => ViewSort::Updated,
        },
        chart: view.chart.map(|chart| ViewChart {
            kind: match chart.kind {
                tmrw_work::ChartKind::Burnup => ChartKind::Burnup,
                tmrw_work::ChartKind::Velocity => ChartKind::Velocity,
                tmrw_work::ChartKind::Cycle => ChartKind::Cycle,
                tmrw_work::ChartKind::Count => ChartKind::Count,
            },
            by: match chart.by {
                tmrw_work::ChartBy::Week => ChartBy::Week,
                tmrw_work::ChartBy::Status => ChartBy::Status,
                tmrw_work::ChartBy::Label => ChartBy::Label,
            },
        }),
    }
}

fn view(view: SavedView) -> tmrw_work::SavedView {
    tmrw_work::SavedView {
        name: view.name,
        layout: match view.layout {
            ViewLayout::List => tmrw_work::ViewLayout::List,
            ViewLayout::Board => tmrw_work::ViewLayout::Board,
            ViewLayout::Timeline => tmrw_work::ViewLayout::Timeline,
        },
        filter: view.filter,
        group: group(view.group),
        sort: match view.sort {
            ViewSort::Rank => tmrw_work::ViewSort::Rank,
            ViewSort::Priority => tmrw_work::ViewSort::Priority,
            ViewSort::Due => tmrw_work::ViewSort::Due,
            ViewSort::Updated => tmrw_work::ViewSort::Updated,
        },
        chart: view.chart.map(|chart| tmrw_work::Chart {
            kind: match chart.kind {
                ChartKind::Burnup => tmrw_work::ChartKind::Burnup,
                ChartKind::Velocity => tmrw_work::ChartKind::Velocity,
                ChartKind::Cycle => tmrw_work::ChartKind::Cycle,
                ChartKind::Count => tmrw_work::ChartKind::Count,
            },
            by: match chart.by {
                ChartBy::Week => tmrw_work::ChartBy::Week,
                ChartBy::Status => tmrw_work::ChartBy::Status,
                ChartBy::Label => tmrw_work::ChartBy::Label,
            },
        }),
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
fn web_item(store: &TrackedStore, item: &Item, items: &[Item], project: &str) -> BacklogItem {
    let effective = Effective::of(item, items, None);
    BacklogItem {
        after: item.after.clone(),
        parent: item.parent.clone(),
        priority: web_priority(effective.priority),
        estimate: effective.estimate.map(|estimate| estimate.to_string()),
        labels: item.labels.clone(),
        iteration: item.iteration.clone(),
        lane: item.lane.clone(),
        fields: item.fields.clone(),
        inferred: effective
            .inferred()
            .into_iter()
            .map(str::to_owned)
            .collect(),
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
        proof: proof_of(Path::new(project), &item.id),
        updated_at: updated_at(store, &item.id),
    }
}

/// The folder of the proof of the item `id` in the project `root`.
fn proof_folder(root: &Path, id: &str) -> PathBuf {
    root.join(".tmrw/proofs")
        .join(super::item_script::proof_name(Some(id)))
}

/// The captures and the sentence an item delivered with, if it left any.
fn proof_of(root: &Path, id: &str) -> Option<ItemProof> {
    let folder = proof_folder(root, id);
    let (before, after) = (
        folder.join("before.png").is_file(),
        folder.join("after.png").is_file(),
    );
    let result = std::fs::read_to_string(folder.join("result.md")).unwrap_or_default();
    let mut lines = result
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty());
    let link = result.split_whitespace().find_map(|word| {
        let word =
            word.trim_matches(|c: char| matches!(c, '(' | ')' | '<' | '>' | '*' | '`' | ','));
        (word.starts_with("http://") || word.starts_with("https://")).then(|| word.to_owned())
    });
    let summary = lines
        .by_ref()
        .filter(|line| !line.starts_with('#'))
        .map(|line| line.trim_start_matches(['-', '*', ' ']))
        .find(|line| !line.contains("://"))
        .map(str::to_owned);
    (before || after || link.is_some() || summary.is_some()).then_some(ItemProof {
        before,
        after,
        link,
        summary,
    })
}

/// The bytes of the capture `shot` (`before` or `after`) of the item `id` of `root`.
pub(super) fn proof_shot(root: &Path, id: &str, shot: &str) -> Option<Vec<u8>> {
    if !matches!(shot, "before" | "after") {
        return None;
    }
    std::fs::read(proof_folder(root, id).join(format!("{shot}.png"))).ok()
}

/// The items of the project at `root` that wait to be tried, each as a line: its title, what
/// changes, the link to test (or the preview) and the folder of the captures.
pub(crate) fn to_try(root: &Path) -> Vec<String> {
    let store = TrackedStore::open(root);
    let Ok(items) = store.items() else {
        return Vec::new();
    };
    items
        .iter()
        .filter(|item| item.status == Status::Test)
        .map(|item| {
            let proof = proof_of(root, &item.id);
            let preview = item
                .links
                .iter()
                .find(|link| link.kind == LinkKind::Preview)
                .map(|link| link.url.clone());
            let mut line = format!("✓ {}", item.title);
            if let Some(summary) = proof.as_ref().and_then(|p| p.summary.as_deref()) {
                line.push_str(&format!(": {summary}"));
            }
            for link in proof
                .as_ref()
                .and_then(|p| p.link.clone())
                .into_iter()
                .chain(preview)
            {
                line.push_str(&format!(" → {link}"));
            }
            if proof.is_some_and(|p| p.before || p.after) {
                let folder = proof_folder(root, &item.id);
                line.push_str(&format!(" (captures: {})", folder.display()));
            }
            line
        })
        .collect()
}

pub(super) fn keep_skill(root: &Path, name: &str) -> Result<(), String> {
    crate::skills_proposed::accept(root, name).map(drop)
}

pub(super) fn discard_skill(root: &Path, name: &str) -> Result<(), String> {
    crate::skills_proposed::reject(root, name)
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
        .filter(|root| !linked_worktree(root))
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

pub(super) fn set_fields(
    root: &Path,
    id: &str,
    set: &std::collections::BTreeMap<String, String>,
    unset: &[String],
) -> Result<(), tmrw_work::Error> {
    TrackedStore::open(root)
        .set_fields(id, set, unset)
        .map(drop)
}

pub(super) fn set_after(root: &Path, id: &str, after: &[String]) -> Result<(), tmrw_work::Error> {
    TrackedStore::open(root).set_after(id, after).map(drop)
}

pub(super) fn triage(
    root: &Path,
    id: &str,
    verdict: BacklogVerdict,
) -> Result<(), tmrw_work::Error> {
    let verdict = match verdict {
        BacklogVerdict::Accept => Verdict::Accept,
        BacklogVerdict::Later => Verdict::Later,
        BacklogVerdict::Reject => Verdict::Reject,
    };
    TrackedStore::open(root).triage(id, verdict).map(drop)
}

pub(super) fn merge(root: &Path, from: &str, into: &str) -> Result<(), tmrw_work::Error> {
    TrackedStore::open(root).merge_item(from, into).map(drop)
}

pub(super) fn set_milestone(
    root: &Path,
    id: &str,
    patch: &MilestonePatch,
) -> Result<(), tmrw_work::Error> {
    TrackedStore::open(root).set_milestone(id, patch).map(drop)
}

pub(super) fn save_view(root: &Path, saved: SavedView) -> Result<(), tmrw_work::Error> {
    TrackedStore::open(root).save_view(&view(saved)).map(drop)
}

pub(super) fn remove_view(root: &Path, slug: &str) -> Result<(), tmrw_work::Error> {
    TrackedStore::open(root).remove_view(slug)
}

pub(super) fn set_board(
    root: &Path,
    wip: Option<u32>,
    lanes: Option<ViewGroup>,
) -> Result<(), tmrw_work::Error> {
    let lanes = lanes.map(|lanes| match lanes {
        ViewGroup::None => None,
        lanes => Some(group(lanes)),
    });
    TrackedStore::open(root).set_board(wip, lanes)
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
    fn a_session_in_the_worktree_of_an_item_belongs_to_the_project() {
        let tree = Path::new("/w/p/.tmrw/worktrees/aaa1-x");
        assert_eq!(project_of(tree), Path::new("/w/p"));
        assert_eq!(project_of(Path::new("/w/p")), Path::new("/w/p"));
    }

    #[test]
    fn the_deliveries_of_the_pilot_come_with_the_title_and_the_pull_request_of_the_item() {
        let dir = tempfile::tempdir().unwrap();
        create(dir.path(), "export", None).unwrap();
        let store = TrackedStore::open(dir.path());
        let id = store.items().unwrap().remove(0).id;
        let ticket = format!("tracked:{}#item:{id}", dir.path().display());
        let found = delivered(vec![
            (ticket, 42),
            ("tracked:/gone#item:zzzz".to_owned(), 41),
        ]);
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].id.as_str(), found[0].at), (id.as_str(), 42));
        assert_eq!(found[0].title, "export");
        assert_eq!(found[0].pr, None);
    }

    #[test]
    fn the_worktree_of_an_item_is_not_a_project_of_the_backlog() {
        let dir = tempfile::tempdir().unwrap();
        let (root, tree) = (dir.path().join("p"), dir.path().join("p/.tmrw/worktrees/x"));
        for folder in [&root, &tree] {
            create(folder, "export", None).unwrap();
        }
        std::fs::write(tree.join(".git"), "gitdir: ../../../.git/worktrees/x\n").unwrap();
        let roots = [tree.clone(), root.clone()];
        assert_eq!(read(&roots, |_| 1).items.len(), 1);
        let id = TrackedStore::open(&root).items().unwrap().remove(0).id;
        assert_eq!(owner(&roots, &id), Some(root));
    }

    #[test]
    fn what_an_item_delivered_with_is_read_from_its_proof_folder_and_skills_wait_to_be_decided() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        create(root, "export", None).unwrap();
        let id = TrackedStore::open(root).items().unwrap().remove(0).id;
        set_status(root, &id, BacklogStatus::Test).unwrap();
        let proofs = proof_folder(root, &id);
        std::fs::create_dir_all(&proofs).unwrap();
        std::fs::write(proofs.join("after.png"), b"png").unwrap();
        std::fs::write(
            proofs.join("result.md"),
            "http://localhost:3000/list\nThe list shows an export button.\n",
        )
        .unwrap();
        let proof = proof_of(root, &id).unwrap();
        assert_eq!((proof.before, proof.after), (false, true));
        assert_eq!(proof.link.as_deref(), Some("http://localhost:3000/list"));
        assert_eq!(
            proof.summary.as_deref(),
            Some("The list shows an export button.")
        );
        assert_eq!(proof_shot(root, &id, "after").unwrap(), b"png");
        assert!(proof_shot(root, &id, "../x").is_none());
        assert!(to_try(root)[0].contains("export button"));

        let skill = root.join(".tmrw/skills-proposed/steps");
        std::fs::create_dir_all(&skill).unwrap();
        std::fs::write(
            skill.join("SKILL.md"),
            "---\nname: steps\ndescription: do it\n---\n",
        )
        .unwrap();
        assert_eq!(read(&[root.to_path_buf()], |_| 1).skills[0].name, "steps");
        keep_skill(root, "steps").unwrap();
        assert!(root.join(".tmrw/skills/steps/SKILL.md").is_file());
        assert!(read(&[root.to_path_buf()], |_| 1).skills.is_empty());
    }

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
            read(&[other.path().to_path_buf()], |_| 1).items[0].title,
            "ship it"
        );

        let backlog = read(&roots, |_| 1);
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
        assert_eq!(read(&roots, |_| 1).items.len(), 1);
        restore(&root, &one).unwrap();
        assert_eq!(read(&roots, |_| 1).items.len(), 2);

        let backlog = read(&roots, |_| 1);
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
