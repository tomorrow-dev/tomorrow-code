//! The backlog pilot: with a source of tickets (the backlog file, or the remote source
//! `tickets.source` names: GitHub issues or board, Linear, Jira, a program) and an objective, the open tickets are given to the planner, the
//! independent ones in parallel (no declared dependency, no file known to both) up to the free
//! places of the project. It stops only on an exception (a question that waits, two failures in a
//! row on an item, an irreversible action submitted to the person, the quota) and says why; a merge that waits for
//! the person holds only its item and the ones that follow it (`after`). It never creates a ticket of its own. The last PR of a backlog item checks its box in its own diff;
//! the last PR of an issue closes it. Each project the daemon knows has its own pilot, rooted at
//! its folder.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use tmrw_core::{InboxEntry, InboxKind};
use tmrw_store::{NewNode, NodeKind, NodeState, TaskGraph, TaskNode};
use tmrw_web_types::PaceCode;
use tmrw_work::{
    BacklogFile, Snapshot, SourceSetting, Ticket, TicketSource, TicketState, TrackedStore,
};

/// What the ticket of a node starts with when it comes from a backlog file.
const SOURCE: &str = "backlog:";
/// What the ticket of a node starts with when it comes from the tracked backlog `.tmrw/backlog`.
const TRACKED: &str = "tracked:";
/// What the ticket of a node starts with when it comes from GitHub issues.
const GITHUB: &str = "github:";
/// The first line of the planner node that only frames an item whose dependencies are not
/// delivered yet: its plan writes the sheet and its questions, nothing runs.
pub(crate) const FRAME_ONLY: &str = "Frame only, run nothing: ";
/// How long a reading of a remote source stands before the pilot reads it again.
const REMOTE_EVERY: Duration = Duration::from_secs(60);

struct Pilot {
    root: PathBuf,
    file: Option<BacklogFile>,
    remote: Option<Remote>,
    /// The tickets filed since the last time they were taken.
    taken: Vec<String>,
    /// Why the last `advance` filed nothing.
    idle: Option<Why>,
    /// Whether it already left its report for having nothing left to do (ADR 0023: report and
    /// standby, never an item created by itself).
    asleep: bool,
    /// The members of each batch still to start, in order: one at a time, after the previous one
    /// left the flight (ADR 0023: same files, failure isolated, so no `depends_on`).
    batches: Vec<VecDeque<(String, Vec<String>)>>,
    /// The items a question or an irreversible action waits on: each holds only itself
    /// (« une question n'arrête que son élément »), without a place, and is not filed again.
    asked: BTreeSet<String>,
}

/// Why `advance` filed nothing when no item is open at all.
const NOTHING_LEFT: &str =
    "no open item: each one is delivered, proposed or waits for its predecessors";
/// What every reason for having no open item starts with.
const NOTHING_OPEN: &str = "no open item";
/// Why a project without any backlog starts nothing: it has no ticket yet.
const NO_TICKET: &str =
    "it has no ticket yet: add one with `tmrw backlog add \"<title>\"` or from Work";
/// Why `advance` filed nothing when items are open but none of their objectives runs now.
const HELD: &str = "its items wait: their objective is paused or runs at other hours";

/// The first item still to do that waits for an item not delivered, with that item: what the
/// status names instead of « its predecessors ».
fn waits_on(tickets: &[Ticket]) -> Option<((String, String), (String, String))> {
    tickets
        .iter()
        .filter(|ticket| !ticket.is_delivered())
        .find_map(|ticket| {
            let before = ticket.after().iter().find(|before| {
                !tickets
                    .iter()
                    .any(|other| other.reference() == *before && other.is_delivered())
            })?;
            let name = |reference: &tmrw_work::TicketRef| {
                reference
                    .to_string()
                    .strip_prefix("item:")
                    .map_or_else(|| reference.to_string(), str::to_owned)
            };
            // Its title, or its id when the backlog no longer has it.
            let title = |reference: &tmrw_work::TicketRef| {
                tickets
                    .iter()
                    .find(|other| other.reference() == reference)
                    .map_or_else(|| name(reference), |other| other.title().to_owned())
            };
            Some((
                (name(ticket.reference()), ticket.title().to_owned()),
                (name(before), title(before)),
            ))
        })
}

/// Why a pilot starts nothing more: a code and its values for the clients, which say it in the
/// person's words, and the sentence for the CLI and the log.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Why {
    code: PaceCode,
    params: Vec<String>,
    sentence: String,
}

impl Why {
    pub(super) fn new(code: PaceCode, sentence: impl Into<String>) -> Self {
        Self {
            code,
            params: Vec::new(),
            sentence: sentence.into(),
        }
    }

    /// The values the code speaks of, in the order of its description.
    pub(super) fn with(mut self, params: impl IntoIterator<Item = String>) -> Self {
        self.params = params.into_iter().collect();
        self
    }
}

fn fresh_wait(title: &str, deciding: bool) -> Why {
    let why = if deciding {
        Why::new(
            PaceCode::Decision,
            format!("waits for your decision: merge of {title}"),
        )
    } else {
        Why::new(
            PaceCode::Fresh,
            format!(
                "a new project goes one item at a time until its first delivery: {title} is in progress"
            ),
        )
    };
    why.with([title.to_string()])
}

impl std::fmt::Display for Why {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.sentence)
    }
}

/// The folder and the id of the item a ticket of the tracked backlog names.
pub(super) fn tracked_item(ticket: &str) -> Option<(&str, &str)> {
    let (root, reference) = ticket.strip_prefix(TRACKED)?.rsplit_once('#')?;
    Some((root, reference.strip_prefix("item:")?))
}

/// The remote source the pilot follows, with its last reading.
struct Remote {
    source: tmrw_work::Remote,
    setting: SourceSetting,
    last: Option<(Instant, Snapshot)>,
}

impl Pilot {
    fn new(root: PathBuf) -> Self {
        Self {
            root,
            file: None,
            remote: None,
            taken: Vec::new(),
            idle: None,
            asleep: false,
            batches: Vec::new(),
            asked: BTreeSet::new(),
        }
    }

    /// Whether `entry` waits on the person: a question with no delay after which its
    /// recommendation applies, or an irreversible action.
    fn waits(entry: &InboxEntry) -> bool {
        (matches!(entry.kind, InboxKind::Question | InboxKind::Framing) && entry.due_at.is_none())
            || (!entry.reversible && !matches!(entry.kind, InboxKind::Notice | InboxKind::Merge))
    }

    /// The item of this pilot `entry` is about: its mission, its node, or the node whose
    /// session asked it.
    fn item_of(&self, entry: &InboxEntry, graph: &TaskGraph) -> Option<String> {
        let mission = entry.question["mission"].as_str().map(str::to_owned);
        let node = entry.question["node"]
            .as_i64()
            .and_then(|id| graph.node(tmrw_store::NodeId(id)))
            .and_then(|node| node.ticket.clone());
        let session = || {
            graph
                .nodes()
                .find(|node| node.session_id.as_deref() == Some(entry.session.0.as_str()))
                .and_then(|node| node.ticket.clone())
        };
        mission
            .filter(|ticket| self.owns(ticket))
            .or_else(|| node.filter(|ticket| self.owns(ticket)))
            .or_else(|| session().filter(|ticket| self.owns(ticket)))
    }

    /// The items of this pilot that wait on the person (`pending`).
    fn asked_items(&self, graph: &TaskGraph, pending: &[InboxEntry]) -> BTreeSet<String> {
        let root = self.root.to_string_lossy();
        pending
            .iter()
            .filter(|entry| entry.project == root && Self::waits(entry))
            .filter_map(|entry| self.item_of(entry, graph))
            .collect()
    }

    /// Why this pilot stops: a question or an irreversible action of its project that waits
    /// (`pending`) and is about no item (one about an item holds only that item), an item that
    /// keeps failing, the quota (`quota`).
    fn stop(&self, graph: &TaskGraph, pending: &[InboxEntry], quota: Option<&str>) -> Option<Stop> {
        if let Some(why) = super::source_conflict(&self.root) {
            return Some(Stop::Sources(why));
        }
        let root = self.root.to_string_lossy();
        let mine = pending
            .iter()
            .filter(|entry| entry.project == root && self.item_of(entry, graph).is_none());
        // A question whose recommendation applies by itself after its delay does not stop the pilot.
        if mine.clone().any(|entry| {
            matches!(entry.kind, InboxKind::Question | InboxKind::Framing) && entry.due_at.is_none()
        }) {
            return Some(Stop::Question);
        }
        if mine.clone().any(|entry| {
            !entry.reversible && !matches!(entry.kind, InboxKind::Notice | InboxKind::Merge)
        }) {
            return Some(Stop::Irreversible);
        }
        if let Some(title) = self.failed_twice(graph) {
            return Some(Stop::Failures(title));
        }
        // A tracked item that keeps failing is blocked alone; an item of another source stops
        // the pilot, which has no other way to set it aside.
        let mut titles: BTreeMap<&str, &str> = BTreeMap::new();
        for node in graph.nodes().filter(|node| {
            self.files(node)
                && node.kind == NodeKind::Plan
                && !node
                    .ticket
                    .as_deref()
                    .is_some_and(|t| t.starts_with(TRACKED))
        }) {
            if let Some(ticket) = node.ticket.as_deref() {
                titles.insert(ticket, node.title.as_str());
            }
        }
        if let Some(title) = titles
            .iter()
            .find(|(ticket, _)| super::relaunch::Streak::of(graph, ticket).blocks())
            .map(|(_, title)| *title)
        {
            let title = super::autonomy::node_subject(title);
            return Some(Stop::Failures(
                title
                    .split(" (objective:")
                    .next()
                    .unwrap_or(&title)
                    .to_owned(),
            ));
        }
        quota.map(|reason| Stop::Quota(reason.to_owned()))
    }

    /// The title of an item of this pilot whose last attempt failed twice in a row on the same
    /// cause: the attempts of one PR node, which the count of failed nodes does not see.
    fn failed_twice(&self, graph: &TaskGraph) -> Option<String> {
        let mut last: BTreeMap<&str, &TaskNode> = BTreeMap::new();
        // A tracked item is blocked alone with its reason: the pilot goes on with the others.
        for node in graph.nodes().filter(|node| {
            self.files(node)
                && matches!(node.kind, NodeKind::Plan | NodeKind::Pr)
                && !graph.stranded(node.id)
                && !node
                    .ticket
                    .as_deref()
                    .is_some_and(|t| t.starts_with(TRACKED))
        }) {
            if let Some(ticket) = node.ticket.as_deref() {
                last.insert(ticket, node);
            }
        }
        let failed = last.into_values().find(|node| {
            node.state == NodeState::Failed
                && graph.runs(node.id).ok().is_some_and(|runs| {
                    runs.last()
                        .is_some_and(|run| run.issue.starts_with(super::review::SAME_TWICE))
                })
        })?;
        let title = graph
            .nodes()
            .find(|node| node.kind == NodeKind::Plan && node.ticket == failed.ticket)
            .map_or(failed.title.as_str(), |plan| plan.title.as_str());
        Some(
            title
                .split(" (objective:")
                .next()
                .unwrap_or(title)
                .to_owned(),
        )
    }

