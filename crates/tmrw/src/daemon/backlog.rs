//! The tracked backlogs of the web: the items of `.tmrw/backlog` and the milestones of
//! `.tmrw/roadmap` of each project, read again at each request (the files are the truth).

use std::path::{Path, PathBuf};

use tmrw_web_types::{
    Backlog, BacklogAssignee, BacklogCriterion, BacklogDecision, BacklogHealth, BacklogHorizon,
    BacklogItem, BacklogLink, BacklogMilestone, BacklogPriority, BacklogSheet, BacklogSkillUse,
    BacklogStatus, BacklogStep, BacklogSubtask, BacklogVerdict, BacklogWip, ChartBy, ChartKind,
    FirstRunAt, ItemProof, ProjectView, ProposedSkill, SavedView, ViewChart, ViewGroup, ViewLayout,
    ViewSort,
};
use tmrw_work::flow::{self, DAY, WEEK};
use tmrw_work::{
    Decision, Effective, Health, Horizon, Item, LinkKind, Milestone, MilestonePatch, NewItem,
    Placement, Priority, Progress, Sheet, SkillUse, Status, Subtask, TicketProgress, TrackedStore,
    Verdict,
};

use super::productivity::Flow;

/// Whether `root` is a linked worktree (its `.git` is a file): the session of an item runs in one,
/// and its copy of the backlog is the branch's, not the project's.
fn linked_worktree(root: &Path) -> bool {
    root.join(".git").is_file()
}

/// The project a session working in `cwd` belongs to: the folder holding `.tmrw/worktrees/` or
/// `.claude/worktrees/` when `cwd` is a worktree under it, the main checkout when `cwd` is a linked
/// git worktree elsewhere or under the worktrees of a project in the data of tmrw (even once
/// removed), `cwd` itself otherwise. A worktree is never a project.
pub(super) fn project_of(cwd: &Path) -> PathBuf {
    let parts: Vec<_> = cwd.components().collect();
    if let Some(at) = parts.windows(2).position(|pair| {
        matches!(pair[0].as_os_str().to_str(), Some(".tmrw" | ".claude"))
            && pair[1].as_os_str() == "worktrees"
    }) {
        return parts[..at].iter().collect();
    }
    owner_of_agent_worktree(cwd)
        .or_else(|| main_checkout(cwd))
        .unwrap_or_else(|| cwd.to_path_buf())
}

/// The project of the registry whose worktrees (`tmrw_worktree::home`) hold `cwd`: found by the
/// path alone, so a session whose worktree is gone still belongs to its project.
fn owner_of_agent_worktree(cwd: &Path) -> Option<PathBuf> {
    let dirs = tmrw_config::Dirs::from_env().ok()?;
    let data = dirs.data();
    if !cwd.starts_with(data.join("worktrees")) {
        return None;
    }
    let roots = super::projects::ProjectList::new(data).paths();
    owner_among(data, &roots, cwd)
}

/// The root among `roots` whose worktrees under `data` hold `cwd`.
fn owner_among(data: &Path, roots: &[String], cwd: &Path) -> Option<PathBuf> {
    roots
        .iter()
        .map(PathBuf::from)
        .find(|root| cwd.starts_with(tmrw_worktree::home_in(data, root)))
}

/// The main checkout of the linked worktree that holds `cwd` (its `.git` is a file naming its git
/// folder): the worktrees live in the data of tmrw, out of their project.
fn main_checkout(cwd: &Path) -> Option<PathBuf> {
    let root = cwd.ancestors().find(|dir| dir.join(".git").exists())?;
    let pointer = std::fs::read_to_string(root.join(".git")).ok()?;
    let gitdir = root.join(pointer.strip_prefix("gitdir:")?.trim());
    let common = std::fs::read_to_string(gitdir.join("commondir")).ok()?;
    let common = gitdir.join(common.trim()).canonicalize().ok()?;
    Some(common.parent()?.to_path_buf())
}

/// The items the pilot delivered since `from` (seconds), newest first, read from its journal of
/// deliveries and the tracked backlog of their project.
pub(super) fn delivered(entries: Vec<(String, i64)>) -> Vec<tmrw_web_types::Delivered> {
    items_of(entries, |_| true)
}

/// The items of the tracked backlogs still done that went to done since `from` (seconds), by the
/// pilot or by hand, at the time `journal` saw it: what the review counts as delivered.
pub(super) fn done_since(journal: &Flow, from: i64) -> Vec<tmrw_web_types::Delivered> {
    items_of(
        journal
            .deliveries
            .iter()
            .filter(|delivery| delivery.delivered >= from)
            .map(|delivery| (delivery.item.clone(), delivery.delivered))
            .collect(),
        |item| item.status == Status::Done,
    )
}