    /// Files the planner nodes of the next independent items, up to `places` items in flight,
    /// among the items of the objectives `runs` lets go on (by their name, empty for an item
    /// outside any objective, which follows the mode of its project); `go` files the next
    /// one whatever the mode, the person asked for it. The items go top of the list first: in the
    /// order of the source, else in `order` (the ids `<source> <reference>` the person ranked).
    /// Returns whether it filed an item.
    async fn advance(
        &mut self,
        graph: &mut TaskGraph,
        runs: impl Fn(&str) -> bool,
        places: usize,
        go: bool,
        order: &[String],
    ) -> Result<bool, tmrw_store::Error> {
        self.idle = None;
        let mut busy: BTreeSet<String> = BTreeSet::new();
        // No dead time: an item whose work waits only on its review or its merge gives its place
        // to the next one, while staying in flight so it is not filed again.
        let mut holding: BTreeSet<String> = BTreeSet::new();
        let mut deciding: BTreeSet<String> = BTreeSet::new();
        let mut filed: BTreeMap<String, NodeState> = BTreeMap::new();
        let mut framed_ahead: BTreeSet<String> = BTreeSet::new();
        for node in graph.nodes().filter(|node| self.files(node)) {
            let Some(ticket) = node.ticket.clone() else {
                continue;
            };
            // A node behind a failed one never starts: it holds no place, and the item it works
            // for is filed again once the person relaunches it.
            if graph.stranded(node.id) {
                continue;
            }
            if node.kind == NodeKind::Pr && node.state == NodeState::WaitingDecision {
                deciding.insert(ticket.clone());
            }
            if !matches!(node.state, NodeState::Done | NodeState::Failed) {
                busy.insert(ticket.clone());
                if !releases_place(node) && !self.asked.contains(&ticket) {
                    holding.insert(ticket.clone());
                }
            }
            // A round starts with its plan; one of its PRs that failed fails the round, even when
            // a later sibling merged: the item was given back and must be filed again.
            // A framing that ended frames no more, so a sheet whose goal changed since is
            // framed again; one that failed is not retried.
            if node.kind == NodeKind::Plan && node.title.starts_with(FRAME_ONLY) {
                if node.state != NodeState::Done {
                    framed_ahead.insert(ticket);
                }
            } else if node.kind == NodeKind::Plan {
                filed.insert(ticket, node.state);
            } else if node.kind == NodeKind::Pr {
                let state = filed.entry(ticket).or_insert(node.state);
                if *state != NodeState::Failed {
                    *state = node.state;
                }
            }
        }
        let free = if go {
            1
        } else {
            places.saturating_sub(holding.len())
        };
        if free == 0 {
            self.idle = Some(Why::new(
                PaceCode::Full,
                "every place of the project is taken",
            ));
            return Ok(false);
        }
        if let Err(e) = propose_design_base(&self.root, || super::level::in_force(&self.root)) {
            tracing::warn!(root = %self.root.display(), "design base ticket: {e}");
        }
        let Some((id, snapshot)) = self.read().await else {
            // A project without any backlog yet has no ticket, which the person creates.
            self.idle = Some(if self.has_backlog() {
                Why::new(PaceCode::Unreadable, "its backlog cannot be read")
            } else {
                Why::new(PaceCode::NoTicket, NO_TICKET)
            });
            return Ok(false);
        };
        let reference = |ticket: &Ticket| format!("{id}#{}", ticket.reference());
        let tracked = id.starts_with(TRACKED);
        if tracked
            && self.root.join(".git").exists()
            && let Some(why) = crate::projects::ready::blocker(&crate::projects::System, &self.root)
        {
            let code = if why == crate::projects::ready::IDENTITY_MISSING {
                PaceCode::Identity
            } else {
                PaceCode::NoCommit
            };
            self.idle = Some(Why::new(code, why));
            return Ok(false);
        }
        // A project with nothing delivered yet goes one item at a time, so a new project does
        // not burn the quota of the person before its first delivery. An item that waits on a
        // question is not that one: it holds only itself (« une question n'arrête que son
        // élément »).
        let fresh = !snapshot.tickets().iter().any(Ticket::is_delivered);
        let working = busy
            .iter()
            .filter(|ticket| !self.asked.contains(*ticket))
            .count();
        let after_fresh = if tracked && fresh && !go {
            free.min(1usize.saturating_sub(working))
        } else {
            free
        };
        // The limit of items in progress holds back the pilot, not the person who asked for one.
        let asked: Vec<&str> = self
            .asked
            .iter()
            .filter_map(|ticket| tracked_item(ticket).map(|(_, id)| id))
            .collect();
        let room = match TrackedStore::open(&self.root).wip_room(places, holding.len(), &asked) {
            Ok(room) if tracked && !go => Some(room),
            _ => None,
        };
        if room == Some(0) {
            self.idle = Some(Why::new(
                PaceCode::Wip,
                "the limit of items in progress is reached: it waits for one to finish before starting another",
            ));
            return Ok(false);
        }
        if after_fresh == 0 {
            let waiting = busy
                .iter()
                .find(|ticket| !self.asked.contains(*ticket))
                .cloned()
                .unwrap_or_default();
            let title = snapshot
                .tickets()
                .iter()
                .find(|ticket| reference(ticket) == waiting)
                .map_or(waiting.clone(), |ticket| ticket.title().to_string());
            self.idle = Some(fresh_wait(&title, deciding.contains(&waiting)));
            return Ok(false);
        }
        let free = after_fresh.min(room.unwrap_or(after_fresh));
        // The gate of a framed item: nothing open and no review asked makes it ready, and the
        // recommendation of a reversible decision applies after the silence of the project.
        if tracked {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |since| since.as_secs());
            let silence = crate::session::ask_delay(&self.root).as_secs();
            if let Err(e) = TrackedStore::open(&self.root).pass_gates(now, silence) {
                tracing::warn!(root = %self.root.display(), "gate of framed items: {e}");
            }
        }
        // On autopilot an item in framing whose dependencies are delivered starts: its planner
        // frames it as the session begins.
        let autopilot = super::level::in_force(&self.root) == tmrw_config::Level::Autopilot;
        let mut open: Vec<&Ticket> = snapshot
            .tickets()
            .iter()
            .filter(|ticket| !ticket.is_delivered())
            .filter(|ticket| {
                !tracked || (ticket.state() == TicketState::Todo && startable(ticket, autopilot))
            })
            .filter(|ticket| {
                ticket
                    .after()
                    .iter()
                    .all(|before| snapshot.ticket(before).is_some_and(Ticket::is_delivered))
            })
            .collect();
        // An item whose objective does not run now is not open, and the reason says so: never
        // « nothing left » while items wait for their hours.
        let held = !open.is_empty();
        open.retain(|ticket| go || runs(ticket.objective().unwrap_or_default()));
        let held = held && open.is_empty();
        // A framed item (`ready`) goes before one only to do.
        open.sort_by_key(|ticket| {
            let ranked = format!("{id} {}", ticket.reference());
            let place = order
                .iter()
                .position(|other| *other == ranked)
                .unwrap_or(usize::MAX);
            (!labelled(ticket, "ready"), place)
        });
        let in_flight: Vec<Item> = open
            .iter()
            .filter(|ticket| busy.contains(&reference(ticket)))
            .map(|ticket| Item::of(ticket))
            .collect();
        // An item merged whose box this checkout does not show checked yet waits; one that failed
        // is filed again after its pause, until it fails too often.
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| {
                i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX)
            });
        let mut pausing = false;
        let waiting: Vec<&Ticket> = open
            .iter()
            .copied()
            .filter(|ticket| !self.asked.contains(&reference(ticket)))
            .filter(|ticket| match filed.get(&reference(ticket)) {
                None => true,
                Some(NodeState::Failed) if busy.contains(&reference(ticket)) => false,
                Some(NodeState::Failed) => {
                    let streak = super::relaunch::Streak::of(graph, &reference(ticket));
                    let waits = streak.blocks() || streak.waits(now_ms);
                    pausing |= waits;
                    !waits
                }
                Some(_) => false,
            })
            .collect();
        // A project with nothing delivered yet starts with its first item, never a later one
        // while the first waits or has not been delivered; the first is the first no question
        // holds.
        let head_only = tracked && fresh && !go;
        let head = open
            .iter()
            .find(|ticket| !self.asked.contains(&reference(ticket)));
        let waiting: Vec<&Ticket> = waiting
            .into_iter()
            .filter(|ticket| {
                !head_only || head.is_some_and(|first| first.reference() == ticket.reference())
            })
            .collect();
        // The next member of a batch starts once the previous ones left the flight; a member no
        // longer waiting (delivered, filed elsewhere) or no longer small (it left its batch)
        // drops out.
        let mut filed_any = false;
        let mut free = free;
        let still: BTreeSet<String> = waiting
            .iter()
            .filter(|ticket| labelled(ticket, "small"))
            .map(|ticket| reference(ticket))
            .collect();
        for queue in &mut self.batches {
            while queue.front().is_some_and(|(key, _)| !still.contains(key)) {
                queue.pop_front();
            }
            let Some((key, with)) = queue.front() else {
                continue;
            };
            if free == 0 || with.iter().any(|other| busy.contains(other)) {
                continue;
            }
            let Some(next) = waiting.iter().find(|ticket| reference(ticket) == *key) else {
                continue;
            };
            file_plan(graph, next, key.clone(), with)?;
            self.taken.push(key.clone());
            busy.insert(key.clone());
            queue.pop_front();
            free -= 1;
            filed_any = true;
        }
        self.batches.retain(|queue| !queue.is_empty());
        let queued: BTreeSet<&str> = self
            .batches
            .iter()
            .flatten()
            .map(|(key, _)| key.as_str())
            .collect();
        let waiting: Vec<&Ticket> = waiting
            .into_iter()
            .filter(|ticket| {
                let key = reference(ticket);
                !busy.contains(&key) && !queued.contains(key.as_str())
            })
            .collect();
        let items: Vec<Item> = waiting.iter().map(|ticket| Item::of(ticket)).collect();
        let chosen = independent(&items, &in_flight, free);
        self.idle = if held {
            Some(Why::new(PaceCode::Held, HELD))
        } else if open.is_empty() {
            Some(match waits_on(snapshot.tickets()) {
                Some(((item, title), (before, before_title))) => Why::new(
                    PaceCode::WaitsOn,
                    format!("{NOTHING_OPEN}: {item} waits for {before}, not delivered"),
                )
                .with([title, before_title]),
                None => Why::new(PaceCode::Nothing, NOTHING_LEFT),
            })
        } else if waiting.is_empty() && pausing {
            Some(Why::new(
                PaceCode::Retry,
                "an item that failed starts again after a pause (1, 5, then 15 min)",
            ))
        } else if waiting.is_empty() {
            Some(Why::new(
                PaceCode::InFlight,
                "its open items are already in flight",
            ))
        } else if chosen.is_empty() {
            Some(Why::new(
                PaceCode::Overlap,
                "the next items name an item or a file already in flight",
            ))
        } else {
            None
        };
        let batches = Batches::of(&items, &in_flight, &chosen);
        for group in &batches.groups {
            let with = |index: usize| -> Vec<String> {
                batches
                    .neighbours(index)
                    .map(|other| reference(waiting[other]))
                    .collect()
            };
            let lead = group[0];
            filed_any = true;
            file_plan(graph, waiting[lead], reference(waiting[lead]), &with(lead))?;
            self.taken.push(reference(waiting[lead]));
            if group.len() > 1 {
                self.batches.push(
                    group[1..]
                        .iter()
                        .map(|&index| (reference(waiting[index]), with(index)))
                        .collect(),
                );
            }
        }
        // An item in framing without a sheet, or whose goal the person changed since the planner
        // wrote it, gets a planner that only frames it, read-only. On
        // autopilot the whole milestone is framed at once: only the items whose dependencies
        // are not delivered, the others start; outside it, an item in framing never starts, so
        // each one is framed.
        if tracked && !go {
            let room = free.saturating_sub(batches.groups.len());
            let unframed: BTreeSet<String> = TrackedStore::open(&self.root)
                .items()
                .unwrap_or_default()
                .into_iter()
                .filter(|item| item.sheet.needs_framing())
                .map(|item| item.id)
                .collect();
            let ahead: Vec<&Ticket> = snapshot
                .tickets()
                .iter()
                .filter(|ticket| !ticket.is_delivered() && labelled(ticket, "framing"))
                .filter(|ticket| unframed.contains(&ticket.reference().to_string()))
                .filter(|ticket| {
                    !autopilot
                        || !ticket
                            .after()
                            .iter()
                            .all(|before| snapshot.ticket(before).is_some_and(Ticket::is_delivered))
                })
                .filter(|ticket| {
                    let key = reference(ticket);
                    !framed_ahead.contains(&key)
                        && !filed.contains_key(&key)
                        && !busy.contains(&key)
                })
                .filter(|ticket| runs(ticket.objective().unwrap_or_default()))
                .take(room)
                .collect();
            for ticket in ahead {
                filed_any = true;
                self.taken.push(reference(ticket));
                graph.add(NewNode {
                    kind: NodeKind::Plan,
                    title: format!("{FRAME_ONLY}{}", ticket.title()),
                    ticket: Some(reference(ticket)),
                    depends_on: vec![],
                    branch: None,
                    worktree: None,
                })?;
            }
        }
        Ok(filed_any)
    }

    /// The steps of this pilot whose session runs now: the agents that take a place, unlike the
    /// items in flight, most of which wait for a place, a review or a merge.
    fn steps_running(&self, graph: &TaskGraph) -> usize {
        graph
            .running()
            .into_iter()
            .filter(|node| self.files(node))
            .count()
    }

    /// The items of this pilot in flight: a node of theirs neither done nor failed, nor stranded
    /// behind a failed one.
    fn in_flight(&self, graph: &TaskGraph) -> usize {
        graph
            .nodes()
            .filter(|node| {
                self.files(node)
                    && !matches!(node.state, NodeState::Done | NodeState::Failed)
                    && !graph.stranded(node.id)
            })
            .filter_map(|node| node.ticket.as_deref())
            .collect::<BTreeSet<_>>()
            .len()
    }

    /// The report left once when nothing is left to do and nothing is in flight, on autopilot;
    /// `None` while there is work, or once said until an item starts again.
    fn standby(&mut self, graph: &TaskGraph, filed: bool) -> Option<String> {
        if filed || !self.nothing_left() || self.in_flight(graph) > 0 {
            self.asleep &= !filed;
            return None;
        }
        if self.asleep || super::level::in_force(&self.root) != tmrw_config::Level::Autopilot {
            return None;
        }
        self.asleep = true;
        let delivered = graph
            .nodes()
            .filter(|node| {
                self.files(node) && node.kind == NodeKind::Pr && node.state == NodeState::Done
            })
            .filter_map(|node| node.ticket.as_deref())
            .collect::<BTreeSet<_>>()
            .len();
        Some(format!(
            "Nothing left to do: {delivered} item(s) delivered; the pilot stands by until a new item is ready"
        ))
    }

    /// Whether the project has a backlog at all: the tracked one, a backlog file, or a remote
    /// source of tickets.
    fn has_backlog(&self) -> bool {
        let setting = super::tickets_source(&self.root);
        TrackedStore::open(&self.root).exists()
            || setting.is_remote()
            || BacklogFile::locate(&self.root, setting.backlog()).is_some()
    }

    /// Whether the last `advance` found nothing left to take: every item delivered or
    /// proposed. An item that waits for one not delivered yet is not « nothing left ».
    fn nothing_left(&self) -> bool {
        self.idle
            .as_ref()
            .is_some_and(|why| why.code == PaceCode::Nothing)
    }

    fn idle_reason(&self) -> Why {
        self.idle
            .clone()
            .unwrap_or_else(|| Why::new(PaceCode::None, "the pilot found no item to take"))
    }

    /// The line added to the task of the executor of `pr` when it is the last PR of its item.
    fn checking(&self, pr: &TaskNode, graph: &TaskGraph) -> Option<String> {
        let ticket = pr.ticket.as_deref()?;
        let last = !graph.nodes().any(|other| {
            other.id != pr.id
                && other.kind == NodeKind::Pr
                && other.ticket.as_deref() == Some(ticket)
                && other.state != NodeState::Done
        });
        if !last {
            return None;
        }
        if let Some(issue) = ticket
            .strip_prefix(GITHUB)
            .and_then(|rest| rest.split_once('#'))
            .map(|(_, issue)| issue)
        {
            return Some(format!(
                "\n\nThis is the last PR of its GitHub issue: write `Closes {issue}` in the description of the pull request, so that its merge closes the issue."
            ));
        }
        let (source, _) = ticket.rsplit_once('#')?;
        if source.starts_with(TRACKED) {
            return Some(
                "\n\nThis is the last PR of its backlog item. Do not edit the item file under `.tmrw/backlog`: the engine writes its status, its proofs and the link of the PR itself."
                    .to_owned(),
            );
        }
        let file = Path::new(source.strip_prefix(SOURCE)?);
        let file = file.strip_prefix(&self.root).unwrap_or(file);
        Some(format!(
            "\n\nThis is the last PR of its backlog item: in the same diff, check the box of the item in `{}` (`- [ ]` becomes `- [x]`).",
            file.display()
        ))
    }

    /// The id and the tickets of the source `tickets.source` names: its remote source (read at
    /// most once a minute), else its backlog file.
    async fn read(&mut self) -> Option<(String, Snapshot)> {
        let mut tracked = TrackedStore::open(&self.root);
        if tracked.exists() {
            if super::source_conflict(&self.root).is_some() {
                return None;
            }
            return Some((tracked.id().to_owned(), tracked.snapshot().await.ok()?));
        }
        let setting = super::tickets_source(&self.root);
        if !setting.is_remote() {
            self.remote = None;
            if self.file.is_none() {
                self.file = BacklogFile::locate(&self.root, setting.backlog());
            }
            let file = self.file.as_mut()?;
            return Some((file.id().to_owned(), file.read().ok()?));
        }
        if self
            .remote
            .as_ref()
            .is_none_or(|remote| remote.setting != setting)
        {
            self.remote = Some(Remote {
                source: super::remote_of(&self.root, &setting)?,
                setting,
                last: None,
            });
        }
        let remote = self.remote.as_mut()?;
        let stale = remote
            .last
            .as_ref()
            .is_none_or(|(at, _)| at.elapsed() >= REMOTE_EVERY);
        if stale && let Ok(snapshot) = remote.source.snapshot().await {
            remote.last = Some((Instant::now(), snapshot));
        }
        let (_, snapshot) = remote.last.as_ref()?;
        Some((remote.source.id().to_owned(), snapshot.clone()))
    }

    /// A node this pilot filed: its ticket comes from the backlog file or the remote source of
    /// its project.
    fn files(&self, node: &TaskNode) -> bool {
        node.ticket
            .as_deref()
            .is_some_and(|ticket| self.owns(ticket))
    }

    /// Whether `ticket` comes from a source of this pilot's project: a backlog file under its
    /// folder, or the remote source its `tickets.source` names.
    fn owns(&self, ticket: &str) -> bool {
        if let Some(rest) = ticket.strip_prefix(TRACKED) {
            return rest
                .split_once('#')
                .is_some_and(|(root, _)| Path::new(root) == self.root);
        }
        if let Some(rest) = ticket.strip_prefix(SOURCE) {
            return rest
                .split_once('#')
                .is_some_and(|(file, _)| Path::new(file).starts_with(&self.root));
        }
        let setting = super::tickets_source(&self.root);
        setting.is_remote()
            && setting.value().is_some_and(|id| {
                ticket
                    .strip_prefix(&id)
                    .is_some_and(|rest| rest.starts_with('#'))
            })
    }
}

/// What the pilots read at each beat.
pub(super) struct Lane<'a> {
    /// Whether the objective (project, name) goes on.
    pub(super) runs: &'a (dyn Fn(&Path, &str) -> bool + Sync),
    /// The items of a project that may be in flight at once.
    pub(super) places: &'a (dyn Fn(&Path) -> usize + Sync),
    /// The order of priority the person gave the tickets of a project whose source keeps none.
    pub(super) order: &'a (dyn Fn(&Path) -> Vec<String> + Sync),
    /// Whether the person asked for the next item of a project.
    pub(super) go: &'a (dyn Fn(&Path) -> bool + Sync),
    /// The group of a project, when the person asked for the next item of that group (« Suivant »
    /// of a group): one item among its projects.
    pub(super) group_go: &'a (dyn Fn(&Path) -> Option<String> + Sync),
    /// Why a project pauses its objectives for now (a budget, the off hours, its hours), when
    /// it does.
    pub(super) held: &'a (dyn Fn(&Path) -> Option<Why> + Sync),
    /// The decisions that wait, of every project.
    pub(super) pending: &'a [InboxEntry],
    /// Why the quota stops the pilots, when it does.
    pub(super) quota: Option<&'a str>,
    /// The places the quota leaves when a window would run out before its reset at the pace so
    /// far: the pilot slows down to them instead of stopping.
    pub(super) paced: Option<usize>,
    /// The 7-day window is past its mark but not spent: the pilot runs one step at a time
    /// machine-wide; the share used (%) and the hour it resets.
    pub(super) slow: Option<(u8, String)>,
}

/// The pilots of the projects the daemon knows, each with its own root: the folders of
/// `projects.json`, whatever folder the daemon runs in.
#[derive(Default)]
pub(super) struct Pilots {
    pilots: Vec<Pilot>,
    /// The stop of each project whose pilot stopped, as last told.
    stops: BTreeMap<PathBuf, Stop>,
    /// The tickets of the tracked backlog filed since the last `take_filed`.
    filed: Vec<String>,
    /// The projects whose ignored backlog file was already told.
    noted: BTreeSet<PathBuf>,
    /// What the pilots say without stopping, told once per project: (project, text).
    notes: Vec<(PathBuf, String)>,
    /// How far each pilot went at its last beat: items in flight, places, why it waits.
    paces: Vec<(PathBuf, tmrw_web_types::PilotPace)>,
}

/// How the reason of a pause for the quota begins; the window it waits for follows.
const QUOTA_PAUSE: &str = "paused until the quota resets";

/// Why the pilot of a project stopped filing items. The person reads it in the status line and the
/// inbox; it goes on by itself once the cause is gone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Stop {
    Question,
    Failures(String),
    Irreversible,
    Quota(String),
    /// The project has two sources of tickets.
    Sources(String),
}

impl Stop {
    pub(super) fn reason(&self) -> String {
        match self {
            Self::Question => "pilot stopped: a question waits for you".to_owned(),
            Self::Failures(title) => format!("pilot stopped: \"{title}\" keeps failing"),
            Self::Irreversible => {
                "pilot stopped: an irreversible action waits for your decision".to_owned()
            }
            Self::Quota(window) => format!("{QUOTA_PAUSE} ({window}), it resumes by itself"),
            Self::Sources(why) => format!("pilot stopped: {why}"),
        }
    }

    /// Its reason with its code: the clients say it in the person's words.
    pub(super) fn why(&self) -> Why {
        let why = |code| Why::new(code, self.reason());
        match self {
            Self::Question => why(PaceCode::Question),
            Self::Failures(title) => why(PaceCode::Failing).with([title.clone()]),
            Self::Irreversible => why(PaceCode::Irreversible),
            Self::Quota(window) => why(PaceCode::Quota).with([window.clone()]),
            Self::Sources(cause) => why(PaceCode::Sources).with([cause.clone()]),
        }
    }

    /// What a reason stored by [`Self::reason`] says, for the clients: the kind and, when there is
    /// one, the item or the cause.
    pub(super) fn wire(reason: &str) -> tmrw_web_types::AutonomyStop {
        use tmrw_web_types::{AutonomyStop, AutonomyStopKind as Kind};
        let stop = |kind, detail: Option<&str>| AutonomyStop {
            kind,
            detail: detail.map(str::to_owned),
        };
        let Some(rest) = reason.strip_prefix("pilot stopped: ") else {
            let window = reason
                .strip_prefix(QUOTA_PAUSE)
                .and_then(|rest| rest.strip_prefix(" ("))
                .and_then(|rest| rest.split_once("), "))
                .map(|(window, _)| window);
            return stop(Kind::Quota, window);
        };
        if rest == "a question waits for you" {
            return stop(Kind::Question, None);
        }
        if rest == "an irreversible action waits for your decision" {
            return stop(Kind::Irreversible, None);
        }
        match rest
            .strip_prefix('"')
            .and_then(|title| title.strip_suffix("\" keeps failing"))
        {
            Some(title) => stop(Kind::Failures, Some(title)),
            None => stop(Kind::Sources, Some(rest)),
        }
    }
}

/// Whether the tracked item is only proposed: the person has not accepted it yet.
/// A node that keeps its item in flight without holding a place: a review, or a step that waits
/// for its merge.
/// The field of the item that frames the design base of a project.
const DESIGN_BASE: &str = "design-base";