/// The items of the tickets of `entries` that `keep` holds, with their time.
fn items_of(
    entries: Vec<(String, i64)>,
    keep: impl Fn(&Item) -> bool,
) -> Vec<tmrw_web_types::Delivered> {
    entries
        .into_iter()
        .filter_map(|(ticket, at)| {
            let (root, id) = super::pilot::tracked_item(&ticket)?;
            let item = TrackedStore::open(Path::new(root))
                .items()
                .ok()?
                .into_iter()
                .find(|item| item.id == id && keep(item))?;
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
/// The tracked backlogs of `roots`, each item done with the day `journal` saw it delivered, and
/// with its steps from the task graph of the journal at `graph`.
pub(super) fn read(
    roots: &[PathBuf],
    journal: &Flow,
    graph: &Path,
    parallel: impl Fn(&Path) -> usize,
) -> Backlog {
    let mut steps = tmrw_store::ticket_steps(graph).unwrap_or_default();
    let mut batches = tmrw_store::ticket_batches(graph).unwrap_or_default();
    let ledger = tmrw_store::MissionLedger::open(graph).ok();
    let spending = tmrw_store::Journal::open(graph).ok();
    let done_at: std::collections::BTreeMap<&str, i64> = journal
        .deliveries
        .iter()
        .map(|delivery| (delivery.item.as_str(), delivery.delivered))
        .collect();
    let mut backlog = Backlog::default();
    for root in roots.iter().filter(|root| !linked_worktree(root)) {
        let store = TrackedStore::open(root);
        // A project whose tickets live in a backlog file and which tracks nothing yet shows the
        // same items as the home: the file is read once into `.tmrw/backlog`, never written.
        if store.items().is_ok_and(|items| items.is_empty())
            && let Some(snapshot) = super::backlog_of(root).and_then(|mut file| file.read().ok())
        {
            let _ = store.import(&snapshot);
        }
        let (Ok(items), Ok(milestones)) = (store.items(), store.milestones()) else {
            continue;
        };
        let project = root.display().to_string();
        let spent = spending
            .as_ref()
            .zip(super::source_id(root))
            .and_then(|(journal, source)| journal.tickets_spent_micro_usd(&source).ok())
            .unwrap_or_default();
        // The tokens the journal counted for each ticket recalibrate its weight once delivered.
        let real: std::collections::BTreeMap<&str, Option<u64>> = items
            .iter()
            .map(|item| {
                let tokens: i64 = steps
                    .get(&ticket(root, &item.id))
                    .map_or(0, |steps| steps.iter().map(|step| step.tokens).sum());
                (
                    item.id.as_str(),
                    u64::try_from(tokens).ok().filter(|&t| t > 0),
                )
            })
            .collect();
        let weighed = |item: &Item| {
            TicketProgress::proven_at(item, real.get(item.id.as_str()).copied().flatten())
        };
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
                let done = count(
                    mine.clone()
                        .filter(|item| item.status == Status::Done)
                        .count(),
                );
                let tickets: Vec<TicketProgress> = mine.clone().map(weighed).collect();
                let total = count(mine.count());
                // « On track » needs a date to be on track for: without one, only a finished
                // milestone or a trouble (stalled, blocked, over its appetite) is told.
                let health = milestone.health.filter(|health| {
                    *health != Health::Green || milestone.due.is_some() || done == total
                });
                BacklogMilestone {
                    id: milestone.id.clone(),
                    project: project.clone(),
                    title: milestone.title.clone(),
                    horizon: horizon(milestone),
                    appetite_days: milestone.appetite,
                    due: milestone.due.clone(),
                    done,
                    total,
                    goal: milestone.goal.clone(),
                    start: milestone.start.clone(),
                    after: milestone.after.clone(),
                    health: health.map(web_health),
                    health_note: milestone.health_note.clone(),
                    forecast: None,
                    progress: (!tickets.is_empty()).then(|| web_progress(&tickets)),
                }
            }));
        backlog.items.extend(items.iter().map(|item| {
            let done = (item.status == Status::Done)
                .then(|| done_at.get(ticket(root, &item.id).as_str()).copied())
                .flatten();
            let steps = steps.remove(&ticket(root, &item.id)).unwrap_or_default();
            let checking = super::review::merges_checking(graph, &steps);
            let mut web = web_item(&store, item, &items, &project, done, steps, &checking);
            web.spent_micro_usd = spent
                .get(&format!("item:{}", item.id))
                .copied()
                .unwrap_or(0);
            web.batch = batches
                .remove(&ticket(root, &item.id))
                .unwrap_or_default()
                .iter()
                .filter_map(|other| other.rsplit_once("#item:").map(|(_, id)| id.to_owned()))
                .collect();
            if let Some(ledger) = &ledger {
                prove_live(&mut web.criteria, ledger, &ticket(root, &item.id));
            }
            web
        }));
        let tickets: Vec<TicketProgress> = items.iter().map(weighed).collect();
        if !tickets.is_empty() {
            backlog
                .progress
                .insert(project.clone(), web_progress(&tickets));
        }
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
                    origin_title: skill.origin.as_deref().and_then(|id| {
                        items
                            .iter()
                            .find(|item| item.id == id)
                            .map(|item| item.title.clone())
                    }),
                    origin: skill.origin,
                    name: skill.name,
                    description: skill.description,
                }),
        );
    }
    backlog
}

/// What a criterion proven in the background shows until a proof is written (ADR 0023).
const LIVE_PROOF: &str = "live";

/// Marks the criteria not proven yet that the background proofs of `mission` see pass, so the
/// card turns them green as the agent works: the ledger write moves the pilot's stamp, which tells
/// the pages to read the backlog again.
fn prove_live(
    criteria: &mut [BacklogCriterion],
    ledger: &tmrw_store::MissionLedger,
    mission: &str,
) {
    let Ok(proven) = ledger.criteria(mission) else {
        return;
    };
    for criterion in criteria.iter_mut().filter(|c| c.proof.is_none()) {
        if proven.iter().any(|p| p.passes && p.text == criterion.text) {
            criterion.proof = Some(LIVE_PROOF.to_owned());
        }
    }
}

/// The ticket the journal of the pilot keeps for the item `id` of the project `root`.
pub(super) fn ticket(root: &Path, id: &str) -> String {
    format!("tracked:{}#item:{id}", root.display())
}

/// What the journal says of the items `mine`: the deliveries and their times.
fn delivered_of(root: &Path, mine: &[&Item], journal: &Flow) -> Vec<flow::Delivery> {
    journal
        .deliveries
        .iter()
        .filter(|delivery| {
            mine.iter()
                .any(|item| delivery.item == ticket(root, &item.id))
        })
        .cloned()
        .collect()
}

fn times(deliveries: &[flow::Delivery]) -> Vec<i64> {
    deliveries
        .iter()
        .map(|delivery| delivery.delivered)
        .collect()
}

/// The health of each milestone of the project `root` that has items, read from its files and the
/// journal: the velocity of the milestone when it has three deliveries in the window, the
/// project's otherwise.
pub(super) fn judge(root: &Path, journal: &Flow, now: i64) -> Vec<(Milestone, flow::Verdict)> {
    let store = TrackedStore::open(root);
    let (Ok(items), Ok(milestones)) = (store.items(), store.milestones()) else {
        return Vec::new();
    };
    let everyone: Vec<&Item> = items.iter().collect();
    let project = times(&delivered_of(root, &everyone, journal));
    let mut judged = Vec::new();
    for milestone in milestones {
        let mine: Vec<&Item> = items
            .iter()
            .filter(|item| item.milestone.as_deref() == Some(&milestone.id))
            .collect();
        if mine.is_empty() {
            continue;
        }
        let own = times(&delivered_of(root, &mine, journal));
        let recent = |times: &[i64], span: i64| times.iter().filter(|at| **at > now - span).count();
        let used = if recent(&own, 4 * WEEK) >= 3 {
            &own
        } else {
            &project
        };
        let started = mine
            .iter()
            .filter_map(|item| journal.started(&ticket(root, &item.id)))
            .min();
        let due = milestone.due.as_deref().and_then(flow::parse_day);
        let length = due.map_or(0, |due| {
            let start = started
                .or_else(|| milestone.appetite.map(|days| due - i64::from(days) * DAY))
                .unwrap_or(due - 4 * WEEK);
            (due - start).max(WEEK)
        });
        let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        let blocked_for = mine
            .iter()
            .filter(|item| item.status == Status::Blocked)
            .map(|item| now - updated_at(&store, &item.id))
            .max();
        let remaining = mine.iter().any(|item| item.status != Status::Done);
        let gauge = flow::Gauge {
            now,
            due,
            length,
            done: count(
                mine.iter()
                    .filter(|item| item.status == Status::Done)
                    .count(),
            ),
            total: count(mine.len()),
            velocity: flow::velocity(used, now),
            stalled: remaining
                && journal.since.is_some_and(|since| since <= now - 2 * WEEK)
                && recent(used, 2 * WEEK) == 0,
            blocked_for,
            over_appetite: !tmrw_work::AppetiteConflict::scan(
                std::slice::from_ref(&milestone),
                &items,
                |id| journal.started(&ticket(root, id)),
                now,
            )
            .is_empty(),
        };
        judged.push((milestone, gauge.verdict()));
    }
    judged
}

/// The pilot writes the health of the milestones of `roots` and its two lines into their files;
/// only a change touches a file. The ids of the milestones written.
pub(super) fn write_health(roots: &[PathBuf], journal: &Flow, now: i64) -> Vec<String> {
    let mut written = Vec::new();
    for root in roots.iter().filter(|root| !linked_worktree(root)) {
        let store = TrackedStore::open(root);
        for (milestone, verdict) in judge(root, journal, now) {
            let said = (milestone.health, milestone.health_note.as_deref());
            if said == (Some(verdict.health), Some(verdict.note.as_str())) {
                continue;
            }
            if store
                .set_health(&milestone.id, verdict.health, &verdict.note)
                .is_ok()
            {
                written.push(milestone.id);
            }
        }
    }
    written
}

/// The health of the milestones of `roots`, as the evening summary tells it.
pub(super) fn health_of(
    roots: &[PathBuf],
    journal: &Flow,
    now: i64,
) -> Vec<tmrw_web_types::SummaryMilestone> {
    roots
        .iter()
        .filter(|root| !linked_worktree(root))
        .flat_map(|root| {
            judge(root, journal, now)
                .into_iter()
                .map(|(milestone, verdict)| tmrw_web_types::SummaryMilestone {
                    project: root.display().to_string(),
                    id: milestone.id,
                    title: milestone.title,
                    health: web_health(verdict.health),
                    note: verdict.note,
                })
        })
        .collect()
}

/// The items of `items` that `filter` keeps: `milestone:<id>` and `status:<state>` (`jalon:` and
/// `état:` too), separated by spaces, commas for several values; any other word keeps everything.
fn filtered<'a>(items: &'a [Item], filter: &str) -> Vec<&'a Item> {
    let mut mine: Vec<&Item> = items.iter().collect();
    for word in filter.split_whitespace() {
        let Some((key, values)) = word.split_once(':') else {
            continue;
        };
        match key {
            "milestone" | "jalon" => mine.retain(|item| {
                values
                    .split(',')
                    .any(|value| item.milestone.as_deref() == Some(value))
            }),
            "status" | "état" | "etat" => {
                mine.retain(|item| values.split(',').any(|value| item.status.as_str() == value));
            }
            _ => {}
        }
    }
    mine
}

/// The flow of the items of the project `root` that `filter` keeps.
pub(super) fn metrics(
    root: &Path,
    filter: &str,
    journal: &Flow,
    now: i64,
) -> Option<tmrw_web_types::BacklogMetrics> {
    let items = TrackedStore::open(root).items().ok()?;
    let mine = filtered(&items, filter);
    let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
    let delivered = delivered_of(root, &mine, journal);
    let at = times(&delivered);
    let done = count(
        mine.iter()
            .filter(|item| item.status == Status::Done)
            .count(),
    );
    let total = count(mine.len());
    let per_week = flow::velocity(&at, now);
    let cycle = flow::cycle(&delivered, now);
    let secs = |secs: i64| u32::try_from(secs.max(0)).unwrap_or(u32::MAX);
    Some(tmrw_web_types::BacklogMetrics {
        done,
        total,
        burnup: flow::burnup(done, total, &at, now, 30)
            .into_iter()
            .map(|point| tmrw_web_types::BurnupPoint {
                day: flow::iso_day(point.day * DAY),
                done: point.done,
                total: point.total,
            })
            .collect(),
        velocity: (0..8)
            .rev()
            .map(|back| {
                let (from, to) = (now - (back + 1) * WEEK, now - back * WEEK);
                tmrw_web_types::WeekDelivered {
                    week: flow::iso_day(from),
                    done: count(at.iter().filter(|t| **t > from && **t <= to).count()),
                }
            })
            .collect(),
        per_week,
        cycle_median_secs: cycle.map(|c| secs(c.median_secs)),
        cycle_p85_secs: cycle.map(|c| secs(c.p85_secs)),
        forecast: flow::forecast(now, total.saturating_sub(done), per_week).map(flow::iso_day),
        by_status: Status::ALL
            .into_iter()
            .map(|state| tmrw_web_types::StatusCount {
                status: web_status(state),
                count: count(mine.iter().filter(|item| item.status == state).count()),
            })
            .filter(|row| row.count > 0)
            .collect(),
    })
}