/// The reason the pilot gives when it blocks the base to frame it with the person.
const FRAME_WITH_YOU: &str = "à cadrer avec toi : choisir la direction visuelle et les jetons avant le premier ticket d'interface";

/// The body of the base when the person frames it.
const BODY_FRAMED: &str = "Le projet n'a pas de base de design. Avant le premier ticket d'interface : \
    des jetons (couleurs, espacements, typographie, clair et sombre) et les \
    composants de base (bouton, champ, liste, carte), en 2-3 directions \
    montrées en captures, à choisir ensemble.";

/// The body of the base when the pilot takes the recommended direction.
const BODY_TAKEN: &str = "Le projet n'a pas de base de design. Avant le premier ticket d'interface : \
    des jetons (couleurs, espacements, typographie, clair et sombre) et les \
    composants de base (bouton, champ, liste, carte), dans la direction recommandée : sobre, \
    lisible, cohérente avec ce que le projet montre déjà et avec ses tickets d'interface. \
    Écris la direction retenue en une phrase en tête de ton compte rendu.";

/// The direction the pilot takes on Autopilot.
const RECOMMENDED: &str = "Sobre et lisible, cohérente avec le projet";

/// The files that say a project already has a design base: tokens, a theme, base components.
const DESIGN_FILES: [&str; 10] = [
    "tailwind.config.js",
    "tailwind.config.ts",
    "tailwind.config.mjs",
    "tokens.json",
    "design-tokens.json",
    "src/styles/tokens.css",
    "src/theme.ts",
    "components/ui",
    "src/components/ui",
    "app/components/ui",
];

/// Before the first item of the interface of a project without a design base, the pilot files an
/// item « tokens + base components » for the person to frame (« À toi »), and the items of the
/// interface wait for it.
/// On Autopilot the base is filed to do and takes the recommended direction, which it says on its sheet.
fn propose_design_base(
    root: &Path,
    level: impl FnOnce() -> tmrw_config::Level,
) -> Result<(), tmrw_work::Error> {
    let store = TrackedStore::open(root);
    if !store.exists() || DESIGN_FILES.iter().any(|file| root.join(file).exists()) {
        return Ok(());
    }
    let items = store.items()?;
    let ui: Vec<&tmrw_work::Item> = items
        .iter()
        .filter(|item| {
            matches!(
                item.status,
                tmrw_work::Status::Todo | tmrw_work::Status::Ready | tmrw_work::Status::Framing
            )
        })
        .filter(|item| super::item_script::is_ui(&format!("{}\n{}", item.title, item.body)))
        .collect();
    if ui.is_empty() {
        return Ok(());
    }
    let existing = items
        .iter()
        .find(|item| item.fields.contains_key(DESIGN_BASE));
    let base = match existing {
        Some(base) if base.status == tmrw_work::Status::Done => return Ok(()),
        Some(base) => {
            let framed = base.status == tmrw_work::Status::Blocked
                && base
                    .fields
                    .get(super::transitions::BLOCKED)
                    .map(String::as_str)
                    == Some(FRAME_WITH_YOU);
            if framed && level() == tmrw_config::Level::Autopilot {
                take_recommended_direction(&store, &base.id)?;
            }
            base.id.clone()
        }
        None => {
            let taken = level() == tmrw_config::Level::Autopilot;
            let base = store.create_item(tmrw_work::NewItem {
                title: "Jetons et composants de base".into(),
                status: Some(if taken {
                    tmrw_work::Status::Todo
                } else {
                    tmrw_work::Status::Blocked
                }),
                body: if taken { BODY_TAKEN } else { BODY_FRAMED }.into(),
                ..tmrw_work::NewItem::default()
            })?;
            store.update_item(&base.id, |item| {
                item.fields.insert(DESIGN_BASE.to_owned(), "1".to_owned());
                if !taken {
                    item.fields.insert(
                        super::transitions::BLOCKED.to_owned(),
                        FRAME_WITH_YOU.to_owned(),
                    );
                }
            })?;
            if taken {
                take_recommended_direction(&store, &base.id)?;
            }
            base.id
        }
    };
    for item in ui.into_iter().filter(|item| !item.after.contains(&base)) {
        store.update_item(&item.id, |item| item.after.push(base.clone()))?;
    }
    Ok(())
}

/// Takes the recommended direction of the base: to do, the block lifted, and the decision
/// answered on the sheet, once.
fn take_recommended_direction(store: &TrackedStore, id: &str) -> Result<(), tmrw_work::Error> {
    const QUESTION: &str = "Direction visuelle de la base de design";
    store.update_item(id, |item| {
        item.status = tmrw_work::Status::Todo;
        item.fields.remove(super::transitions::BLOCKED);
        item.body = BODY_TAKEN.to_owned();
    })?;
    store.update_sheet(id, |sheet| {
        if sheet.decisions.iter().any(|d| d.question == QUESTION) {
            return;
        }
        sheet.decisions.push(tmrw_work::Decision {
            question: QUESTION.into(),
            options: vec![RECOMMENDED.into(), "Une autre direction, à cadrer avec toi".into()],
            recommended: Some(RECOMMENDED.into()),
            reversible: true,
            answer: Some(RECOMMENDED.into()),
            why: Some("Autopilote : décision réversible prise sur sa recommandation ; change-la sur la fiche si tu en veux une autre".into()),
            due_at: None,
            asked_by: None,
        });
    })?;
    Ok(())
}

fn releases_place(node: &TaskNode) -> bool {
    node.kind == NodeKind::Review
        || (node.kind == NodeKind::Pr && node.state == NodeState::WaitingDecision)
}

fn labelled(ticket: &Ticket, status: &str) -> bool {
    ticket.labels().iter().any(|label| label == status)
}

/// Whether the pilot may start a tracked item: framed (`ready`) or to do, never an idea
/// (`proposed`) nor one being framed.
fn startable(ticket: &Ticket, autopilot: bool) -> bool {
    !labelled(ticket, "proposed") && (autopilot || !labelled(ticket, "framing"))
}

/// What the pilot knows of an item to tell whether it is independent of the others: its key
/// (`P2` of `P2. Title`) and the text that may name other keys and files.
struct Item {
    key: Option<String>,
    text: String,
    small: bool,
}

impl Item {
    fn of(ticket: &Ticket) -> Self {
        let mut item = Self::new(ticket.title(), ticket.untrusted_body().unwrap_or_default());
        item.small = labelled(ticket, "small");
        item
    }

    fn new(title: &str, body: &str) -> Self {
        let key = title
            .split_once(". ")
            .map(|(key, _)| key.trim())
            .filter(|key| {
                !key.is_empty()
                    && key.len() <= 8
                    && !key.contains(' ')
                    && key.chars().any(|c| c.is_ascii_digit())
            })
            .map(str::to_owned);
        let text = format!("{title}\n{body}");
        let text = match &key {
            Some(key) => text.replacen(&format!("{key}."), "", 1),
            None => text,
        };
        Self {
            key,
            text,
            small: false,
        }
    }

    /// Whether the item names `key` as a word.
    fn names(&self, key: &str) -> bool {
        self.text
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .any(|word| word == key)
    }

    /// The files it names between backticks.
    fn files(&self) -> BTreeSet<&str> {
        self.text
            .split('`')
            .skip(1)
            .step_by(2)
            .filter(|code| !code.contains(' ') && (code.contains('/') || code.contains('.')))
            .map(|code| code.trim_end_matches('/'))
            .collect()
    }
}

/// The indexes of `items`, in order, that may start now beside `in_flight`, at most `free`: an
/// item waits when it names the key of an earlier open item or of one in flight (a declared
/// dependency), or a file an item started or in flight names.
fn independent(items: &[Item], in_flight: &[Item], free: usize) -> Vec<usize> {
    let mut chosen: Vec<usize> = Vec::new();
    let mut taken: BTreeSet<&str> = in_flight.iter().flat_map(Item::files).collect();
    for (index, item) in items.iter().enumerate() {
        if chosen.len() >= free {
            break;
        }
        let depends = items[..index]
            .iter()
            .chain(in_flight)
            .filter_map(|other| other.key.as_deref())
            .any(|key| item.names(key));
        let files = item.files();
        if depends || files.iter().any(|file| taken.contains(file)) {
            continue;
        }
        taken.extend(files);
        chosen.push(index);
    }
    chosen
}

/// Files the plan node of `next`, with the mention of its batch.
fn file_plan(
    graph: &mut TaskGraph,
    next: &Ticket,
    key: String,
    with: &[String],
) -> Result<(), tmrw_store::Error> {
    graph.add(NewNode {
        kind: NodeKind::Plan,
        title: match next
            .objective()
            .filter(|objective| !objective.trim().is_empty())
        {
            // On a line of its own: the first line names the sessions of the item.
            Some(objective) => format!("{}\n\nObjective: {objective}", next.title()),
            None => next.title().to_owned(),
        } + &batched(with),
        ticket: Some(key),
        depends_on: vec![],
        branch: None,
        worktree: None,
    })?;
    Ok(())
}

/// The mention a batched item carries on its card (ADR 0023, lots de tickets voisins).
fn batched(with: &[String]) -> String {
    if with.is_empty() {
        String::new()
    } else {
        format!("\n\nTraité avec {}", with.join(", "))
    }
}

/// The planner session of the member of its batch `node` follows, the last one done: the next
/// member goes on from it, so one agent treats the batch (ADR 0023, lots de tickets voisins).
pub(super) fn batch_session(graph: &TaskGraph, node: &TaskNode) -> Option<String> {
    let with = node
        .title
        .lines()
        .find_map(|line| line.strip_prefix("Traité avec "))?;
    let with: Vec<&str> = with.split(", ").collect();
    graph
        .nodes()
        .filter(|other| {
            other.id.0 < node.id.0
                && other.kind == NodeKind::Plan
                && other.state == NodeState::Done
                && !other.title.starts_with(FRAME_ONLY)
                && other
                    .ticket
                    .as_deref()
                    .is_some_and(|ticket| with.contains(&ticket))
        })
        .filter_map(|other| other.session_id.clone())
        .last()
}

/// The batches of neighbour items (ADR 0023): a small item started with at most two other small
/// items that name a file it names, none in flight nor naming the key of another open item.
/// Each item keeps its own node, so each is delivered and fails on its own.
struct Batches {
    groups: Vec<Vec<usize>>,
}

impl Batches {
    const SIZE: usize = 3;

    fn of(items: &[Item], in_flight: &[Item], chosen: &[usize]) -> Self {
        let flying: BTreeSet<&str> = in_flight.iter().flat_map(Item::files).collect();
        let mut used: BTreeSet<usize> = chosen.iter().copied().collect();
        let mut groups = Vec::new();
        for &lead in chosen {
            let mut group = vec![lead];
            let head = &items[lead];
            if head.small {
                let files = head.files();
                for (index, item) in items.iter().enumerate() {
                    if group.len() >= Self::SIZE {
                        break;
                    }
                    let mine = item.files();
                    let free = !used.contains(&index)
                        && item.small
                        && !mine.is_empty()
                        && mine.iter().any(|file| files.contains(file))
                        && !mine.iter().any(|file| flying.contains(file))
                        && !items[..index]
                            .iter()
                            .chain(in_flight)
                            .filter_map(|other| other.key.as_deref())
                            .any(|key| item.names(key));
                    if free {
                        used.insert(index);
                        group.push(index);
                    }
                }
            }
            groups.push(group);
        }
        Self { groups }
    }

    #[cfg(test)]
    /// Every item to file, lead first then its neighbours.
    fn order(&self) -> Vec<usize> {
        self.groups.iter().flatten().copied().collect()
    }

    /// The other items of the batch of `index`.
    fn neighbours(&self, index: usize) -> impl Iterator<Item = usize> + '_ {
        self.groups
            .iter()
            .find(|group| group.contains(&index))
            .into_iter()
            .flatten()
            .copied()
            .filter(move |other| *other != index)
    }
}