/// One line of blocks, from the lowest to the highest of `values`.
fn spark(values: &[u32]) -> String {
    const BLOCKS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
    let top = values.iter().copied().max().unwrap_or(0).max(1);
    values
        .iter()
        .map(|value| BLOCKS[(*value as usize * (BLOCKS.len() - 1)).div_ceil(top as usize)])
        .collect()
}

/// The health of the milestones of the project `root` as text, for the terminal: a dot with the
/// word, the two lines, the curves as blocks and the figures. `only` names one milestone.
pub(crate) fn health_text(root: &Path, data: &Path, only: Option<&str>, now: i64) -> String {
    let journal = super::productivity::Productivity::new(data).flow();
    let mut out = Vec::new();
    for (milestone, verdict) in judge(root, &journal, now) {
        if only.is_some_and(|name| name != milestone.id && name != milestone.title) {
            continue;
        }
        let word = match verdict.health {
            Health::Green => "vert",
            Health::Amber => "ambre",
            Health::Red => "rouge",
        };
        out.push(format!("● {} ({word})", milestone.title));
        out.extend(verdict.note.lines().map(|line| format!("  {line}")));
        let Some(figures) = metrics(root, &format!("milestone:{}", milestone.id), &journal, now)
        else {
            continue;
        };
        let done: Vec<u32> = figures.burnup.iter().map(|point| point.done).collect();
        let weeks: Vec<u32> = figures.velocity.iter().map(|week| week.done).collect();
        out.push(format!("  fini sur 30 j  {}", spark(&done)));
        out.push(format!(
            "  par semaine    {}  {:.1} en moyenne",
            spark(&weeks),
            figures.per_week
        ));
        if let (Some(median), Some(p85)) = (figures.cycle_median_secs, figures.cycle_p85_secs) {
            let days = |secs: u32| f64::from(secs) / 86_400.0;
            out.push(format!(
                "  délai : {:.1} j en médiane, {:.1} j dans 85 % des cas",
                days(median),
                days(p85)
            ));
        }
    }
    if out.is_empty() {
        "Aucun jalon avec des éléments.".to_owned()
    } else {
        out.join("\n")
    }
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
            tmrw_work::ViewLayout::Graph => ViewLayout::Graph,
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
            ViewLayout::Graph => tmrw_work::ViewLayout::Graph,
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
        Status::Framing => BacklogStatus::Framing,
        Status::Ready => BacklogStatus::Ready,
        Status::Todo => BacklogStatus::Todo,
        Status::Doing => BacklogStatus::Doing,
        Status::Test => BacklogStatus::Test,
        Status::Done => BacklogStatus::Done,
        Status::Blocked => BacklogStatus::Blocked,
    }
}

pub(super) fn status(status: BacklogStatus) -> Status {
    match status {
        BacklogStatus::Proposed => Status::Proposed,
        BacklogStatus::Framing => Status::Framing,
        BacklogStatus::Ready => Status::Ready,
        BacklogStatus::Todo => Status::Todo,
        BacklogStatus::Doing => Status::Doing,
        BacklogStatus::Test => Status::Test,
        BacklogStatus::Done => Status::Done,
        BacklogStatus::Blocked => Status::Blocked,
    }
}

fn web_sheet(sheet: &Sheet) -> BacklogSheet {
    BacklogSheet {
        goal: sheet.goal.clone(),
        out_of_scope: sheet.out_of_scope.clone(),
        assumptions: sheet.assumptions.clone(),
        verify: sheet.verify.clone(),
        subtasks: sheet
            .subtasks
            .iter()
            .map(|subtask| BacklogSubtask {
                title: subtask.title.clone(),
                after: subtask.after.clone(),
            })
            .collect(),
        decisions: sheet
            .decisions
            .iter()
            .map(|decision| BacklogDecision {
                question: decision.question.clone(),
                options: decision.options.clone(),
                recommended: decision.recommended.clone(),
                reversible: decision.reversible,
                why: decision.why.clone(),
                answer: decision.answer.clone(),
                due_at: decision.due_at,
            })
            .collect(),
        review: sheet.review,
        review_reason: sheet.review_reason.clone(),
        budget_tokens: sheet.budget_tokens,
        skills_used: sheet
            .skills_used
            .iter()
            .map(|skill| BacklogSkillUse {
                name: skill.name.clone(),
                tokens: skill.tokens,
            })
            .collect(),
        framed_subtasks: sheet.framed_subtasks,
        framed_goal: sheet.framed_goal.clone(),
    }
}

fn sheet(sheet: BacklogSheet) -> Sheet {
    Sheet {
        goal: sheet.goal,
        out_of_scope: sheet.out_of_scope,
        assumptions: sheet.assumptions,
        verify: sheet.verify,
        subtasks: sheet
            .subtasks
            .into_iter()
            .map(|subtask| Subtask {
                title: subtask.title,
                after: subtask.after,
            })
            .collect(),
        decisions: sheet
            .decisions
            .into_iter()
            .map(|decision| Decision {
                question: decision.question,
                options: decision.options,
                recommended: decision.recommended,
                reversible: decision.reversible,
                why: decision.why,
                answer: decision.answer,
                due_at: decision.due_at,
                asked_by: None,
            })
            .collect(),
        review: sheet.review,
        review_reason: sheet.review_reason,
        budget_tokens: sheet.budget_tokens,
        skills_used: sheet
            .skills_used
            .into_iter()
            .map(|skill| SkillUse {
                name: skill.name,
                tokens: skill.tokens,
            })
            .collect(),
        framed_subtasks: sheet.framed_subtasks,
        framed_goal: sheet.framed_goal,
        planned_goal: None,
        decided_dependencies: Vec::new(),
    }
}

/// The progress of `tickets` in whole percents.
fn web_progress(tickets: &[TicketProgress]) -> tmrw_web_types::BacklogProgress {
    let progress = Progress::of(tickets);
    tmrw_web_types::BacklogProgress {
        value: percent(progress.value),
        low: percent(progress.low),
        high: percent(progress.high),
        framed: percent(progress.framed),
    }
}

/// A ratio between 0 and 1 as a whole percent.
fn percent(ratio: f64) -> u32 {
    (ratio.clamp(0.0, 1.0) * 100.0).round() as u32
}

/// The person has the ball when an item waits for a try or for an unblocking.
fn web_item(
    store: &TrackedStore,
    item: &Item,
    items: &[Item],
    project: &str,
    done_at: Option<i64>,
    steps: Vec<tmrw_store::TicketStep>,
    checking: &std::collections::HashSet<i64>,
) -> BacklogItem {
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
        sheet: web_sheet(&item.sheet),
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
        done_at,
        body: body_of(&item.body),
        progress: Some(percent(TicketProgress::proven(item).ratio())),
        batch: Vec::new(),
        spent_micro_usd: 0,
        steps: steps
            .into_iter()
            .map(|step| BacklogStep {
                title: step.title,
                state: step.state.name().to_owned(),
                session: step.session_id,
                started_at: step.started_at.map(|ms| ms / 1000),
                ended_at: step.ended_at.map(|ms| ms / 1000),
                cost_micro_usd: step.cost_micro_usd,
                tokens: step.tokens,
                checking: checking.contains(&step.node),
            })
            .collect(),
    }
}

/// The most of an item's text a list carries: no route reads one item, and a list of 200 must stay light.
const BODY_MAX: usize = 4096;

/// The text of an item, cut at `BODY_MAX` bytes on a character with « … »; `None` when blank.
fn body_of(body: &str) -> Option<String> {
    let body = body.trim();
    if body.is_empty() {
        return None;
    }
    if body.len() <= BODY_MAX {
        return Some(body.to_owned());
    }
    let cut = (0..=BODY_MAX)
        .rev()
        .find(|&at| body.is_char_boundary(at))
        .unwrap_or(0);
    Some(format!("{}…", body[..cut].trim_end()))
}

/// The folder of the proof of the item `id` in the project `root`.
fn proof_folder(root: &Path, id: &str) -> PathBuf {
    super::item_script::latest_proof(
        &root
            .join(".tmrw/proofs")
            .join(super::item_script::proof_name(Some(id))),
    )
}

/// The captures a proof folder can serve, in the order they are shown.
#[derive(Clone, Copy)]
enum ProofShot {
    Desktop,
    Mobile,
    Dark,
    Before,
    After,
}

impl ProofShot {
    const ALL: [Self; 5] = [
        Self::Desktop,
        Self::Mobile,
        Self::Dark,
        Self::Before,
        Self::After,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Desktop => "desktop",
            Self::Mobile => "mobile",
            Self::Dark => "dark",
            Self::Before => "before",
            Self::After => "after",
        }
    }

    fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|shot| shot.name() == name)
    }

    fn file(self, folder: &Path) -> PathBuf {
        folder.join(format!("{}.png", self.name()))
    }
}

/// The captures and the sentence an item delivered with, if it left any.
fn proof_of(root: &Path, id: &str) -> Option<ItemProof> {
    let folder = proof_folder(root, id);
    let shots: Vec<String> = ProofShot::ALL
        .into_iter()
        .filter(|shot| shot.file(&folder).is_file())
        .map(|shot| shot.name().to_owned())
        .collect();
    let has = |name: &str| shots.iter().any(|shot| shot == name);
    let (before, after) = (has("before"), has("after"));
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
    let no_capture = folder.join(super::item_script::NO_CAPTURE).is_file();
    (!shots.is_empty() || no_capture || link.is_some() || summary.is_some()).then_some(ItemProof {
        before,
        after,
        shots,
        link,
        summary,
        no_capture,
    })
}

/// The bytes of the capture `shot` of the item `id` of `root`.
pub(super) fn proof_shot(root: &Path, id: &str, shot: &str) -> Option<Vec<u8>> {
    let shot = ProofShot::parse(shot)?;
    std::fs::read(shot.file(&proof_folder(root, id))).ok()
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

/// An item the person writes: a title, and what the full form adds; a blank field is left out.
pub(super) struct Draft<'a> {
    pub title: &'a str,
    pub milestone: Option<String>,
    pub description: Option<String>,
    pub priority: Option<String>,
    pub labels: Option<String>,
    pub parent: Option<String>,
    pub status: Option<BacklogStatus>,
}

impl<'a> Draft<'a> {
    /// A draft with only a title and a milestone, as the quick add writes it.
    #[cfg(test)]
    pub(super) fn quick(title: &'a str, milestone: Option<String>) -> Self {
        Self {
            title,
            milestone,
            description: None,
            priority: None,
            labels: None,
            parent: None,
            status: None,
        }
    }

    pub(super) fn create(self, project: &Path) -> Result<(), tmrw_work::Error> {
        let filled = |value: Option<String>| value.filter(|v| !v.trim().is_empty());
        let store = TrackedStore::open(project);
        let item = store.create_item(NewItem {
            title: self.title.to_owned(),
            // The person made it: it is to do unless a column of the board said otherwise.
            status: Some(self.status.map_or(Status::Todo, status)),
            milestone: filled(self.milestone),
            body: filled(self.description).unwrap_or_default(),
            parent: filled(self.parent),
            ..NewItem::default()
        })?;
        let fields: std::collections::BTreeMap<String, String> =
            [("priority", self.priority), ("labels", self.labels)]
                .into_iter()
                .filter_map(|(key, value)| Some((key.to_owned(), filled(value)?)))
                .collect();
        if !fields.is_empty() {
            store.set_fields(&item.id, &fields, &[])?;
        }
        Ok(())
    }
}