impl Pilots {
    /// Follows the projects of `roots`: a new one gets its pilot, a removed one loses it.
    pub(super) fn refresh(&mut self, roots: &[String]) {
        self.pilots
            .retain(|pilot| roots.iter().any(|root| Path::new(root) == pilot.root));
        for root in roots {
            if !self
                .pilots
                .iter()
                .any(|pilot| Path::new(root) == pilot.root)
            {
                self.pilots.push(Pilot::new(PathBuf::from(root)));
            }
        }
    }

    /// Advances the pilot of each project; `runs` says whether the objective (project, name)
    /// goes on, `places` how many items of a project may be in flight, `go` whether the person
    /// asked for its next item. A pilot that stops on `pending` or `quota` files nothing; the
    /// stops that changed are returned, `None` for a pilot that goes on again.
    pub(super) async fn advance(
        &mut self,
        graph: &mut TaskGraph,
        lane: &Lane<'_>,
    ) -> Result<Vec<(PathBuf, Option<Stop>)>, tmrw_store::Error> {
        let mut changed = Vec::new();
        // The groups whose asked item was filed in this beat: one item each.
        let mut served = BTreeSet::new();
        for pilot in &mut self.pilots {
            let root = pilot.root.clone();
            let group = (lane.group_go)(&root).filter(|group| !served.contains(group));
            let go = (lane.go)(&root) || group.is_some();
            let stop = pilot.stop(graph, lane.pending, lane.quota);
            pilot.asked = pilot.asked_items(graph, lane.pending);
            if self.stops.get(&root) != stop.as_ref() {
                match &stop {
                    Some(stop) => self.stops.insert(root.clone(), stop.clone()),
                    None => self.stops.remove(&root),
                };
                changed.push((root.clone(), stop.clone()));
            }
            let places = (lane.places)(&root);
            let pace =
                |pilot: &Pilot, graph: &TaskGraph, why: Option<Why>| tmrw_web_types::PilotPace {
                    running: u32::try_from(pilot.steps_running(graph)).unwrap_or(u32::MAX),
                    places: u32::try_from(places).unwrap_or(u32::MAX),
                    in_flight: u32::try_from(pilot.in_flight(graph)).unwrap_or(u32::MAX),
                    reason: why.as_ref().map(|why| why.sentence.clone()),
                    code: why.as_ref().map(|why| why.code),
                    params: why.map(|why| why.params).unwrap_or_default(),
                };
            // A Go does not pass the quota: its item would be `doing` while nothing can start
            // (ntwm). It stays to do, and the Go waits for the reset.
            if matches!(stop, Some(Stop::Sources(_) | Stop::Quota(_))) || (stop.is_some() && !go) {
                let reason = stop.as_ref().map(Stop::why);
                self.paces.push((root, pace(pilot, graph, reason)));
                continue;
            }
            if !self.noted.contains(&root)
                && let Some(note) = super::ignored_backlog(&root)
            {
                self.noted.insert(root.clone());
                self.notes.push((root.clone(), note));
            }
            let runs = |name: &str| (lane.runs)(&root, name);
            let order = (lane.order)(&root);
            let filed = pilot.advance(graph, runs, places, go, &order).await?;
            self.filed.append(&mut pilot.taken);
            let reason = (!filed).then(|| match (lane.held)(&root) {
                // The 7-day window slows the machine to one step: said with its use and reset,
                // never as places kept.
                _ if lane.slow.is_some()
                    && pilot.idle.as_ref().is_some_and(|idle| {
                        matches!(idle.code, PaceCode::Full | PaceCode::Wip | PaceCode::Fresh | PaceCode::Decision)
                    }) =>
                {
                    let (used, reset) = lane.slow.clone().unwrap_or_default();
                    Why::new(
                        PaceCode::QuotaSlow,
                        format!(
                            "slowed by the quota: 7-day window at {used} %, one step at a time until 95 %, a pause after (resumes {reset})"
                        ),
                    )
                    .with([used.to_string(), reset])
                }
                // The quota left fewer places: the pilot slows down, said with how many.
                _ if lane.paced.is_some()
                    && pilot.idle.as_ref().is_some_and(|idle| {
                        matches!(idle.code, PaceCode::Full | PaceCode::Wip | PaceCode::Fresh | PaceCode::Decision)
                    }) =>
                {
                    let places = lane.paced.unwrap_or(places);
                    Why::new(
                        PaceCode::QuotaPaced,
                        format!(
                            "the quota is used faster than it resets: the pilot keeps {places} place(s) until the reset"
                        ),
                    )
                    .with([places.to_string()])
                }
                Some(why)
                    if pilot
                        .idle
                        .as_ref()
                        .is_some_and(|idle| idle.code == PaceCode::Held) =>
                {
                    why
                }
                _ => pilot.idle_reason(),
            });
            if let Some(report) = pilot.standby(graph, filed) {
                self.notes.push((root.clone(), report));
            }
            self.paces.push((root.clone(), pace(pilot, graph, reason)));
            if (lane.go)(&root) && !filed {
                self.notes.push((
                    root.clone(),
                    format!("Go: nothing starts, {}", pilot.idle_reason()),
                ));
            }
            if let Some(group) = group.filter(|_| filed) {
                served.insert(group);
            }
        }
        Ok(changed)
    }

    /// The tickets filed since the last call.
    pub(super) fn take_filed(&mut self) -> Vec<String> {
        std::mem::take(&mut self.filed)
    }

    /// What the pilots said without stopping since the last call, once per project.
    pub(super) fn take_notes(&mut self) -> Vec<(PathBuf, String)> {
        std::mem::take(&mut self.notes)
    }

    /// How far each pilot went at its last beat, since the last call.
    pub(super) fn take_paces(&mut self) -> Vec<(PathBuf, tmrw_web_types::PilotPace)> {
        std::mem::take(&mut self.paces)
    }

    /// The projects whose stop is still told (`told`) while their pilot goes on: the stops live in
    /// memory, so one told before a restart of the daemon was never taken back (zggq: a quota
    /// pause left on a project for hours while the account served the others).
    pub(super) fn stale(&self, told: impl Fn(&Path) -> bool) -> Vec<PathBuf> {
        self.pilots
            .iter()
            .map(|pilot| pilot.root.clone())
            .filter(|root| !self.stops.contains_key(root) && told(root))
            .collect()
    }

    /// Whether the pilot of `root` waits for the quota: a Go asked for it waits with it.
    pub(super) fn waits_for_quota(&self, root: &Path) -> bool {
        matches!(self.stops.get(root), Some(Stop::Quota(_)))
    }

    /// The folders of the projects followed.
    pub(super) fn roots(&self) -> Vec<PathBuf> {
        self.pilots.iter().map(|pilot| pilot.root.clone()).collect()
    }

    /// The folder of the project `ticket` belongs to, when a pilot filed it.
    pub(super) fn root_of(&self, ticket: &str) -> Option<&Path> {
        self.pilots
            .iter()
            .find(|pilot| pilot.owns(ticket))
            .map(|pilot| pilot.root.as_path())
    }

    pub(super) fn checking(&self, pr: &TaskNode, graph: &TaskGraph) -> Option<String> {
        let ticket = pr.ticket.as_deref()?;
        self.pilots
            .iter()
            .find(|pilot| pilot.owns(ticket))?
            .checking(pr, graph)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tmrw_store::{NodeId, TaskRun};

    #[test]
    fn the_last_pr_of_an_issue_closes_it() {
        let dir = tempfile::tempdir().unwrap();
        let mut graph = TaskGraph::open(dir.path().join("journal.db")).unwrap();
        let id = graph
            .add(NewNode {
                kind: NodeKind::Pr,
                title: "Router".into(),
                ticket: Some("github:me/project##12".into()),
                depends_on: vec![],
                branch: None,
                worktree: None,
            })
            .unwrap();
        let pr = graph.nodes().find(|node| node.id == id).unwrap().clone();
        let line = Pilot::new(dir.path().to_path_buf())
            .checking(&pr, &graph)
            .unwrap();
        assert!(line.contains("`Closes #12`"), "{line}");
    }

    #[test]
    fn a_tracked_ticket_names_its_folder_and_its_item() {
        assert_eq!(
            tracked_item("tracked:/a/b#item:k7m2"),
            Some(("/a/b", "k7m2"))
        );
        assert_eq!(tracked_item("backlog:/a/docs/backlog.md#fp:1"), None);
        assert_eq!(tracked_item("tracked:/a/b#other"), None);
    }

    #[test]
    fn each_project_has_its_pilot_and_owns_its_tickets() {
        let mut pilots = Pilots::default();
        pilots.refresh(&["/a".to_owned(), "/b".to_owned()]);
        assert_eq!(
            pilots.root_of("backlog:/b/docs/backlog.md#fp:0123456789abcdef"),
            Some(Path::new("/b"))
        );
        assert_eq!(pilots.root_of("backlog:/ab/docs/backlog.md##1"), None);
        pilots.refresh(&["/a".to_owned()]);
        assert_eq!(pilots.root_of("backlog:/b/docs/backlog.md##1"), None);
        assert_eq!(
            pilots.root_of("backlog:/a/docs/backlog.md##1"),
            Some(Path::new("/a"))
        );
    }

    #[tokio::test]
    async fn next_of_a_group_files_one_item_among_its_projects() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        for (root, text) in [
            (&a, "# Backlog\n\n- [x] A1. Done\n"),
            (&b, "# Backlog\n\n- [ ] B1. Router\n- [ ] B2. Docs\n"),
        ] {
            std::fs::create_dir_all(root.join("docs")).unwrap();
            std::fs::write(root.join("docs/backlog.md"), text).unwrap();
        }
        let c = dir.path().join("c");
        std::fs::create_dir_all(c.join("docs")).unwrap();
        std::fs::write(c.join("docs/backlog.md"), "# Backlog\n\n- [ ] C1. Other\n").unwrap();
        let mut graph = TaskGraph::open(dir.path().join("journal.db")).unwrap();
        let mut pilots = Pilots::default();
        let roots = [&a, &b, &c].map(|root| root.display().to_string());
        pilots.refresh(&roots);
        let (in_group, outside) = (a.clone(), b.clone());
        let lane = Lane {
            runs: &|_, _| false,
            places: &|_| 4,
            order: &|_| Vec::new(),
            go: &|_| false,
            group_go: &|root| (root == in_group || root == outside).then(|| "g".to_owned()),
            held: &|_| None,
            pending: &[],
            quota: None,
            paced: None,
            slow: None,
        };

        pilots.advance(&mut graph, &lane).await.unwrap();

        let titles = graph
            .nodes()
            .map(|node| node.title.clone())
            .collect::<Vec<_>>();
        assert_eq!(titles.len(), 1, "{titles:?}");
        assert!(titles[0].starts_with("B1. Router"), "{titles:?}");
    }

    /// 4v2t: a window that would run out before its reset slows the pilot down to the places
    /// the quota leaves, said with their number; it never stops it short of spent.
    #[tokio::test]
    async fn a_quota_that_runs_out_slows_the_pilot_down_and_says_to_how_many_places() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("p");
        std::fs::create_dir_all(root.join("docs")).unwrap();
        std::fs::write(
            root.join("docs/backlog.md"),
            "# Backlog\n\n- [ ] P1. Router\n- [ ] P2. Docs\n",
        )
        .unwrap();
        let mut graph = TaskGraph::open(dir.path().join("journal.db")).unwrap();
        let mut pilots = Pilots::default();
        pilots.refresh(&[root.display().to_string()]);
        let lane = Lane {
            runs: &|_, _| true,
            places: &|_| 1,
            order: &|_| Vec::new(),
            go: &|_| false,
            group_go: &|_| None,
            held: &|_| None,
            pending: &[],
            quota: None,
            paced: Some(1),
            slow: None,
        };

        let stops = pilots.advance(&mut graph, &lane).await.unwrap();
        assert!(stops.iter().all(|(_, stop)| stop.is_none()), "{stops:?}");
        assert_eq!(graph.nodes().count(), 1, "one item takes the one place");
        pilots.take_paces();
        pilots.advance(&mut graph, &lane).await.unwrap();

        let pace = pilots.take_paces().remove(0).1;
        assert_eq!(pace.code, Some(tmrw_web_types::PaceCode::QuotaPaced));
        assert_eq!(pace.params, vec!["1".to_owned()]);
    }

    #[tokio::test]
    async fn go_with_nothing_to_take_says_why() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("p");
        std::fs::create_dir_all(root.join("docs")).unwrap();
        std::fs::write(
            root.join("docs/backlog.md"),
            "# Backlog\n\n- [x] P1. Router\n",
        )
        .unwrap();
        let mut graph = TaskGraph::open(dir.path().join("journal.db")).unwrap();
        let mut pilots = Pilots::default();
        pilots.refresh(&[root.display().to_string()]);
        let lane = Lane {
            runs: &|_, _| true,
            places: &|_| 4,
            order: &|_| Vec::new(),
            go: &|_| true,
            group_go: &|_| None,
            held: &|_| None,
            pending: &[],
            quota: None,
            paced: None,
            slow: None,
        };

        pilots.advance(&mut graph, &lane).await.unwrap();

        let notes = pilots.take_notes();
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert!(
            notes[0].1.starts_with("Go: nothing starts, no open item"),
            "{notes:?}"
        );
    }

    #[tokio::test]
    async fn an_item_without_an_objective_follows_its_project() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("p");
        std::fs::create_dir_all(root.join("docs")).unwrap();
        std::fs::write(
            root.join("docs/backlog.md"),
            "# Backlog\n\n- [ ] P1. Router\n",
        )
        .unwrap();
        let mut graph = TaskGraph::open(dir.path().join("journal.db")).unwrap();
        let mut pilots = Pilots::default();
        pilots.refresh(&[root.display().to_string()]);
        let lane = Lane {
            runs: &|_, name| name.is_empty(),
            places: &|_| 4,
            order: &|_| Vec::new(),
            go: &|_| false,
            group_go: &|_| None,
            held: &|_| None,
            pending: &[],
            quota: None,
            paced: None,
            slow: None,
        };

        pilots.advance(&mut graph, &lane).await.unwrap();

        let titles = graph
            .nodes()
            .map(|node| node.title.clone())
            .collect::<Vec<_>>();
        assert_eq!(titles.len(), 1, "{titles:?}");
        assert!(titles[0].starts_with("P1. Router"), "{titles:?}");
    }

    #[tokio::test]
    async fn the_pilot_files_the_tickets_of_a_program_source() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("p");
        std::fs::create_dir_all(&root).unwrap();
        // A system binary answers each request: no script is written then run.
        let answer = r#"{"tickets":[{"ref":"T-1","title":"Router","state":"todo"},{"ref":"T-2","title":"Done","state":"delivered"}]}"#;
        let source = format!("cmd:/bin/echo {answer}");
        let dirs = tmrw_config::Dirs::from_env().unwrap();
        tmrw_config::SettingsStore::open(tmrw_config::Schema::builtin(), &root, dirs.config())
            .set_tickets_source(Some(&source))
            .unwrap();
        let mut graph = TaskGraph::open(dir.path().join("journal.db")).unwrap();
        let mut pilot = Pilot::new(root.clone());
        pilot
            .advance(&mut graph, |_| true, 4, false, &[])
            .await
            .unwrap();
        let nodes: Vec<(String, Option<String>)> = graph
            .nodes()
            .map(|node| (node.title.clone(), node.ticket.clone()))
            .collect();
        assert_eq!(
            nodes,
            [("Router".to_owned(), Some(format!("{source}#T-1")))]
        );
        assert!(pilot.owns(&format!("{source}#T-1")));
    }

    #[tokio::test]
    async fn the_pilot_takes_the_top_of_the_list_or_the_order_the_person_gave() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("p");
        std::fs::create_dir_all(root.join("docs")).unwrap();
        std::fs::write(
            root.join("docs/backlog.md"),
            "# Backlog\n\n- [ ] Loose\n\n## Goal\n\n- [ ] Framed\n",
        )
        .unwrap();
        let file = BacklogFile::at(root.join("docs/backlog.md"));
        let mut graph = TaskGraph::open(dir.path().join("journal.db")).unwrap();
        let mut pilot = Pilot::new(root.clone());
        pilot
            .advance(&mut graph, |_| true, 1, false, &[])
            .await
            .unwrap();
        let first = graph
            .nodes()
            .map(|node| node.title.clone())
            .collect::<Vec<_>>();
        assert_eq!(first, ["Loose"]);

        let mut graph = TaskGraph::open(dir.path().join("journal2.db")).unwrap();
        let framed = file.order().unwrap()[1].clone();
        let ranked = [format!("{} {framed}", file.id())];
        pilot
            .advance(&mut graph, |_| true, 1, false, &ranked)
            .await
            .unwrap();
        let first = graph
            .nodes()
            .map(|node| node.title.clone())
            .collect::<Vec<_>>();
        assert_eq!(first, ["Framed\n\nObjective: Goal"]);
    }

    #[test]
    fn the_independent_items_start_together_up_to_the_free_places() {
        let items = [
            Item::new("A1. Router in `crates/a/x.rs`", ""),
            Item::new("A2. Wire the router of A1", ""),
            Item::new("A3. Rename in `crates/a/x.rs`", ""),
            Item::new("A4. Docs", "in `docs/b.md`"),
            Item::new("A5. Tests", ""),
        ];
        assert_eq!(independent(&items, &[], 3), vec![0, 3, 4]);
        assert_eq!(independent(&items, &[], 1), vec![0]);
        assert_eq!(independent(&items, &[], 9), vec![0, 3, 4]);
        let flight = [Item::new("B1. Same file", "`docs/b.md`")];
        assert_eq!(
            independent(&items[3..], &flight, 2),
            vec![1],
            "a file in flight waits"
        );
        let flight = [Item::new("A1. Router", "")];
        assert_eq!(independent(&items[1..2], &flight, 2), Vec::<usize>::new());
    }

    #[test]
    fn small_neighbours_go_in_one_batch_of_three_at_most() {
        let small = |title: &str, body: &str| {
            let mut item = Item::new(title, body);
            item.small = true;
            item
        };
        let items = [
            small("A1. Fix `web/a.ts`", ""),
            small("A2. Label in `web/a.ts`", ""),
            Item::new("A3. Big rework of `web/a.ts`", ""),
            small("A4. Colour of `web/a.ts`", ""),
            small("A5. Typo in `web/a.ts`", ""),
            small("A6. Then A1", "`web/a.ts`"),
        ];
        let chosen = independent(&items, &[], 3);
        assert_eq!(chosen, vec![0]);
        let batches = Batches::of(&items, &[], &chosen);
        assert_eq!(
            batches.order(),
            vec![0, 1, 3],
            "small, same file, three at most"
        );
        assert_eq!(batches.neighbours(1).collect::<Vec<_>>(), vec![0, 3]);
        assert_eq!(batched(&["x#item:b".into()]), "\n\nTraité avec x#item:b");
        let flight = [Item::new("B1. Elsewhere", "`web/a.ts`")];
        assert_eq!(Batches::of(&items, &flight, &[0]).order(), vec![0]);
    }

    #[test]
    fn a_project_without_a_design_base_frames_one_before_its_first_interface_item() {
        let dir = tempfile::tempdir().unwrap();
        let store = TrackedStore::open(dir.path());
        let page = store
            .create_item(tmrw_work::NewItem {
                title: "Settings page".into(),
                status: Some(tmrw_work::Status::Todo),
                body: "## Files\n- web/page.tsx\n".into(),
                ..tmrw_work::NewItem::default()
            })
            .unwrap();
        propose_design_base(dir.path(), || tmrw_config::Level::ValidateDeliveries).unwrap();
        propose_design_base(dir.path(), || tmrw_config::Level::ValidateDeliveries).unwrap();
        let items = store.items().unwrap();
        let bases: Vec<_> = items
            .iter()
            .filter(|item| item.fields.contains_key(DESIGN_BASE))
            .collect();
        assert_eq!(bases.len(), 1, "filed once");
        assert_eq!(bases[0].status, tmrw_work::Status::Blocked);
        let page = items.iter().find(|item| item.id == page.id).unwrap();
        assert_eq!(page.after, [bases[0].id.clone()]);
        let other = tempfile::tempdir().unwrap();
        std::fs::write(other.path().join("tailwind.config.js"), "").unwrap();
        let store = TrackedStore::open(other.path());
        store
            .create_item(tmrw_work::NewItem {
                title: "Settings page".into(),
                status: Some(tmrw_work::Status::Todo),
                body: "## Files\n- web/page.tsx\n".into(),
                ..tmrw_work::NewItem::default()
            })
            .unwrap();
        propose_design_base(other.path(), || tmrw_config::Level::ValidateDeliveries).unwrap();
        assert_eq!(store.items().unwrap().len(), 1, "a base exists");
    }

    #[test]
    fn in_autopilot_the_design_base_takes_the_recommended_direction_and_says_it() {
        use tmrw_config::Level;
        let file_page = |dir: &Path| {
            TrackedStore::open(dir)
                .create_item(tmrw_work::NewItem {
                    title: "Settings page".into(),
                    status: Some(tmrw_work::Status::Todo),
                    body: "## Files\n- web/page.tsx\n".into(),
                    ..tmrw_work::NewItem::default()
                })
                .unwrap()
        };
        let dir = tempfile::tempdir().unwrap();
        let store = TrackedStore::open(dir.path());
        let page_id = file_page(dir.path()).id;
        propose_design_base(dir.path(), || Level::Autopilot).unwrap();
        propose_design_base(dir.path(), || Level::Autopilot).unwrap();
        let items = store.items().unwrap();
        let bases: Vec<_> = items
            .iter()
            .filter(|item| item.fields.contains_key(DESIGN_BASE))
            .collect();
        assert_eq!(bases.len(), 1);
        let base = bases[0];
        assert_eq!(base.status, tmrw_work::Status::Todo);
        assert!(!base.fields.contains_key(super::super::transitions::BLOCKED));
        assert!(!base.body.contains("choisir") && !base.body.contains("directions"));
        assert_eq!(base.sheet.decisions.len(), 1);
        let decision = &base.sheet.decisions[0];
        assert!(decision.reversible);
        assert_eq!(decision.answer.as_deref(), Some(RECOMMENDED));
        assert_eq!(decision.recommended.as_deref(), Some(RECOMMENDED));
        let page = items.iter().find(|item| item.id == page_id).unwrap();
        assert_eq!(page.after, [base.id.clone()]);

        let second = tempfile::tempdir().unwrap();
        let store = TrackedStore::open(second.path());
        file_page(second.path());
        propose_design_base(second.path(), || Level::ValidateDeliveries).unwrap();
        let blocked = store.items().unwrap();
        let blocked = blocked
            .iter()
            .find(|i| i.fields.contains_key(DESIGN_BASE))
            .unwrap();
        assert_eq!(blocked.status, tmrw_work::Status::Blocked);
        propose_design_base(second.path(), || Level::Autopilot).unwrap();
        let items = store.items().unwrap();
        let base = items.iter().find(|i| i.id == blocked.id).unwrap();
        assert_eq!(base.status, tmrw_work::Status::Todo);
        assert_eq!(base.sheet.decisions.len(), 1);

        let third = tempfile::tempdir().unwrap();
        let store = TrackedStore::open(third.path());
        file_page(third.path());
        propose_design_base(third.path(), || Level::ValidateDeliveries).unwrap();
        let id = store
            .items()
            .unwrap()
            .iter()
            .find(|i| i.fields.contains_key(DESIGN_BASE))
            .unwrap()
            .id
            .clone();
        store
            .update_item(&id, |item| {
                item.fields.insert(
                    super::super::transitions::BLOCKED.to_owned(),
                    "autre raison".into(),
                );
            })
            .unwrap();
        propose_design_base(third.path(), || Level::Autopilot).unwrap();
        let items = store.items().unwrap();
        assert_eq!(
            items.iter().find(|i| i.id == id).unwrap().status,
            tmrw_work::Status::Blocked
        );
    }

    fn put_item(root: &Path, id: &str, rank: &str, status: &str, after: &str, title: &str) {
        let dir = root.join(".tmrw/backlog");
        std::fs::create_dir_all(&dir).unwrap();
        let after = if after.is_empty() {
            String::new()
        } else {
            format!("after:\n  - {after}\n")
        };
        std::fs::write(
            dir.join(format!("{id}.md")),
            format!("---\nid: {id}\ntitle: {title}\nstatus: {status}\nrank: {rank}\n{after}---\n"),
        )
        .unwrap();
    }

    #[tokio::test]
    async fn the_pilot_takes_a_tracked_item_once_its_predecessors_are_done() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("p");
        put_item(&root, "aaaa", "a", "todo", "", "Alpha");
        put_item(&root, "bbbb", "b", "todo", "aaaa", "Beta");
        put_item(&root, "cccc", "c", "todo", "", "Gamma");
        put_item(&root, "dddd", "d", "proposed", "", "Delta");
        put_item(&root, "eeee", "e", "blocked", "", "Epsilon");
        put_item(&root, "ffff", "f", "done", "", "Zeta");
        let mut graph = TaskGraph::open(dir.path().join("journal.db")).unwrap();
        let mut pilot = Pilot::new(root.clone());
        pilot
            .advance(&mut graph, |_| true, 4, false, &[])
            .await
            .unwrap();
        let titles = graph
            .nodes()
            .map(|node| node.title.clone())
            .collect::<Vec<_>>();
        assert_eq!(titles, ["Alpha", "Gamma"], "independent items go together");
        let ticket = graph.nodes().next().unwrap().ticket.clone().unwrap();
        assert_eq!(ticket, format!("tracked:{}#item:aaaa", root.display()));
        assert!(pilot.owns(&ticket));

        put_item(&root, "aaaa", "a", "done", "", "Alpha");
        pilot
            .advance(&mut graph, |_| true, 4, false, &[])
            .await
            .unwrap();
        let titles = graph
            .nodes()
            .map(|node| node.title.clone())
            .collect::<Vec<_>>();
        assert_eq!(titles, ["Alpha", "Gamma", "Beta"]);
    }

    /// Seen on the VPS: tickets to do in a new project, the pilot on, a weekend with the default
    /// account past half its window; nothing started and the pilot said « no open item: each
    /// one is delivered, proposed or waits for its predecessors ». It says why it waits.
    #[tokio::test]
    async fn items_held_by_their_hours_are_said_held_never_nothing_left() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("p");
        put_item(&root, "aaaa", "a", "todo", "", "Alpha");
        let mut graph = TaskGraph::open(dir.path().join("journal.db")).unwrap();
        let mut pilots = Pilots::default();
        pilots.refresh(&[root.display().to_string()]);
        let why = "paused for the off hours: the default account's window is at 59 %";
        let mut lane = Lane {
            runs: &|_, _| false,
            places: &|_| 4,
            order: &|_| Vec::new(),
            go: &|_| false,
            group_go: &|_| None,
            held: &|_| Some(Why::new(PaceCode::OffHours, why).with(["59".to_owned()])),
            pending: &[],
            quota: None,
            paced: None,
            slow: None,
        };
        pilots.advance(&mut graph, &lane).await.unwrap();
        let paces = pilots.take_paces();
        assert_eq!(paces[0].1.reason.as_deref(), Some(why));
        assert_eq!(paces[0].1.code, Some(PaceCode::OffHours));
        assert_eq!(paces[0].1.params, ["59"]);
        assert!(pilots.take_notes().is_empty(), "no « nothing left » report");
        assert_eq!(graph.nodes().count(), 0);

        // A manual objective: no budget to name, the reason still is not « nothing left ».
        lane.held = &|_| None;
        pilots.advance(&mut graph, &lane).await.unwrap();
        let pace = pilots.take_paces().remove(0).1;
        assert_eq!(pace.reason.as_deref(), Some(HELD));
        assert_eq!(pace.code, Some(PaceCode::Held));

        // The person asks for the next one: it starts whatever the hours.
        lane.go = &|_| true;
        pilots.advance(&mut graph, &lane).await.unwrap();
        assert_eq!(graph.nodes().count(), 1);
    }

    /// Seen in the e2e: between the merge of A and its item marked done, B (after A) is not open
    /// yet; the pilot left « Nothing left to do » and stood by.
    #[tokio::test]
    async fn an_item_waiting_for_its_predecessor_is_not_nothing_left() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("p");
        put_item(&root, "aaaa", "a", "doing", "", "Alpha");
        put_item(&root, "bbbb", "b", "todo", "aaaa", "Beta");
        let mut graph = TaskGraph::open(dir.path().join("journal.db")).unwrap();
        let mut pilot = Pilot::new(root.clone());
        pilot
            .advance(&mut graph, |_| true, 4, false, &[])
            .await
            .unwrap();
        assert!(pilot.idle_reason().sentence.starts_with(NOTHING_OPEN));
        assert!(!pilot.nothing_left(), "{}", pilot.idle_reason());
        assert_eq!(pilot.standby(&graph, false), None);

        put_item(&root, "aaaa", "a", "done", "", "Alpha");
        put_item(&root, "bbbb", "b", "done", "aaaa", "Beta");
        pilot
            .advance(&mut graph, |_| true, 4, false, &[])
            .await
            .unwrap();
        assert!(pilot.nothing_left(), "{}", pilot.idle_reason());
    }

    #[test]
    fn the_next_member_of_a_batch_goes_on_from_the_planner_of_the_previous_one() {
        let dir = tempfile::tempdir().unwrap();
        let mut graph = TaskGraph::open(dir.path().join("journal.db")).unwrap();
        let mut plan = |title: &str, ticket: &str| {
            graph
                .add(NewNode {
                    kind: NodeKind::Plan,
                    title: title.into(),
                    ticket: Some(ticket.into()),
                    depends_on: vec![],
                    branch: None,
                    worktree: None,
                })
                .unwrap()
        };
        let lead = plan("A\n\nTraité avec x#item:b", "x#item:a");
        let next = plan("B\n\nTraité avec x#item:a", "x#item:b");
        let alone = plan("C", "x#item:c");
        graph.start(lead, "lead", None, None).unwrap();
        let run = TaskRun {
            node: lead,
            session_id: "lead".into(),
            issue: String::new(),
            cost_micro_usd: None,
            proofs: vec![],
        };
        graph.finish(lead, true, run).unwrap();
        let node = |id| graph.node(id).unwrap().clone();
        assert_eq!(batch_session(&graph, &node(next)).as_deref(), Some("lead"));
        assert_eq!(batch_session(&graph, &node(alone)), None);
        assert_eq!(batch_session(&graph, &node(lead)), None);
    }

    #[tokio::test]
    async fn an_item_given_back_after_a_failed_pr_is_filed_again_even_when_a_sibling_merged() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("p");
        put_item(&root, "aaaa", "a", "done", "", "Alpha");
        put_item(&root, "bbbb", "b", "todo", "aaaa", "Beta");
        let mut graph = TaskGraph::open(dir.path().join("journal.db")).unwrap();
        let ticket = format!("tracked:{}#item:bbbb", root.display());
        let mut end = |kind, success| {
            let id = graph
                .add(NewNode {
                    kind,
                    title: "Beta".into(),
                    ticket: Some(ticket.clone()),
                    depends_on: vec![],
                    branch: None,
                    worktree: None,
                })
                .unwrap();
            let run = TaskRun {
                node: id,
                session_id: "s".into(),
                issue: if success { "merged" } else { "crash loop" }.into(),
                cost_micro_usd: None,
                proofs: vec![],
            };
            graph.finish(id, success, run).unwrap();
        };
        end(NodeKind::Plan, true);
        end(NodeKind::Pr, false);
        end(NodeKind::Pr, true);
        let mut pilot = Pilot::new(root.clone());
        let filed = pilot
            .advance(&mut graph, |_| true, 4, false, &[])
            .await
            .unwrap();
        assert!(filed, "{}", pilot.idle_reason());
        assert_eq!(graph.nodes().last().unwrap().kind, NodeKind::Plan);
    }

    #[tokio::test]
    async fn the_pilot_takes_a_ready_item_first_and_never_one_being_framed() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("p");
        put_item(&root, "aaaa", "a", "todo", "", "Alpha");
        put_item(&root, "bbbb", "b", "framing", "", "Beta");
        put_item(&root, "cccc", "c", "ready", "", "Gamma");
        put_item(&root, "ffff", "f", "done", "", "Zeta");
        let mut graph = TaskGraph::open(dir.path().join("journal.db")).unwrap();
        let mut pilot = Pilot::new(root.clone());
        let titles = |graph: &TaskGraph| graph.nodes().map(|n| n.title.clone()).collect::<Vec<_>>();
        pilot
            .advance(&mut graph, |_| true, 1, false, &[])
            .await
            .unwrap();
        assert_eq!(titles(&graph), ["Gamma"]);
        pilot
            .advance(&mut graph, |_| true, 4, false, &[])
            .await
            .unwrap();
        assert_eq!(titles(&graph), ["Gamma", "Alpha"]);
    }

    #[tokio::test]
    async fn an_item_waiting_for_its_merge_gives_its_place_to_the_next() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("p");
        put_item(&root, "dddd", "a", "done", "", "Delivered");
        put_item(&root, "aaaa", "b", "todo", "", "Alpha");
        put_item(&root, "bbbb", "c", "todo", "", "Beta");
        let mut graph = TaskGraph::open(dir.path().join("journal.db")).unwrap();
        let mut pilot = Pilot::new(root.clone());
        pilot
            .advance(&mut graph, |_| true, 1, false, &[])
            .await
            .unwrap();
        let titles = |graph: &TaskGraph| graph.nodes().map(|n| n.title.clone()).collect::<Vec<_>>();
        assert_eq!(titles(&graph), ["Alpha"]);
        let plan = graph.nodes().next().unwrap().clone();
        let run = |issue: &str| TaskRun {
            node: plan.id,
            session_id: "s".into(),
            issue: issue.into(),
            cost_micro_usd: None,
            proofs: vec![],
        };
        graph.finish(plan.id, true, run("exited")).unwrap();
        let pr = graph
            .add(NewNode {
                kind: NodeKind::Pr,
                title: "Alpha step".into(),
                ticket: plan.ticket.clone(),
                depends_on: vec![],
                branch: None,
                worktree: None,
            })
            .unwrap();
        assert!(
            !pilot
                .advance(&mut graph, |_| true, 1, false, &[])
                .await
                .unwrap(),
            "a step at work holds the place"
        );
        graph.wait_for_decision(pr).unwrap();
        pilot
            .advance(&mut graph, |_| true, 1, false, &[])
            .await
            .unwrap();
        assert_eq!(
            titles(&graph),
            ["Alpha", "Alpha step", "Beta"],
            "the next item starts while Alpha waits for its merge, and Alpha is not filed again"
        );
    }

    #[tokio::test]
    async fn a_new_project_names_the_merge_decision_it_waits_for() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("p");
        put_item(&root, "aaaa", "a", "todo", "", "Alpha");
        put_item(&root, "bbbb", "b", "todo", "", "Beta");
        let mut graph = TaskGraph::open(dir.path().join("journal.db")).unwrap();
        let mut pilot = Pilot::new(root.clone());
        pilot
            .advance(&mut graph, |_| true, 4, false, &[])
            .await
            .unwrap();
        let plan = graph.nodes().next().unwrap().clone();
        graph
            .finish(
                plan.id,
                true,
                TaskRun {
                    node: plan.id,
                    session_id: "s".into(),
                    issue: "exited".into(),
                    cost_micro_usd: None,
                    proofs: vec![],
                },
            )
            .unwrap();
        let pr = graph
            .add(NewNode {
                kind: NodeKind::Pr,
                title: "Alpha step".into(),
                ticket: plan.ticket.clone(),
                depends_on: vec![],
                branch: None,
                worktree: None,
            })
            .unwrap();
        assert!(
            !pilot
                .advance(&mut graph, |_| true, 4, false, &[])
                .await
                .unwrap()
        );
        assert_eq!(pilot.idle_reason().code, PaceCode::Fresh);
        graph.wait_for_decision(pr).unwrap();
        assert!(
            !pilot
                .advance(&mut graph, |_| true, 4, false, &[])
                .await
                .unwrap()
        );
        assert_eq!(graph.nodes().count(), 2, "nothing more filed");
        let why = pilot.idle_reason();
        assert_eq!(why.code, PaceCode::Decision);
        assert_eq!(why.params, ["Alpha"]);
        assert!(
            why.sentence
                .contains("waits for your decision: merge of Alpha")
        );
        assert!(!why.sentence.contains("limit of items in progress"));
    }

    #[tokio::test]
    async fn the_pilot_starts_nothing_while_the_limit_of_items_in_progress_is_reached() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("p");
        put_item(&root, "aaaa", "a", "doing", "", "Alpha");
        put_item(&root, "bbbb", "b", "todo", "", "Beta");
        put_item(&root, "cccc", "c", "todo", "", "Gamma");
        let store = TrackedStore::open(&root);
        store.set_board(Some(2), None).unwrap();
        let mut graph = TaskGraph::open(dir.path().join("journal.db")).unwrap();
        let mut pilot = Pilot::new(root.clone());
        pilot
            .advance(&mut graph, |_| true, 4, false, &[])
            .await
            .unwrap();
        let titles = |graph: &TaskGraph| graph.nodes().map(|n| n.title.clone()).collect::<Vec<_>>();
        assert_eq!(
            titles(&graph),
            ["Beta"],
            "one place left under the limit of 2"
        );
        put_item(&root, "bbbb", "b", "doing", "", "Beta");
        assert!(
            !pilot
                .advance(&mut graph, |_| true, 4, false, &[])
                .await
                .unwrap()
        );
        assert!(
            pilot
                .idle_reason()
                .sentence
                .contains("limit of items in progress")
        );
        assert_eq!(titles(&graph), ["Beta"]);
        pilot
            .advance(&mut graph, |_| true, 4, true, &[])
            .await
            .unwrap();
        assert_eq!(
            titles(&graph),
            ["Beta", "Gamma"],
            "the person can go over it"
        );
    }

    #[tokio::test]
    async fn the_default_backlog_file_is_ignored_beside_the_tracked_backlog_and_said_once() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("p");
        put_item(&root, "aaaa", "a", "todo", "", "Alpha");
        std::fs::create_dir_all(root.join("docs")).unwrap();
        std::fs::write(
            root.join("docs/backlog.md"),
            "# Backlog\n\n- [ ] M1. From the file\n",
        )
        .unwrap();
        let mut graph = TaskGraph::open(dir.path().join("journal.db")).unwrap();
        let mut pilots = Pilots::default();
        pilots.refresh(&[root.display().to_string()]);
        let lane = Lane {
            runs: &|_, _| true,
            places: &|_| 4,
            order: &|_| Vec::new(),
            go: &|_| false,
            group_go: &|_| None,
            held: &|_| None,
            pending: &[],
            quota: None,
            paced: None,
            slow: None,
        };

        let stops = pilots.advance(&mut graph, &lane).await.unwrap();

        assert!(stops.is_empty(), "no stop: {stops:?}");
        let titles = graph
            .nodes()
            .map(|node| node.title.clone())
            .collect::<Vec<_>>();
        assert_eq!(titles, ["Alpha"], "the tracked backlog is the source");
        let notes = pilots.take_notes();
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert!(
            notes[0].1.contains("docs/backlog.md is ignored")
                && notes[0].1.contains(".tmrw/backlog"),
            "{notes:?}"
        );
        pilots.advance(&mut graph, &lane).await.unwrap();
        assert!(pilots.take_notes().is_empty(), "said once");
    }

    #[test]
    fn two_sources_stop_the_pilot_with_a_clear_reason() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("p");
        put_item(&root, "aaaa", "a", "todo", "", "Alpha");
        let graph = TaskGraph::open(dir.path().join("journal.db")).unwrap();
        let pilot = Pilot::new(root.clone());
        assert_eq!(pilot.stop(&graph, &[], None), None);
        std::fs::write(
            root.join(".tmrw/tmrw.jsonc"),
            r#"{ "tickets": { "source": "github:me/p" } }"#,
        )
        .unwrap();
        let Some(Stop::Sources(why)) = pilot.stop(&graph, &[], None) else {
            panic!("two sources must stop the pilot");
        };
        assert!(
            why.contains(".tmrw/backlog") && why.contains("github:me/p"),
            "{why}"
        );
        for tracker in [
            "linear:ENG",
            "jira:PROJ",
            "github-project:me/1",
            "cmd:./tickets.sh",
        ] {
            std::fs::write(
                root.join(".tmrw/tmrw.jsonc"),
                format!(r#"{{ "tickets": {{ "source": "{tracker}" }} }}"#),
            )
            .unwrap();
            let Some(Stop::Sources(why)) = pilot.stop(&graph, &[], None) else {
                panic!("{tracker} and .tmrw/backlog must stop the pilot");
            };
            assert!(
                why.contains(".tmrw/backlog") && why.contains(tracker),
                "{why}"
            );
        }
    }

    fn entry(project: &str, kind: InboxKind, reversible: bool) -> InboxEntry {
        InboxEntry {
            id: "e".into(),
            session: tmrw_core::SessionId("s".into()),
            project: project.into(),
            kind,
            question: serde_json::json!({}),
            recommendation: None,
            reversible,
            due_at: None,
            state: tmrw_core::InboxState::Pending,
            answer: None,
            settled_by: None,
            created_at: 0,
            updated_at: 0,
        }
    }

    #[test]
    fn a_pr_that_fails_twice_on_the_same_cause_stops_the_pilot_unless_tracked() {
        let dir = tempfile::tempdir().unwrap();
        let mut graph = TaskGraph::open(dir.path().join("journal.db")).unwrap();
        let pilot = Pilot::new(PathBuf::from("/p"));
        let ticket = "backlog:/p/docs/backlog.md#fp:1";
        let mut add = |kind: NodeKind, title: &str, depends_on: Vec<NodeId>| {
            graph
                .add(NewNode {
                    kind,
                    title: title.into(),
                    ticket: Some(ticket.into()),
                    depends_on,
                    branch: None,
                    worktree: None,
                })
                .unwrap()
        };
        let plan = add(NodeKind::Plan, "Todo app (objective: Demo)", vec![]);
        let api = add(NodeKind::Pr, "# Task\napi", vec![]);
        add(NodeKind::Pr, "# Task\nweb", vec![api]);
        let run = |node: NodeId, issue: &str| TaskRun {
            node,
            session_id: "s".into(),
            issue: issue.into(),
            cost_micro_usd: None,
            proofs: vec![],
        };
        graph.finish(plan, true, run(plan, "exited")).unwrap();
        let issue = format!(
            "{}: The proof commands failed",
            super::super::review::SAME_TWICE
        );
        graph.finish(api, false, run(api, &issue)).unwrap();
        let stop = pilot.stop(&graph, &[], None);
        assert_eq!(
            stop,
            Some(Stop::Failures("Todo app".into())),
            "the web PR behind it never starts: the API PR is the last attempt"
        );
        assert!(stop.unwrap().reason().contains("keeps failing"));
        let tracked = graph
            .add(NewNode {
                kind: NodeKind::Pr,
                title: "# Task\nother".into(),
                ticket: Some("tracked:/p#item:psew".into()),
                depends_on: vec![],
                branch: None,
                worktree: None,
            })
            .unwrap();
        graph.finish(tracked, false, run(tracked, &issue)).unwrap();
        assert_eq!(
            pilot.failed_twice(&graph).as_deref(),
            Some("Todo app"),
            "a tracked item is blocked alone"
        );
    }

    #[test]
    fn the_pilot_stops_only_on_an_exception_and_says_why() {
        let dir = tempfile::tempdir().unwrap();
        let mut graph = TaskGraph::open(dir.path().join("journal.db")).unwrap();
        let pilot = Pilot::new(PathBuf::from("/p"));
        let mut file = |state: NodeState| {
            let id = graph
                .add(NewNode {
                    kind: NodeKind::Plan,
                    title: "A1. Router (objective: Lot)".into(),
                    ticket: Some("backlog:/p/docs/backlog.md#fp:1".into()),
                    depends_on: vec![],
                    branch: None,
                    worktree: None,
                })
                .unwrap();
            let run = TaskRun {
                node: id,
                session_id: "s".into(),
                issue: "crash loop".into(),
                cost_micro_usd: None,
                proofs: vec![],
            };
            if state == NodeState::Failed {
                graph.finish(id, false, run).unwrap();
            }
        };
        file(NodeState::Failed);
        assert_eq!(
            pilot.stop(&graph, &[], None),
            None,
            "one failure is tried again"
        );
        let other = [entry("/q", InboxKind::Question, true)];
        assert_eq!(pilot.stop(&graph, &other, None), None, "another project");
        let question = [entry("/p", InboxKind::Question, true)];
        assert_eq!(pilot.stop(&graph, &question, None), Some(Stop::Question));
        let mut decided = entry("/p", InboxKind::Framing, true);
        decided.due_at = Some(1);
        assert_eq!(
            pilot.stop(&graph, &[decided], None),
            None,
            "a question that applies by itself after its delay does not stop the pilot"
        );
        let merge = [entry("/p", InboxKind::Merge, false)];
        assert_eq!(
            pilot.stop(&graph, &merge, None),
            None,
            "a merge that waits holds its own item, the independent ones go on"
        );
        let wipe = [entry("/p", InboxKind::Escalation, false)];
        assert_eq!(pilot.stop(&graph, &wipe, None), Some(Stop::Irreversible));
        let ended = [entry("/p", InboxKind::Notice, false)];
        assert_eq!(
            pilot.stop(&graph, &ended, None),
            None,
            "the notice of a background session that ended decides nothing"
        );
        let quota = pilot.stop(&graph, &[], Some("5h 96 % · 2026-12-13 18:00 UTC"));
        let quota = quota.unwrap();
        assert_eq!(
            quota.reason(),
            "paused until the quota resets (5h 96 % · 2026-12-13 18:00 UTC), it resumes by itself"
        );
        assert_eq!(
            Stop::wire(&quota.reason()).detail.as_deref(),
            Some("5h 96 % · 2026-12-13 18:00 UTC")
        );
        for stop in [
            Stop::Question,
            Stop::Irreversible,
            Stop::Quota("x".into()),
            Stop::Failures("A1".into()),
            Stop::Sources("two".into()),
        ] {
            let kind = Stop::wire(&stop.reason()).kind;
            assert_eq!(
                matches!(stop, Stop::Question),
                kind == tmrw_web_types::AutonomyStopKind::Question
            );
            assert_eq!(
                matches!(stop, Stop::Quota(_)),
                kind == tmrw_web_types::AutonomyStopKind::Quota
            );
        }
        let mut graph = graph;
        let fail = |graph: &mut TaskGraph, issue: &str| {
            let id = graph
                .add(NewNode {
                    kind: NodeKind::Plan,
                    title: "A1. Router (objective: Lot)".into(),
                    ticket: Some("backlog:/p/docs/backlog.md#fp:1".into()),
                    depends_on: vec![],
                    branch: None,
                    worktree: None,
                })
                .unwrap();
            let run = TaskRun {
                node: id,
                session_id: "s".into(),
                issue: issue.into(),
                cost_micro_usd: None,
                proofs: vec![],
            };
            graph.finish(id, false, run).unwrap();
        };
        fail(&mut graph, "crash loop");
        fail(
            &mut graph,
            super::super::relaunch::Interruption::Person.issue(),
        );
        assert_eq!(
            pilot.stop(&graph, &[], None),
            None,
            "two failures and a stop by the person start it again"
        );
        fail(&mut graph, "crash loop");
        let stop = pilot.stop(&graph, &[], None).unwrap();
        assert_eq!(stop, Stop::Failures("A1. Router".into()));
        assert!(stop.reason().contains("keeps failing"), "{}", stop.reason());
    }
}