/// Puts the item `id` of `root` first of its backlog, to do, for the pilot to take it now; why it
/// cannot start, as the pilot would find it.
pub(super) fn start(root: &Path, id: &str) -> Result<(), String> {
    if let Some(why) = super::source_conflict(root) {
        return Err(why);
    }
    let store = TrackedStore::open(root);
    let items = store.items().map_err(|e| e.to_string())?;
    let item = items
        .iter()
        .find(|item| item.id == id)
        .ok_or_else(|| format!("no item {id}"))?;
    match item.status {
        Status::Proposed | Status::Framing | Status::Ready | Status::Todo => {}
        Status::Doing | Status::Test => return Err("this item is already in progress".to_owned()),
        Status::Done => return Err("this item is already done".to_owned()),
        Status::Blocked => return Err("this item is blocked: unblock it first".to_owned()),
    }
    if let Some(before) = items
        .iter()
        .find(|other| item.after.contains(&other.id) && other.status != Status::Done)
    {
        return Err(format!(
            "it waits for « {} » to be done first",
            before.title
        ));
    }
    if root.join(".git").exists()
        && let Some(why) = crate::projects::ready::blocker(&crate::projects::System, root)
    {
        return Err(why.to_owned());
    }
    if let Some(first) = items.first().filter(|first| first.id != id) {
        store
            .move_item(id, Placement::Before(&first.id))
            .map_err(|e| e.to_string())?;
    }
    let to = match item.status {
        Status::Proposed => Some(Status::Todo),
        Status::Framing => Some(Status::Ready),
        _ => None,
    };
    if let Some(to) = to {
        store.set_status(id, to).map_err(|e| e.to_string())?;
    }
    Ok(())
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

/// Where the items a person closed by hand wait for the pilot to let go of their steps.
pub(crate) fn closed_dir(data: &Path) -> PathBuf {
    data.join("closed-by-person")
}

/// Notes that the person closed the item `id` of `root` by hand: the pilot abandons its open steps
/// and questions instead of pulling it back to review.
pub(crate) fn closed_by_person(data: &Path, root: &Path, id: &str) {
    let dir = closed_dir(data);
    let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let _ = std::fs::create_dir_all(&dir).and_then(|()| {
        std::fs::write(
            dir.join(format!("{id}.txt")),
            format!("{}\n{id}", root.display()),
        )
    });
}

/// The notes of the items the person closed by hand, read in one place: while a note stands,
/// no beat pulls its item out of done.
pub(crate) struct ClosedByPerson {
    data: PathBuf,
}

impl ClosedByPerson {
    pub(crate) fn new(data: &Path) -> Self {
        Self {
            data: data.to_path_buf(),
        }
    }

    /// The notes waiting: the file and its content (root, then id).
    pub(crate) fn pending(&self) -> impl Iterator<Item = (PathBuf, String)> {
        std::fs::read_dir(closed_dir(&self.data))
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter_map(|file| std::fs::read_to_string(&file).ok().map(|text| (file, text)))
    }

    /// Whether the item `id` of `root` stays done because the person closed it.
    pub(crate) fn is_closed(&self, root: &Path, id: &str) -> bool {
        let same = |other: &Path| {
            other == root
                || matches!((other.canonicalize(), root.canonicalize()), (Ok(a), Ok(b)) if a == b)
        };
        self.pending().any(|(_, text)| {
            text.split_once('\n')
                .is_some_and(|(other, other_id)| other_id.trim() == id && same(Path::new(other)))
        })
    }

    /// Drops the note of `id`: its steps are let go or merged.
    pub(crate) fn release(&self, id: &str) {
        let _ = std::fs::remove_file(closed_dir(&self.data).join(format!("{id}.txt")));
    }
}

/// The person changing the state of an item: the same effects whichever surface they use.
pub(crate) struct PersonMove {
    data: PathBuf,
}

impl PersonMove {
    pub(crate) fn new(data: &Path) -> Self {
        Self {
            data: data.to_path_buf(),
        }
    }

    /// Records the incident, then (for done) the note the pilot reads before it can see the file,
    /// writes the file, then the delivery.
    pub(crate) fn set_status(
        &self,
        root: &Path,
        id: &str,
        to: Status,
    ) -> Result<tmrw_work::Item, tmrw_work::Error> {
        super::Incidents::at(self.data.join("journal.db")).status_forced(root, id, to);
        if to == Status::Done {
            closed_by_person(&self.data, root, id);
        }
        let item = TrackedStore::open(root).set_status(id, to)?;
        if to == Status::Done {
            super::productivity::Productivity::new(&self.data)
                .done(&ticket(root, id), jiff::Timestamp::now().as_second());
        }
        Ok(item)
    }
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

pub(super) fn set_sheet(root: &Path, id: &str, to: BacklogSheet) -> Result<(), tmrw_work::Error> {
    TrackedStore::open(root).set_sheet(id, sheet(to)).map(drop)
}

pub(super) fn split(root: &Path, id: &str) -> Result<(), tmrw_work::Error> {
    TrackedStore::open(root).split(id).map(drop)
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

    fn create(root: &Path, title: &str, milestone: Option<String>) -> Result<(), tmrw_work::Error> {
        Draft::quick(title, milestone).create(root)
    }

    #[test]
    fn a_move_to_done_by_the_person_notes_it_and_counts_a_delivery() {
        let root = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        create(root.path(), "Ship", None).unwrap();
        let id = TrackedStore::open(root.path()).items().unwrap()[0]
            .id
            .clone();
        PersonMove::new(data.path())
            .set_status(root.path(), &id, Status::Done)
            .unwrap();
        assert!(closed_dir(data.path()).join(format!("{id}.txt")).exists());
        let flow = super::super::productivity::Productivity::new(data.path()).flow();
        assert!(
            flow.deliveries
                .iter()
                .any(|d| d.item == ticket(root.path(), &id))
        );
    }

    #[test]
    fn a_draft_from_a_column_starts_in_its_state_and_to_do_otherwise() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        Draft {
            status: Some(BacklogStatus::Framing),
            ..Draft::quick("Framed", None)
        }
        .create(root)
        .unwrap();
        create(root, "Plain", None).unwrap();
        let items = TrackedStore::open(root).items().unwrap();
        let of = |title: &str| items.iter().find(|i| i.title == title).unwrap().status;
        assert_eq!(of("Framed"), Status::Framing);
        assert_eq!(of("Plain"), Status::Todo);
    }

    #[test]
    fn a_criterion_the_background_proofs_see_pass_shows_proven() {
        let dir = tempfile::tempdir().unwrap();
        let ledger = tmrw_store::MissionLedger::open(dir.path().join("journal.db")).unwrap();
        let set = |id: &str, text: &str, passes: bool| {
            ledger
                .set_criterion(
                    "m",
                    &tmrw_store::Criterion {
                        id: id.into(),
                        text: text.into(),
                        proof_command: Some("true".into()),
                        passes,
                    },
                )
                .unwrap();
        };
        set("1", "a", true);
        set("2", "b", false);
        let mut criteria = ["a", "b"].map(|text| BacklogCriterion {
            text: text.into(),
            proof: None,
        });
        prove_live(&mut criteria, &ledger, "m");
        assert_eq!(criteria[0].proof.as_deref(), Some(LIVE_PROOF));
        assert_eq!(criteria[1].proof, None);
    }

    #[test]
    fn the_health_of_a_milestone_is_judged_from_the_journal_and_written_when_it_changes() {
        let project = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let root = project.path();
        let store = TrackedStore::open(root);
        store
            .create_milestone(&Milestone {
                due: Some("2027-01-31".into()),
                ..Milestone::new("m1".into(), "Beta".into(), Horizon::Now)
            })
            .unwrap();
        let productivity = super::super::productivity::Productivity::new(data.path());
        let now = flow::parse_day("2027-01-04").unwrap();
        for n in 0..6 {
            let item = store
                .create_item(NewItem {
                    title: format!("Item {n}"),
                    milestone: Some("m1".into()),
                    status: Some(Status::Todo),
                    ..NewItem::default()
                })
                .unwrap();
            if n < 3 {
                store.set_status(&item.id, Status::Done).unwrap();
                productivity.started(&ticket(root, &item.id), now - 10 * DAY);
                productivity.delivered(&ticket(root, &item.id), now - (n + 1) * DAY, true, 0, "m");
            }
        }
        let journal = productivity.flow();
        let judged = judge(root, &journal, now);
        assert_eq!(judged.len(), 1);
        // 3 left at 0.75 a week: four weeks, the day after the due date, within the slack.
        assert_eq!(judged[0].1.health, Health::Amber);
        assert!(
            judged[0]
                .1
                .note
                .starts_with("3 sur 6 finis, fin prévue le 1 févr.")
        );
        let roots = [root.to_path_buf()];
        assert_eq!(write_health(&roots, &journal, now), ["m1"]);
        assert!(write_health(&roots, &journal, now).is_empty());
        let read = read(&roots, &Flow::default(), Path::new(""), |_| 1);
        assert_eq!(read.milestones[0].health, Some(BacklogHealth::Amber));
        assert_eq!(health_of(&roots, &journal, now)[0].title, "Beta");
        let figures = metrics(root, "milestone:m1", &journal, now).unwrap();
        assert_eq!((figures.done, figures.total), (3, 6));
        assert_eq!(figures.burnup.len(), 30);
        assert_eq!(figures.burnup.last().unwrap().done, 3);
        assert_eq!(figures.burnup[0].done, 0);
        assert_eq!(figures.velocity.len(), 8);
        assert_eq!(figures.velocity.iter().map(|w| w.done).sum::<u32>(), 3);
        assert_eq!(
            figures.cycle_median_secs,
            Some(u32::try_from(8 * DAY).unwrap())
        );
        assert_eq!(figures.forecast.as_deref(), Some("2027-02-01"));
        let todo = metrics(root, "milestone:m1 status:todo", &journal, now).unwrap();
        assert_eq!(todo.total, 3);
        assert!(health_text(root, data.path(), Some("Beta"), now).contains("● Beta (ambre)"));
    }

    #[test]
    fn blocks_follow_the_values() {
        assert_eq!(spark(&[0, 1, 2, 4]), "▁▃▅█");
        assert_eq!(spark(&[]), "");
    }

    #[test]
    fn a_session_in_the_worktree_of_an_item_belongs_to_the_project() {
        let tree = Path::new("/w/p/.tmrw/worktrees/aaa1-x");
        assert_eq!(project_of(tree), Path::new("/w/p"));
        assert_eq!(
            project_of(Path::new("/w/p/.claude/worktrees/pr-62")),
            Path::new("/w/p")
        );
        assert_eq!(project_of(Path::new("/w/p")), Path::new("/w/p"));
    }

    #[tokio::test]
    async fn a_session_in_a_worktree_out_of_the_project_belongs_to_the_project() {
        let dir = tempfile::tempdir().unwrap();
        let main = dir.path().join("p");
        std::fs::create_dir_all(&main).unwrap();
        let git = |args: &[&str]| {
            let status = std::process::Command::new("git")
                .arg("-C")
                .arg(&main)
                .args(args)
                .status()
                .unwrap();
            assert!(status.success());
        };
        git(&["init", "-q"]);
        git(&[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "a",
        ]);
        let tree = tmrw_worktree::home_in(&dir.path().join("data"), &main).join("ab12-x");
        git(&["worktree", "add", "-q", "--detach", tree.to_str().unwrap()]);
        assert!(!tree.starts_with(&main));
        std::fs::create_dir_all(tree.join("src")).unwrap();
        assert_eq!(project_of(&tree), main.canonicalize().unwrap());
        assert_eq!(project_of(&tree.join("src")), main.canonicalize().unwrap());
    }

    #[test]
    fn a_removed_agent_worktree_belongs_to_its_project_by_its_path() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        let main = dir.path().join("brained");
        std::fs::create_dir_all(&main).unwrap();
        let roots = vec![
            dir.path().join("other").display().to_string(),
            main.display().to_string(),
        ];
        let gone = tmrw_worktree::home_in(&data, &main).join("khto-x-1953");
        assert!(!gone.exists());
        assert_eq!(owner_among(&data, &roots, &gone), Some(main.clone()));
        assert_eq!(owner_among(&data, &roots, &gone.join("src")), Some(main));
        assert_eq!(
            owner_among(&data, &roots, &dir.path().join("elsewhere")),
            None
        );
    }

    #[test]
    fn a_linked_worktree_elsewhere_belongs_to_its_main_checkout() {
        let dir = tempfile::tempdir().unwrap();
        let main = dir.path().join("p");
        let gitdir = main.join(".git/worktrees/slot-1");
        let tree = dir.path().join("slot-1");
        std::fs::create_dir_all(&gitdir).unwrap();
        std::fs::create_dir_all(&tree).unwrap();
        std::fs::write(gitdir.join("commondir"), "../..\n").unwrap();
        std::fs::write(tree.join(".git"), format!("gitdir: {}\n", gitdir.display())).unwrap();
        assert_eq!(project_of(&tree), main.canonicalize().unwrap());
    }

    #[test]
    fn a_started_item_is_first_and_to_do_and_one_that_cannot_start_says_why() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        create(root, "one", None).unwrap();
        create(root, "two", None).unwrap();
        let store = TrackedStore::open(root);
        let ids: Vec<String> = store.items().unwrap().into_iter().map(|i| i.id).collect();
        store.set_status(&ids[1], Status::Proposed).unwrap();

        start(root, &ids[1]).unwrap();
        let items = store.items().unwrap();
        assert_eq!(items[0].id, ids[1]);
        assert_eq!(items[0].status, Status::Todo);

        store
            .update_item(&ids[0], |item| item.after = vec![ids[1].clone()])
            .unwrap();
        assert_eq!(
            start(root, &ids[0]).unwrap_err(),
            "it waits for « two » to be done first"
        );
        store.set_status(&ids[1], Status::Doing).unwrap();
        assert_eq!(
            start(root, &ids[1]).unwrap_err(),
            "this item is already in progress"
        );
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
    fn the_captures_the_engine_took_are_listed_and_served() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        create(root, "export", None).unwrap();
        let id = TrackedStore::open(root).items().unwrap().remove(0).id;
        let folder = root
            .join(".tmrw/proofs")
            .join(super::super::item_script::proof_name(Some(&id)))
            .join("7");
        std::fs::create_dir_all(&folder).unwrap();
        for name in ["dark", "desktop", "mobile"] {
            std::fs::write(folder.join(format!("{name}.png")), name).unwrap();
        }
        let proof = proof_of(root, &id).unwrap();
        assert_eq!(proof.shots, ["desktop", "mobile", "dark"]);
        assert_eq!(proof_shot(root, &id, "dark").unwrap(), b"dark");
        assert!(proof_shot(root, &id, "../x").is_none());
        assert!(proof_shot(root, &id, "desktop.png").is_none());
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
        assert_eq!(
            read(&roots, &Flow::default(), Path::new(""), |_| 1)
                .items
                .len(),
            1
        );
        let id = TrackedStore::open(&root).items().unwrap().remove(0).id;
        assert_eq!(owner(&roots, &id), Some(root));
    }

    #[test]
    fn what_an_item_delivered_with_is_read_from_its_proof_folder_and_skills_wait_to_be_decided() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        create(root, "export", None).unwrap();
        let id = TrackedStore::open(root).items().unwrap().remove(0).id;
        PersonMove::new(dir.path())
            .set_status(root, &id, Status::Test)
            .unwrap();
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
        assert_eq!(
            read(
                &[root.to_path_buf()],
                &Flow::default(),
                Path::new(""),
                |_| 1
            )
            .skills[0]
                .name,
            "steps"
        );
        keep_skill(root, "steps").unwrap();
        assert!(root.join(".tmrw/skills/steps/SKILL.md").is_file());
        assert!(
            read(
                &[root.to_path_buf()],
                &Flow::default(),
                Path::new(""),
                |_| 1
            )
            .skills
            .is_empty()
        );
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
            read(
                &[other.path().to_path_buf()],
                &Flow::default(),
                Path::new(""),
                |_| 1
            )
            .items[0]
                .title,
            "Ship it"
        );

        let backlog = read(&roots, &Flow::default(), Path::new(""), |_| 1);
        assert_eq!(backlog.items.len(), 2);
        assert_eq!(backlog.items[0].title, "one");
        assert_eq!(backlog.items[0].project, root.display().to_string());
        assert_eq!(backlog.items[0].status, BacklogStatus::Todo);
        assert_eq!(backlog.milestones.len(), 1);
        assert_eq!(
            (backlog.milestones[0].done, backlog.milestones[0].total),
            (0, 1)
        );

        let (one, two) = (backlog.items[0].id.clone(), backlog.items[1].id.clone());
        assert_eq!(owner(&roots, &two), Some(root.clone()));
        let data = tempfile::tempdir().unwrap();
        let person = PersonMove::new(data.path());
        person.set_status(&root, &one, Status::Done).unwrap();
        person.set_status(&root, &two, Status::Test).unwrap();
        place(&root, &two, Some(&one), None).unwrap();
        rename(&root, &one, "uno").unwrap();
        remove(&root, &one).unwrap();
        assert_eq!(
            read(&roots, &Flow::default(), Path::new(""), |_| 1)
                .items
                .len(),
            1
        );
        restore(&root, &one).unwrap();
        assert_eq!(
            read(&roots, &Flow::default(), Path::new(""), |_| 1)
                .items
                .len(),
            2
        );

        let backlog = read(&roots, &Flow::default(), Path::new(""), |_| 1);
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
