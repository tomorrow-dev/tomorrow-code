//! The executor of the task graph: on a beat, it settles the nodes that run (done, failed, parked
//! for a lost heartbeat, relaunched when no session lives), then starts the ready nodes of kind
//! PR that the admission control lets in, one fresh session each, and tells the clients.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use serde_json::json;
use tmrw_config::Probe;
use tmrw_context::AgentRole;
use tmrw_core::{
    Admission, Bounds, Estimate, Event, Footprints, GoalPlan, InboxEntry, InboxKind, InboxState,
    Load, Mechanics, Method, MethodPhase, NodeMemory, QuotaWindow, Router, SessionId,
    SupervisorBrief, SupervisorDecision, SupervisorEvent, WindowPace,
};
use tmrw_provider::AccountRegistry;
use tmrw_store::{
    Criterion, Journal, LedgerEntry, LedgerKind, MissionLedger, NewNode, NodeId, NodeKind,
    NodeState, TaskGraph, TaskNode, TaskRun,
};
use tmrw_web_types::PaceCode;
use tmrw_work::Status;
use tmrw_worktree::{Request, WorktreeSettings, Worktrees, repository};
use tokio::sync::broadcast;

use super::federation::Federation;
use super::incidents::{IncidentKind, Incidents};
use super::jobs::{Card, JobState, Jobs, Launch};
use super::pilot::{Pilots, Why};
use super::planning::Planning;
use super::review::{self, ATTEMPTS, Verdict};
use super::transitions::{Change, Transitions};
use crate::session::{PHASE_CORE_VAR, PhaseCore};

/// The pause between two looks at the graph.
const BEAT: Duration = Duration::from_secs(5);
/// The file, beside the journal, of what the nodes of each project took of the memory at most.
const FOOTPRINTS: &str = "footprints.json";
/// The file, beside the journal, of where each item in flight stands and since when: an hour
/// without moving is counted across restarts of the daemon.
const PROGRESS: &str = "progress.json";
/// How often the pilot writes the health of the milestones.
const HEALTH_EVERY: Duration = Duration::from_secs(60);
/// How often the done items are checked against the main branch, and the merged worktrees swept.
const AUDIT_EVERY: Duration = Duration::from_secs(3600);
/// How long an item in flight may run without moving before « À toi » gets it.
const NO_PROGRESS_AFTER: Duration = Duration::from_secs(3600);
/// How often the progress of the items in flight is looked at.
const PROGRESS_EVERY: Duration = Duration::from_secs(300);
/// The provider whose windows pace the engine.
/// The model of the planner sessions: the strong one.
/// The title of a supervision node starts with this, then the id of the PR node it looks at.
const GRANT: &str = "OK";
const LATER: &str = "Plus tard";
/// The answers to a step whose worktree disappeared.
const RELAUNCH: &str = "Relancer l'étape";
const ABANDON: &str = "Abandonner";
/// The same merge failure this many times in a row stops the retries: the failure path takes it.
const MERGE_REPEATS: u32 = 3;
/// How the run of a step whose project folder kept it from merging ends: the person settles it.
const FOLDER_BLOCKS: &str = "blocked by the project folder: ";
const SUPERVISION_OF: &str = "supervision of node ";
const PACED_PROVIDER: &str = "anthropic";
/// The answer « Ne pas fusionner » gives a merge: the agent works again with the reason.
const REWORK: &str = "rework";
/// The answer « Commiter ces changements » to a merge held by a modified project folder.
const COMMIT_BASE: &str = "commit_base";
/// The answer « Les mettre de côté »: a named stash, never lost.
const STASH_BASE: &str = "stash_base";
/// How the executor names its work to the person.
/// The file of the folder of a node where its session writes the report of its mission.
const MISSION_REPORT: &str = "mission-report.json";
const NAMING: &str = "\n\nWhen you name a ticket or a step to the person (a commit, a message, a question), cite its title, never its id alone nor the heading `# Task`.";
/// ADR 0023, organisation: a task list only for work of three actions or more, and subagents only
/// where they pay. A task left open still sends the node back to its executor.
const ORGANISATION: &str = "\n\nUse subagents (Agent) where they pay: a read-only search across the code, independent pieces in separate places, a cold second opinion on your change, running the tests. At most three at a time, each with a precise brief; they spend the budget of this ticket and start no subagent of their own. Do the rest yourself.";
/// How a step of the pilot is delivered, over what the instructions of the machine say of pull
/// requests and merges (qczt: a global CLAUDE.md asked for a PR and `merge-ok` in the sessions of
/// the pilot, which tmrw never writes): the engine merges, the session commits.
const DELIVERY: &str = "\n\n## How this step is delivered\nThe engine of tmrw delivers this step: once you stop, it runs the proofs and the checks, then merges the branch itself. Commit on this branch and stop: open no pull request, push nothing, merge nothing, run no `merge-ok` nor `senior-mode` command, whatever the instructions of this machine (CLAUDE.md, a plugin) say of pull requests and merges. Read a file with the Read tool before you Edit or Write it: one seen only through `cat`, `grep` or `sed` in Bash cannot be edited.";

pub(super) struct Executor {
    journal: PathBuf,
    graph: TaskGraph,
    jobs: Arc<Jobs>,
    events: broadcast::Sender<String>,
    admission: Admission,
    /// The folder nodes without a worktree of their own run in; its disk is the one measured.
    root: PathBuf,
    registry: AccountRegistry,
    /// Why each ready node waits, as the clients read it.
    waits: BTreeMap<NodeId, String>,
    /// The worktree and branch made for a node that starts, until the graph holds them.
    places: super::places::Places,
    pilots: Pilots,
    /// What the engine writes into the tracked backlogs, flushed at the end of each beat.
    transitions: Transitions,
    /// The failed nodes whose item was already sent back to `todo`.
    reported: BTreeSet<NodeId>,
    /// The method of the plugins, or the built-in one: which skill each phase calls.
    method: Method,
    /// The proof and boundary commands a plugin brings.
    mechanics: Mechanics,
    /// The installed hub that proves interfaces, which the items of the interface follow.
    ui_hub: Option<tmrw_core::Hub>,
    /// The hosts that take the PR nodes the local machine has no room for.
    federation: Federation,
    /// The fast guard profile: a node whose proofs are green merges without the cold reviewer.
    fast: bool,
    /// The model of each role of the engine.
    models: tmrw_core::RoleModels,
    /// The queue « after the reopening »: the account the next item starts on.
    quota: Option<Arc<super::quota::Steward>>,
    /// Asks the provider where the windows stand while the pilot waits for them; unset in tests.
    probe: Option<super::quota::Probe>,
    /// The account the nodes start on while the default one is full.
    account: Option<String>,
    /// The 7-day window slows the pilot to one step: its use (%) and the hour it resets.
    slow: Option<(u8, String)>,
    /// When the periodic sweep of the idle build caches last ran.
    swept: Instant,
    /// The trust projects earn before their deliveries merge by themselves (D4a); unset in tests.
    trust: Option<super::trust::Trust>,
    /// When the pilot last wrote the health of the milestones.
    judged: Instant,
    /// The daemon log; unset in tests.
    log: Option<super::channels::Logger>,
    /// What the last nodes of each project took of the memory at most.
    footprints: Footprints,
    /// The tickets the person started while the pilot of their project was paused: their nodes
    /// go on, the pause holds the others.
    asked: BTreeSet<String>,
    /// What was already told about the shared environment of each project, so it is told once.
    env_told: BTreeSet<String>,
    /// The projects whose pilot is on and whose environment was looked at since it came on.
    ignited: BTreeSet<String>,
    /// The proofs that run in the background while the steps work.
    live: super::live_proofs::LiveProofs,
    /// The installs of the shared environments, run off this loop.
    preparations: tmrw_worktree::Preparations,
    /// When the done items were last checked against the main branch, and whether an item passed
    /// done since, which asks for a check at the next beat.
    audited: Instant,
    audit_due: bool,
    /// The done items already checked: their delivery stays on the main branch.
    checked: BTreeSet<String>,
    /// What each item still to do has been held by, since when, and whether « À toi » said it.
    stalls: BTreeMap<String, (String, Instant, bool)>,
    /// Where each item in flight stands (its merged steps, its commits off the main branch, its
    /// green proofs, its status), since when, and whether « À toi » was asked; kept in
    /// [`PROGRESS`].
    progress: BTreeMap<String, (String, SystemTime, bool)>,
    /// When the progress of the items in flight was last looked at.
    progress_seen: Instant,
    /// When the merged worktrees of the agents were last swept.
    pruned: Instant,
    /// Whether this machine can take the captures of the visual proof now.
    browser: fn() -> bool,
    /// Takes the captures of a published page into a folder, off this loop.
    capture: fn(PathBuf, String),
    /// Takes the captures of the step at a worktree into its proof folder, on its dev server
    /// (fb7c); why they could not be taken otherwise.
    shoot: fn(&Path, &Path) -> Result<(), outputs::ShotFailure>,
}

/// When a reversible recommendation filed at `now` applies by itself after `delay`, as one a
/// session parks; `None` when it never does (`askTimeoutMinutes: 0`).
fn due(now: i64, delay: Duration) -> Option<i64> {
    (!delay.is_zero())
        .then(|| now.saturating_add(i64::try_from(delay.as_millis()).unwrap_or(i64::MAX)))
}

impl Executor {
    /// Sets the guard profile (`fast` or `safe`).
    pub(super) fn with_profile(mut self, profile: &str) -> Self {
        self.fast = profile != "safe";
        self
    }

    /// Sets the installed hub that proves interfaces, which the items of the interface follow.
    pub(super) fn with_ui_hub(mut self, hub: Option<tmrw_core::Hub>) -> Self {
        self.ui_hub = hub;
        self
    }

    /// Sets the models of the roles (`executorModel`, `strongModel`).
    pub(super) fn with_models(mut self, models: tmrw_core::RoleModels) -> Self {
        self.models = models;
        self
    }

    /// Removes the build cache of the worktrees no running node uses and that were idle for
    /// `min_idle` at least; each removal is a row of the journal.
    fn free_build_caches(&self, min_idle: Duration, reason: &str) {
        let busy: Vec<_> = self
            .graph
            .running()
            .into_iter()
            .filter_map(|node| node.worktree.clone())
            .chain(self.places.paths().cloned())
            .collect();
        let trees: Vec<PathBuf> = self
            .graph
            .nodes()
            .filter_map(|node| node.worktree.clone())
            .filter(|tree| !busy.contains(tree))
            .map(PathBuf::from)
            .collect();
        let freed =
            super::build_cache::free(&self.journal, &trees, min_idle, reason, SystemTime::now());
        if freed > 0 {
            tracing::info!("build caches removed ({reason}): {} MB", freed >> 20);
        }
    }
}

impl Executor {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn new(
        journal: PathBuf,
        graph: TaskGraph,
        jobs: Arc<Jobs>,
        events: broadcast::Sender<String>,
        admission: Admission,
        registry: AccountRegistry,
        method: Method,
        mechanics: Mechanics,
        federation: Federation,
    ) -> Self {
        let places = super::places::Places::open(journal.with_file_name("places.json"));
        let footprints = std::fs::read_to_string(journal.with_file_name(FOOTPRINTS))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        let progress = std::fs::read_to_string(journal.with_file_name(PROGRESS))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        // A failure the graph already holds was applied by an earlier run: a restart never
        // replays it onto an item done or unblocked by hand since.
        let reported = graph
            .nodes()
            .filter(|node| node.state == NodeState::Failed)
            .map(|node| node.id)
            .collect();
        Self {
            journal,
            graph,
            jobs,
            events,
            admission,
            pilots: Pilots::default(),
            transitions: Transitions::default(),
            reported,
            root: std::env::current_dir().unwrap_or_default(),
            registry,
            waits: BTreeMap::new(),
            places,
            method,
            mechanics,
            ui_hub: None,
            federation,
            fast: true,
            models: tmrw_core::RoleModels::default(),
            quota: None,
            probe: None,
            account: None,
            slow: None,
            swept: Instant::now(),
            trust: None,
            judged: Instant::now() - HEALTH_EVERY,
            log: None,
            footprints,
            asked: BTreeSet::new(),
            env_told: BTreeSet::new(),
            ignited: BTreeSet::new(),
            preparations: tmrw_worktree::Preparations::default(),
            live: super::live_proofs::LiveProofs::default(),
            audited: Instant::now(),
            audit_due: true,
            checked: BTreeSet::new(),
            stalls: BTreeMap::new(),
            progress,
            progress_seen: Instant::now(),
            pruned: Instant::now(),
            browser: crate::capture::available,
            capture: outputs::capture_page,
            shoot: outputs::shoot_step,
        }
    }

    pub(super) fn with_log(mut self, log: super::channels::Logger) -> Self {
        self.log = Some(log);
        self
    }

    pub(super) fn with_trust(mut self, user_dir: PathBuf) -> Self {
        self.trust = Some(super::trust::Trust::new(self.journal.clone(), user_dir));
        self
    }

    pub(super) fn with_quota(mut self, quota: Option<Arc<super::quota::Steward>>) -> Self {
        self.probe = quota
            .is_some()
            .then(|| super::quota::Probe::new(self.registry.clone()));
        self.quota = quota;
        self
    }

    /// Moves the worktrees still in `<project>/.tmrw/worktrees/` to the data of tmrw, and points
    /// the nodes and the places made ahead at their new place: the tools of a project never walk
    /// into the copies of its agents.
    async fn move_worktrees(&mut self, projects: &[String]) {
        for project in projects {
            for (from, to) in tmrw_worktree::migrate(Path::new(project)).await {
                if let Some(log) = &self.log {
                    log(&format!(
                        "[autonomy] worktree {} moved to {}",
                        from.display(),
                        to.display()
                    ));
                }
            }
        }
        let moved: Vec<(NodeId, String)> = self
            .graph
            .nodes()
            .filter_map(|node| {
                let new = tmrw_worktree::relocated(Path::new(node.worktree.as_deref()?))?;
                new.exists()
                    .then(|| (node.id, new.to_string_lossy().into_owned()))
            })
            .collect();
        for (id, worktree) in moved {
            let _ = self.graph.relocate(id, &worktree);
        }
        self.places.relocate();
    }

    /// At the start of the daemon, the items of `projects` blocked under a rule that changed since
    /// are reexamined under the current rules.
    pub(super) fn reexamine_blocked(&self, projects: &[String]) {
        for project in projects {
            for id in super::delivery::reexamine_blocked(Path::new(project)) {
                self.log_line(&format!(
                    "[autonomy] item {id} of {project} was blocked under a former rule: back to todo"
                ));
            }
        }
    }

    pub(super) async fn run(mut self) {
        let journal = self.journal.clone();
        let data = journal.parent().unwrap_or(Path::new(".")).to_path_buf();
        let projects = super::projects::ProjectList::new(&data).paths();
        self.move_worktrees(&projects).await;
        self.reexamine_blocked(&projects);
        let _ = Planning::new(&mut self.graph, &journal).catch_up(now_secs().saturating_mul(1000));
        let _ =
            Planning::new(&mut self.graph, &journal).settle_moot(now_secs().saturating_mul(1000));
        loop {
            // The routines of the scheduler file their nodes through their own connection: read
            // the journal again, as it stands.
            if let Ok(graph) = TaskGraph::open(&self.journal) {
                self.graph = graph;
            }
            self.federation.refresh().await;
            let trees = self
                .graph
                .running()
                .into_iter()
                .filter_map(|node| Some((node.id.0, PathBuf::from(node.worktree.clone()?))))
                .collect();
            self.federation.bring_back(&trees).await;
            let data = self
                .journal
                .parent()
                .unwrap_or(Path::new("."))
                .to_path_buf();
            let file = super::autopilot::ModesFile::new(&data);
            let modes = file.load();
            self.pilots
                .refresh(&super::projects::ProjectList::new(&data).paths());
            self.settle(&modes);
            self.ignite(&modes, &super::projects::ProjectList::new(&data).paths());
            self.settle_adhoc();
            let journal = self.journal.clone();
            let _ =
                Planning::new(&mut self.graph, &journal).apply_due(now_secs().saturating_mul(1000));
            let _ = Planning::new(&mut self.graph, &journal).open_answered();
            let _ = Planning::new(&mut self.graph, &journal)
                .settle_moot(now_secs().saturating_mul(1000));
            let (root, registry) = (self.root.clone(), self.registry.clone());
            let mut load = tokio::task::spawn_blocking(move || sample(&root, &registry))
                .await
                .unwrap_or_default();
            load.nodes = self.measure_nodes().await;
            self.let_go_closed();
            self.revive_lost_waits();
            self.settle_merges();
            self.settle_decisions();
            self.settle_grants();
            self.settle_trust();
            let minute = super::autopilot::minute_now();
            let pending = Journal::open(&self.journal)
                .and_then(|journal| journal.inbox_pending(0, 500))
                .map(|page| page.entries)
                .unwrap_or_default();
            let quota = load.windows.iter().find(|pace| pace.spent()).map(pause);
            if quota.is_some()
                && let Some(probe) = &mut self.probe
            {
                probe.refresh(super::quota::now().saturating_mul(1000));
            }
            let tuning = self.productivity().tuning(
                self.models.executor_model(),
                &self
                    .models
                    .tier(tmrw_core::Role::Executor, tmrw_core::FAILURES_BEFORE_STRONG)
                    .model,
            );
            self.admission = self.admission.with_cut(tuning.cut);
            self.models.promote_executor(tuning.promote_executor);
            let ceiling = self.admission.capacity(self.graph.running().len(), &load);
            // A window that would run out before its reset slows the pilot down to the places
            // that bring it to its end right at the reset (4v2t): never a stop short of spent.
            let paced = (load.quota_share() < 1.0).then_some(ceiling);
            let key = |root: &Path| root.display().to_string();
            let spent_out = self.settle_nights(&file, &modes);
            let lane = super::pilot::Lane {
                runs: &|root, name| {
                    !spent_out.contains_key(root)
                        && modes.runs(&super::objectives::id(&key(root), name), minute)
                },
                places: &|root| {
                    super::web::share_of(&data, root)
                        .map_or(ceiling, |share| share.places().min(ceiling))
                },
                order: &|root| modes.order(&key(root)).to_vec(),
                go: &|root| modes.asked(&key(root)),
                group_go: &|root| {
                    crate::projects::SessionGroup::of(&data, root)
                        .map(|group| group.group().id().to_owned())
                        .filter(|group| modes.group_asked(group))
                },
                held: &|root| spent_out.get(root).cloned(),
                pending: &pending,
                quota: quota.as_deref(),
                paced,
                slow: self.slow.clone(),
            };
            if let Ok(changed) = self.pilots.advance(&mut self.graph, &lane).await {
                for (root, stop) in changed {
                    let reason = stop.as_ref().map(super::pilot::Stop::reason);
                    let _ = file.set_stop(&key(&root), reason.as_deref());
                    let week = load
                        .windows
                        .iter()
                        .find(|pace| pace.spent() && pace.window() == QuotaWindow::SevenDay);
                    if stop.is_none() {
                        self.settle_stop_notices(&root);
                    }
                    if let Some(reason) = reason
                        && (!matches!(stop, Some(super::pilot::Stop::Quota(_))) || week.is_some())
                    {
                        let reason = match week {
                            Some(pace) if matches!(stop, Some(super::pilot::Stop::Quota(_))) => {
                                format!("{reason}: 7-day window spent, resumes {}", pause(pace))
                            }
                            _ => reason,
                        };
                        if let Some(stop) = &stop {
                            self.notice_pilot_stop(&root, stop, &reason);
                        }
                    }
                }
            }
            for root in self.pilots.stale(|root| modes.stop(&key(root)).is_some()) {
                self.settle_stop_notices(&root);
                let _ = file.set_stop(&key(&root), None);
            }
            self.settle_machine_pauses(&modes, &pending);
            for root in self.pilots.roots() {
                self.keep_learned(&root);
                if modes.asked(&key(&root)) && !self.pilots.waits_for_quota(&root) {
                    let _ = file.set_go(&key(&root), false);
                }
            }
            for group in modes.asked_groups() {
                let _ = file.set_group_go(group, false);
            }
            for (root, pace) in self.pilots.take_paces() {
                let _ = file.set_pace(&key(&root), pace);
            }
            for (root, note) in self.pilots.take_notes() {
                let _ = file.set_note(&key(&root), &note);
            }
            for ticket in self.pilots.take_filed() {
                if super::pilot::tracked_item(&ticket).is_some_and(|(root, _)| !modes.on(root)) {
                    self.asked.insert(ticket.clone());
                }
                self.productivity().started(&ticket, now_secs());
                self.transitions
                    .record(&ticket, Change::Status(Status::Doing));
            }
            let delivered = self.settle_items();
            if self.judged.elapsed() >= HEALTH_EVERY {
                self.judged = Instant::now();
                let journal = self.productivity().flow();
                let roots = self.pilots.roots();
                let _ = tokio::task::spawn_blocking(move || {
                    super::backlog::write_health(&roots, &journal, now_secs())
                })
                .await;
            }
            if self.audit_due || !delivered.is_empty() || self.audited.elapsed() >= AUDIT_EVERY {
                self.audit_deliveries();
            }
            if self.progress_seen.elapsed() >= PROGRESS_EVERY {
                self.progress_seen = Instant::now();
                self.audit_progress();
            }
            if self.pruned.elapsed() >= AUDIT_EVERY {
                self.pruned = Instant::now();
                self.prune_worktrees();
            }
            if self.swept.elapsed() >= super::build_cache::SWEEP_EVERY {
                self.swept = Instant::now();
                self.free_build_caches(super::build_cache::WHEN_STALE, "idle for a day");
            }
            self.start_ready(&load, &modes).await;
            for (root, why) in self.transitions.flush() {
                self.notice_stop(&root, &format!("backlog update: {why}"));
            }
            tokio::time::sleep(BEAT).await;
        }
    }

    /// The items of the tracked backlogs as the graph leaves them at this beat: done once all
    /// their steps are merged, back in progress, to review, to start again or blocked. The
    /// changes are queued for the end of the beat; returns the items delivered.
    fn settle_items(&mut self) -> Vec<String> {
        let closed =
            super::backlog::ClosedByPerson::new(self.journal.parent().unwrap_or(Path::new(".")));
        for (ticket, change) in unmerged_done(&self.graph, |ticket| item_is(ticket, Status::Done)) {
            // Done set by the person holds while its step ends.
            let by_person = super::pilot::tracked_item(&ticket)
                .is_some_and(|(root, id)| closed.is_closed(Path::new(root), id));
            if by_person && matches!(change, Change::Status(_)) {
                continue;
            }
            self.transitions.record(&ticket, change);
        }
        // An item its workflow works on is in progress all along, even when a checkout brought
        // back an older state of its file.
        for (ticket, change) in unmerged_done(&self.graph, |ticket| item_is(ticket, Status::Todo)) {
            if matches!(change, Change::Status(_)) {
                self.transitions.record(&ticket, change);
            }
        }
        for ticket in waiting_person(&self.graph, |ticket| item_is(ticket, Status::Doing)) {
            self.transitions
                .record(&ticket, Change::Status(Status::Test));
        }
        let delivered = merged_through(&self.graph, |ticket| {
            item_is(ticket, Status::Doing) || item_is(ticket, Status::Test)
        });
        for ticket in &delivered {
            // Delivered by its merges: the review counts it as shipped like any other.
            self.productivity().done(ticket, now_secs());
            let proofs = proofs_of(&self.journal, ticket);
            self.transitions.record(ticket, Change::Proofs(proofs));
            self.transitions
                .record(ticket, Change::Status(Status::Done));
        }
        for ticket in orphans(&self.graph, |ticket| item_is(ticket, Status::Doing))
            .into_iter()
            .filter(|ticket| !delivered.contains(ticket))
        {
            if let Some(log) = &self.log {
                log(&format!(
                    "[autonomy] {ticket} was doing with nothing working on it, back to todo"
                ));
            }
            self.transitions.record(
                &ticket,
                Change::Abandoned("nothing worked on it any more; it starts again".to_owned()),
            );
        }
        // « À relire » only while a decision waits for the person: an item in test with none
        // (no merge asked, no open decision, no review the person asked) is taken back.
        let reviewed = self.to_review();
        for (ticket, change) in unwaited_reviews(&self.graph, &reviewed)
            .into_iter()
            .filter(|(ticket, _)| !delivered.contains(ticket))
        {
            if let Some(log) = &self.log {
                log(&format!(
                    "[autonomy] {ticket} was to review with no decision waiting for the person, taken back"
                ));
            }
            self.transitions.record(&ticket, change);
        }
        for step in half_merged_failures(&self.graph)
            .into_iter()
            .filter(|step| {
                step.ticket.as_deref().is_some_and(|ticket| {
                    item_is(ticket, Status::Doing) || item_is(ticket, Status::Test)
                })
            })
        {
            if let Err(error) = self.ask_failed_step(&step) {
                self.log_line(&format!(
                    "[autonomy] the failed node {} was not asked to the person: {error}",
                    step.id.0
                ));
            }
        }
        for gone in abandoned(&self.graph, &mut self.reported)
            .into_iter()
            .filter(|gone| !delivered.contains(&gone.ticket))
            // Only an item still in progress takes the failure: one done, blocked or put
            // back by hand since keeps its state.
            .filter(|gone| {
                item_is(&gone.ticket, Status::Doing) || item_is(&gone.ticket, Status::Test)
            })
        {
            let change = self.give_back(&gone);
            if let Some(log) = &self.log {
                let item = super::pilot::tracked_item(&gone.ticket)
                    .map_or(gone.ticket.as_str(), |(_, id)| id);
                let attempts = self.graph.node(gone.node).map_or(0, |node| node.attempt);
                let why = match &change {
                    Change::Blocked(why) => format!("blocked: {why}"),
                    _ => format!("back to todo: {}", gone.reason),
                };
                log(&format!(
                    "[autonomy] item {item} failed after {attempts} attempts ({}), {why}",
                    gone.reason
                ));
            }
            self.transitions.record(&gone.ticket, change);
        }
        delivered
    }

    /// What becomes of an item whose work failed: blocked with why once a supervisor looked at
    /// it or its PRs kept failing, the person decides; back to `todo` otherwise.
    fn give_back(&self, gone: &Abandoned) -> Change {
        let says = std::fs::read_to_string(review::side_file(
            &self.journal,
            "supervisor-says",
            gone.node.0,
        ))
        .ok()
        .filter(|says| !says.is_empty());
        let waits = undelivered_after(&gone.ticket);
        if !waits.is_empty() {
            // Nothing to do before its dependencies land: no failure, it waits for them.
            Change::Abandoned(format!(
                "{}{}",
                super::relaunch::WAITS_FOR,
                waits.join(", ")
            ))
        } else if gone.reason.starts_with(review::SAME_TWICE)
            || gone.reason.starts_with(INSTANT)
            || gone.reason.starts_with(LACKS)
        {
            Change::Blocked(gone.reason.clone())
        } else if gone.streak.blocks() {
            let reason = says.as_deref().unwrap_or(&gone.reason);
            Change::Blocked(format!(
                "stopped after {} failures in a row without progress: {reason}",
                gone.streak.failures()
            ))
        } else if let Some(says) = says.filter(|_| self.supervised(gone.node)) {
            Change::Blocked(says)
        } else {
            let pause = gone.streak.pause().unwrap_or_default().as_secs() / 60;
            Change::Abandoned(format!("{}; it starts again in {pause} min", gone.reason))
        }
    }

    /// Keeps the nights of the pilots (ADR 0023): within off hours, the projects whose
    /// `autopilot.offHoursBudget` is spent, which start nothing more, nor any project once the
    /// person's default account has used half its window (the rest is theirs); back in the day, the
    /// report of the night each project worked, left as its note. In the day, the projects
    /// whose `autopilot.dayBudget` is spent pause, warned by a note from 80 %; at any hour, the
    /// projects past their `autopilot.quotaBudget` of the default account, and those outside their `autopilot.hours` pause, said by a note.
    /// Returns the projects that pause, each with why: the pace of its pilot says it.
    fn settle_nights(
        &self,
        file: &super::autopilot::ModesFile,
        modes: &super::autopilot::Modes,
    ) -> BTreeMap<PathBuf, Why> {
        let off = super::off_hours::OffHours::now();
        let Ok(journal) = Journal::open(&self.journal) else {
            return BTreeMap::new();
        };
        let dirs = tmrw_config::Dirs::from_env().ok();
        let mut spent_out = BTreeMap::new();
        let rooms = super::quota::rooms(self.registry.path(), super::quota::now());
        let default_fullest = rooms
            .iter()
            .filter(|room| room.default)
            .map(|room| room.fullest)
            .fold(0.0, f64::max);
        // An account dedicated to the Autopilot keeps no share for a person.
        let person_fullest = super::quota::person_fullest(&rooms);
        let person_needs =
            off.start().is_some() && super::off_hours::OffHours::person_needs(person_fullest);
        for root in self.pilots.roots() {
            let key = root.display().to_string();
            let budget = dirs.as_ref().map_or(0, |dirs| {
                tmrw_config::Config::load(&root, dirs.config())
                    .off_hours_budget()
                    .unwrap_or(0)
            });
            let activity = |start: i64| {
                journal
                    .activity_since(&key, start.saturating_mul(1000))
                    .unwrap_or((0, 0))
            };
            let spent = |start: i64| activity(start).1;
            match (off.start(), modes.night(&key)) {
                (Some(start), _) => {
                    let _ = file.set_night(&key, Some(start));
                    if person_needs {
                        let used = (person_fullest * 100.0).round() as u64;
                        spent_out.insert(
                            root.clone(),
                            Why::new(PaceCode::OffHours, format!("paused for the off hours: the default account's window is at {used} %, the rest is left to you; it starts again at 07:00 on a working day")).with([used.to_string()]),
                        );
                    } else if super::off_hours::OffHours::spent_out(spent(start), budget) {
                        spent_out.insert(
                            root.clone(),
                            Why::new(PaceCode::OffBudget, format!("paused: the ${budget} off-hours budget is spent; it starts again at 07:00 on a working day")).with([budget.to_string()]),
                        );
                    }
                }
                (None, Some(start)) => {
                    let (sessions, cost) = activity(start);
                    if cost > 0 {
                        let commits = super::off_hours::OffHours::commits_since(&root, start);
                        let proofs = super::off_hours::OffHours::proofs_since(&root, start);
                        let report = super::off_hours::OffHours::report(
                            sessions, commits, &proofs, cost, budget,
                        );
                        let _ = file.set_note(&key, &report);
                    }
                    let _ = file.set_night(&key, None);
                }
                (None, None) => {}
            }
            if off.start().is_none() {
                let dollars = dirs.as_ref().map_or(0, |dirs| {
                    tmrw_config::Config::load(&root, dirs.config())
                        .day_budget()
                        .unwrap_or(0)
                });
                let day = super::day_budget::DayBudget::new(
                    spent(super::day_budget::DayBudget::day_start()),
                    dollars,
                );
                if let Some(note) = day.note().filter(|note| modes.note(&key) != Some(note)) {
                    let _ = file.set_note(&key, &note);
                }
                if day.spent_out() {
                    spent_out.insert(root.clone(), day.why());
                }
            }
            let percent = dirs.as_ref().map_or(0, |dirs| {
                tmrw_config::Config::load(&root, dirs.config())
                    .quota_budget()
                    .unwrap_or(0)
            });
            let quota = super::day_budget::QuotaBudget::new(default_fullest, percent);
            if quota.spent_out() {
                let note = quota.note();
                if modes.note(&key) != Some(note.as_str()) {
                    let _ = file.set_note(&key, &note);
                }
                spent_out.insert(root.clone(), quota.why());
            }
            let hours = dirs.as_ref().and_then(|dirs| {
                tmrw_config::Config::load(&root, dirs.config())
                    .autopilot_hours()
                    .ok()
                    .flatten()
            });
            if let Some(hours) = hours.map(super::day_budget::Hours::new)
                && !hours.holds(super::day_budget::Hours::now())
            {
                let note = hours.note();
                if modes.note(&key) != Some(note.as_str()) {
                    let _ = file.set_note(&key, &note);
                }
                spent_out.insert(root, hours.why());
            }
        }
        spent_out
    }

    fn node_budgets(&self) -> super::node_budget::NodeBudgets {
        super::node_budget::NodeBudgets::new(self.journal.parent().unwrap_or(Path::new(".")))
    }

    fn productivity(&self) -> super::productivity::Productivity {
        super::productivity::Productivity::new(self.journal.parent().unwrap_or(Path::new(".")))
    }

    /// Journals the delivery of the item `ticket` the PR `pr` closed: whether it passed at the
    /// first try, its cost and the model that finished it.
    fn log_delivery(&self, pr: &TaskNode, ticket: &str) {
        let failures = review::Failures::of(&self.journal, pr.id.0).count();
        let first_try = failures == 0 && !self.supervised(pr.id);
        let cost = self
            .graph
            .runs(pr.id)
            .unwrap_or_default()
            .iter()
            .filter_map(|run| run.cost_micro_usd)
            .sum();
        let model = self.models.tier(tmrw_core::Role::Executor, failures).model;
        self.productivity()
            .delivered(ticket, now_secs(), first_try, cost, &model);
    }

    fn publish(&self, event: &Event) {
        let line = json!({ "jsonrpc": "2.0", "method": "task", "params": event });
        let _ = self.events.send(line.to_string());
    }

    /// Settles the nodes a session carries, and wakes the parked ones whose session answers again.
    fn settle(&mut self, modes: &super::autopilot::Modes) {
        let mut cards = self.jobs.list();
        cards.extend(self.federation.cards());
        let carried: Vec<TaskNode> = self
            .graph
            .nodes()
            .filter(|node| {
                matches!(
                    node.kind,
                    NodeKind::Pr | NodeKind::Plan | NodeKind::Review | NodeKind::Supervision
                )
            })
            .filter(|node| matches!(node.state, NodeState::Running | NodeState::Parked))
            .cloned()
            .collect();
        self.live
            .keep(&carried.iter().map(|node| node.id.0).collect());
        for node in carried {
            let card = node
                .session_id
                .as_ref()
                .and_then(|id| cards.iter().find(|card| card.id == *id));
            let result = match (node.state, card) {
                (NodeState::Running, None) if self.paused(&node, modes) => Ok(()),
                (NodeState::Running, None) => self.launch(&node),
                (NodeState::Running, Some(card)) => {
                    self.prove_live(&node, card);
                    self.follow(&node, card)
                }
                (_, Some(card))
                    if !matches!(card.state, JobState::Unresponsive | JobState::Exited) =>
                {
                    self.resume(&node)
                }
                // Parked for a lost heartbeat, and its session will not answer again: the node
                // starts again instead of holding its place with nothing working on it.
                (NodeState::Parked, card)
                    if card.is_none_or(|card| card.state == JobState::Exited) =>
                {
                    Incidents::at(&self.journal).of_node(
                        IncidentKind::DeadSession,
                        &self.root_of(&node),
                        &node,
                        "la session de l'étape ne répond plus et a disparu, l'étape repart",
                    );
                    self.take_back(&node)
                }
                _ => Ok(()),
            };
            if let Err(error) = result {
                self.publish(&Event::TaskParked {
                    node: node.id.0,
                    reason: error.to_string(),
                });
            }
        }
    }

    /// Starts again a node nothing works on any more.
    fn take_back(&mut self, node: &TaskNode) -> Result<(), tmrw_store::Error> {
        if let Some(log) = &self.log {
            log(&format!(
                "[autonomy] node {} lost its session, it starts again",
                node.id.0
            ));
        }
        self.graph.requeue(node.id)
    }

    /// The workflows started by hand end with their session: done when it exited clean, failed
    /// after a crash loop or when the daemon no longer knows it. They are never relaunched.
    fn settle_adhoc(&mut self) {
        let cards = self.jobs.list();
        let running: Vec<TaskNode> = self
            .graph
            .running()
            .into_iter()
            .filter(|node| node.kind == NodeKind::Adhoc)
            .cloned()
            .collect();
        for node in running {
            let Some(session) = node.session_id.clone() else {
                continue;
            };
            let (success, issue) = match cards.iter().find(|card| card.id == session) {
                None => (false, "lost"),
                Some(card) if card.state == JobState::Exited => {
                    if !card.failed() {
                        (true, "exited")
                    } else {
                        (false, "crash loop")
                    }
                }
                Some(_) => continue,
            };
            let run = TaskRun {
                node: node.id,
                session_id: session,
                issue: issue.to_owned(),
                cost_micro_usd: None,
                proofs: vec![],
            };
            if self.graph.finish(node.id, success, run).is_ok() {
                self.publish(&Event::TaskFinished {
                    node: node.id.0,
                    success,
                });
            }
        }
    }

    /// Proves a step that works in the background each time its worktree changes.
    fn prove_live(&mut self, node: &TaskNode, card: &Card) {
        if node.kind != NodeKind::Pr || matches!(card.state, JobState::Exited) {
            return;
        }
        let Some(worktree) = node.worktree.as_ref().map(PathBuf::from) else {
            return;
        };
        let base = review::merge_base(&worktree).unwrap_or_else(|| review::base(&worktree));
        let tests = if self.mechanics.proofs(&base).is_empty() {
            super::targeted::commands(
                &worktree,
                &super::live_proofs::touched_files(&worktree, &base),
            )
        } else {
            vec![]
        };
        let run = super::live_proofs::ProofRun {
            tests,
            journal: self.journal.clone(),
            mission: Self::mission_of(node),
            worktree,
            criteria: self.criteria(node),
            env: self.proof_env(),
        };
        self.live.watch(node.id.0, run);
    }

    /// A running node whose session ended or went quiet.
    fn follow(&mut self, node: &TaskNode, card: &Card) -> Result<(), tmrw_store::Error> {
        match card.state {
            JobState::Exited
                if card.stopped && matches!(node.kind, NodeKind::Plan | NodeKind::Pr) =>
            {
                // Stopped by the person once its work reached the main branch: the step is done,
                // else it is interrupted and the pilot takes it up again.
                let merged = node.kind == NodeKind::Pr
                    && node.branch.as_deref().is_some_and(|branch| {
                        super::worktree::branch_on_main(&self.root_of(node), branch)
                    });
                let issue = if merged {
                    "stopped, its work already on the main branch"
                } else {
                    super::relaunch::Interruption::Person.issue()
                };
                self.graph
                    .finish(node.id, merged, Self::run_of(node, &card.id, issue))?;
                self.publish(&Event::TaskFinished {
                    node: node.id.0,
                    success: merged,
                });
            }
            // A restart of the service took the session down: no failure, the node starts again.
            JobState::Exited if card.interrupted() => self.take_back(node)?,
            // The worktree went away under the session: read in an empty place, its work would
            // count as nothing written and start again in a folder that does not exist.
            JobState::Exited if node.kind == NodeKind::Pr && self.worktree_lost(node).is_some() => {
                let branch = node.branch.clone().unwrap_or_default();
                return self.lost_step(node, &card.id, &self.root_of(node), &branch, None);
            }
            JobState::Exited => {
                let mut success = !card.failed();
                let mut rejected = None;
                // exy7: a failure at once counts twice only in a row; a session that succeeds
                // between two clears the first.
                if success {
                    let _ = std::fs::remove_file(review::side_file(
                        &self.journal,
                        "instant",
                        node.id.0,
                    ));
                }
                if success
                    && node.kind == NodeKind::Plan
                    && let Some(waits) = self.plan_waits(node)
                {
                    // Its code needs items not delivered yet: the item waits for them, no failure.
                    let issue = format!("{}{waits}", super::relaunch::WAITS_FOR);
                    self.graph
                        .finish(node.id, false, Self::run_of(node, &card.id, &issue))?;
                    self.publish(&Event::TaskFinished {
                        node: node.id.0,
                        success: false,
                    });
                    return Ok(());
                }
                if success
                    && node.kind == NodeKind::Plan
                    && let Err(why) = self.take_plan(node)
                {
                    success = false;
                    rejected = Some(format!("the plan was rejected: {why}"));
                    let _ = std::fs::write(self.rejection_file(node), &why);
                }
                if node.kind == NodeKind::Review {
                    return self.judge(node, card, success);
                }
                if node.kind == NodeKind::Supervision {
                    return self.supervise(node, card, success);
                }
                if success && node.kind == NodeKind::Pr {
                    return self.guard(node, card);
                }
                let cause = Self::end_cause(rejected.clone(), card.cause.as_deref());
                // A session that dies at once, before the model said anything, met its
                // environment, not its task (jqlw: 30 plans and 30 PRs in 5 s each, a folder
                // with no git repository): the node starts again as it is, never planned again,
                // and the second time in a row its item waits for the person with the cause.
                if !success
                    && rejected.is_none()
                    && matches!(node.kind, NodeKind::Plan | NodeKind::Pr)
                    && machine_failure(&cause)
                    && self.pause_for_machine(node, &cause)
                {
                    return self.graph.requeue(node.id);
                }
                if !success
                    && rejected.is_none()
                    && matches!(node.kind, NodeKind::Plan | NodeKind::Pr)
                {
                    let marker = review::side_file(&self.journal, "instant", node.id.0);
                    if self.instant(card) {
                        if marker.exists() {
                            let _ = std::fs::remove_file(&marker);
                            self.log_line(&format!(
                                "[autonomy] the session of node {} failed at once twice ({cause}): its item waits for the person",
                                node.id.0
                            ));
                            Incidents::at(&self.journal).of_node(
                                IncidentKind::RepeatedFailure,
                                &self.root_of(node),
                                node,
                                &format!("la session échoue aussitôt, deux fois : {cause}"),
                            );
                            self.graph.finish(
                                node.id,
                                false,
                                Self::run_of(node, &card.id, &format!("{INSTANT}{cause}")),
                            )?;
                            self.publish(&Event::TaskFinished {
                                node: node.id.0,
                                success: false,
                            });
                            return Ok(());
                        }
                        std::fs::write(&marker, &cause)?;
                        self.log_line(&format!(
                            "[autonomy] the session of node {} failed at once ({cause}), it starts again as it is",
                            node.id.0
                        ));
                        if node.kind == NodeKind::Pr {
                            let _ = std::fs::write(
                                review::side_file(&self.journal, "report", node.id.0),
                                format!("The previous session ended in error at once: {cause}."),
                            );
                        }
                        return self.graph.requeue(node.id);
                    }
                    let _ = std::fs::remove_file(&marker);
                }
                // A session that dies once (the network, the provider) is no crash loop: the
                // step starts again in its worktree, the merged steps before it stay.
                if !success && node.kind == NodeKind::Pr && node.attempt < ATTEMPTS {
                    if let Some(log) = &self.log {
                        log(&format!(
                            "[autonomy] the session of node {} ended in error ({cause}), the step starts again (attempt {} of {ATTEMPTS})",
                            node.id.0,
                            node.attempt + 1
                        ));
                    }
                    Incidents::at(&self.journal).of_node(
                        IncidentKind::DeadSession,
                        &self.root_of(node),
                        node,
                        &format!(
                            "la session de l'étape est morte en erreur ({cause}), l'étape repart"
                        ),
                    );
                    let _ = std::fs::write(
                        review::side_file(&self.journal, "report", node.id.0),
                        format!("The previous session ended in error: {cause}."),
                    );
                    return self.graph.requeue(node.id);
                }
                if !success && let Some(log) = &self.log {
                    log(&format!(
                        "[autonomy] the session of node {} ended in error ({cause})",
                        node.id.0
                    ));
                }
                if !success {
                    Incidents::at(&self.journal).of_node(
                        IncidentKind::RepeatedFailure,
                        &self.root_of(node),
                        node,
                        &format!("l'étape s'arrête en échec : {cause}"),
                    );
                }
                self.graph.finish(
                    node.id,
                    success,
                    TaskRun {
                        node: node.id,
                        session_id: card.id.clone(),
                        issue: if success {
                            "exited".to_owned()
                        } else {
                            format!("crash loop: {cause}")
                        },
                        cost_micro_usd: None,
                        proofs: vec![],
                    },
                )?;
                self.publish(&Event::TaskFinished {
                    node: node.id.0,
                    success,
                });
            }
            JobState::Unresponsive => {
                self.graph.park(node.id)?;
                self.publish(&Event::TaskParked {
                    node: node.id.0,
                    reason: "no heartbeat".to_owned(),
                });
            }
            _ => {}
        }
        Ok(())
    }

    /// The questions an executor parked that still wait, one after the other.
    fn unanswered(pending: &[tmrw_core::InboxEntry]) -> String {
        pending
            .iter()
            .filter(|entry| entry.kind == tmrw_core::InboxKind::Question)
            .flat_map(|entry| {
                entry.question["questions"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|question| question["question"].as_str().map(str::to_owned))
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>()
            .join(" / ")
    }

    fn mission_of(node: &TaskNode) -> String {
        node.ticket
            .clone()
            .unwrap_or_else(|| format!("node-{}", node.id.0))
    }

    fn run_of(node: &TaskNode, session: &str, issue: &str) -> TaskRun {
        TaskRun {
            node: node.id,
            session_id: session.to_owned(),
            issue: issue.to_owned(),
            cost_micro_usd: None,
            proofs: vec![],
        }
    }

    /// The executor of a PR ended: its proof commands run, then a cold reviewer is filed. A red
    /// proof sends its report to a new executor instead.
    /// Whether the content of the step `node` is on the main branch already, so it closes as
    /// satisfied: its branch brings nothing the base lacks, and it wrote something or proofs that
    /// ran pass. A branch that wrote nothing is never satisfied on its emptiness alone.
    fn satisfied(&self, node: &TaskNode, worktree: &Path) -> Result<bool, tmrw_store::Error> {
        if !review::adds_nothing(worktree) {
            return Ok(false);
        }
        if !review::nothing_written(worktree) {
            return Ok(true);
        }
        let ledger = MissionLedger::open(&self.journal)?;
        Ok(self
            .criteria(node)
            .iter()
            .any(|criterion| criterion.proof_command.is_some())
            && review::run_proofs(
                &ledger,
                &Self::mission_of(node),
                self.criteria(node),
                worktree,
                &self.proof_env(),
            )
            .is_ok_and(|failed| failed.is_empty()))
    }

    fn guard(&mut self, node: &TaskNode, card: &Card) -> Result<(), tmrw_store::Error> {
        let mission = Self::mission_of(node);
        let ledger = MissionLedger::open(&self.journal)?;
        let worktree = node
            .worktree
            .as_ref()
            .map_or_else(|| self.root_of(node), PathBuf::from);
        // The report in the folder of the node, else beside the journal where a session started
        // before the folder existed wrote it.
        for file in [
            review::node_dir(&self.journal, node.id.0).join(MISSION_REPORT),
            review::side_file(&self.journal, "mission-report", node.id.0),
        ] {
            if let Some(report) = std::fs::read_to_string(&file)
                .ok()
                .and_then(|text| serde_json::from_str::<tmrw_store::MissionReport>(&text).ok())
            {
                ledger.file_report(&mission, &card.id, &report)?;
                let _ = std::fs::remove_file(&file);
            }
        }
        // What the step left is settled first: its mockups published, a question asked in text
        // handed to the person, the contract of its kind checked (sent back when it lacks).
        if self.settle_outputs(node, card, &worktree)? {
            return Ok(());
        }
        // fwo6: a capability the machine lacks stops the step, named, never worked around.
        if let Some(cause) = self.lacks_capability(card, &worktree) {
            return self.stop_for_capability(node, &card.id, &cause);
        }
        // A decision the executor could not take back waits for the person: not a failure.
        if let Some((index, decision)) = self.irreversible_asked(node, card) {
            return self.ask_decision(node, index, &decision);
        }
        // The content of the step is already on the main branch: it closes as satisfied, with no
        // new executor nor reviewer. A branch that wrote nothing counts only on proofs that pass.
        if self.satisfied(node, &worktree)? {
            return self.satisfied_by_main(node, &card.id);
        }
        if review::nothing_written(&worktree) {
            return self.empty_delivery(node, card);
        }
        // The executor got stuck, or asked what nobody answered: the supervisor looks at it, once
        // per PR, before anything else is judged.
        if !self.supervised(node.id) {
            let journal = tmrw_store::Journal::open(&self.journal)?;
            if let Some(stuck) = journal.stagnations(&card.id)?.pop() {
                let reason = format!("the executor was stuck: {}", stuck.reason());
                let event = SupervisorEvent::Stagnation { stuck };
                return self.call_supervisor(node, &card.id, event, &reason);
            }
            let pending = journal.inbox_pending_of(&card.id)?;
            let pending = match super::level::in_force(&self.root_of(node)) {
                tmrw_config::Level::Autopilot => taken_alone(&journal, pending)?,
                _ => pending,
            };
            let asked = Self::unanswered(&pending);
            if !asked.is_empty() {
                let reason = format!("the executor asked: {asked}");
                let event = SupervisorEvent::ExecutorQuestion { question: asked };
                return self.call_supervisor(node, &card.id, event, &reason);
            }
        }
        // A task list, when the executor keeps one, is finished before the node moves on.
        let open = tmrw_store::Journal::open(&self.journal)
            .map(|journal| crate::session::open_tasks(&journal, &card.id))
            .unwrap_or_default();
        if !open.is_empty() {
            return self.retry(
                node,
                card,
                &format!(
                    "Your task list still has open tasks: finish them, or mark them completed if they are done or no longer apply:\n{}",
                    open.join("\n")
                ),
            );
        }
        let failed = review::run_proofs(
            &ledger,
            &mission,
            self.criteria(node),
            &worktree,
            &self.proof_env(),
        )?;
        if !failed.is_empty() {
            let report = failed
                .iter()
                .map(review::RedProof::line)
                .collect::<Vec<_>>()
                .join("\n");
            return self.retry_told(
                node,
                card,
                &format!("The proof commands failed:\n{report}"),
                &Self::outputs(&failed),
            );
        }
        match self.take_captures(node, &worktree, &ledger, &mission)? {
            Some(outputs::ShotFailure::Lacks(cause)) => {
                return self.stop_for_capability(node, &card.id, &cause);
            }
            Some(outputs::ShotFailure::Unserved(cause)) => {
                return self.stop_unserved(node, &card.id, &cause);
            }
            None => {}
        }
        if !self.supervised(node.id)
            && let Some((spent, limit)) = self.budget_use(node)
            && spent * 5.0 >= limit * 4.0
        {
            let event = SupervisorEvent::BudgetAt80 {
                spent_usd: format!("{spent:.2}"),
                limit_usd: format!("{limit:.2}"),
            };
            return self.call_supervisor(node, &card.id, event, "Budget at 80 %");
        }
        if !self.supervised(node.id)
            && let Some((estimate, limit)) = self.node_budgets().limit(&mission)
            && let Ok(spent) = self.graph.cost_micro_usd(node.id)
            && spent as f64 / 1e6 > limit
        {
            let event = SupervisorEvent::NodeOverBudget {
                spent_usd: format!("{:.2}", spent as f64 / 1e6),
                estimate_usd: format!("{estimate:.2}"),
            };
            return self.call_supervisor(node, &card.id, event, "Over the node estimate");
        }
        let base = review::merge_base(&worktree).unwrap_or_else(|| review::base(&worktree));
        let mut proofs = self.mechanics.proofs(&base);
        if proofs.is_empty() {
            proofs = super::targeted::commands(&worktree, &review::changed_files(&worktree, &base));
        }
        if let Some((command, output)) =
            review::first_failure(&proofs, &worktree, &self.proof_env())
        {
            return self.retry_told(
                node,
                card,
                &format!("The proof failed: `{command}`"),
                &review::told(&command, &output),
            );
        }
        if let Some((command, output)) = review::first_failure(
            &crate::setup::required_checks(&self.root_of(node)),
            &worktree,
            &self.proof_env(),
        ) {
            return self.retry_told(
                node,
                card,
                &format!("The tests you asked for before a delivery fail: `{command}`"),
                &review::told(&command, &output),
            );
        }
        if self.fast_for(node) && !Self::touches_ui(node) {
            for criterion in self.criteria(node) {
                if criterion.proof_command.is_none() {
                    ledger.record_proof(&mission, &criterion.id, true)?;
                }
            }
            if let Some(why) = review::merge_hold(
                &worktree,
                &self.mechanics,
                true,
                self.merges_dependencies(node) || self.decided_dependencies(node),
                &self.proof_env(),
            )
            .or_else(|| self.validated_by_hand(node))
            .or_else(|| self.untrusted(node))
            {
                return self.ask_merge(node, &mission, why);
            }
            if let Some(why) = held_for_test(
                unproven(&self.journal, &self.graph, node),
                super::level::in_force(&self.root_of(node)),
            ) {
                return self.hold_for_test(node, &mission, why);
            }
            return self.merge(node, &card.id);
        }
        let reviewer = self.graph.add(NewNode {
            kind: NodeKind::Review,
            title: review::review_title(node.id.0, &node.title),
            ticket: node.ticket.clone(),
            depends_on: vec![],
            branch: node.branch.clone(),
            worktree: node.worktree.clone(),
        })?;
        self.graph.wait_for_decision(node.id)?;
        self.publish(&Event::TaskStarted {
            node: reviewer.0,
            session_id: SessionId(card.id.clone()),
        });
        Ok(())
    }

    /// A reviewer ended: `ok` merges the PR (or asks a person when it adds a dependency), `block`
    /// sends the review to a new executor.
    fn judge(
        &mut self,
        node: &TaskNode,
        card: &Card,
        success: bool,
    ) -> Result<(), tmrw_store::Error> {
        let text = std::fs::read_to_string(review::side_file(&self.journal, "review", node.id.0))
            .unwrap_or_default();
        let verdict = if success {
            Verdict::of(&text)
        } else {
            Verdict::Block
        };
        self.graph.finish(
            node.id,
            success,
            Self::run_of(
                node,
                &card.id,
                if verdict == Verdict::Ok {
                    "ok"
                } else {
                    "block"
                },
            ),
        )?;
        let Some(pr) =
            review::reviewed(&node.title).and_then(|id| self.graph.node(NodeId(id)).cloned())
        else {
            return Ok(());
        };
        let mission = Self::mission_of(&pr);
        let ledger = MissionLedger::open(&self.journal)?;
        ledger.engine_fact(
            &mission,
            &format!("cold review of node {}: {verdict:?}", pr.id.0),
        )?;
        if verdict == Verdict::Block {
            let body = if text.is_empty() {
                "The reviewer gave no verdict.".to_owned()
            } else {
                text
            };
            if Self::touches_ui(&pr) {
                let rounds = review::side_file(&self.journal, "visual-rounds", pr.id.0);
                let done = std::fs::read_to_string(&rounds)
                    .ok()
                    .and_then(|text| text.trim().parse::<u32>().ok())
                    .unwrap_or(0);
                if done >= review::VISUAL_ROUNDS {
                    let issue = format!(
                        "the visual review finds the rendering raw after {done} reworks: {}",
                        body.replace('\n', " ")
                    );
                    self.graph
                        .finish(pr.id, false, Self::run_of(&pr, &card.id, &issue))?;
                    self.publish(&Event::TaskFinished {
                        node: pr.id.0,
                        success: false,
                    });
                    return Ok(());
                }
                std::fs::write(&rounds, (done + 1).to_string())?;
                return self.retry(
                    &pr,
                    card,
                    &format!(
                        "The visual reviewer finds the rendering raw; fix each remark:\n{body}"
                    ),
                );
            }
            return self.retry(&pr, card, &format!("The cold reviewer blocked:\n{body}"));
        }
        let worktree = pr.worktree.as_ref().map(PathBuf::from).unwrap_or_default();
        let failed = review::run_proofs(
            &ledger,
            &mission,
            self.criteria(&pr),
            &worktree,
            &self.proof_env(),
        )?;
        if !failed.is_empty() {
            let report = failed
                .iter()
                .map(review::RedProof::line)
                .collect::<Vec<_>>()
                .join("\n");
            return self.retry_told(
                &pr,
                card,
                &format!("Delivery refused, a proof is red:\n{report}"),
                &Self::outputs(&failed),
            );
        }
        for criterion in self.criteria(&pr) {
            if criterion.proof_command.is_none() {
                ledger.record_proof(&mission, &criterion.id, true)?;
            }
        }
        if let Some(why) = review::merge_hold(
            &worktree,
            &self.mechanics,
            false,
            self.merges_dependencies(&pr) || self.decided_dependencies(&pr),
            &self.proof_env(),
        )
        .or_else(|| self.validated_by_hand(&pr))
        .or_else(|| self.untrusted(&pr))
        {
            return self.ask_merge(&pr, &mission, why);
        }
        if let Some(why) = unproven(&self.journal, &self.graph, &pr) {
            return self.hold_for_test(&pr, &mission, why);
        }
        self.merge(&pr, &card.id)
    }

    /// The commands of the red proofs `failed` and the end of their output, for the next attempt.
    fn outputs(failed: &[review::RedProof]) -> String {
        failed
            .iter()
            .map(review::RedProof::told)
            .collect::<Vec<_>>()
            .join("\n\n")
    }

    /// Sends the report to a new executor, within the attempts a PR gets. The same failure twice
    /// in a row stops the PR: another attempt would spend the quota on it again, the person
    /// decides (the pilot of the project stops, the item is blocked with the cause).
    fn retry(&mut self, pr: &TaskNode, card: &Card, report: &str) -> Result<(), tmrw_store::Error> {
        self.retry_told(pr, card, report, "")
    }

    /// [`Self::retry`], the next attempt reading `output` too: the end of what the red commands
    /// wrote. Only `report` tells a failure from the one before: an output changes from a run to
    /// the next (a time, an address) when the failure does not.
    fn retry_told(
        &mut self,
        pr: &TaskNode,
        card: &Card,
        report: &str,
        output: &str,
    ) -> Result<(), tmrw_store::Error> {
        self.send_back(pr, &card.id, report, output)
    }

    /// [`Self::retry_told`] for the step `pr` whose last session is `session`.
    fn send_back(
        &mut self,
        pr: &TaskNode,
        session: &str,
        report: &str,
        output: &str,
    ) -> Result<(), tmrw_store::Error> {
        let met = self
            .criteria(pr)
            .iter()
            .filter(|criterion| criterion.passes)
            .count();
        if review::Failures::of(&self.journal, pr.id.0).again(report, met) {
            let issue = format!("{}: {}", review::SAME_TWICE, report.replace('\n', " "));
            Incidents::at(&self.journal).of_node(
                IncidentKind::Loop,
                &self.root_of(pr),
                pr,
                &format!("la même erreur revient : {}", report.replace('\n', " ")),
            );
            self.graph
                .finish(pr.id, false, Self::run_of(pr, session, &issue))?;
            self.publish(&Event::TaskFinished {
                node: pr.id.0,
                success: false,
            });
            return Ok(());
        }
        let failures = review::Failures::of(&self.journal, pr.id.0).settle(met);
        if failures >= ATTEMPTS {
            Incidents::at(&self.journal).of_node(
                IncidentKind::RepeatedFailure,
                &self.root_of(pr),
                pr,
                &format!("l'étape échoue {failures} fois"),
            );
        }
        if failures >= ATTEMPTS && !self.supervised(pr.id) {
            let event = SupervisorEvent::AttemptsExhausted { attempts: failures };
            return self.call_supervisor(pr, session, event, report);
        }
        if failures >= ATTEMPTS {
            self.graph.finish(
                pr.id,
                false,
                Self::run_of(pr, session, "attempts exhausted"),
            )?;
            self.publish(&Event::TaskFinished {
                node: pr.id.0,
                success: false,
            });
            return Ok(());
        }
        let told = if output.is_empty() {
            report.to_owned()
        } else {
            format!("{report}\n\n## Output of what failed\n{output}")
        };
        std::fs::write(review::side_file(&self.journal, "report", pr.id.0), &told)?;
        // Its work stays in its worktree: the next attempt fixes what failed (etws: the attempts
        // taken up again were 30 % of the cost when each one implemented the step again). Only a
        // red proof or check, with its output: any other report (a review, nothing written, open
        // tasks) is no failure a Fix takes up.
        if !output.is_empty() {
            std::fs::write(review::side_file(&self.journal, "fix", pr.id.0), &told)?;
        }
        Self::drop_captures(pr);
        self.graph.requeue(pr.id)
    }

    /// xaae: the captures of a step sent back show the code before its fix; they are removed so
    /// that the engine takes them again on the fixed code once the next attempt ends.
    fn drop_captures(pr: &TaskNode) {
        let Some(worktree) = pr.worktree.as_deref() else {
            return;
        };
        let folder = Path::new(worktree).join(Self::proof_of_step(pr));
        for shot in outputs::STEP_SHOTS {
            let _ = std::fs::remove_file(folder.join(shot));
        }
    }

    /// Whether the supervisor already looked at `pr`: it is called once per PR.
    fn supervised(&self, pr: NodeId) -> bool {
        let title = format!("{SUPERVISION_OF}{}", pr.0);
        self.graph.nodes().any(|node| {
            node.kind == NodeKind::Supervision && node.title.lines().next() == Some(&title)
        })
    }

    /// The attempts are spent: a fresh supervisor session reads a bounded brief and answers with
    /// one action; the PR waits for it.
    fn call_supervisor(
        &mut self,
        pr: &TaskNode,
        session: &str,
        event: SupervisorEvent,
        report: &str,
    ) -> Result<(), tmrw_store::Error> {
        let mission = Self::mission_of(pr);
        let ledger = MissionLedger::open(&self.journal)?;
        let mut attempts: Vec<String> = self
            .graph
            .runs(pr.id)?
            .iter()
            .map(|run| format!("session {}: {}", run.session_id, run.issue))
            .collect();
        attempts.push(report.replace('\n', " "));
        let brief = SupervisorBrief {
            event,
            node: format!("{} ({})", Self::subject_of(pr), pr.state.name()),
            model: self.executor_model(pr),
            attempts,
            failed_proofs: self
                .criteria(pr)
                .into_iter()
                .filter(|criterion| !criterion.passes)
                .map(|criterion| format!("{}: {}", criterion.id, criterion.text))
                .collect(),
            ledger: ledger
                .entries(&mission)?
                .into_iter()
                .map(|entry| entry.text)
                .collect(),
            lang: self.lang_of(&self.root_of(pr)),
        };
        std::fs::write(
            review::side_file(&self.journal, "supervised-event", pr.id.0),
            serde_json::to_string(&brief.event).unwrap_or_default(),
        )?;
        self.graph.add(NewNode {
            kind: NodeKind::Supervision,
            title: format!("{SUPERVISION_OF}{}\n\n{}", pr.id.0, brief.render()),
            ticket: pr.ticket.clone(),
            depends_on: vec![],
            branch: None,
            worktree: None,
        })?;
        self.graph.wait_for_decision(pr.id)?;
        self.publish(&Event::TaskParked {
            node: pr.id.0,
            reason: format!("supervisor called after session {}", session),
        });
        Ok(())
    }

    /// A supervisor ended: its decision goes to the ledger and to the journal, then applies to
    /// the PR it looked at.
    fn supervise(
        &mut self,
        node: &TaskNode,
        card: &Card,
        success: bool,
    ) -> Result<(), tmrw_store::Error> {
        let text =
            std::fs::read_to_string(review::side_file(&self.journal, "supervision", node.id.0))
                .unwrap_or_default();
        let decision = SupervisorDecision::parse(&text).ok().filter(|_| success);
        self.graph.finish(
            node.id,
            decision.is_some(),
            Self::run_of(
                node,
                &card.id,
                decision.as_ref().map_or("unread", |d| d.action()),
            ),
        )?;
        let Some(pr) = node
            .title
            .lines()
            .next()
            .and_then(|line| line.strip_prefix(SUPERVISION_OF))
            .and_then(|id| id.trim().parse().ok())
            .and_then(|id| self.graph.node(NodeId(id)).cloned())
        else {
            return Ok(());
        };
        let mission = Self::mission_of(&pr);
        let event = std::fs::read_to_string(review::side_file(
            &self.journal,
            "supervised-event",
            pr.id.0,
        ))
        .ok()
        .and_then(|text| serde_json::from_str::<SupervisorEvent>(&text).ok())
        .unwrap_or(SupervisorEvent::AttemptsExhausted { attempts: ATTEMPTS });
        let Some(decision) = decision else {
            self.graph.finish(
                pr.id,
                false,
                Self::run_of(&pr, &card.id, "attempts exhausted"),
            )?;
            self.publish(&Event::TaskFinished {
                node: pr.id.0,
                success: false,
            });
            return Ok(());
        };
        let says = decision.reason().to_owned();
        std::fs::write(
            review::side_file(&self.journal, "supervisor-says", pr.id.0),
            &says,
        )?;
        let line = decision.ledger_line(&event);
        MissionLedger::open(&self.journal)?.append(
            &mission,
            &LedgerEntry {
                kind: LedgerKind::Decision,
                text: line.clone(),
                source: "supervisor".to_owned(),
            },
        )?;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_millis() as i64);
        let journal = Journal::open(&self.journal)?;
        match decision {
            SupervisorDecision::Retry { instruction, .. } => {
                std::fs::write(
                    review::side_file(&self.journal, "report", pr.id.0),
                    instruction,
                )?;
                self.graph.requeue(pr.id)?;
            }
            SupervisorDecision::RaiseModel { .. } => {
                std::fs::write(
                    review::side_file(&self.journal, "model", pr.id.0),
                    SupervisorDecision::raised(&self.executor_model(&pr)),
                )?;
                self.graph.requeue(pr.id)?;
            }
            SupervisorDecision::Split { reason } => {
                self.graph.add(NewNode {
                    kind: NodeKind::Plan,
                    title: format!(
                        "Split node {} ({}): {reason}",
                        pr.id.0,
                        Self::subject_of(&pr)
                    ),
                    ticket: pr.ticket.clone(),
                    depends_on: vec![],
                    branch: None,
                    worktree: None,
                })?;
                self.graph
                    .finish(pr.id, false, Self::run_of(&pr, &card.id, "split"))?;
                self.publish(&Event::TaskFinished {
                    node: pr.id.0,
                    success: false,
                });
            }
            SupervisorDecision::Park {
                question,
                recommendation,
                options,
                ..
            } => {
                let choices = tmrw_core::answer_choices(&recommendation, &options);
                let recommendation = choices.first().cloned().unwrap_or(recommendation);
                let project = self.root_of(&pr).to_string_lossy().into_owned();
                // The same question, still open for the project, is not asked twice.
                let asked = journal
                    .inbox_pending(0, 200)
                    .map(|page| page.entries)
                    .unwrap_or_default()
                    .iter()
                    .any(|entry| {
                        entry.kind == InboxKind::Framing
                            && entry.project == project
                            && entry.question["text"].as_str() == Some(question.as_str())
                    });
                if !asked {
                    journal.record_inbox(&InboxEntry {
                        id: crate::session::uuid(),
                        session: SessionId(pr.session_id.clone().unwrap_or_default()),
                        project,
                        kind: InboxKind::Framing,
                        question: json!({
                            "text": question, "mission": mission, "options": choices,
                        }),
                        recommendation: Some(json!(recommendation)),
                        reversible: true,
                        due_at: super::planning::framing_delay(&self.root_of(&pr)).map(|delay| {
                            now.saturating_add(i64::try_from(delay.as_millis()).unwrap_or(i64::MAX))
                        }),
                        state: InboxState::Pending,
                        answer: None,
                        settled_by: None,
                        created_at: now,
                        updated_at: now,
                    })?;
                }
                if let Some(ticket) = pr.ticket.as_deref() {
                    self.transitions.record(ticket, Change::Blocked(says));
                }
                self.publish(&Event::TaskParked {
                    node: pr.id.0,
                    reason: question,
                });
            }
        }
        Ok(())
    }

    /// The id of the item `pr` belongs to, when the tracked backlog names it.
    fn origin_of(pr: &TaskNode) -> Option<&str> {
        pr.ticket
            .as_deref()
            .and_then(super::pilot::tracked_item)
            .map(|(_, id)| id)
    }

    fn merge(&mut self, pr: &TaskNode, session: &str) -> Result<(), tmrw_store::Error> {
        let worktree = pr.worktree.as_ref().map(PathBuf::from).unwrap_or_default();
        if let Some(branch) = self.worktree_lost(pr) {
            return self.lost_step(pr, session, &self.root_of(pr), &branch, None);
        }
        if let Some((command, said)) = self.broken_with_base(pr, &worktree) {
            let report = format!(
                "With the latest base merged into your branch, the check of the project fails: \
                 merged as it is, main would break (`{command}`). Your branch holds the base \
                 now: make the two changes work together, rerun the check and commit."
            );
            return self.send_back(pr, session, &report, &review::told(&command, &said));
        }
        let root = self.delivery_root(pr);
        let mut merged = review::merge(
            &worktree,
            &root,
            Self::pr_title(pr).as_deref(),
            Self::pr_body(pr).as_deref(),
            Self::origin_of(pr),
        );
        if let Err(reason) = &merged
            && pr.worktree.is_some()
            && review::dirty_files(reason).is_empty()
            && !reason.starts_with(review::OFF_BRANCH)
            && !reason.starts_with(review::EMPTY_MERGE)
        {
            merged = self.settle_base(pr, &worktree, reason)?;
        }
        let repeated = merged
            .as_ref()
            .err()
            .is_some_and(|reason| self.merge_failed_again(pr, reason));
        match merged {
            Ok(url) => {
                let _ =
                    std::fs::remove_file(review::side_file(&self.journal, "merge-error", pr.id.0));
                if let Some(ticket) = pr.ticket.as_deref().filter(|_| !url.is_empty()) {
                    self.transitions.record(ticket, Change::Link(url));
                }
                MissionLedger::open(&self.journal)?.engine_fact(
                    &Self::mission_of(pr),
                    &format!("PR of node {} merged", pr.id.0),
                )?;
                self.graph
                    .finish(pr.id, true, Self::run_of(pr, session, "merged"))?;
                let updated = review::fast_forward(&root);
                let broke = match &updated {
                    Ok(()) => self.verify_delivery(pr),
                    Err(_) => None,
                };
                if let Some(Broken {
                    command,
                    said,
                    reverted: true,
                }) = &broke
                {
                    return self.rework_reverted(pr, session, &root, command, said);
                }
                // The criteria proven so far show on the item at each merged step, not only
                // at its delivery.
                if let Some(ticket) = pr.ticket.as_deref()
                    && broke.is_none()
                {
                    let proofs = proofs_of(&self.journal, &Self::mission_of(pr));
                    self.transitions.record(ticket, Change::Proofs(proofs));
                }
                if let Some(ticket) = pr.ticket.as_deref()
                    && last_pr(&self.graph, pr)
                    && broke.is_none()
                {
                    self.log_delivery(pr, ticket);
                    self.transitions
                        .record(ticket, Change::Status(Status::Done));
                    self.audit_due = true;
                    self.clear_steps(ticket);
                }
                if broke.is_none() {
                    for step in merged_leftovers(&self.graph, pr) {
                        if let (Some(worktree), Some(branch)) = (&step.worktree, &step.branch) {
                            // A failed attempt's work is kept under `refs/archive/`, never lost.
                            if step.id != pr.id {
                                review::archive(&root, branch);
                            }
                            review::discard(Path::new(worktree), &root, branch);
                        }
                    }
                }
                if let Err(why) = updated {
                    self.notice(pr, &format!("Merged, but the checkout was not updated: {why}. Update it so the autopilot sees the box checked."))?;
                }
                self.publish(&Event::TaskFinished {
                    node: pr.id.0,
                    success: true,
                });
            }
            // The branch brings nothing the main branch lacks (its content landed there another
            // way): never an empty delivery, nor an agent sent back to work for nothing.
            Err(reason)
                if pr.worktree.is_some() && self.satisfied(pr, &worktree).unwrap_or(false) =>
            {
                self.log_line(&format!(
                    "[autonomy] node {} brings nothing to merge ({reason}): satisfied by main",
                    pr.id.0
                ));
                self.satisfied_by_main(pr, session)?;
            }
            // ihg4: a merge that brings no change delivers nothing, never counted merged: the
            // step goes back to work with why, and the same emptiness twice is the person's.
            Err(reason) if reason.starts_with(review::EMPTY_MERGE) => {
                self.log_line(&format!(
                    "[autonomy] node {} delivers nothing: {reason}",
                    pr.id.0
                ));
                self.send_back(
                    pr,
                    session,
                    "Your branch brings no change outside .tmrw/ to the main branch: nothing was delivered. Do the work of the step in your worktree, rerun the proofs of its criteria and commit.",
                    "",
                )?;
            }
            // Changes the person left in the project folder: only they can commit them or put
            // them aside, neither the agent nor a supervisor.
            Err(reason) if !review::dirty_files(&reason).is_empty() => {
                self.log_line(&format!("[autonomy] node {} waits: {reason}", pr.id.0));
                self.ask_merge(
                    pr,
                    &Self::mission_of(pr),
                    &format!("does not merge: {reason}"),
                )?;
                self.publish(&Event::TaskParked {
                    node: pr.id.0,
                    reason,
                });
            }
            // The project folder is on no branch (a rebase in progress, a detached HEAD): only the
            // person can put it back, neither the agent nor a supervisor. « À toi » says the cause;
            // the same cause again after their answer is not asked once more: the item waits
            // blocked on it.
            Err(reason) if reason.starts_with(review::OFF_BRANCH) => {
                if self.merge_failed_before(pr, &reason) {
                    self.log_line(&format!(
                        "[autonomy] node {} still does not merge, blocked: {reason}",
                        pr.id.0
                    ));
                    self.graph.finish(
                        pr.id,
                        false,
                        Self::run_of(pr, session, &format!("{FOLDER_BLOCKS}{reason}")),
                    )?;
                    // Blocked, not given back to start again.
                    self.reported.insert(pr.id);
                    if let Some(ticket) = pr.ticket.as_deref() {
                        self.transitions
                            .record(ticket, Change::Blocked(reason.clone()));
                    }
                    self.publish(&Event::TaskFinished {
                        node: pr.id.0,
                        success: false,
                    });
                } else {
                    self.log_line(&format!("[autonomy] node {} waits: {reason}", pr.id.0));
                    self.ask_merge(
                        pr,
                        &Self::mission_of(pr),
                        &format!("does not merge: {reason}"),
                    )?;
                    self.publish(&Event::TaskParked {
                        node: pr.id.0,
                        reason,
                    });
                }
            }
            // The same failure again and again: no more retries at each tick, the supervisor looks
            // at it once, then the person decides from « À toi » (merge again, or rework).
            Err(reason) if repeated => {
                Incidents::at(&self.journal).of_node(
                    IncidentKind::Loop,
                    &self.root_of(pr),
                    pr,
                    &format!("la fusion échoue {MERGE_REPEATS} fois sur : {reason}"),
                );
                self.log_line(&format!(
                    "[autonomy] node {} does not merge, {MERGE_REPEATS} times on: {reason}",
                    pr.id.0
                ));
                if self.supervised(pr.id) {
                    self.ask_merge(
                        pr,
                        &Self::mission_of(pr),
                        &format!("does not merge: {reason}"),
                    )?;
                    self.publish(&Event::TaskParked {
                        node: pr.id.0,
                        reason,
                    });
                } else {
                    let event = SupervisorEvent::MergeConflict {
                        files: vec![reason.clone()],
                    };
                    self.call_supervisor(pr, session, event, &reason)?;
                }
            }
            // A conflict goes back to the agent of the item, in its worktree, once: it knows the
            // intent of its change, a supervisor only sees the files.
            Err(reason) if self.merge_retry(pr, &reason)? => {}
            Err(reason) if !self.supervised(pr.id) => {
                let event = SupervisorEvent::MergeConflict {
                    files: vec![reason.clone()],
                };
                self.call_supervisor(pr, session, event, &reason)?;
            }
            // The supervisor had its turn: the person decides, from a question in « À toi »,
            // never from a node that waits for nothing.
            Err(reason) => {
                self.log_line(&format!(
                    "[autonomy] node {} does not merge: {reason}",
                    pr.id.0
                ));
                self.ask_merge(
                    pr,
                    &Self::mission_of(pr),
                    &format!("does not merge: {reason}"),
                )?;
                self.publish(&Event::TaskParked {
                    node: pr.id.0,
                    reason,
                });
            }
        }
        Ok(())
    }

    /// Brings the base into the branch of `pr` after its merge failed on `reason`: conflicts on
    /// proofs and lockfiles settle alone, the proofs run again and the merge is tried once more.
    /// A conflict on a source file keeps the failure, with the files named.
    fn settle_base(
        &mut self,
        pr: &TaskNode,
        worktree: &Path,
        reason: &str,
    ) -> Result<Result<String, String>, tmrw_store::Error> {
        let done = match review::bring_base(worktree) {
            review::BaseMerge::Settled(done) => done,
            review::BaseMerge::Source(files) => {
                return Ok(Err(format!(
                    "{reason} (conflict in source files: {})",
                    files.join(", ")
                )));
            }
            review::BaseMerge::Failed(why) => {
                self.log_line(&format!(
                    "[autonomy] the base does not come into node {}: {why}",
                    pr.id.0
                ));
                return Ok(Err(reason.to_owned()));
            }
        };
        let mission = Self::mission_of(pr);
        let ledger = MissionLedger::open(&self.journal)?;
        let settled = if done.is_empty() {
            "no conflict".to_owned()
        } else {
            done.join("; ")
        };
        self.log_line(&format!(
            "[autonomy] base merged into node {}: {settled}",
            pr.id.0
        ));
        ledger.engine_fact(
            &mission,
            &format!("base merged into node {}: {settled}", pr.id.0),
        )?;
        let failed = review::run_proofs(
            &ledger,
            &mission,
            self.criteria(pr),
            worktree,
            &self.proof_env(),
        )?;
        if !failed.is_empty() {
            let ids = failed
                .iter()
                .map(|red| red.criterion.id.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            return Ok(Err(format!(
                "with the base merged in, a proof is red: {ids}"
            )));
        }
        Ok(review::merge(
            worktree,
            &self.delivery_root(pr),
            Self::pr_title(pr).as_deref(),
            Self::pr_body(pr).as_deref(),
            Self::origin_of(pr),
        ))
    }

    /// Whether the merge of `pr` failed on `reason` at least twice in a row: noted already by
    /// [`Self::merge_failed_again`] for this failure, so it is not the first.
    fn merge_failed_before(&self, pr: &TaskNode, reason: &str) -> bool {
        std::fs::read_to_string(review::side_file(&self.journal, "merge-error", pr.id.0))
            .ok()
            .and_then(|text| {
                let (count, last) = text.split_once('\n')?;
                (last == reason).then(|| count.parse::<u32>().ok())?
            })
            .is_some_and(|count| count >= 2)
    }

    /// Notes that the merge of `pr` failed on `reason`; whether it failed on it
    /// [`MERGE_REPEATS`] times in a row.
    fn merge_failed_again(&self, pr: &TaskNode, reason: &str) -> bool {
        let file = review::side_file(&self.journal, "merge-error", pr.id.0);
        let before = std::fs::read_to_string(&file).unwrap_or_default();
        let count = before
            .split_once('\n')
            .filter(|(_, last)| *last == reason)
            .and_then(|(count, _)| count.parse::<u32>().ok())
            .unwrap_or(0)
            + 1;
        let _ = std::fs::write(&file, format!("{count}\n{reason}"));
        count >= MERGE_REPEATS
    }

    /// The worktree of the step `node` was removed (a cleanup by hand): its branch brings it back
    /// in place; the branch when it is gone too, and the step is lost.
    fn worktree_lost(&self, node: &TaskNode) -> Option<String> {
        let (path, branch) = (node.worktree.as_deref()?, node.branch.as_deref()?);
        let path = Path::new(path);
        (!path.is_dir() && !review::restore_worktree(&self.root_of(node), path, branch))
            .then(|| branch.to_owned())
    }

    /// The worktree of `pr` and its branch are gone: a step whose archive brings nothing more to
    /// the main branch is satisfied by it; else the person relaunches or abandons it from « À toi »,
    /// told why the last relaunch failed (`relaunch`) when it did.
    fn lost_step(
        &mut self,
        pr: &TaskNode,
        session: &str,
        root: &Path,
        branch: &str,
        relaunch: Option<&str>,
    ) -> Result<(), tmrw_store::Error> {
        let archive = review::archived(root, branch);
        if archive
            .as_deref()
            .is_some_and(|archive| review::brings_nothing_to(root, archive))
        {
            return self.satisfied_by_main(pr, session);
        }
        // Proofs that pass on main never close it: one whose tool is missing counts as passed,
        // and none proves the step's own code is there.
        self.log_line(&format!(
            "[autonomy] node {}: {} and its branch {branch} too",
            pr.id.0,
            review::WORKTREE_MISSING
        ));
        let id = crate::session::uuid();
        let now = now_secs() * 1000;
        // The git reference of the archive is a detail, out of the question the person reads.
        let context = [
            relaunch.map(|why| format!("La relance a échoué : {why}")),
            archive.map(|name| format!("Archive git de l'étape : {name}")),
        ]
        .into_iter()
        .flatten()
        .reduce(|a, b| format!("{a}\n{b}"));
        Journal::open(&self.journal)?.record_inbox(&InboxEntry {
            id: id.clone(),
            session: SessionId(pr.session_id.clone().unwrap_or_default()),
            project: root.to_string_lossy().into_owned(),
            kind: InboxKind::Question,
            question: json!({
                "text": format!(
                    "La copie de travail de l'étape « {} » a été supprimée : la relancer ou l'abandonner ?",
                    node_subject(&pr.title)
                ),
                "subject": Self::subject_of(pr),
                "context": context,
                "options": [RELAUNCH, ABANDON],
                "lost": branch,
                "mission": Self::mission_of(pr),
                "node": pr.id.0,
            }),
            recommendation: Some(json!(RELAUNCH)),
            reversible: true,
            due_at: None,
            state: InboxState::Pending,
            answer: None,
            settled_by: None,
            created_at: now,
            updated_at: now,
        })?;
        std::fs::write(review::side_file(&self.journal, "ask", pr.id.0), id)?;
        self.graph.wait_for_decision(pr.id)
    }

    /// The step `step` failed while another step of its plan is merged: the item is half on main
    /// and is never delivered without the rest, nor started again over what landed. The person
    /// relaunches the step or abandons it from « À toi ».
    fn ask_failed_step(&mut self, step: &TaskNode) -> Result<(), tmrw_store::Error> {
        let reason = last_issue(&self.graph, step.id);
        self.log_line(&format!(
            "[autonomy] node {} failed ({reason}) while other steps of its item are merged: asked to the person",
            step.id.0
        ));
        let id = crate::session::uuid();
        let now = now_secs() * 1000;
        Journal::open(&self.journal)?.record_inbox(&InboxEntry {
            id: id.clone(),
            session: SessionId(step.session_id.clone().unwrap_or_default()),
            project: self.root_of(step).to_string_lossy().into_owned(),
            kind: InboxKind::Question,
            question: json!({
                "text": format!(
                    "L'étape « {} » a échoué et son code n'est pas sur main, alors que d'autres étapes du ticket sont livrées : la relancer ou l'abandonner ?",
                    node_subject(&step.title)
                ),
                "subject": Self::subject_of(step),
                "context": format!("Dernière erreur : {reason}"),
                "options": [RELAUNCH, ABANDON],
                "failed": reason,
                "mission": Self::mission_of(step),
                "node": step.id.0,
            }),
            recommendation: Some(json!(RELAUNCH)),
            reversible: true,
            due_at: None,
            state: InboxState::Pending,
            answer: None,
            settled_by: None,
            created_at: now,
            updated_at: now,
        })?;
        std::fs::write(review::side_file(&self.journal, "ask", step.id.0), id)?;
        self.graph.wait_for_decision(step.id)
    }

    /// The person answered for the failed step `node` of an item half on main: relaunched in its
    /// worktree, or abandoned, and its item blocked: never done without the step's code.
    fn settle_failed(&mut self, node: &TaskNode, choice: Option<&str>) {
        if choice != Some(ABANDON) {
            if let (Some(worktree), Some(branch)) =
                (node.worktree.as_deref(), node.branch.as_deref())
                && !Path::new(worktree).is_dir()
            {
                let (root, worktree) = (self.root_of(node), Path::new(worktree));
                if !review::restore_worktree(&root, worktree, branch) {
                    let _ = review::renew_worktree(&root, worktree, branch);
                }
            }
            // A failure of the relaunched step is reported again.
            self.reported.remove(&node.id);
            let _ = self.graph.requeue(node.id);
            return;
        }
        let session = node.session_id.clone().unwrap_or_default();
        let _ = self.graph.finish(
            node.id,
            false,
            Self::run_of(node, &session, "abandoned by the person"),
        );
        // The person decided: the failure is not given back as one to start again.
        self.reported.insert(node.id);
        if let Some(ticket) = node.ticket.as_deref() {
            self.transitions.record(
                ticket,
                Change::Blocked(format!(
                    "the person abandoned the step « {} »: its code is not on main",
                    node_subject(&node.title)
                )),
            );
        }
        self.publish(&Event::TaskFinished {
            node: node.id.0,
            success: false,
        });
    }

    /// The person answered for the step `node` whose work disappeared: relaunched from the main
    /// branch in a new worktree, or abandoned.
    fn settle_lost(&mut self, node: &TaskNode, branch: &str, choice: Option<&str>) {
        let _ = std::fs::remove_file(review::side_file(&self.journal, "merge-error", node.id.0));
        let session = node.session_id.clone().unwrap_or_default();
        if choice != Some(ABANDON) {
            let root = self.root_of(node);
            // Its work comes back when a branch, an archive or the remote still holds it, else
            // from nothing.
            let relaunched = match node.worktree.as_deref().map(Path::new) {
                Some(worktree) if review::restore_worktree(&root, worktree, branch) => Ok(()),
                Some(worktree) => review::renew_worktree(&root, worktree, branch),
                None => Err("the step has no worktree to start again in".to_owned()),
            };
            match relaunched {
                Ok(()) => {
                    let _ = self.graph.requeue(node.id);
                }
                // The person asked for it: never an abandon they did not choose, the question
                // comes back with why.
                Err(why) => {
                    self.log_line(&format!(
                        "[autonomy] node {} was not relaunched: {why}",
                        node.id.0
                    ));
                    let _ = self.lost_step(node, &session, &root, branch, Some(&why));
                }
            }
            return;
        }
        let _ = self.graph.finish(
            node.id,
            false,
            Self::run_of(
                node,
                &session,
                "abandoned: the work of the step disappeared",
            ),
        );
        self.publish(&Event::TaskFinished {
            node: node.id.0,
            success: false,
        });
    }

    fn log_line(&self, line: &str) {
        if let Some(log) = &self.log {
            log(line);
        }
    }

    /// Sends `pr` back to its own session to settle a merge that failed on `reason`, the first time
    /// only; whether it did.
    fn merge_retry(&mut self, pr: &TaskNode, reason: &str) -> Result<bool, tmrw_store::Error> {
        let marker = review::side_file(&self.journal, "merge-conflict", pr.id.0);
        if marker.exists() || pr.worktree.is_none() {
            return Ok(false);
        }
        std::fs::write(&marker, reason)?;
        std::fs::write(
            review::side_file(&self.journal, "report", pr.id.0),
            format!(
                "Your work did not merge into the base branch: {reason}. Bring the latest base into your branch (fetch, then rebase or merge), resolve every conflict keeping both intents, rerun the proofs of the touched criteria and commit. Do not drop the other change."
            ),
        )?;
        if let Some(log) = &self.log {
            log(&format!(
                "[autonomy] the merge of node {} conflicts, its session settles it",
                pr.id.0
            ));
        }
        self.graph.requeue(pr.id)?;
        Ok(true)
    }

    /// The delivery of `pr` broke the default branch of `root` and was reverted: the step goes back
    /// to work by itself, in its own worktree holding its work again, with the output of the red
    /// check (no « Relancer » for the person), within the attempts a step gets.
    fn rework_reverted(
        &mut self,
        pr: &TaskNode,
        session: &str,
        root: &Path,
        command: &str,
        said: &str,
    ) -> Result<(), tmrw_store::Error> {
        let restored = pr.worktree.as_deref().map_or_else(
            || Err("the step has no worktree".to_owned()),
            |worktree| super::delivery::restore_reverted(Path::new(worktree), root),
        );
        let holds = match &restored {
            Ok(()) => "Your worktree holds your work again over the main branch",
            Err(_) => "Your work is no longer on the main branch: deliver it again",
        };
        self.log_line(&format!(
            "[autonomy] node {} broke the main branch ({command}), reverted: back to work",
            pr.id.0
        ));
        let report = format!(
            "Your work merged, then `{command}` failed on the main branch, so the merge was reverted. {holds}; make `{command}` pass, rerun the proofs of the touched criteria and commit."
        );
        self.send_back(pr, session, &report, &review::told(command, said))
    }

    /// The check main runs after the merge of `pr` (see [`Self::verify_delivery`]), run before it
    /// in the worktree of the step once the latest base is merged in, when the base moved on
    /// since the step left it (wtjr: notes-cli zbps passed on its old base and broke main next to
    /// an item merged meanwhile). The failing command and what it said.
    fn broken_with_base(&self, pr: &TaskNode, worktree: &Path) -> Option<(String, String)> {
        let (root, _) = super::pilot::tracked_item(pr.ticket.as_deref()?)?;
        if !worktree.is_dir() || !last_pr(&self.graph, pr) || !review::behind_base(worktree) {
            return None;
        }
        // A base that does not come in cleanly is left to the merge, which settles it.
        if !matches!(review::bring_base(worktree), review::BaseMerge::Settled(_)) {
            return None;
        }
        let root = Path::new(root);
        let checks = super::delivery::checks(root, self.mechanics.proofs(&review::base(root)));
        let broken = super::delivery::broken_by(worktree, &checks, &self.proof_env());
        if let Some((command, _)) = &broken {
            self.log_line(&format!(
                "[autonomy] node {} breaks main next to the latest base ({command}): back to work, \
                 not merged",
                pr.id.0
            ));
        }
        broken
    }

    /// Keeps the commit of the delivery of the item of `pr` and runs the project checks on the
    /// default branch, after the merge: a delivery that breaks it is reverted at once, the item
    /// stays in progress. Returns the failing command, what it said and whether the revert went.
    fn verify_delivery(&self, pr: &TaskNode) -> Option<Broken> {
        let ticket = pr.ticket.as_deref()?;
        let (root, id) = super::pilot::tracked_item(ticket)?;
        if !last_pr(&self.graph, pr) {
            return None;
        }
        let root = Path::new(root);
        super::delivery::keep(&self.journal, root, id);
        let checks = super::delivery::checks(root, self.mechanics.proofs(&review::base(root)));
        let Some((command, said)) = super::delivery::broken_by(root, &checks, &self.proof_env())
        else {
            if let Some(url) = super::delivery::preview_url(root)
                && let Some(why) =
                    super::delivery::preview_down(&url, 3, std::time::Duration::from_secs(10))
            {
                let _ = self.notice(
                    pr,
                    &format!(
                        "The merge is in, but the deployed preview {url} does not answer: {why}"
                    ),
                );
            }
            return None;
        };
        let subject = Self::subject_of(pr);
        let reverted =
            match super::delivery::revert(&self.journal, root, id, Change::Status(Status::Doing)) {
                Ok(()) => {
                    let _ = self.notify(
                        pr,
                        &tmrw_web_types::Phrase::new("daemon.reverted")
                            .with(&subject)
                            .with(&command)
                            .to_string(),
                    );
                    if let Some(trust) = &self.trust {
                        trust.cancelled(
                            &self.root_of(pr),
                            pr.session_id.as_deref().unwrap_or_default(),
                        );
                    }
                    true
                }
                Err(error) => {
                    let _ = self.notify(
                        pr,
                        &tmrw_web_types::Phrase::new("daemon.revert_failed")
                            .with(&subject)
                            .with(&command)
                            .with(error)
                            .to_string(),
                    );
                    false
                }
            };
        Some(Broken {
            command,
            said,
            reverted,
        })
    }

    /// Tells the person something about `pr` through the inbox, with nothing to decide.
    fn notice(&self, pr: &TaskNode, text: &str) -> Result<(), tmrw_store::Error> {
        self.notify(pr, &format!("« {} » : {text}", Self::subject_of(pr)))
    }

    /// [`Self::notice`] whose text `notice` is whole: a phrase of the web client names the
    /// subject in its own words.
    fn notify(&self, pr: &TaskNode, notice: &str) -> Result<(), tmrw_store::Error> {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_millis() as i64);
        Journal::open(&self.journal)?
            .record_inbox(&InboxEntry {
                id: crate::session::uuid(),
                session: SessionId(pr.session_id.clone().unwrap_or_default()),
                project: self.root_of(pr).to_string_lossy().into_owned(),
                kind: InboxKind::Notice,
                question: json!({
                    "notice": notice,
                    "subject": Self::subject_of(pr),
                    "mission": Self::mission_of(pr),
                    "node": pr.id.0,
                    "attempt": pr.attempt,
                }),
                recommendation: None,
                reversible: true,
                due_at: None,
                state: InboxState::Pending,
                answer: None,
                settled_by: None,
                created_at: now,
                updated_at: now,
            })
            .map(|_| ())
    }

    /// Checks that each item the pilots delivered and the backlog says done has its code on the
    /// main branch. One without stops the pilot of its project and says why in « À toi »: an
    /// item done with its work left on a branch is a delivery nobody sees.
    /// The items in test of the projects piloted: each ticket, and whether its sheet asks the
    /// person something (an open decision, a review the person asked).
    fn to_review(&self) -> Vec<(String, bool)> {
        self.pilots
            .roots()
            .iter()
            .flat_map(|root| {
                tmrw_work::TrackedStore::open(root)
                    .items()
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|item| item.status == Status::Test)
                    .map(|item| {
                        let asks =
                            item.sheet.has_open_decision() || item.sheet.review == Some(true);
                        (super::backlog::ticket(root, &item.id), asks)
                    })
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    fn audit_deliveries(&mut self) {
        self.audited = Instant::now();
        self.audit_due = false;
        for (ticket, _) in unwaited_reviews(&self.graph, &self.to_review()) {
            if let Some(log) = &self.log {
                log(&format!(
                    "[autonomy] audit: {ticket} is to review with no decision waiting for the person"
                ));
            }
        }
        self.audit_stalls();
        let delivered: BTreeSet<String> = self
            .graph
            .nodes()
            .filter(|node| node.kind == NodeKind::Pr && node.state == NodeState::Done)
            .filter_map(|node| node.ticket.clone())
            .filter(|ticket| !self.checked.contains(ticket))
            .filter(|ticket| item_is(ticket, Status::Done))
            .collect();
        for ticket in delivered {
            let Some((root, id)) = super::pilot::tracked_item(&ticket) else {
                continue;
            };
            let Some(code) = review::delivered_code(Path::new(root), id) else {
                continue;
            };
            if code {
                self.clear_steps(&ticket);
            } else {
                let handle = tmrw_work::TrackedStore::open(root)
                    .handle_of(id)
                    .unwrap_or_else(|_| id.to_owned());
                // v4ed: a question holds only its item; the pilot goes on with the others.
                self.transitions.record(
                    &ticket,
                    Change::Blocked(format!(
                        "done with no code on main: no commit named after {handle} changes a file outside .tmrw/"
                    )),
                );
                self.notice_stop(
                    Path::new(root),
                    &format!(
                        "item {handle} is done with no code on main: blocked until you deliver it or close it again"
                    ),
                );
                self.log_line(&format!(
                    "[autonomy] item {handle} is done with no code on main, blocked"
                ));
            }
            self.checked.insert(ticket);
        }
    }

    /// The items still to do held by the same thing for more than an hour: « À toi » says it once,
    /// with what holds them, so the person can act where the pilot cannot.
    fn audit_stalls(&mut self) {
        let mut now = BTreeMap::new();
        for root in self.pilots.roots() {
            let Ok(items) = tmrw_work::TrackedStore::open(&root).items() else {
                continue;
            };
            for (item, why) in stalled_items(&self.graph, &self.journal, &root, &items) {
                now.insert(format!("{}#{item}", root.display()), (root.clone(), why));
            }
        }
        self.stalls
            .retain(|key, (why, _, _)| now.get(key).is_some_and(|(_, held)| held == why));
        for (key, (root, why)) in now {
            let entry = self
                .stalls
                .entry(key)
                .or_insert_with(|| (why.clone(), Instant::now(), false));
            if !entry.2 && entry.1.elapsed() >= STALL_AFTER {
                entry.2 = true;
                self.notice_stop(
                    &root,
                    &format!("{why}. Réponds aux décisions, relance ou passe l'élément à done."),
                );
                self.log_line(&format!("[autonomy] audit: {why}"));
            }
        }
    }

    /// The items in flight that did not move for an hour (no commit on the branches of their steps,
    /// no step merged on the main branch, no proof turned green, no new status) go to « À toi »
    /// with the cause instead of going round for hours: their step stops and waits for the person.
    fn audit_progress(&mut self) {
        let mut statuses = BTreeMap::new();
        for root in self.pilots.roots() {
            for item in tmrw_work::TrackedStore::open(&root)
                .items()
                .unwrap_or_default()
            {
                statuses.insert(
                    format!("tracked:{}#item:{}", root.display(), item.id),
                    item.status,
                );
            }
        }
        let mut items: BTreeMap<String, Vec<&TaskNode>> = BTreeMap::new();
        for node in self.graph.nodes() {
            if let Some(ticket) = &node.ticket {
                items.entry(ticket.clone()).or_default().push(node);
            }
        }
        let ledger = MissionLedger::open(&self.journal).ok();
        let mut now = BTreeMap::new();
        for (ticket, nodes) in items {
            let busy = nodes
                .iter()
                .any(|node| matches!(node.state, NodeState::Running | NodeState::Parked));
            // An item that waits for the person is already « À toi ».
            let asked = nodes
                .iter()
                .any(|node| node.state == NodeState::WaitingDecision);
            if !busy || asked {
                continue;
            }
            let mut stands: Vec<String> = nodes
                .iter()
                .filter(|node| node.kind == NodeKind::Pr && node.state == NodeState::Done)
                .map(|node| format!("merged:{}", node.id.0))
                .collect();
            for node in &nodes {
                if let Some(branch) = node.branch.as_deref()
                    && let Some(head) = commit_off_main(&self.root_of(node), branch)
                {
                    stands.push(head);
                }
            }
            let green = ledger
                .as_ref()
                .and_then(|ledger| ledger.criteria(&ticket).ok())
                .unwrap_or_default()
                .iter()
                .filter(|criterion| criterion.passes)
                .count();
            stands.push(format!("green:{green}"));
            if let Some(status) = statuses.get(&ticket) {
                stands.push(format!("{status:?}"));
            }
            now.insert(ticket, stands.join(" "));
        }
        self.progress
            .retain(|ticket, (stands, _, _)| now.get(ticket) == Some(stands));
        let mut due = Vec::new();
        for (ticket, stands) in now {
            let entry = self
                .progress
                .entry(ticket.clone())
                .or_insert_with(|| (stands, SystemTime::now(), false));
            let since = entry.1.elapsed().unwrap_or_default();
            if !entry.2 && since >= NO_PROGRESS_AFTER {
                entry.2 = true;
                due.push((ticket, since));
            }
        }
        if let Ok(text) = serde_json::to_string(&self.progress) {
            let _ = std::fs::write(self.journal.with_file_name(PROGRESS), text);
        }
        for (ticket, since) in due {
            if let Err(error) = self.ask_no_progress(&ticket, since) {
                self.log_line(&format!(
                    "[autonomy] {ticket} does not move, the person could not be asked: {error}"
                ));
            }
        }
    }

    /// The item `ticket` did not move for `since`: its step stops and « À toi » asks to relaunch
    /// or abandon it, with the cause.
    fn ask_no_progress(&mut self, ticket: &str, since: Duration) -> Result<(), tmrw_store::Error> {
        let Some(step) = self
            .graph
            .nodes()
            .filter(|node| node.ticket.as_deref() == Some(ticket) && node.kind == NodeKind::Pr)
            .filter(|node| {
                matches!(
                    node.state,
                    NodeState::Running | NodeState::Parked | NodeState::Ready
                )
            })
            .min_by_key(|node| (node.state != NodeState::Running, node.id.0))
            .cloned()
        else {
            return Ok(());
        };
        let minutes = since.as_secs() / 60;
        let runs = self.graph.runs(step.id).unwrap_or_default();
        let last = runs.last().map_or_else(String::new, |run| {
            format!(" Dernier essai : {}.", run.issue)
        });
        let cause = format!(
            "aucune avancée depuis {} h {:02} : aucun commit sur sa branche, aucune étape fusionnée sur main, aucune preuve passée au vert ; {} essai(s) terminé(s).{last}",
            minutes / 60,
            minutes % 60,
            runs.len()
        );
        self.log_line(&format!(
            "[autonomy] node {} does not move ({cause}): asked to the person",
            step.id.0
        ));
        let id = crate::session::uuid();
        let now = now_secs() * 1000;
        Journal::open(&self.journal)?.record_inbox(&InboxEntry {
            id: id.clone(),
            session: SessionId(step.session_id.clone().unwrap_or_default()),
            project: self.root_of(&step).to_string_lossy().into_owned(),
            kind: InboxKind::Question,
            question: json!({
                "text": format!(
                    "L'étape « {} » tourne sans avancer : la relancer ou l'abandonner ?",
                    node_subject(&step.title)
                ),
                "subject": Self::subject_of(&step),
                "context": format!("Cause : {cause}"),
                "options": [RELAUNCH, ABANDON],
                "failed": cause,
                "mission": Self::mission_of(&step),
                "node": step.id.0,
            }),
            recommendation: Some(json!(ABANDON)),
            reversible: true,
            due_at: None,
            state: InboxState::Pending,
            answer: None,
            settled_by: None,
            created_at: now,
            updated_at: now,
        })?;
        std::fs::write(review::side_file(&self.journal, "ask", step.id.0), id)?;
        self.graph.wait_for_decision(step.id)?;
        // The session going round stops: nothing works on the item until the person answers.
        if step.state == NodeState::Running
            && let Some(session) = step.session_id.as_deref()
        {
            let _ = self.jobs.stop(session);
        }
        Ok(())
    }

    /// Removes, off this loop, the worktrees of the agents whose work is on the main branch and
    /// that nothing uses (a dirty one stays), and those whose repository is gone.
    fn prune_worktrees(&self) {
        let busy: Vec<PathBuf> = self
            .graph
            .running()
            .into_iter()
            .filter_map(|node| node.worktree.clone())
            .chain(self.places.paths().cloned())
            .map(PathBuf::from)
            // A session not ended may stand there while its worker is gone between two turns.
            .chain(
                self.jobs
                    .list()
                    .into_iter()
                    .filter(|card| card.state != JobState::Exited)
                    .map(|card| card.cwd),
            )
            .collect();
        let roots = self.pilots.roots();
        let log = self.log.clone();
        tokio::task::spawn_blocking(move || {
            for root in roots {
                let home = tmrw_worktree::home(&root);
                for gone in super::worktree::sweep_merged(&root, &home, &busy) {
                    if let Some(log) = &log {
                        log(&format!(
                            "[autonomy] merged worktree removed: {}",
                            gone.display()
                        ));
                    }
                }
            }
            let data = tmrw_config::Dirs::from_env().map(|dirs| dirs.data().to_path_buf());
            for gone in data
                .map(|data| tmrw_worktree::prune_orphans(&data))
                .unwrap_or_default()
            {
                if let Some(log) = &log {
                    log(&format!(
                        "[autonomy] worktree of a repository gone removed: {}",
                        gone.display()
                    ));
                }
            }
        });
    }

    /// Tells the person through the inbox why the pilot of `root` stopped; the notice is put
    /// away when the stop lifts.
    /// A question already waits in the inbox: it is not told twice.
    fn notice_pilot_stop(&self, root: &Path, stop: &super::pilot::Stop, reason: &str) {
        if matches!(stop, super::pilot::Stop::Question) {
            return;
        }
        self.record_notice(root, json!({ "notice": reason, "stop": true }));
    }

    /// On Autopilot, keeps the skills proposed that are safe to keep, and says so with a notice
    /// that offers to undo.
    fn keep_learned(&self, root: &Path) {
        if super::level::in_force(root) != tmrw_config::Level::Autopilot {
            return;
        }
        for name in crate::skills_proposed::keep_safe(root) {
            let notice = tmrw_web_types::Phrase::new("daemon.skill_kept").with(&name);
            self.record_notice(
                root,
                json!({"notice": String::from(notice), "undo_skill": name}),
            );
        }
    }

    /// Puts away the notices of a stop of the pilot of `root` that still wait: its cause is gone.
    fn settle_stop_notices(&self, root: &Path) {
        let Ok(journal) = Journal::open(&self.journal) else {
            return;
        };
        let project = root.to_string_lossy();
        let mut after = 0;
        loop {
            let Ok(page) = journal.inbox_pending(after, 500) else {
                return;
            };
            for entry in page.entries {
                if entry.kind == InboxKind::Notice
                    && entry.project == project
                    && entry
                        .question
                        .get("stop")
                        .and_then(serde_json::Value::as_bool)
                        == Some(true)
                {
                    Self::cancel_notice(&journal, entry);
                }
            }
            match page.next {
                Some(next) => after = next,
                None => return,
            }
        }
    }

    fn cancel_notice(journal: &Journal, entry: InboxEntry) {
        let _ = journal.record_inbox(&InboxEntry {
            state: InboxState::Cancelled,
            settled_by: None,
            updated_at: Self::now_ms(),
            ..entry
        });
    }

    /// Puts away the machine pause notices of the projects whose pilot is on again.
    fn settle_machine_pauses(&self, modes: &super::autopilot::Modes, pending: &[InboxEntry]) {
        let Ok(journal) = Journal::open(&self.journal) else {
            return;
        };
        for entry in pending {
            if entry.kind == InboxKind::Notice
                && entry
                    .question
                    .get("machine")
                    .and_then(serde_json::Value::as_bool)
                    == Some(true)
                && modes.on(&entry.project)
            {
                Self::cancel_notice(&journal, entry.clone());
            }
        }
    }

    fn now_ms() -> i64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_millis() as i64)
    }

    fn notice_stop(&self, root: &Path, reason: &str) {
        self.record_notice(root, json!({ "notice": reason }));
    }

    fn record_notice(&self, root: &Path, question: serde_json::Value) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_millis() as i64);
        let _ = Journal::open(&self.journal).and_then(|journal| {
            journal.record_inbox(&InboxEntry {
                id: crate::session::uuid(),
                session: SessionId(String::new()),
                project: root.to_string_lossy().into_owned(),
                kind: InboxKind::Notice,
                question,
                recommendation: None,
                reversible: true,
                due_at: None,
                state: InboxState::Pending,
                answer: None,
                settled_by: None,
                created_at: now,
                updated_at: now,
            })
        });
    }

    /// Files the merge of `pr` as a decision of the inbox; the node waits for the answer.
    fn ask_merge(
        &mut self,
        pr: &TaskNode,
        mission: &str,
        why: &str,
    ) -> Result<(), tmrw_store::Error> {
        let id = crate::session::uuid();
        let subject = Self::subject_of(pr);
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_millis() as i64);
        // A merge asked again replaces the question asked before, which would stay in « À toi ».
        close_merge_question(&self.journal, pr.id);
        let steps: Vec<NodeId> = self
            .graph
            .nodes()
            .filter(|node| node.kind == NodeKind::Pr && node.ticket == pr.ticket)
            .map(|node| node.id)
            .collect();
        let step = steps
            .iter()
            .position(|id| *id == pr.id)
            .map_or(1, |n| n + 1);
        let criteria = self.criteria(pr);
        let proved = criteria.iter().filter(|criterion| criterion.passes).count();
        let (files, deps) = pr
            .worktree
            .as_deref()
            .map(|worktree| review::change(Path::new(worktree)))
            .unwrap_or_default();
        Journal::open(&self.journal)?.record_inbox(&InboxEntry {
            id: id.clone(),
            session: SessionId(pr.session_id.clone().unwrap_or_default()),
            project: self.root_of(pr).to_string_lossy().into_owned(),
            kind: InboxKind::Merge,
            question: json!({
                "text": format!("Merge the PR of \"{subject}\"? It {why}."),
                "subject": subject,
                "hold": why,
                "mission": mission,
                "summary": node_subject(&pr.title),
                "step": step,
                "steps": steps.len().max(step),
                // Merged, this step delivers its ticket: every other step is merged already.
                "delivers": last_pr(&self.graph, pr),
                "proved": proved,
                "criteria": criteria.len(),
                "deps": deps,
                "files": files
                    .iter()
                    .map(|(path, added)| json!({ "path": path, "added": added }))
                    .collect::<Vec<_>>(),
                "node": pr.id.0,
            }),
            recommendation: Some(json!("merge")),
            reversible: false,
            due_at: None,
            state: InboxState::Pending,
            answer: None,
            settled_by: None,
            created_at: now,
            updated_at: now,
        })?;
        std::fs::write(review::side_file(&self.journal, "merge", pr.id.0), id)?;
        self.graph.wait_for_decision(pr.id)?;
        Ok(())
    }

    /// The last PR of an item has criteria no proof command showed: it is opened for the person
    /// to try, the item moves to `test`, and the merge waits for the person.
    fn hold_for_test(
        &mut self,
        pr: &TaskNode,
        mission: &str,
        why: &str,
    ) -> Result<(), tmrw_store::Error> {
        let worktree = pr.worktree.as_ref().map(PathBuf::from).unwrap_or_default();
        let url = review::publish(
            &worktree,
            "gh",
            Self::pr_title(pr).as_deref(),
            Self::pr_body(pr).as_deref(),
            Self::origin_of(pr),
        )
        .unwrap_or_default();
        if let Some(ticket) = pr.ticket.as_deref() {
            if !url.is_empty() {
                self.transitions.record(ticket, Change::Link(url));
            }
            let proofs = proofs_of(&self.journal, mission);
            self.transitions.record(ticket, Change::Proofs(proofs));
            self.transitions
                .record(ticket, Change::Status(Status::Test));
        }
        self.ask_merge(pr, mission, why)
    }

    /// The items the person closed by hand. Done means validated: a step whose code is not on
    /// the main branch yet is merged first (a conflict it cannot settle comes back to the person
    /// in « À toi », and the item is not done); a step with nothing to merge is let go, with its
    /// questions. A step a session still works on is taken at a later beat.
    pub(super) fn let_go_closed(&mut self) {
        let closed =
            super::backlog::ClosedByPerson::new(self.journal.parent().unwrap_or(Path::new(".")));
        for (file, text) in closed.pending().collect::<Vec<_>>() {
            let Some((root, id)) = text.split_once('\n') else {
                let _ = std::fs::remove_file(&file);
                continue;
            };
            let steps = closed_steps(&self.graph, Path::new(root), id.trim());
            if steps
                .iter()
                .any(|node| matches!(node.state, NodeState::Running | NodeState::Parked))
            {
                continue;
            }
            closed.release(id.trim());
            for node in steps {
                close_questions(&self.journal, node.id);
                let session = node.session_id.clone().unwrap_or_default();
                let unmerged = node.kind == NodeKind::Pr
                    && node.worktree.is_some()
                    && node.branch.as_deref().is_some_and(|branch| {
                        !super::worktree::branch_on_main(&self.root_of(&node), branch)
                    });
                let what = if unmerged {
                    match self.merge(&node, &session) {
                        Ok(()) => "merged: the person validated its item",
                        Err(_) => "did not merge",
                    }
                } else {
                    let _ = self.graph.finish(
                        node.id,
                        true,
                        Self::run_of(&node, &session, CLOSED_BY_PERSON),
                    );
                    "let go: the person closed its item"
                };
                self.log_line(&format!("[autonomy] node {} {what}", node.id.0));
            }
        }
    }

    /// The PR nodes that wait for a decision nobody can answer any more (cancelled with the
    /// session that asked it, lost in a restart): a step whose work is already on the main branch
    /// is done, a merge is asked again, any other question gives the step back to its agent.
    pub(super) fn revive_lost_waits(&mut self) {
        for (id, kind) in lost_waits(&self.graph, &self.journal) {
            let Some(node) = self.graph.node(id).cloned() else {
                continue;
            };
            let root = self.root_of(&node);
            let merged = node
                .branch
                .as_deref()
                .is_some_and(|branch| super::worktree::branch_on_main(&root, branch));
            for side in ["merge", "ask", "decision"] {
                let _ = std::fs::remove_file(review::side_file(&self.journal, side, id.0));
            }
            let outcome = if merged {
                let session = node.session_id.clone().unwrap_or_default();
                self.graph
                    .finish(
                        id,
                        true,
                        Self::run_of(&node, &session, "already on the main branch"),
                    )
                    .map(|()| "done: its work is already on the main branch")
            } else if kind == "merge" {
                self.ask_merge(
                    &node,
                    &Self::mission_of(&node),
                    "asked again: the question was lost",
                )
                .map(|()| "its merge is asked again")
            } else {
                self.graph.requeue(id).map(|()| "back in line")
            };
            if let Ok(what) = outcome {
                self.log_line(&format!(
                    "[autonomy] node {} waited for a decision that no longer exists, {what}",
                    id.0
                ));
            }
        }
    }

    /// The PR nodes whose merge a person decided: merged now. A node that no longer waits (merged
    /// another way, finished, abandoned) settles the question it left in the inbox.
    fn settle_merges(&mut self) {
        let over: Vec<TaskNode> = self
            .graph
            .nodes()
            .filter(|node| node.kind == NodeKind::Pr && node.state != NodeState::WaitingDecision)
            .filter(|node| review::side_file(&self.journal, "merge", node.id.0).exists())
            .cloned()
            .collect();
        for node in &over {
            close_merge_question(&self.journal, node.id);
        }
        let waits: std::collections::HashSet<i64> = self
            .graph
            .nodes()
            .filter(|node| node.kind == NodeKind::Pr && node.state == NodeState::WaitingDecision)
            .map(|node| node.id.0)
            .collect();
        for node in recover_merge_answers(&self.journal, |id| waits.contains(&id)) {
            self.log_line(&format!(
                "[autonomy] node {node} waits for a merge already answered: the answer is applied"
            ));
        }
        let waiting: Vec<(TaskNode, String)> = self
            .graph
            .nodes()
            .filter(|node| node.kind == NodeKind::Pr && node.state == NodeState::WaitingDecision)
            .filter_map(|node| {
                let id =
                    std::fs::read_to_string(review::side_file(&self.journal, "merge", node.id.0))
                        .ok()?;
                Some((node.clone(), id))
            })
            .collect();
        let Ok(journal) = Journal::open(&self.journal) else {
            return;
        };
        for (node, question) in waiting {
            let entry = journal
                .inbox_entry(&question)
                .ok()
                .flatten()
                .filter(|entry| matches!(entry.state, InboxState::Settled | InboxState::Applied));
            let answered = entry.is_some();
            // « adds a dependency » merged: the item keeps them as decided for its next merges.
            let accepted: Vec<String> = entry
                .as_ref()
                .filter(|entry| entry.question["hold"] == review::HOLD_DEPENDENCY)
                .and_then(|entry| entry.question["deps"].as_array())
                .map(|deps| {
                    deps.iter()
                        .filter_map(|dep| dep.as_str().map(str::to_owned))
                        .collect()
                })
                .unwrap_or_default();
            // « Ne pas fusionner » answers `rework` with a short reason: the agent works again.
            // « Commiter ces changements » / « Les mettre de côté »: the project folder is settled
            // first, then the merge runs.
            let base_choice = entry
                .as_ref()
                .and_then(|entry| entry.answer.as_ref())
                .and_then(|answer| answer["choice"].as_str())
                .filter(|choice| *choice == COMMIT_BASE || *choice == STASH_BASE)
                .map(|choice| choice == COMMIT_BASE);
            let refused = entry
                .and_then(|entry| entry.answer)
                .filter(|answer| answer["choice"] == REWORK)
                .map(|answer| {
                    answer["text"]
                        .as_str()
                        .unwrap_or("no reason given")
                        .to_owned()
                });
            if let Some(reason) = refused {
                let _ = std::fs::remove_file(review::side_file(&self.journal, "merge", node.id.0));
                let report = format!(
                    "The person did not merge this work: {reason}. Rework it without what they \
                     refused, or propose an alternative."
                );
                let _ = std::fs::write(
                    review::side_file(&self.journal, "report", node.id.0),
                    report,
                );
                let _ = self.graph.requeue(node.id);
            } else if answered {
                if let Some(ticket) = node.ticket.as_deref()
                    && !accepted.is_empty()
                {
                    self.transitions
                        .record(ticket, Change::DecidedDependencies(accepted));
                }
                let side = review::side_file(&self.journal, "merge", node.id.0);
                let _ = std::fs::remove_file(&side);
                if let Some(commit) = base_choice
                    && let Err(why) =
                        review::settle_dirty_base(&self.root_of(&node), commit, node.id.0)
                {
                    self.log_line(&format!(
                        "[autonomy] the project folder of node {} was not settled: {why}",
                        node.id.0
                    ));
                }
                let session = node.session_id.clone().unwrap_or_default();
                if let Err(error) = self.merge(&node, &session) {
                    self.log_line(&format!(
                        "[autonomy] the merge of node {} decided by the person failed: {error}",
                        node.id.0
                    ));
                    // The question comes back in « À toi » rather than leaving the node waiting
                    // for an answer it already has.
                    let _ = self.ask_merge(
                        &node,
                        &Self::mission_of(&node),
                        &format!("did not merge: {error}"),
                    );
                }
                if let Ok(Some(entry)) = journal.inbox_entry(&question)
                    && entry.state == InboxState::Settled
                {
                    let _ = journal.record_inbox(&InboxEntry {
                        state: InboxState::Applied,
                        updated_at: now_secs() * 1000,
                        ..entry
                    });
                }
                if let Some(trust) = &self.trust {
                    trust.offer(&self.root_of(&node));
                }
            }
        }
    }

    /// The session ended without a commit nor a file: never a success. A prudent project asks the
    /// person once for the permission the sessions lacked; else the node goes back in line, then
    /// stops after its attempts, and the inbox says it in a sentence.
    /// Closes `pr` as satisfied by the main branch, which already holds its content: a fact in
    /// the ledger, the node done, its branch discarded, the ticket done when it was the last step.
    fn satisfied_by_main(&mut self, pr: &TaskNode, session: &str) -> Result<(), tmrw_store::Error> {
        MissionLedger::open(&self.journal)?.engine_fact(
            &Self::mission_of(pr),
            &format!(
                "Step of node {} satisfied by main: its content is already there",
                pr.id.0
            ),
        )?;
        self.graph
            .finish(pr.id, true, Self::run_of(pr, session, "satisfied by main"))?;
        if let (Some(worktree), Some(branch)) = (&pr.worktree, &pr.branch) {
            review::discard(Path::new(worktree), &self.delivery_root(pr), branch);
        }
        if let Some(ticket) = pr.ticket.as_deref()
            && last_pr(&self.graph, pr)
        {
            self.log_delivery(pr, ticket);
            self.transitions
                .record(ticket, Change::Status(Status::Done));
            self.audit_due = true;
            self.clear_steps(ticket);
        }
        self.publish(&Event::TaskFinished {
            node: pr.id.0,
            success: true,
        });
        Ok(())
    }

    /// z3bv: the item of `ticket` is delivered, so no step of it keeps a worktree nor a branch:
    /// merged ones go, the others leave their work under `refs/archive/` first. Steps still at
    /// work are left alone.
    fn clear_steps(&self, ticket: &str) {
        for step in self.graph.nodes().filter(|node| {
            node.kind == NodeKind::Pr
                && node.ticket.as_deref() == Some(ticket)
                && !matches!(node.state, NodeState::Running | NodeState::Parked)
        }) {
            let (Some(worktree), Some(branch)) = (&step.worktree, &step.branch) else {
                continue;
            };
            let root = self.delivery_root(step);
            if step.state != NodeState::Done {
                review::archive(&root, branch);
            }
            review::discard(Path::new(worktree), &root, branch);
        }
    }

    /// The step `pr` cannot be done on this machine: it stops red, the capability it lacks named,
    /// and its item goes to the person with it (fwo6).
    fn stop_for_capability(
        &mut self,
        pr: &TaskNode,
        session: &str,
        cause: &str,
    ) -> Result<(), tmrw_store::Error> {
        let issue = format!("{LACKS}{}", cause.replace('\n', " "));
        self.stop_red(pr, session, issue)
    }

    /// The dev server of the step `pr` never answered: an ordinary failure, no capability missing.
    fn stop_unserved(
        &mut self,
        pr: &TaskNode,
        session: &str,
        cause: &str,
    ) -> Result<(), tmrw_store::Error> {
        let issue = format!(
            "the dev server of the step did not answer: {}",
            cause.replace('\n', " ")
        );
        self.stop_red(pr, session, issue)
    }

    fn stop_red(
        &mut self,
        pr: &TaskNode,
        session: &str,
        issue: String,
    ) -> Result<(), tmrw_store::Error> {
        self.log_line(&format!("[autonomy] node {} stopped: {issue}", pr.id.0));
        self.graph
            .finish(pr.id, false, Self::run_of(pr, session, &issue))?;
        self.publish(&Event::TaskFinished {
            node: pr.id.0,
            success: false,
        });
        Ok(())
    }

    fn empty_delivery(&mut self, node: &TaskNode, card: &Card) -> Result<(), tmrw_store::Error> {
        let root = self.root_of(node);
        let granted =
            std::fs::metadata(review::side_file(&self.journal, "grant", node.id.0)).is_ok();
        if !granted && super::level::in_force(&root) == tmrw_config::Level::ValidateAll {
            return self.ask_permission(node, &root);
        }
        self.notice(
            node,
            "L'agent n'a rien produit (ni fichier ni commit) : sans doute une permission refusée, \
             il réessaie.",
        )?;
        self.retry(
            node,
            card,
            "The previous session wrote nothing: no file, no commit. Its tools may have been \
             refused; work in this worktree and commit.",
        )
    }

    /// Files the permission the sessions of `pr` lacked as a decision of the inbox; the node
    /// waits for the answer.
    fn ask_permission(&mut self, pr: &TaskNode, root: &Path) -> Result<(), tmrw_store::Error> {
        let id = crate::session::uuid();
        let now = now_secs() * 1000;
        let subject = Self::subject_of(pr);
        Journal::open(&self.journal)?.record_inbox(&InboxEntry {
            id: id.clone(),
            session: SessionId(pr.session_id.clone().unwrap_or_default()),
            project: root.to_string_lossy().into_owned(),
            kind: InboxKind::Question,
            question: json!({
                "text": format!("L'agent a besoin de ton accord pour écrire et lancer des commandes dans le projet (« {subject} »)."),
                "options": [GRANT, LATER],
                "mission": Self::mission_of(pr),
                // Each step asks for itself: two steps of a ticket never cancel each other.
                "node": pr.id.0,
            }),
            recommendation: Some(json!(GRANT)),
            reversible: true,
            due_at: None,
            state: InboxState::Pending,
            answer: None,
            settled_by: None,
            created_at: now,
            updated_at: now,
        })?;
        std::fs::write(review::side_file(&self.journal, "ask", pr.id.0), id)?;
        self.graph.wait_for_decision(pr.id)?;
        Ok(())
    }

    /// What a person reads to know which work `node` is: the title of its ticket, else the
    /// first line of the node that is not a heading of the card (`# Task`).
    fn subject_of(node: &TaskNode) -> String {
        node.ticket
            .as_deref()
            .and_then(super::pilot::tracked_item)
            .and_then(|(root, id)| {
                let items = tmrw_work::TrackedStore::open(Path::new(root))
                    .items()
                    .ok()?;
                items.into_iter().find(|item| item.id == id)
            })
            .map(|item| item.title)
            .unwrap_or_else(|| node_subject(&node.title))
    }

    /// The decisions of the ticket of `node`, in the order of its sheet.
    fn decisions_of(node: &TaskNode) -> Vec<tmrw_work::Decision> {
        Self::sheet_of(node).decisions
    }

    /// The sheet of the ticket of `node`; empty when it has none.
    /// The title of the tracked item `node` serves.
    fn ticket_title(node: &TaskNode) -> Option<String> {
        let (root, id) = super::pilot::tracked_item(node.ticket.as_deref()?)?;
        let items = tmrw_work::TrackedStore::open(Path::new(root))
            .items()
            .ok()?;
        items
            .into_iter()
            .find(|item| item.id == id)
            .map(|item| item.title)
    }

    fn sheet_of(node: &TaskNode) -> tmrw_work::Sheet {
        node.ticket
            .as_deref()
            .and_then(super::pilot::tracked_item)
            .and_then(|(root, id)| {
                let items = tmrw_work::TrackedStore::open(Path::new(root))
                    .items()
                    .ok()?;
                items.into_iter().find(|item| item.id == id)
            })
            .map(|item| item.sheet)
            .unwrap_or_default()
    }

    /// The first decision the executor of `node` added to its ticket during the run of `card`
    /// that cannot be taken back and has no answer yet: one its sessions asked, not one of
    /// another step of the ticket that runs at the same time (q5vf).
    fn irreversible_asked(
        &self,
        node: &TaskNode,
        card: &Card,
    ) -> Option<(usize, tmrw_work::Decision)> {
        let known =
            std::fs::read_to_string(review::side_file(&self.journal, "decisions", node.id.0))
                .ok()?
                .trim()
                .parse::<usize>()
                .ok()?;
        let sessions = Self::step_sessions(&Journal::open(&self.journal).ok()?, card);
        Self::decisions_of(node)
            .into_iter()
            .enumerate()
            .skip(known)
            .find(|(_, decision)| {
                decision.is_open() && !decision.reversible && outputs::asked_in(decision, &sessions)
            })
    }

    /// Hands the irreversible `decision` (number `index` of the ticket) to the person: the node
    /// waits for the answer, which counts as no failure.
    fn ask_decision(
        &mut self,
        node: &TaskNode,
        index: usize,
        decision: &tmrw_work::Decision,
    ) -> Result<(), tmrw_store::Error> {
        let id = crate::session::uuid();
        let now = now_secs() * 1000;
        let subject = Self::subject_of(node);
        Journal::open(&self.journal)?.record_inbox(&InboxEntry {
            id: id.clone(),
            session: SessionId(node.session_id.clone().unwrap_or_default()),
            project: self.root_of(node).to_string_lossy().into_owned(),
            kind: InboxKind::Question,
            question: json!({
                "text": format!("« {subject} » : {}", decision.question),
                "subject": subject,
                "options": decision.options,
                "why": decision.why,
                // Each step asks for itself: two steps of a ticket never cancel each other.
                "node": node.id.0,
                "previews": self.previews(node, &decision.options),
            }),
            recommendation: decision.recommended.as_ref().map(|choice| json!(choice)),
            reversible: false,
            due_at: None,
            state: InboxState::Pending,
            answer: None,
            settled_by: None,
            created_at: now,
            updated_at: now,
        })?;
        std::fs::write(
            review::side_file(&self.journal, "decision", node.id.0),
            format!("{id}\n{index}\n{}", decision.question),
        )?;
        self.graph.wait_for_decision(node.id)?;
        Ok(())
    }

    /// Takes the answers to the irreversible decisions handed to the person: the answer goes on
    /// the ticket, and the node starts again.
    fn settle_decisions(&mut self) {
        let waiting: Vec<(TaskNode, String, usize, Option<String>)> = self
            .graph
            .nodes()
            .filter(|node| node.kind == NodeKind::Pr && node.state == NodeState::WaitingDecision)
            .filter_map(|node| {
                let file = std::fs::read_to_string(review::side_file(
                    &self.journal,
                    "decision",
                    node.id.0,
                ))
                .ok()?;
                let mut lines = file.splitn(3, '\n');
                let id = lines.next()?.to_owned();
                let index = lines.next()?.trim().parse().ok()?;
                let question = lines.next().map(str::to_owned);
                Some((node.clone(), id, index, question))
            })
            .collect();
        let Ok(journal) = Journal::open(&self.journal) else {
            return;
        };
        for (node, entry_id, index, question) in waiting {
            let Some(entry) = journal.inbox_entry(&entry_id).ok().flatten() else {
                continue;
            };
            if !matches!(entry.state, InboxState::Settled | InboxState::Applied) {
                continue;
            }
            // A choice, else the note alone the person wrote (`{"text": …}`), never raw JSON.
            let answer = entry.answer.as_ref().map(|answer| {
                answer["choice"]
                    .as_str()
                    .or_else(|| answer["text"].as_str())
                    .or_else(|| answer.as_str())
                    .map_or_else(|| answer.to_string(), str::to_owned)
            });
            let mut waits = None;
            if let (Some(answer), Some((root, id))) = (
                answer,
                node.ticket.as_deref().and_then(super::pilot::tracked_item),
            ) {
                let store = tmrw_work::TrackedStore::open(Path::new(root));
                if let Ok(items) = store.items() {
                    waits = waited_item(&answer, &items, id);
                }
                // The decision asked, found again on the sheet as it stands: another step of the
                // ticket may have added or withdrawn one before it since (q5vf).
                let _ = store.update_sheet(id, |sheet| {
                    let at = match &question {
                        Some(question) => sheet
                            .decisions
                            .get(index)
                            .filter(|decision| decision.question == *question)
                            .map(|_| index)
                            .or_else(|| {
                                sheet.decisions.iter().position(|decision| {
                                    decision.is_open() && decision.question == *question
                                })
                            }),
                        None => Some(index),
                    };
                    if let Some(decision) = at.and_then(|at| sheet.decisions.get_mut(at)) {
                        decision.answer = Some(answer);
                    }
                });
                // « Wait for that item »: it becomes a dependency, and the item waits for it.
                if let Some(dependency) = &waits {
                    let _ = store.update_item(id, |item| {
                        if !item.after.contains(dependency) {
                            item.after.push(dependency.clone());
                        }
                    });
                }
            }
            let _ = std::fs::remove_file(review::side_file(&self.journal, "decision", node.id.0));
            let _ = journal.record_inbox(&InboxEntry {
                state: InboxState::Applied,
                updated_at: now_secs() * 1000,
                ..entry.clone()
            });
            match waits {
                Some(dependency) => {
                    let run = Self::run_of(
                        &node,
                        node.session_id.as_deref().unwrap_or_default(),
                        &format!("{}{dependency}", super::relaunch::WAITS_FOR),
                    );
                    let _ = self.graph.finish(node.id, false, run);
                }
                None => {
                    let _ = self.graph.requeue(node.id);
                }
            }
        }
    }

    /// Takes the answers to the permissions asked: « OK » starts the node again with sessions that
    /// work alone in their worktree, « Plus tard » leaves it waiting.
    fn settle_grants(&mut self) {
        let waits: std::collections::HashSet<i64> = self
            .graph
            .nodes()
            .filter(|node| node.kind == NodeKind::Pr && node.state == NodeState::WaitingDecision)
            .map(|node| node.id.0)
            .collect();
        for node in recover_merge_answers(&self.journal, |id| waits.contains(&id)) {
            self.log_line(&format!(
                "[autonomy] node {node} waits for a merge already answered: the answer is applied"
            ));
        }
        let waiting: Vec<(TaskNode, String)> = self
            .graph
            .nodes()
            .filter(|node| node.kind == NodeKind::Pr && node.state == NodeState::WaitingDecision)
            .filter_map(|node| {
                let id =
                    std::fs::read_to_string(review::side_file(&self.journal, "ask", node.id.0))
                        .ok()?;
                Some((node.clone(), id))
            })
            .collect();
        let Ok(journal) = Journal::open(&self.journal) else {
            return;
        };
        for (node, question) in waiting {
            let Some(entry) = journal.inbox_entry(&question).ok().flatten() else {
                continue;
            };
            if !matches!(entry.state, InboxState::Settled | InboxState::Applied) {
                continue;
            }
            let _ = std::fs::remove_file(review::side_file(&self.journal, "ask", node.id.0));
            let _ = journal.record_inbox(&InboxEntry {
                state: InboxState::Applied,
                updated_at: now_secs() * 1000,
                ..entry.clone()
            });
            let choice = entry
                .answer
                .as_ref()
                .and_then(|answer| answer["choice"].as_str());
            if let Some(branch) = entry.question["lost"].as_str() {
                self.settle_lost(&node, branch, choice);
                continue;
            }
            if entry.question["failed"].is_string() {
                self.settle_failed(&node, choice);
                continue;
            }
            let granted = choice.is_none_or(|choice| choice == GRANT);
            if granted {
                let _ = std::fs::write(review::side_file(&self.journal, "grant", node.id.0), "");
                let _ = self.graph.requeue(node.id);
            } else {
                // « Plus tard »: the step stays on its permission question, still open in « À
                // toi »; a node left waiting with no question would be asked to deliver nothing.
                let _ = std::fs::write(
                    review::side_file(&self.journal, "ask", node.id.0),
                    &question,
                );
                let _ = journal.record_inbox(&InboxEntry {
                    state: InboxState::Pending,
                    answer: None,
                    settled_by: None,
                    updated_at: now_secs() * 1000,
                    ..entry
                });
            }
        }
    }

    /// Where the answer of the planner session of `node` is written.
    /// Why the last plan of the item of `node` was rejected, kept for its next framing.
    fn rejection_file(&self, node: &TaskNode) -> PathBuf {
        let item: String = node
            .ticket
            .clone()
            .unwrap_or_else(|| node.title.clone())
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        self.journal
            .with_file_name(format!("plan-rejected-{item}.txt"))
    }

    fn plan_file(&self, node: NodeId) -> PathBuf {
        self.journal.with_file_name(format!("plan-{}.json", node.0))
    }

    /// The items not delivered yet whose code the plan of `node` says its goal needs, now
    /// dependencies of its item; `None` when it needs none.
    fn plan_waits(&self, node: &TaskNode) -> Option<String> {
        let plan = std::fs::read_to_string(self.plan_file(node.id))
            .ok()
            .and_then(|text| GoalPlan::parse(&text).ok())?;
        let (root, id) = node
            .ticket
            .as_deref()
            .and_then(super::pilot::tracked_item)?;
        let store = tmrw_work::TrackedStore::open(Path::new(root));
        let items = store.items().ok()?;
        let waits: Vec<String> = plan
            .after_items
            .iter()
            .filter(|after| {
                *after != id
                    && items
                        .iter()
                        .any(|item| &item.id == *after && item.status != Status::Done)
            })
            .cloned()
            .collect();
        if waits.is_empty() {
            return None;
        }
        store
            .update_item(id, |item| {
                for after in &waits {
                    if !item.after.contains(after) {
                        item.after.push(after.clone());
                    }
                }
            })
            .ok()?;
        Some(waits.join(", "))
    }

    /// Reads the plan the finished planner session wrote and makes its nodes; false when it does
    /// not read, which fails the node.
    fn take_plan(&mut self, node: &TaskNode) -> Result<(), String> {
        let file = self.plan_file(node.id);
        let text = std::fs::read_to_string(&file)
            .map_err(|error| format!("{} does not read: {error}", file.display()))?;
        let plan = GoalPlan::parse(&text).map_err(|error| error.to_string())?;
        let mut plan = super::planning::undecided(plan, &Self::sheet_of(node));
        Self::assume(node, &plan.assume_reversible());
        let mission = node
            .ticket
            .clone()
            .unwrap_or_else(|| format!("plan-{}", node.id.0));
        let (journal, session) = (
            self.journal.clone(),
            node.session_id.clone().unwrap_or_default(),
        );
        let root = self.root_of(node);
        let project = root.to_string_lossy().into_owned();
        let delay = super::planning::framing_delay(&root);
        if node.title.starts_with(super::pilot::FRAME_ONLY) {
            Self::write_sheet(node, &plan, delay.is_some());
            return Ok(());
        }
        Planning::new(&mut self.graph, &journal)
            .materialize(&plan, &mission, &session, &project, delay)
            .map_err(|error| format!("its graph was not written: {error}"))?;
        self.journal_estimate(&plan, &session, node.ticket.as_deref(), &mission);
        Self::write_sheet(node, &plan, delay.is_some());
        if let Some(ticket) = node.ticket.as_deref() {
            let texts = MissionLedger::open(&self.journal)
                .and_then(|ledger| ledger.criteria(&mission))
                .map(|criteria| criteria.into_iter().map(|c| c.text).collect())
                .unwrap_or_default();
            self.transitions.record(ticket, Change::Criteria(texts));
        }
        Ok(())
    }

    /// Adds to the sheet of the tracked item of `node` the `assumptions` its planner took instead
    /// of asking: the person sees them and may change them, the executor reads them as decided.
    fn assume(node: &TaskNode, assumptions: &[String]) {
        let Some((root, id)) = node.ticket.as_deref().and_then(super::pilot::tracked_item) else {
            return;
        };
        if assumptions.is_empty() {
            return;
        }
        let written = tmrw_work::TrackedStore::open(Path::new(root)).update_item(id, |item| {
            for assumption in assumptions {
                if !item.sheet.assumptions.contains(assumption) {
                    item.sheet.assumptions.push(assumption.clone());
                }
            }
        });
        if let Err(error) = written {
            tracing::warn!(
                item = id,
                "the assumptions of the framing were not written: {error}"
            );
        }
    }

    /// The framing of the planner, written as the sheet of its tracked item (spec 5 § 4) when the
    /// item has none yet: its goal, its sub-tasks, its open decisions, and the criteria and the
    /// verify command an item without them lacks to be ready. When the person changed
    /// the goal the planner wrote, the goal stays theirs and the sub-tasks and open decisions are
    /// framed again. A sheet a person wrote is never replaced.
    fn write_sheet(node: &TaskNode, plan: &GoalPlan, reversible: bool) {
        let Some((root, id)) = node.ticket.as_deref().and_then(super::pilot::tracked_item) else {
            return;
        };
        let title = |key: &str| {
            plan.prs
                .iter()
                .find(|pr| pr.key == key)
                .map_or_else(|| key.to_owned(), |pr| pr.title.clone())
        };
        let written = tmrw_work::TrackedStore::open(Path::new(root)).update_item(id, |item| {
            if !item.sheet.needs_framing() {
                return;
            }
            let sheet = &mut item.sheet;
            if sheet.goal.is_none() {
                sheet.goal = node
                    .title
                    .lines()
                    .next()
                    .map(|line| line.trim_start_matches(super::pilot::FRAME_ONLY).to_owned());
            }
            sheet.planned_goal = sheet.goal.clone();
            let settled: Vec<tmrw_work::Decision> = sheet
                .decisions
                .drain(..)
                .filter(|decision| !decision.is_open())
                .collect();
            sheet.subtasks = plan
                .prs
                .iter()
                .map(|pr| tmrw_work::Subtask {
                    title: pr.title.clone(),
                    after: pr.depends_on.iter().map(|key| title(key)).collect(),
                })
                .collect();
            sheet.decisions = plan
                .questions
                .iter()
                .map(|question| tmrw_work::Decision {
                    question: question.question.clone(),
                    options: question.choices(),
                    recommended: Some(question.recommendation.clone()),
                    reversible,
                    why: None,
                    answer: None,
                    due_at: None,
                    asked_by: None,
                })
                .filter(|decision| {
                    !settled
                        .iter()
                        .any(|done| done.question == decision.question)
                })
                .collect();
            sheet.decisions.splice(0..0, settled);
            sheet.review = Some(false);
            // The gate makes ready a framed item only (a goal, criteria, a verify command): an
            // item without its own takes the criteria of the plan, and their proofs as verify.
            if item.criteria.is_empty() {
                item.criteria = plan
                    .prs
                    .iter()
                    .flat_map(|pr| &pr.criteria)
                    .map(|criterion| tmrw_work::Criterion {
                        text: criterion.text.clone(),
                        proof: None,
                    })
                    .collect();
            }
            if item.sheet.verify.is_none() {
                let mut proofs: Vec<&str> = Vec::new();
                for proof in plan
                    .prs
                    .iter()
                    .flat_map(|pr| &pr.criteria)
                    .filter_map(|criterion| criterion.proof_command.as_deref())
                {
                    if !proofs.contains(&proof) {
                        proofs.push(proof);
                    }
                }
                item.sheet.verify = (!proofs.is_empty()).then(|| proofs.join(" && "));
            }
        });
        if let Err(error) = written {
            tracing::warn!(
                item = id,
                "the sheet of the framing was not written: {error}"
            );
        }
    }

    /// Whether the session of `card` failed at once: within [`INSTANT_SECS`] of its start, and
    /// neither it nor a session it started wrote a message.
    fn instant(&self, card: &Card) -> bool {
        if card.updated.saturating_sub(card.started) >= INSTANT_SECS {
            return false;
        }
        let Ok(journal) = Journal::open(&self.journal) else {
            return false;
        };
        let silent = |id: &str| {
            journal
                .messages(id)
                .is_ok_and(|messages| messages.is_empty())
        };
        silent(&card.id)
            && journal
                .children(&card.id)
                .is_ok_and(|children| children.iter().all(|child| silent(child)))
    }

    /// exy7: a session that met a failure of the machine (an expired login, a 401) fails the same
    /// way for every item: the pilot of its project pauses and says why, the step waits as it
    /// is, no item blocked. `false` when the pilot was already paused (a ticket the person
    /// started herself): the failure counts against the step as any other.
    fn pause_for_machine(&self, node: &TaskNode, cause: &str) -> bool {
        let root = self.root_of(node);
        let project = root.display().to_string();
        let file =
            super::autopilot::ModesFile::new(self.journal.parent().unwrap_or(Path::new(".")));
        if !file.load().on(&project)
            || file
                .set_pilot(&project, tmrw_web_types::Pilot::Off)
                .is_err()
        {
            return false;
        }
        self.record_notice(
            &root,
            json!({
                "notice": format!("pilot paused: the machine cannot reach the model ({cause}); sign in again, then start the pilot"),
                "machine": true,
            }),
        );
        self.log_line(&format!(
            "[autonomy] the session of node {} met a failure of the machine ({cause}): pilot of {project} paused",
            node.id.0
        ));
        true
    }

    /// Why a session counts as failed: the plan it gave was rejected, else the cause of its card,
    /// never an empty text.
    fn end_cause(rejected: Option<String>, card: Option<&str>) -> String {
        rejected
            .or_else(|| {
                card.map(str::trim)
                    .filter(|cause| !cause.is_empty())
                    .map(str::to_owned)
            })
            .unwrap_or_else(|| "the session exited without saying why".to_owned())
    }

    /// Estimates the plan from what the journal counted, journals the calculation, announces it;
    /// past the budget the ticket has left, a decision goes to the inbox.
    fn journal_estimate(
        &self,
        plan: &GoalPlan,
        session: &str,
        ticket: Option<&str>,
        mission: &str,
    ) {
        let Ok(journal) = tmrw_store::Journal::open(&self.journal) else {
            return;
        };
        let tallies = journal.route_cells().unwrap_or_default();
        let mut candidates: Vec<_> = tallies
            .iter()
            .map(|tally| (tally.cell.model.clone(), tally.cell.effort))
            .collect();
        candidates.dedup();
        let Some(estimate) = Estimate::of(plan, &Router::default(), &candidates, &tallies) else {
            return;
        };
        let _ = journal.record_route_decision(session, &estimate.journaled());
        self.node_budgets().set(mission, estimate.per_pr_usd());
        let remaining = ticket.and_then(|ticket| self.remaining_budget(&journal, ticket));
        let over_budget = estimate.exceeds(remaining);
        self.publish(&Event::TaskEstimated {
            session_id: SessionId(session.to_owned()),
            announcement: estimate.announcement(),
            over_budget,
        });
        if over_budget {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_millis() as i64);
            let _ = journal.record_inbox(&InboxEntry {
                id: crate::session::uuid(),
                session: SessionId(session.to_owned()),
                project: self.root_of_ticket(ticket).to_string_lossy().into_owned(),
                kind: InboxKind::Budget,
                question: json!({
                    "text": format!(
                        "{}; ${:.2} left of the budget. Launch anyway?",
                        estimate.announcement(),
                        remaining.unwrap_or_default()
                    ),
                    "mission": ticket,
                }),
                recommendation: Some(json!("hold")),
                reversible: true,
                due_at: due(now, crate::session::ask_delay(&self.root_of_ticket(ticket))),
                state: InboxState::Pending,
                answer: None,
                settled_by: None,
                created_at: now,
                updated_at: now,
            });
        }
    }

    /// The budget the ticket sets (`budget:<usd>` label) less what its sessions already cost.
    /// The spent and the limit in dollars of the ticket budget of `node`.
    fn budget_use(&self, node: &TaskNode) -> Option<(f64, f64)> {
        let journal = tmrw_store::Journal::open(&self.journal).ok()?;
        let remaining = self.remaining_budget(&journal, node.ticket.as_deref()?)?;
        let source = super::source_id(&self.root_of_ticket(node.ticket.as_deref()))?;
        let reference = ticket_reference(node.ticket.as_deref()?, &source)?;
        let limit = journal
            .ticket_budget_usd(&source, reference.as_str())
            .ok()??;
        Some((limit - remaining, limit))
    }

    fn remaining_budget(&self, journal: &tmrw_store::Journal, ticket: &str) -> Option<f64> {
        let source = super::source_id(&self.root_of_ticket(Some(ticket)))?;
        let reference = ticket_reference(ticket, &source)?;
        let limit = journal
            .ticket_budget_usd(&source, reference.as_str())
            .ok()??;
        let spent = journal
            .ticket_spent_usd(&source, reference.as_str())
            .unwrap_or_default();
        Some(limit - spent)
    }

    /// A parked node whose session beats again runs again.
    fn resume(&mut self, node: &TaskNode) -> Result<(), tmrw_store::Error> {
        if let Some(session) = &node.session_id {
            self.graph.start(node.id, session, None, None)?;
        }
        Ok(())
    }

    async fn start_ready(&mut self, load: &Load, modes: &super::autopilot::Modes) {
        self.release_places().await;
        self.slow = None;
        let mut slow_wait = None;
        if let Some(quota) = &self.quota {
            use super::quota::PilotAccount;
            let now = super::quota::now();
            let rooms = super::quota::rooms(self.registry.path(), now);
            match quota.pick(&rooms, now) {
                PilotAccount::Default => self.account = None,
                PilotAccount::Other(name) => self.account = Some(name),
                PilotAccount::Slow { used, reset } => {
                    self.account = None;
                    let used = (used * 100.0).round() as u8;
                    slow_wait = Some(format!(
                        "slowed by the quota: 7-day window at {used} %, one step at a time until 95 %, a pause after (resumes {})",
                        hour(reset)
                    ));
                    self.slow = Some((used, hour(reset)));
                }
                PilotAccount::Wait(reopens) => {
                    let wait = format!("the usage windows are full: resumes at {}", hour(reopens));
                    for node in self.graph.ready() {
                        self.waits.insert(node.id, wait.clone());
                    }
                    return;
                }
            }
        }
        // The ceiling counts the places of this machine; the nodes on a host have theirs there.
        let mut running = self
            .graph
            .running()
            .len()
            .saturating_sub(self.federation.placed());
        let ready: Vec<TaskNode> = self
            .graph
            .ready()
            .into_iter()
            .filter(|node| {
                matches!(
                    node.kind,
                    NodeKind::Pr | NodeKind::Plan | NodeKind::Review | NodeKind::Supervision
                )
            })
            .filter(|node| !self.paused(node, modes))
            .cloned()
            .collect();
        let ready = self.priority_first(ready);
        self.waits
            .retain(|id, _| ready.iter().any(|node| node.id == *id));
        let mut load = load.clone();
        let mut started = 0usize;
        let mut prepared = false;
        let mut short = BTreeMap::new();
        let now = now_secs();
        // The files the steps that run change, by project: a step whose card lists one of them
        // waits for it, else both merge into conflicts (nmhp: 6 supervisions of 10 were conflicts,
        // notes-cli 3 in a row on one file).
        let mut changing: Vec<(PathBuf, BTreeSet<String>)> = self
            .graph
            .running()
            .into_iter()
            .filter(|node| node.kind == NodeKind::Pr)
            .map(|node| (self.root_of(node), super::item_script::files(&node.title)))
            .collect();
        for node in ready {
            if let Some(wait) = &slow_wait
                && (running > 0 || started > 0)
            {
                self.waits.insert(node.id, wait.clone());
                continue;
            }
            let files = if node.kind == NodeKind::Pr {
                super::item_script::files(&node.title)
            } else {
                Default::default()
            };
            let root = self.root_of(&node);
            let shared = shared_files(&changing, &root, &files);
            if !shared.is_empty() {
                self.waits.insert(
                    node.id,
                    format!(
                        "a step that runs changes the same files: {}",
                        shared.join(", ")
                    ),
                );
                continue;
            }
            let expected = self
                .footprints
                .expected_mb(&self.root_of(&node).display().to_string(), now);
            if let Err(wait) = self.admission.admit_taking(running, &load, expected) {
                if load.disk_short() {
                    self.free_build_caches(super::build_cache::WHEN_SHORT, "disk short");
                }
                if node.kind == NodeKind::Pr && self.place_remote(&node).await {
                    self.waits.remove(&node.id);
                } else {
                    if let Some(memory) = wait.memory() {
                        // A tenth of a GB: the file is not written again at each beat.
                        short
                            .entry(self.root_of(&node).display().to_string())
                            .or_insert(tmrw_web_types::AutonomyMemory {
                                free_mb: memory.free_mb / 100 * 100,
                                need_mb: memory.need_mb / 100 * 100,
                            });
                    }
                    self.waits.insert(node.id, wait.to_string());
                    // The first PR in line gets its worktree now, so it starts the beat room
                    // opens; the disk short, nothing more is made.
                    if !prepared && !load.disk_short() && self.needs_place(&node) {
                        prepared = true;
                        self.place(&node).await;
                    }
                }
                continue;
            }
            self.waits.remove(&node.id);
            if self.needs_place(&node) {
                self.place(&node).await;
            }
            match self.launch(&node) {
                Ok(()) => {
                    running += 1;
                    started += 1;
                    load.reserve(expected);
                    if !files.is_empty() {
                        changing.push((root, files));
                    }
                }
                Err(error) => self.publish(&Event::TaskParked {
                    node: node.id.0,
                    reason: error.to_string(),
                }),
            }
        }
        if let Some(data) = self.journal.parent() {
            let _ = super::autopilot::ModesFile::new(data).set_memory(short);
        }
    }

    /// Gives back the worktrees made ahead for the PR nodes that no longer wait to start
    /// (cancelled, parked, done, gone from the graph): their place of the pool is free again.
    async fn release_places(&mut self) {
        let waiting: BTreeSet<NodeId> = self
            .graph
            .ready()
            .into_iter()
            .filter(|node| node.kind == NodeKind::Pr)
            .map(|node| node.id)
            .collect();
        for (id, place) in self.places.take_unwanted(&waiting) {
            let root = self
                .graph
                .node(id)
                .map_or_else(|| self.root.clone(), |node| self.root_of(node));
            super::places::release(&root, &place.1, &place).await;
        }
    }

    /// Whether `node` is a PR with no worktree yet, made or in the making.
    fn needs_place(&self, node: &TaskNode) -> bool {
        node.kind == NodeKind::Pr && node.worktree.is_none() && !self.places.contains(node.id)
    }

    /// Makes the worktree of a PR node that has none, a warm one when the pool has one.
    async fn place(&mut self, node: &TaskNode) {
        let Some((repository, _)) = repository(&self.root_of(node)).await else {
            return;
        };
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let settings = WorktreeSettings::load(&repository, home.as_deref());
        #[cfg(target_os = "linux")]
        let warm = settings
            .tomorrow_source
            .then(|| tmrw_workspace::WarmSeed::of(&repository));
        let service = Worktrees::new(tmrw_hooks::Hooks::default(), settings);
        let env = tmrw_worktree::SharedEnv::of(&repository);
        self.prepare_env(&repository, &env);
        let (name, branch) = self.names(node);
        let began = std::time::Instant::now();
        let made = service
            .create(Request {
                owner: &name,
                session: &name,
                launch: &repository,
                name: &name,
                branch: &branch,
                what: "worktree",
                pooled: true,
            })
            .await;
        tracing::info!(
            "worktree of node {} prepared in {} ms",
            node.id.0,
            began.elapsed().as_millis()
        );
        if let Ok(made) = made {
            env.link(&made.path);
            #[cfg(target_os = "linux")]
            if let Some(warm) = warm {
                warm.seed(&made.path);
            }
            self.places.insert(
                node.id,
                (
                    made.path.display().to_string(),
                    made.branch.unwrap_or(branch),
                ),
            );
        }
    }

    /// Starts preparing the shared environment of `repository` in the background when its
    /// lockfiles changed; a missing tool, or an install that failed since the last look, is told
    /// once.
    fn prepare_env(&mut self, repository: &Path, env: &tmrw_worktree::SharedEnv) {
        if !env.is_empty() && !env.fresh() {
            let missing = env.missing();
            if !missing.is_empty() {
                self.tell_env(
                    repository,
                    &format!("outils manquants : {}", missing.join(", ")),
                );
            }
            self.preparations.start(env);
        }
        for (root, failed) in self.preparations.take_failures() {
            self.tell_env(
                &root,
                &format!("préparation de l'environnement en échec : {failed}"),
            );
        }
    }

    /// Prepares the environment of each project whose pilot just came on, so a missing tool is
    /// told at ignition rather than at the first worktree.
    fn ignite(&mut self, modes: &super::autopilot::Modes, projects: &[String]) {
        for project in projects {
            if !modes.on(project) {
                self.ignited.remove(project);
            } else if self.ignited.insert(project.clone()) {
                let root = Path::new(project);
                self.prepare_env(root, &tmrw_worktree::SharedEnv::of(root));
            }
        }
    }

    fn tell_env(&mut self, repository: &Path, told: &str) {
        if self
            .env_told
            .insert(format!("env:{}:{told}", repository.display()))
        {
            self.notice_stop(repository, told);
        }
    }

    /// The name of the worktree and of the branch of a PR node: the handle of its backlog item
    /// (`k7m2-add-the-login-page`) so that GitHub finds the item again, `pr-<node>` otherwise.
    fn names(&self, node: &TaskNode) -> (String, String) {
        let handle = node
            .ticket
            .as_deref()
            .and_then(super::pilot::tracked_item)
            .and_then(|(root, id)| tmrw_work::TrackedStore::open(root).handle_of(id).ok());
        let taken: Vec<&str> = self
            .graph
            .nodes()
            .filter(|other| other.id != node.id)
            .filter_map(|other| other.branch.as_deref())
            .collect();
        names_of(handle.as_deref(), node.id, &taken)
    }

    /// The title of the pull request of `pr`, which the squashed merge keeps: its item's handle,
    /// then what it does, never the heading of its card (`# Task`).
    fn pr_title(pr: &TaskNode) -> Option<String> {
        let (root, id) = super::pilot::tracked_item(pr.ticket.as_deref()?)?;
        let store = tmrw_work::TrackedStore::open(root);
        let handle = store.handle_of(id).ok()?;
        let mut what = node_subject(&pr.title);
        if what.starts_with('#') || what.is_empty() {
            what = store
                .items()
                .ok()
                .and_then(|items| items.into_iter().find(|item| item.id == id))
                .map(|item| item.title)
                .unwrap_or(what);
        }
        let what = what.trim();
        Some(format!(
            "{handle}: {}",
            what.chars().take(72).collect::<String>()
        ))
    }

    /// The description of the pull request of `pr`, from the sheet of its item: the goal, the
    /// criteria and their proofs, the command that proves it. The ticket stays the reference.
    fn pr_body(pr: &TaskNode) -> Option<String> {
        let (root, id) = super::pilot::tracked_item(pr.ticket.as_deref()?)?;
        let store = tmrw_work::TrackedStore::open(root);
        let item = store.items().ok()?.into_iter().find(|item| item.id == id)?;
        Some(sheet_body(
            &store.handle_of(id).ok()?,
            item.sheet.goal.as_deref(),
            &item.criteria,
            item.sheet.verify.as_deref(),
        ))
    }

    /// The session of `node` started with what failed before: a later start implements again. A
    /// start that fails keeps it for the next one.
    pub(super) fn fix_taken(&self, node: NodeId) {
        let _ = std::fs::remove_file(review::side_file(&self.journal, "fix", node.0));
    }

    /// Starts `node` on a fresh session, in its worktree, linked to its ticket so that the ticket
    /// budget applies to it.
    fn launch(&mut self, node: &TaskNode) -> Result<(), tmrw_store::Error> {
        self.federation.forget(node.id);
        let id = crate::session::uuid();
        if let Some(branch) = self.worktree_lost(node) {
            let session = node.session_id.clone().unwrap_or_default();
            return self.lost_step(node, &session, &self.root_of(node), &branch, None);
        }
        let place = self.places.remove(node.id);
        let cwd = Self::cwd_of(node, place.as_ref(), &self.root_of(node));
        let mut launch = self.spec(node, &id, cwd);
        bound(&mut launch.env, self.bounded_env(self.local_running() + 1));
        if let Err(error) = self.jobs.spawn_pilot(launch) {
            self.publish(&Event::TaskParked {
                node: node.id.0,
                reason: error.message().to_owned(),
            });
            return Ok(());
        }
        self.fix_taken(node.id);
        if node.kind == NodeKind::Pr {
            let known = Self::decisions_of(node).len();
            let _ = std::fs::write(
                review::side_file(&self.journal, "decisions", node.id.0),
                known.to_string(),
            );
        }
        let (path, branch) = place.unzip();
        self.graph
            .start(node.id, &id, path.as_deref(), branch.as_deref())?;
        self.publish(&Event::TaskStarted {
            node: node.id.0,
            session_id: SessionId(id),
        });
        Ok(())
    }
}

impl Executor {
    /// The nodes that run on this machine; those placed on a host run there.
    fn local_running(&self) -> usize {
        self.graph
            .running()
            .len()
            .saturating_sub(self.federation.placed())
    }

    /// The variables that bound the commands of a node, one of `nodes` that share the machine:
    /// its share of the cores and of the memory, and the preload that brings it to jest.
    fn bounded_env(&self, nodes: usize) -> Vec<(String, String)> {
        let machine = Probe::new(&self.root).light();
        let total = machine.memory().map(|memory| memory.total_mb());
        let mut env = Bounds::of(machine.cpus(), total, nodes).env();
        let preload = self.journal.with_file_name("jest-workers.cjs");
        let written = std::fs::read_to_string(&preload).is_ok_and(|text| text == JEST_PRELOAD)
            || std::fs::write(&preload, JEST_PRELOAD).is_ok();
        if written {
            let path = preload.display().to_string();
            let require = if path.contains(' ') {
                format!("--require \"{path}\"")
            } else {
                format!("--require {path}")
            };
            let options = match std::env::var("NODE_OPTIONS") {
                Ok(options) if !options.trim().is_empty() => format!("{options} {require}"),
                _ => require,
            };
            env.push(("NODE_OPTIONS".to_owned(), options));
        }
        env
    }

    /// What each node that runs here takes of the memory, its session and all it started, noted
    /// in the footprints of its project, with what its project is expected to take.
    async fn measure_nodes(&mut self) -> Vec<NodeMemory> {
        let cards = self.jobs.list();
        let running: Vec<(i64, String, u32)> = self
            .graph
            .running()
            .into_iter()
            .filter_map(|node| {
                let session = node.session_id.as_ref()?;
                let pid = cards.iter().find(|card| card.id == *session)?.pid?;
                Some((node.id.0, self.root_of(node).display().to_string(), pid))
            })
            .collect();
        let pids: Vec<u32> = running.iter().map(|(_, _, pid)| *pid).collect();
        let resident = tokio::task::spawn_blocking(move || {
            let tree = tmrw_config::ProcessTree::read();
            pids.iter().map(|pid| tree.resident_mb(*pid)).collect()
        })
        .await
        .unwrap_or_else(|_| Vec::new());
        let now = now_secs();
        let mut changed = false;
        let nodes = running
            .iter()
            .zip(resident)
            .map(|((node, project, _), resident_mb)| {
                changed |= self.footprints.observe(project, *node, resident_mb, now);
                NodeMemory {
                    resident_mb,
                    expected_mb: self.footprints.expected_mb(project, now),
                }
            })
            .collect();
        if changed && let Ok(text) = serde_json::to_string(&self.footprints) {
            let _ = std::fs::write(self.journal.with_file_name(FOOTPRINTS), text);
        }
        nodes
    }

    /// The variables of the proofs the engine runs for a node that runs.
    fn proof_env(&self) -> Vec<(String, String)> {
        self.bounded_env(self.local_running().max(1))
    }

    /// The folder of the project `node` works for: the one whose pilot filed its ticket, else
    /// the folder the daemon runs in.
    /// The models of the roles for the project at `root`: its own `executorModel` and
    /// `strongModel` over those of the daemon.
    fn models_of(&self, root: &Path) -> tmrw_core::RoleModels {
        let Ok(dirs) = tmrw_config::Dirs::from_env() else {
            return self.models.clone();
        };
        let config = tmrw_config::Config::load(root, dirs.config());
        let vars: std::collections::HashMap<String, String> = std::env::vars().collect();
        let settings = crate::model_settings::ModelSettings::read_in(root, dirs.config(), &vars);
        self.models
            .overridden(
                executor_of(config.executor_model().ok().flatten(), &vars, &settings).as_deref(),
                config.strong_model().ok().flatten(),
            )
            .with_light(config.light_model().ok().flatten())
    }

    /// Whether a delivery of `node` that adds a dependency merges by itself
    /// (`merge.dependencies: auto`); by default it goes to the person, even on autopilot.
    fn merges_dependencies(&self, node: &TaskNode) -> bool {
        tmrw_config::Dirs::from_env().is_ok_and(|dirs| {
            tmrw_config::Config::load(&self.root_of(node), dirs.config())
                .merges_dependencies()
                .unwrap_or(false)
        })
    }

    /// Whether, on autopilot, every dependency the delivery of `node` adds was chosen by a
    /// decision of its item (answered, or reversible and taken as recommended): no person
    /// reviews a choice already made (ADR 0023).
    fn decided_dependencies(&self, node: &TaskNode) -> bool {
        if self.validated_by_hand(node).is_some() {
            return false;
        }
        let Some(worktree) = node.worktree.as_deref() else {
            return false;
        };
        let (_, deps) = review::change(Path::new(worktree));
        let sheet = Self::sheet_of(node);
        let chosen: String = sheet
            .decisions
            .iter()
            .filter_map(|decision| {
                decision.answer.as_deref().or(decision
                    .recommended
                    .as_deref()
                    .filter(|_| decision.reversible))
            })
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase();
        let words: Vec<&str> = chosen
            .split(|c: char| !c.is_alphanumeric() && c != '-')
            .filter(|word| !word.is_empty())
            .collect();
        !deps.is_empty()
            && deps.iter().all(|dep| {
                sheet.dependency_decided(dep)
                    || dep
                        .to_lowercase()
                        .split('/')
                        .map(|part| part.trim_start_matches('@').to_owned())
                        .any(|part| words.contains(&part.as_str()))
            })
    }

    /// The model and effort of each phase of the item script of `node`: `build` (Implement, Fix)
    /// on the executor's model at its effort, the review and the show of the result on the light
    /// model.
    fn phases(&self, node: &TaskNode, build: String) -> super::item_script::Phases {
        let models = self.models_of(&self.root_of(node));
        let failures = review::Failures::of(&self.journal, node.id.0).count();
        let effort = models.tier(tmrw_core::Role::Executor, failures).effort;
        super::item_script::Phases {
            build: tmrw_core::ModelTier {
                model: build,
                effort,
            },
            review: models.tier(tmrw_core::Role::Reviewer, 0),
            show: models.tier(tmrw_core::Role::Show, 0),
        }
    }

    /// The model the executor of `node` runs on now: the one a supervisor raised it to, else the
    /// tier of its failures.
    fn executor_model(&self, node: &TaskNode) -> String {
        std::fs::read_to_string(review::side_file(&self.journal, "model", node.id.0))
            .ok()
            .unwrap_or_else(|| {
                let failures = review::Failures::of(&self.journal, node.id.0).count();
                self.models_of(&self.root_of(node))
                    .tier(tmrw_core::Role::Executor, failures)
                    .model
            })
    }

    /// The language of the person for the project at `root`: its `lang`, else Claude Code's
    /// `language`, then the locale.
    fn lang_of(&self, root: &Path) -> tmrw_config::Lang {
        let vars: std::collections::HashMap<String, String> = std::env::vars().collect();
        let store = tmrw_config::Dirs::from_env().ok().map(|dirs| {
            tmrw_config::SettingsStore::open(tmrw_config::Schema::builtin(), root, dirs.config())
        });
        let forced = store.and_then(|store| store.get("lang", None).ok());
        let forced = forced
            .as_ref()
            .and_then(|effective| effective.value()?.as_str());
        crate::session::person_lang(forced, root, &vars)
    }

    /// Whether the pause of its project holds `node`: nothing of a paused project starts but
    /// what the person asked for.
    fn paused(&self, node: &TaskNode, modes: &super::autopilot::Modes) -> bool {
        let Some(root) = node.ticket.as_deref().and_then(|t| self.pilots.root_of(t)) else {
            return false;
        };
        held(modes, &root.display().to_string(), node, &self.asked)
    }

    /// `ready` with the nodes of the projects marked `autopilot.priority` first, the order kept
    /// otherwise: when places run short, a priority project passes first (ADR 0023).
    fn priority_first(&self, mut ready: Vec<TaskNode>) -> Vec<TaskNode> {
        let config = tmrw_config::Dirs::from_env().ok();
        let mut first: BTreeMap<PathBuf, bool> = BTreeMap::new();
        ready.sort_by_cached_key(|node| {
            let root = self.root_of(node);
            let priority = *first.entry(root).or_insert_with_key(|root| {
                config.as_ref().is_some_and(|dirs| {
                    tmrw_config::Config::load(root, dirs.config())
                        .autopilot_priority()
                        .unwrap_or(false)
                })
            });
            !priority
        });
        ready
    }

    fn root_of(&self, node: &TaskNode) -> PathBuf {
        self.root_of_ticket(node.ticket.as_deref())
    }

    /// The project folder the step `pr` delivers into: the main checkout of its worktree while
    /// that exists (a step without ticket, or of a project no pilot follows any more, has no
    /// other: the daemon's own folder would be wrong), else the folder of its ticket.
    fn delivery_root(&self, pr: &TaskNode) -> PathBuf {
        pr.worktree
            .as_deref()
            .map(Path::new)
            .filter(|worktree| worktree.is_dir())
            .and_then(review::main_checkout)
            .unwrap_or_else(|| self.root_of(pr))
    }

    /// Why the PR of `node` waits for the person: its project did not earn the right to merge by
    /// itself yet (D4a).
    fn untrusted(&self, node: &TaskNode) -> Option<&'static str> {
        self.trust.as_ref()?.holds(&self.root_of(node))
    }

    /// Takes the answers to the offers to merge alone; the first time, the projects that already
    /// have PRs keep merging by themselves.
    fn settle_trust(&mut self) {
        let Some(trust) = &self.trust else { return };
        let roots: Vec<PathBuf> = self
            .graph
            .nodes()
            .filter(|node| node.kind == NodeKind::Pr)
            .map(|node| self.root_of(node))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        trust.keep_existing(&roots);
        trust.settle();
    }

    /// Whether the fast guard applies to `node`: the profile of its project (its own
    /// `guardProfile`, else its level of autonomy) over the daemon's.
    fn fast_for(&self, node: &TaskNode) -> bool {
        let root = self.root_of(node);
        tmrw_config::Dirs::from_env()
            .ok()
            .and_then(|dirs| {
                let config = tmrw_config::Config::load(&root, dirs.config());
                config
                    .guard_profile_for(&root)
                    .ok()
                    .flatten()
                    .map(|profile| profile != "safe")
            })
            .unwrap_or(self.fast)
    }

    /// Why the PR of `node` waits for the person: its project's pilot is « Je valide ».
    fn validated_by_hand(&self, node: &TaskNode) -> Option<&'static str> {
        let data = self.journal.parent()?;
        let project = self.root_of(node).display().to_string();
        (super::autopilot::ModesFile::new(data)
            .load()
            .pilot(&project)
            == tmrw_web_types::Pilot::Validate)
            .then_some(review::HOLD_VALIDATE)
    }

    fn root_of_ticket(&self, ticket: Option<&str>) -> PathBuf {
        ticket
            .and_then(|ticket| self.pilots.root_of(ticket))
            .map_or_else(|| self.root.clone(), Path::to_path_buf)
    }

    fn cwd_of(
        node: &TaskNode,
        place: Option<&(String, String)>,
        root: &std::path::Path,
    ) -> PathBuf {
        node.worktree
            .clone()
            .or_else(|| place.map(|(path, _)| path.clone()))
            .map_or_else(|| root.to_path_buf(), PathBuf::from)
    }

    /// Gives a ready PR node to a host with room: the session runs there, its worktree stays here.
    async fn place_remote(&mut self, node: &TaskNode) -> bool {
        if !self.federation.has_room() {
            return false;
        }
        if self.needs_place(node) {
            self.place(node).await;
        }
        let place = self.places.get(node.id).cloned();
        let cwd = Self::cwd_of(node, place.as_ref(), &self.root_of(node));
        let id = crate::session::uuid();
        let launch = self.spec(node, &id, cwd.clone());
        if !self.federation.place(node.id, &cwd, launch).await {
            return false;
        }
        self.fix_taken(node.id);
        self.places.remove(node.id);
        if let Some(label) = self.step_label(node) {
            let _ = self.jobs.rename(&id, &label);
        }
        let (path, branch) = place.unzip();
        let started = self
            .graph
            .start(node.id, &id, path.as_deref(), branch.as_deref());
        if started.is_ok() {
            self.publish(&Event::TaskStarted {
                node: node.id.0,
                session_id: SessionId(id),
            });
        }
        true
    }

    /// What the line of the session of `node` says: the framing, the review, or the title of its
    /// step with its rank among the steps of its ticket (« Tests de composants · étape 2/2 »).
    fn step_label(&self, node: &TaskNode) -> Option<String> {
        let french = self.lang_of(&self.root_of(node)) == tmrw_config::Lang::Fr;
        let word = |fr: &'static str, en: &'static str| if french { fr } else { en };
        match node.kind {
            NodeKind::Plan
                if node
                    .ticket
                    .as_deref()
                    .is_some_and(|t| !t.starts_with("question:")) =>
            {
                Some(format!(
                    "{} · {}",
                    word("Cadrage", "Framing"),
                    Self::subject_of(node)
                ))
            }
            NodeKind::Review => Some(format!(
                "{} · {}",
                word("Relecture", "Review"),
                Self::subject_of(node)
            )),
            NodeKind::Pr => {
                let steps: Vec<NodeId> = self
                    .graph
                    .nodes()
                    .filter(|other| other.kind == NodeKind::Pr && other.ticket == node.ticket)
                    .map(|other| other.id)
                    .collect();
                let n = steps.iter().position(|id| *id == node.id)? + 1;
                // The sessions of the steps of a ticket are told apart by their step, after the
                // ticket they serve.
                let step = node_subject(&node.title);
                Some(match Self::ticket_title(node) {
                    Some(ticket) => {
                        format!("{} · {n}/{} : {step}", short_title(&ticket), steps.len())
                    }
                    None => format!("{step} · {} {n}/{}", word("étape", "step"), steps.len()),
                })
            }
            _ => None,
        }
    }

    /// How a session for `node` starts in `cwd`.
    fn spec(&self, node: &TaskNode, id: &str, cwd: PathBuf) -> Launch {
        let mut args: Vec<String> = node
            .ticket
            .iter()
            .flat_map(|ticket| ["--ticket".to_owned(), ticket.clone()])
            .collect();
        if let Some(account) = &self.account {
            args.push(format!("--account={account}"));
        }
        let mut prompt = node.title.clone();
        let mut workflow = false;
        if matches!(node.kind, NodeKind::Plan | NodeKind::Pr) {
            self.reexamine_sheet(node);
        }
        if node.kind == NodeKind::Plan {
            let tier = self
                .models_of(&self.root_of(node))
                .tier(tmrw_core::Role::Planner, 0);
            args.extend([
                "-p".to_owned(),
                "--model".to_owned(),
                tier.model,
                "--effort".to_owned(),
                tier.effort.to_owned(),
                "--json-schema".to_owned(),
                GoalPlan::schema().to_string(),
                "-o".to_owned(),
                self.plan_file(node.id).to_string_lossy().into_owned(),
            ]);
            prompt = format!(
                "{}{}{}",
                AgentRole::planner().render(),
                self.directive(MethodPhase::Frame),
                node.title
            );
            prompt.push_str(&OfficeContext::of(&cwd).render());
            let mut decided = Self::sheet_of(node).decided();
            if let Some((_, _, inherited)) = Self::inherited_of(node) {
                decided.extend(inherited);
            }
            if !decided.is_empty() {
                prompt.push_str(
                    "\n\n## Already decided for this item\nTake these as given: never ask them \
                     again, not even in other words.\n",
                );
                for line in decided {
                    prompt.push_str(&format!("- {line}\n"));
                }
            }
            let rejection = self.rejection_file(node);
            if let Ok(why) = std::fs::read_to_string(&rejection) {
                prompt.push_str(&format!(
                    "\n\n## Your previous plan was rejected\n{why}\nFix it in this plan."
                ));
                let _ = std::fs::remove_file(rejection);
            }
        }
        match node.kind {
            NodeKind::Supervision => {
                let tier = self
                    .models_of(&self.root_of(node))
                    .tier(tmrw_core::Role::Closing, 0);
                args.extend([
                    "-p".to_owned(),
                    "--model".to_owned(),
                    tier.model,
                    "--effort".to_owned(),
                    tier.effort.to_owned(),
                    "--json-schema".to_owned(),
                    SupervisorDecision::schema().to_string(),
                    "-o".to_owned(),
                    review::side_file(&self.journal, "supervision", node.id.0)
                        .to_string_lossy()
                        .into_owned(),
                ]);
            }
            NodeKind::Pr => {
                // What the person decided for the ticket in the inbox, after an escalation.
                let consigne = node.ticket.as_deref().and_then(|ticket| {
                    let data = self.journal.parent()?;
                    super::consignes::Consignes::new(data).take(ticket)
                });
                let model = consigne
                    .as_ref()
                    .and_then(|consigne| consigne.model.clone())
                    .unwrap_or_else(|| self.executor_model(node));
                let mut task = self.executor_prompt(node, &cwd);
                let mut brief = self.brief(node);
                task.push_str(&outputs::instructions(node));
                if let Some(consigne) = consigne {
                    let said = format!(
                        "\n\n## Instruction of the person for this ticket\n{}",
                        consigne.text
                    );
                    task.push_str(&said);
                    brief.push_str(&said);
                }
                // The work of the item is a workflow script: the project's, else the default.
                let config = tmrw_config::Dirs::from_env().ok();
                let script = super::item_script::script_of(
                    &self.root_of(node),
                    config.as_ref().map(|dirs| dirs.config()),
                );
                // A step taken up after a red check or a review that blocked starts from Fix; the
                // file goes once its session started ([`Self::fix_taken`]), not before.
                let fix = review::side_file(&self.journal, "fix", node.id.0);
                // Made here, outside the sandbox: inside it `.tmrw` is read-only but for its
                // proofs, which `tmrw capture --out` then writes to.
                let proof = Self::proof_of_step(node);
                let _ = std::fs::create_dir_all(cwd.join(&proof));
                let step = super::item_script::Step {
                    fix: std::fs::read_to_string(&fix).ok(),
                    proof: Some(proof),
                    brief: Some(brief),
                    base: review::merge_base(&cwd),
                    ..super::item_script::Step::new(self.phases(node, model))
                };
                args.extend(super::item_script::argv(
                    &script,
                    &task,
                    &step,
                    node.ticket.as_deref(),
                ));
                // Nobody answers in a worktree: the sessions start in the mode of the level of
                // the project, over any older `autonomy` of another file.
                let granted =
                    std::fs::metadata(review::side_file(&self.journal, "grant", node.id.0)).is_ok();
                let mode = match super::level::in_force(&self.root_of(node)) {
                    tmrw_config::Level::ValidateAll if granted => {
                        tmrw_config::Level::ValidateDeliveries.session_mode()
                    }
                    level => level.session_mode(),
                };
                args.push(format!("--permission-mode={mode}"));
                // Its sessions read and write the folder of the node: their report goes there.
                let folder = review::node_dir(&self.journal, node.id.0);
                let _ = std::fs::create_dir_all(&folder);
                args.push(format!("--add-dir={}", folder.display()));
                workflow = true;
            }
            NodeKind::Review => {
                let criteria = self.criteria(node);
                let tier = self
                    .models_of(&self.root_of(node))
                    .tier(tmrw_core::Role::Reviewer, 0);
                args.extend([
                    "-p".to_owned(),
                    "--model".to_owned(),
                    tier.model,
                    "--effort".to_owned(),
                    tier.effort.to_owned(),
                    "-o".to_owned(),
                    review::side_file(&self.journal, "review", node.id.0)
                        .to_string_lossy()
                        .into_owned(),
                ]);
                // An item of the interface adds the visual review to the cold review of the code;
                // on the fast path, where the code is not reviewed, the visual review stands alone.
                let code = format!(
                    "{}{}",
                    self.directive(MethodPhase::Review),
                    review::reviewer_prompt(&node.title, &criteria, &review::base(&cwd))
                );
                let proof = Self::proof_of_step(node);
                // Without captures there is nothing to judge: the step's report says why.
                prompt = if Self::touches_ui(node)
                    && !super::item_script::Captures::impossible(&cwd.join(&proof))
                {
                    let visual = review::visual_prompt(
                        &format!("{}{}", node.title, Self::ticket_brief(node)),
                        &proof,
                    );
                    if self.fast_for(node) {
                        visual
                    } else {
                        format!(
                            "{code}\n\n## Then the visual review\n{visual}\nOne final `VERDICT:` line covers both: `ok` only when the code and the rendering are both ready."
                        )
                    }
                } else {
                    code
                };
            }
            _ => {}
        }
        let phase_core = self.write_phase_core(node);
        Launch {
            id: id.to_owned(),
            // A workflow takes no `--name` (see `Launch::argv`), but its card is named all the same.
            name: Some(
                self.step_label(node)
                    .unwrap_or_else(|| Self::subject_of(node)),
            ),
            cwd,
            exe: std::env::current_exe().unwrap_or_default(),
            args,
            prompt: (!workflow).then_some(prompt),
            // The session of a tracked item knows it: its `Ticket` tool reads and writes it.
            env: std::env::vars()
                .filter(|(name, _)| {
                    !matches!(
                        name.as_str(),
                        "TMRW_JOB_ID" | "TMRW_TICKET" | PHASE_CORE_VAR
                    )
                })
                .map(|(name, value)| match name.as_str() {
                    "PATH" => (name, with_project_tools(&value)),
                    _ => (name, value),
                })
                // Nobody waits on the judge of the calls in the sessions of the pilot.
                .chain(std::iter::once((
                    crate::session::AUTOPILOT_VAR.to_owned(),
                    "1".to_owned(),
                )))
                .chain(
                    node.ticket
                        .as_deref()
                        .and_then(super::pilot::tracked_item)
                        .map(|(root, id)| ("TMRW_TICKET".to_owned(), format!("{root}#{id}"))),
                )
                .chain(phase_core.map(|path| {
                    (
                        PHASE_CORE_VAR.to_owned(),
                        path.to_string_lossy().into_owned(),
                    )
                }))
                .collect(),
            resume_from: (node.kind == NodeKind::Plan)
                .then(|| super::pilot::batch_session(&self.graph, node))
                .flatten(),
        }
    }

    /// The core of the phase of `node` for its session, in the file `TMRW_PHASE_CORE` names: none
    /// for a node outside the phases, or for a phase the method leaves without words.
    fn write_phase_core(&self, node: &TaskNode) -> Option<PathBuf> {
        let phase = match node.kind {
            NodeKind::Plan => MethodPhase::Frame,
            NodeKind::Pr => MethodPhase::Deliver,
            NodeKind::Review => MethodPhase::Review,
            _ => return None,
        };
        let text = self
            .method
            .directive(phase)
            .filter(|text| !text.is_empty())?;
        let path = review::side_file(&self.journal, "core", node.id.0);
        PhaseCore::new(phase, self.method.skill_of(phase), text)
            .write(&path)
            .ok()?;
        Some(path)
    }

    fn directive(&self, phase: MethodPhase) -> String {
        self.method.directive(phase).unwrap_or_default()
    }

    /// The criteria `node` is judged on: those of its PR, the PR it reviews for a reviewer.
    fn criteria(&self, node: &TaskNode) -> Vec<Criterion> {
        let pr = match node.kind {
            NodeKind::Review => review::reviewed(&node.title)
                .and_then(|id| self.graph.node(NodeId(id)))
                .unwrap_or(node),
            _ => node,
        };
        let all = MissionLedger::open(&self.journal)
            .and_then(|ledger| ledger.criteria(&Self::mission_of(pr)))
            .unwrap_or_default();
        super::planning::PrCriteria::new(&self.journal, &self.graph).of(pr, all)
    }

    /// The task of a fresh executor: its role with scope, criteria and ledger, then the report
    /// of the attempt before it when there was one.
    fn executor_prompt(&self, node: &TaskNode, cwd: &std::path::Path) -> String {
        let mut prompt = format!(
            "{}{}",
            AgentRole::executor(
                &Self::card(node),
                &self.criteria_lines(node),
                &self.ledger_of(node)
            )
            .render(),
            // No Verify directive: the engine runs the proofs and the checks once the step ends.
            self.directive(MethodPhase::Deliver),
        );
        prompt.push_str(&self.pilots.checking(node, &self.graph).unwrap_or_default());
        prompt.push_str(&Self::ticket_brief(node));
        if Self::touches_ui(node) {
            prompt.push_str(&super::item_script::design(self.ui_hub.as_ref()));
        }
        prompt.push_str(&self.neighbours(node));
        prompt.push_str(&OfficeContext::of(cwd).render());
        prompt.push_str(&files_outline(&node.title, cwd));
        prompt.push_str(ORGANISATION);
        prompt.push_str(NAMING);
        prompt.push_str(DELIVERY);
        prompt.push_str(&format!(
            "\n\nThe working directory of every command is the worktree `{}`: no `cd` needed.",
            cwd.display()
        ));
        prompt.push_str(&Self::milestone(cwd));
        prompt.push_str(&format!(
            "\n\nBefore you stop, write your report as JSON {{\"facts\": [], \"decisions\": [], \"dead_ends\": []}} to `{}`, whole, with the Write tool: it does not exist yet, no need to read it first.",
            review::node_dir(&self.journal, node.id.0)
                .join(MISSION_REPORT)
                .display()
        ));
        let report = review::side_file(&self.journal, "report", node.id.0);
        if let Ok(text) = std::fs::read_to_string(&report) {
            prompt.push_str("\n\n## Report of the previous attempt\n");
            prompt.push_str(&text);
        }
        prompt
    }

    /// The card of the step without its `## Proofs`: the criteria say them once, with their state.
    fn card(node: &TaskNode) -> String {
        without_section(&node.title, "## Proofs")
    }

    /// The criteria of `node` once, each with its proof and whether it passes already.
    fn criteria_lines(&self, node: &TaskNode) -> String {
        self.criteria(node)
            .iter()
            .map(|criterion| {
                let mark = if criterion.passes { 'x' } else { ' ' };
                match &criterion.proof_command {
                    Some(command) => format!("- [{mark}] {} (proof: `{command}`)", criterion.text),
                    None => format!("- [{mark}] {}", criterion.text),
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// What the review, a Fix and the show of the result judge against: the card, its criteria and
    /// the ticket, once.
    fn brief(&self, node: &TaskNode) -> String {
        format!(
            "{}\n\n## Criteria\n{}{}{DELIVERY}",
            Self::card(node).trim_end(),
            self.criteria_lines(node),
            Self::ticket_brief(node)
        )
    }

    /// The memory of the mission for a fresh session: its decisions and dead ends, and its last
    /// facts but the runs of the proofs the engine records (they repeat what the criteria say).
    fn ledger_of(&self, node: &TaskNode) -> String {
        const KEPT: usize = 12;
        let entries = MissionLedger::open(&self.journal)
            .and_then(|ledger| ledger.entries(&Self::mission_of(node)))
            .unwrap_or_default();
        let mut out = String::new();
        for (kind, title) in [
            (tmrw_store::LedgerKind::Decision, "Decisions"),
            (tmrw_store::LedgerKind::DeadEnd, "Dead ends"),
            (tmrw_store::LedgerKind::Fact, "Facts"),
        ] {
            let texts: Vec<&tmrw_store::LedgerEntry> = entries
                .iter()
                .filter(|entry| entry.kind == kind)
                .filter(|entry| !entry.text.starts_with("proof `"))
                .collect();
            if texts.is_empty() {
                continue;
            }
            out.push_str(&format!("\n### {title}\n"));
            for entry in &texts[texts.len().saturating_sub(KEPT)..] {
                out.push_str(&format!("- {}\n", entry.text));
            }
        }
        if out.is_empty() {
            "nothing yet".to_owned()
        } else {
            out
        }
    }
}

/// `text` without the section that opens on the line `heading`, up to the next heading of its
/// level or above.
fn without_section(text: &str, heading: &str) -> String {
    let mut out = Vec::new();
    let mut inside = false;
    for line in text.lines() {
        if line.trim() == heading {
            inside = true;
            continue;
        }
        if inside && (line.starts_with("## ") || line.starts_with("# ")) {
            inside = false;
        }
        if !inside {
            out.push(line);
        }
    }
    out.join("\n")
}

/// The longest outline the files of a card get in a prompt.
const OUTLINE_LIMIT: usize = 8_000;

/// The words a line of an outline starts with: the definitions of the common languages.
const DEFINITIONS: [&str; 22] = [
    "pub fn ",
    "fn ",
    "pub(crate) fn ",
    "pub(super) fn ",
    "async fn ",
    "pub async fn ",
    "pub struct ",
    "struct ",
    "pub enum ",
    "enum ",
    "impl ",
    "pub trait ",
    "trait ",
    "export ",
    "function ",
    "async function ",
    "class ",
    "def ",
    "async def ",
    "interface ",
    "type ",
    "mod ",
];

/// The files the card `card` lists under `## Files` as they stand in `cwd`, each with its size
/// and the outline of its definitions, so the session starts from them rather than looking for
/// them (qczt: 40 s median of exploration before the first change).
fn files_outline(card: &str, cwd: &std::path::Path) -> String {
    let mut out = String::new();
    for file in super::item_script::files_of(card) {
        let file = file.trim_matches('`');
        let path = std::path::Path::new(file);
        if path.is_absolute()
            || path
                .components()
                .any(|part| part == std::path::Component::ParentDir)
        {
            out.push_str(&format!("- `{file}`: outside the project, not read\n"));
            continue;
        }
        let Ok(text) = std::fs::read_to_string(cwd.join(file)) else {
            out.push_str(&format!("- `{file}`: new file\n"));
            continue;
        };
        out.push_str(&format!("- `{file}`: {} lines\n", text.lines().count()));
        for (at, line) in text.lines().enumerate() {
            let indent = line.len() - line.trim_start().len();
            let trimmed = line.trim_start();
            if indent <= 4 && DEFINITIONS.iter().any(|word| trimmed.starts_with(word)) {
                let shown: String = trimmed.chars().take(120).collect();
                out.push_str(&format!("  - L{}: {shown}\n", at + 1));
            }
            if out.len() > OUTLINE_LIMIT {
                break;
            }
        }
        if out.len() > OUTLINE_LIMIT {
            out.push_str("  - (outline cut)\n");
            break;
        }
    }
    if out.is_empty() {
        return out;
    }
    format!("\n\n## Files of the card, as they stand\n{out}")
}

/// The files of `files` that a step running in the project `root` changes too, by the `## Files`
/// of the cards of `changing`.
fn shared_files(
    changing: &[(PathBuf, BTreeSet<String>)],
    root: &Path,
    files: &BTreeSet<String>,
) -> Vec<String> {
    changing
        .iter()
        .filter(|(other, _)| other == root)
        .flat_map(|(_, theirs)| files.intersection(theirs).cloned())
        .collect()
}

/// A session that fails within this many seconds of its start, silent, failed at once.
const INSTANT_SECS: u64 = 30;
/// How the run of a node whose session failed at once twice in a row begins: its item waits for
/// the person with the cause, an error of the environment no new plan mends.
pub(super) const INSTANT: &str = "failed at once twice, an error of the environment: ";
/// The start of the cause of a step stopped for a capability the machine lacks: its item goes to
/// the person at once, another attempt would lack it as well (fwo6).
pub(super) const LACKS: &str = "missing capability: ";

/// A delivery that broke the default branch: the check that fails, the end of what it said, and
/// whether its merge was reverted.
struct Broken {
    command: String,
    said: String,
    reverted: bool,
}

/// `path` with the tools the projects pin in front of it when they are installed and missing: the
/// shims of mise and the home of pnpm, which a daemon started by systemd does not have.
pub(super) fn with_project_tools(path: &str) -> String {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    let mise = std::env::var_os("MISE_DATA_DIR")
        .map_or_else(|| home.join(".local/share/mise"), PathBuf::from)
        .join("shims");
    let pnpm =
        std::env::var_os("PNPM_HOME").map_or_else(|| home.join(".local/share/pnpm"), PathBuf::from);
    let present: Vec<&str> = path.split(':').collect();
    let mut dirs: Vec<String> = [mise, pnpm]
        .into_iter()
        .filter(|dir| dir.is_dir())
        .map(|dir| dir.display().to_string())
        .filter(|dir| !present.contains(&dir.as_str()))
        .collect();
    dirs.extend(
        present
            .into_iter()
            .filter(|dir| !dir.is_empty())
            .map(str::to_owned),
    );
    dirs.join(":")
}

impl Executor {
    /// The sheet of the tracked item `node` serves, read once into the first message of its
    /// session: nothing in it changes during the session, so the cached prefix holds.
    /// fb7c: the visual proof of a step of the interface is the engine's, the step need not think
    /// of it. Once the step ends, the engine takes the captures its proof folder lacks (desktop,
    /// mobile, dark) on the dev server of the worktree. Why they cannot be taken otherwise: the
    /// step then stops red with it.
    fn take_captures(
        &self,
        node: &TaskNode,
        worktree: &Path,
        ledger: &MissionLedger,
        mission: &str,
    ) -> Result<Option<outputs::ShotFailure>, tmrw_store::Error> {
        if !Self::touches_ui(node) {
            return Ok(None);
        }
        let proof = Self::proof_of_step(node);
        let folder = worktree.join(&proof);
        if outputs::STEP_SHOTS
            .iter()
            .all(|shot| folder.join(shot).is_file())
        {
            return Ok(None);
        }
        if !(self.browser)() {
            return Ok(Some(outputs::ShotFailure::Lacks(
                "no browser on this machine to take the captures of the interface (no Chromium \
                 in PATH and none downloaded by tmrw)"
                    .to_owned(),
            )));
        }
        Ok(match (self.shoot)(worktree, &folder) {
            Ok(()) => {
                let _ = std::fs::remove_file(folder.join(super::item_script::NO_CAPTURE));
                ledger.engine_fact(
                    mission,
                    &format!("the engine took the captures of the step in `{proof}`"),
                )?;
                None
            }
            Err(failure) => {
                let cause = format!(
                    "the engine could not take the captures of the interface: {failure}"
                );
                Some(match failure {
                    outputs::ShotFailure::Lacks(_) => outputs::ShotFailure::Lacks(cause),
                    outputs::ShotFailure::Unserved(_) => outputs::ShotFailure::Unserved(cause),
                })
            }
        })
    }

    /// The proof folder of the step `node` works for: its own, the one it reviews for a reviewer.
    fn proof_of_step(node: &TaskNode) -> String {
        let step = match node.kind {
            NodeKind::Review => review::reviewed(&node.title).unwrap_or(node.id.0),
            _ => node.id.0,
        };
        super::item_script::step_proof_dir(node.ticket.as_deref(), step)
    }

    /// Whether the item of `node` touches the interface (its step, its ticket).
    fn touches_ui(node: &TaskNode) -> bool {
        let item = node
            .ticket
            .as_deref()
            .and_then(super::pilot::tracked_item)
            .and_then(|(root, id)| {
                tmrw_work::TrackedStore::open(std::path::Path::new(root))
                    .items()
                    .ok()?
                    .into_iter()
                    .find(|item| item.id == id)
            })
            .map(|item| format!("{}\n{}\n{}", item.title, item.body, item.sheet.brief()))
            .unwrap_or_default();
        super::item_script::is_ui(&format!("{}\n{item}", node.title))
    }

    fn ticket_brief(node: &TaskNode) -> String {
        let Some((root, id)) = node.ticket.as_deref().and_then(super::pilot::tracked_item) else {
            return String::new();
        };
        let brief = tmrw_work::TrackedStore::open(std::path::Path::new(root))
            .items()
            .ok()
            .and_then(|items| items.into_iter().find(|item| item.id == id))
            .map(|item| (item.title, item.sheet.brief()))
            .unwrap_or_default();
        let parent = Self::inherited_of(node)
            .map(|(id, title, lines)| {
                format!(
                    "\n\n## Decided by the parent ticket « {title} » ({id})\nThis ticket is a \
                     part of it: these hold here too and prevail over anything of this ticket \
                     that says otherwise.\n- {}",
                    lines.join("\n- ")
                )
            })
            .unwrap_or_default();
        match brief {
            (_, brief) if brief.is_empty() => parent,
            (title, brief) => format!("\n\n## Ticket « {title} » ({id})\n{brief}{parent}"),
        }
    }

    /// The tickets next to the one of `node`: those in progress in its backlog and those whose
    /// step merged last, so the agent does not redo nor break them.
    fn neighbours(&self, node: &TaskNode) -> String {
        let Some((root, id)) = node.ticket.as_deref().and_then(super::pilot::tracked_item) else {
            return String::new();
        };
        let Ok(items) = tmrw_work::TrackedStore::open(std::path::Path::new(root)).items() else {
            return String::new();
        };
        let mut merged: Vec<&TaskNode> = self
            .graph
            .nodes()
            .filter(|other| other.kind == NodeKind::Pr && other.state == NodeState::Done)
            .collect();
        merged.sort_by_key(|other| std::cmp::Reverse(other.id.0));
        let merged: Vec<&str> = merged
            .into_iter()
            .filter_map(|other| other.ticket.as_deref().and_then(super::pilot::tracked_item))
            .filter(|(other_root, _)| *other_root == root)
            .map(|(_, other)| other)
            .collect();
        neighbours_section(&items, id, &merged)
    }

    /// The reset at the milestone: the git state the fresh session starts from, and the rule of
    /// one session per step, which meets every criterion of the step, proves and commits.
    fn milestone(cwd: &std::path::Path) -> String {
        let git = |args: &[&str]| {
            std::process::Command::new("git")
                .args(args)
                .current_dir(cwd)
                .output()
                .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_owned())
                .unwrap_or_default()
        };
        format!(
            "\n\n## Git state\n```\n{}\n```\nUncommitted:\n```\n{}\n```\n\n## Session rule\n\
Meet every criterion of this step that does not pass yet, in this session: prove each one, \
commit as you go, and stop once they all pass. Start over only on a saturated context or a real \
failure: the journal then carries the memory to the fresh session.",
            git(&["log", "--oneline", "-5"]),
            git(&["status", "--short"])
        )
    }
}

/// The context every agent gets from its worktree (ADR 0023): the map of the committed tree,
/// which only moves when a merge lands so the cached prefix holds, and the project's skills.
struct OfficeContext {
    dirs: Vec<String>,
    skills: Vec<String>,
}

impl OfficeContext {
    /// The directories at most two levels deep that `HEAD` of `cwd` tracks, and the skills
    /// of its `.tmrw/skills` and `.claude/skills`.
    fn of(cwd: &std::path::Path) -> Self {
        let dirs = std::process::Command::new("git")
            .arg("-C")
            .arg(cwd)
            .args(["ls-tree", "-r", "-d", "--name-only", "HEAD"])
            .output()
            .ok()
            .filter(|out| out.status.success())
            .map(|out| String::from_utf8_lossy(&out.stdout).into_owned())
            .unwrap_or_default();
        let dirs = dirs
            .lines()
            .filter(|dir| dir.matches('/').count() < 2 && !dir.starts_with('.'))
            .take(120)
            .map(str::to_owned)
            .collect();
        let mut skills: Vec<String> = [".tmrw/skills", ".claude/skills"]
            .iter()
            .filter_map(|root| std::fs::read_dir(cwd.join(root)).ok())
            .flatten()
            .flatten()
            .filter(|entry| entry.path().join("SKILL.md").is_file())
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        skills.sort();
        skills.dedup();
        Self { dirs, skills }
    }

    fn render(&self) -> String {
        let mut out = String::new();
        if !self.dirs.is_empty() {
            out.push_str(&format!("\n\n## Repository map\n{}", self.dirs.join("\n")));
        }
        if !self.skills.is_empty() {
            out.push_str(&format!(
                "\n\n## Project skills\nLoad with the Skill tool the one that fits a step: {}.",
                self.skills.join(", ")
            ));
        }
        out
    }
}

/// The section of the neighbours of ticket `id`: the other items in progress, then up to five
/// distinct tickets of `merged` (most recent first), each by id and title.
fn neighbours_section(items: &[tmrw_work::Item], id: &str, merged: &[&str]) -> String {
    use tmrw_work::Status;
    let line = |item: &tmrw_work::Item| format!("- {} {}", item.id, item.title);
    let doing: Vec<String> = items
        .iter()
        .filter(|item| item.id != id && matches!(item.status, Status::Doing | Status::Test))
        .map(line)
        .collect();
    let mut seen = BTreeSet::new();
    let fresh: Vec<String> = merged
        .iter()
        .filter(|other| **other != id && seen.insert(**other))
        .filter_map(|other| items.iter().find(|item| item.id == *other))
        .take(5)
        .map(line)
        .collect();
    let mut out = String::new();
    if !doing.is_empty() {
        out.push_str(&format!(
            "\n\n## Tickets in progress next to this one\n{}",
            doing.join("\n")
        ));
    }
    if !fresh.is_empty() {
        out.push_str(&format!("\n\n## Tickets merged last\n{}", fresh.join("\n")));
    }
    out
}

/// Whether `cause` is a failure of the machine rather than of the step: the provider refused the
/// login (401, an expired or missing authentication), which every other step would meet too.
fn machine_failure(cause: &str) -> bool {
    let lower = cause.to_lowercase();
    lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|word| word == "401")
        || [
            "authentication",
            "unauthorized",
            "oauth token",
            "invalid x-api-key",
            "invalid api key",
            "not logged in",
            "/login",
        ]
        .iter()
        .any(|sign| lower.contains(sign))
}

/// Whether the pause of `project` holds `node`: the person paused it (or every project) and did
/// not start the ticket of `node` herself.
fn held(
    modes: &super::autopilot::Modes,
    project: &str,
    node: &TaskNode,
    asked: &BTreeSet<String>,
) -> bool {
    !modes.on(project)
        && !node
            .ticket
            .as_ref()
            .is_some_and(|ticket| asked.contains(ticket))
}

fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| {
            i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX)
        })
}

/// Whether no other PR of the ticket of `pr` is left to merge.
fn last_pr(graph: &TaskGraph, pr: &TaskNode) -> bool {
    // Only a step a newer plan redid no longer counts: a failed step no plan replaced has its
    // code off main, and its ticket is never delivered without it.
    !graph.nodes().any(|other| {
        other.id != pr.id
            && other.kind == NodeKind::Pr
            && other.ticket == pr.ticket
            && other.state != NodeState::Done
            && !((other.state == NodeState::Failed
                || (other.state == NodeState::Pending && stranded(graph, other.id)))
                && replaced(graph, other))
    })
}

/// Whether a newer plan of the ticket of `node` redid its work: the item started again (after a
/// failure, a split), and the steps of that plan cover what `node` was to bring.
fn replaced(graph: &TaskGraph, node: &TaskNode) -> bool {
    node.ticket.is_some()
        && graph.nodes().any(|plan| {
            plan.kind == NodeKind::Plan
                && plan.ticket == node.ticket
                && plan.id.0 > node.id.0
                && !plan.title.starts_with(super::pilot::FRAME_ONLY)
        })
}

/// The steps whose branch a merge of `pr` leaves without purpose: `pr` itself, and the failed
/// attempts of its ticket a newer plan redid.
fn merged_leftovers<'a>(graph: &'a TaskGraph, pr: &'a TaskNode) -> Vec<&'a TaskNode> {
    graph
        .nodes()
        .filter(|other| {
            other.id == pr.id
                || (other.kind == NodeKind::Pr
                    && other.ticket == pr.ticket
                    && other.state == NodeState::Failed
                    && replaced(graph, other))
        })
        .collect()
}

/// The issue the last run of `node` ended on.
fn last_issue(graph: &TaskGraph, node: NodeId) -> String {
    graph
        .runs(node)
        .ok()
        .and_then(|runs| runs.last().map(|run| run.issue.clone()))
        .unwrap_or_else(|| "failed".to_owned())
}

/// The failed steps of tracked items whose plan merged another step, once nothing else works on
/// the item: half on main, they wait for the person. A step that gave way to a dependency, or one
/// the person abandoned, is not asked again.
fn half_merged_failures(graph: &TaskGraph) -> Vec<TaskNode> {
    graph
        .nodes()
        .filter(|node| {
            node.kind == NodeKind::Pr
                && node.state == NodeState::Failed
                && node
                    .ticket
                    .as_deref()
                    .is_some_and(|ticket| super::pilot::tracked_item(ticket).is_some())
                && !replaced(graph, node)
                && partly_merged(graph, node)
                && !graph.nodes().any(|other| {
                    other.ticket == node.ticket
                        && !matches!(other.state, NodeState::Done | NodeState::Failed)
                        && !graph.stranded(other.id)
                })
        })
        .filter(|node| {
            let issue = last_issue(graph, node.id);
            !issue.starts_with(super::relaunch::WAITS_FOR)
                && !issue.starts_with("abandoned")
                && !issue.starts_with(FOLDER_BLOCKS)
        })
        .cloned()
        .collect()
}

/// Whether a step of the ticket of `node` the current plan made is merged: a failure of `node`
/// leaves the item half on main, and only the person can say what becomes of the rest.
fn partly_merged(graph: &TaskGraph, node: &TaskNode) -> bool {
    graph.nodes().any(|other| {
        other.kind == NodeKind::Pr
            && other.ticket.is_some()
            && other.ticket == node.ticket
            && other.state == NodeState::Done
            && !replaced(graph, other)
    })
}

/// The tracked tickets in progress (as `in_progress` reads the backlog) whose code steps are all
/// merged: nothing works on them any more and their latest step is a merged PR. They are delivered.
fn merged_through(graph: &TaskGraph, in_progress: impl Fn(&str) -> bool) -> Vec<String> {
    let mut by_ticket: BTreeMap<&str, (bool, Option<&TaskNode>)> = BTreeMap::new();
    for node in graph.nodes() {
        let Some(ticket) = node
            .ticket
            .as_deref()
            .filter(|ticket| super::pilot::tracked_item(ticket).is_some())
        else {
            continue;
        };
        let entry = by_ticket.entry(ticket).or_default();
        entry.0 |=
            !matches!(node.state, NodeState::Done | NodeState::Failed) && !graph.stranded(node.id);
        if matches!(node.kind, NodeKind::Plan | NodeKind::Pr)
            && entry.1.is_none_or(|latest| latest.id.0 < node.id.0)
        {
            entry.1 = Some(node);
        }
    }
    by_ticket
        .into_iter()
        .filter_map(|(ticket, (live, latest))| {
            let latest = latest.filter(|_| !live)?;
            (latest.kind == NodeKind::Pr
                && latest.state == NodeState::Done
                && last_pr(graph, latest))
            .then_some(ticket)
        })
        .filter(|ticket| in_progress(ticket))
        .map(str::to_owned)
        .collect()
}

/// Why the last PR of a tracked item may not merge by itself: a criterion has no proof command
/// that ran and passed, or the item has no criteria. The merge also needs the green review the
/// guard already asks for.
fn unproven(journal: &Path, graph: &TaskGraph, pr: &TaskNode) -> Option<&'static str> {
    super::pilot::tracked_item(pr.ticket.as_deref()?)?;
    if !last_pr(graph, pr) {
        return None;
    }
    let criteria = MissionLedger::open(journal)
        .and_then(|ledger| ledger.criteria(pr.ticket.as_deref().unwrap_or_default()))
        .unwrap_or_default();
    (criteria.is_empty()
        || criteria
            .iter()
            .any(|criterion| criterion.proof_command.is_none() || !criterion.passes))
    .then_some("has a criterion no test or command proved")
}

/// The hold of an unproven delivery: only a level that holds merges waits for the person to try
/// it; « Autopilote » merges by itself.
fn held_for_test(
    unproven: Option<&'static str>,
    level: tmrw_config::Level,
) -> Option<&'static str> {
    unproven.filter(|_| level.holds_merge())
}

/// The criteria of `mission` a proof command proved, with that command: what the item records.
fn proofs_of(journal: &Path, mission: &str) -> Vec<(String, String)> {
    MissionLedger::open(journal)
        .and_then(|ledger| ledger.criteria(mission))
        .unwrap_or_default()
        .into_iter()
        .filter(|criterion| criterion.passes)
        .filter_map(|criterion| Some((criterion.text, criterion.proof_command?)))
        .collect()
}

/// The invariant of a delivery: an item is `done` only once its work is merged (the PR merged, or
/// the local merge made). An item found `done` while a PR node of it is unfinished, or failed
/// with no merge, was marked by something else than the merge (an agent editing the file): it is
/// put back, `test` when its merge waits for a person, `blocked` when nothing is left to merge.
/// Whether a pending node depends, directly or not, on a node that failed.
fn stranded(graph: &TaskGraph, id: tmrw_store::NodeId) -> bool {
    let mut seen = std::collections::BTreeSet::new();
    let mut todo: Vec<_> = graph.depends_on(id).collect();
    while let Some(dep) = todo.pop() {
        if !seen.insert(dep) {
            continue;
        }
        match graph.node(dep).map(|node| node.state) {
            Some(NodeState::Failed) => return true,
            Some(_) => todo.extend(graph.depends_on(dep)),
            None => {}
        }
    }
    false
}

fn unmerged_done(graph: &TaskGraph, is_done: impl Fn(&str) -> bool) -> Vec<(String, Change)> {
    // (live node, waiting for a person, failed node, merged node, a step still to run)
    let mut by_ticket: BTreeMap<&str, (bool, bool, bool, bool, bool)> = BTreeMap::new();
    for node in graph.nodes().filter(|node| node.kind == NodeKind::Pr) {
        let Some(ticket) = node
            .ticket
            .as_deref()
            .filter(|ticket| super::pilot::tracked_item(ticket).is_some())
        else {
            continue;
        };
        // A step that waits on a step that failed never runs: what is left of an attempt the pilot
        // gave up is not work in progress, and must not pull a finished item back.
        if node.state == NodeState::Pending && stranded(graph, node.id) {
            continue;
        }
        let entry = by_ticket.entry(ticket).or_default();
        match node.state {
            NodeState::Done => entry.3 = true,
            NodeState::Failed => entry.2 = true,
            NodeState::WaitingDecision => {
                entry.0 = true;
                entry.1 = true;
            }
            _ => {
                entry.0 = true;
                entry.4 = true;
            }
        }
    }
    by_ticket
        .into_iter()
        .filter(|(ticket, _)| is_done(ticket))
        .filter_map(|(ticket, (live, waiting, failed, merged, ahead))| {
            let change = if live {
                // To review only once its work is delivered: a step held while others are still
                // to run is work in progress.
                Change::Status(if waiting && !ahead {
                    Status::Test
                } else {
                    Status::Doing
                })
            } else if failed && !merged {
                Change::Blocked("marked done without its work being merged".to_owned())
            } else {
                return None;
            };
            Some((ticket.to_owned(), change))
        })
        .collect()
}

/// Whether the tracked item `ticket` names has `status` in its backlog.
fn item_is(ticket: &str, status: Status) -> bool {
    super::pilot::tracked_item(ticket).is_some_and(|(root, id)| {
        tmrw_work::TrackedStore::open(Path::new(root))
            .items()
            .is_ok_and(|items| {
                items
                    .iter()
                    .any(|item| item.id == id && item.status == status)
            })
    })
}

/// The item the answer `answer` to a decision of the item `own` says to wait for: an answer that
/// waits, naming another item not done yet by its title or its id.
fn waited_item(answer: &str, items: &[tmrw_work::Item], own: &str) -> Option<String> {
    let lower = answer.to_lowercase();
    if !["attend", "wait"].iter().any(|word| lower.contains(word)) {
        return None;
    }
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    items
        .iter()
        .filter(|item| item.id != own && item.status != Status::Done)
        .find(|item| {
            let title = item.title.to_lowercase();
            (title.len() >= 8 && lower.contains(&title))
                || words.contains(&item.id.to_lowercase().as_str())
        })
        .map(|item| item.id.clone())
}

/// The dependencies of the tracked item `ticket` that are not done yet.
fn undelivered_after(ticket: &str) -> Vec<String> {
    let Some((root, id)) = super::pilot::tracked_item(ticket) else {
        return Vec::new();
    };
    let Ok(items) = tmrw_work::TrackedStore::open(Path::new(root)).items() else {
        return Vec::new();
    };
    let Some(item) = items.iter().find(|item| item.id == id) else {
        return Vec::new();
    };
    item.after
        .iter()
        .filter(|after| {
            items
                .iter()
                .any(|other| &other.id == *after && other.status != Status::Done)
        })
        .cloned()
        .collect()
}

/// A tracked item nothing works on any more, whose last attempt failed.
#[derive(Debug, PartialEq, Eq)]
struct Abandoned {
    ticket: String,
    /// The node whose failure ended it.
    node: NodeId,
    reason: String,
    /// Its endings since its last delivered PR.
    streak: super::relaunch::Streak,
}

/// The tickets of the tracked backlog that nothing works on any more and whose last attempt
/// failed, each with why, once per failed node. A node behind a failed one works on nothing.
fn abandoned(graph: &TaskGraph, reported: &mut BTreeSet<NodeId>) -> Vec<Abandoned> {
    let mut by_ticket: BTreeMap<&str, (bool, Option<&TaskNode>)> = BTreeMap::new();
    for node in graph.nodes() {
        let Some(ticket) = node
            .ticket
            .as_deref()
            .filter(|ticket| super::pilot::tracked_item(ticket).is_some())
        else {
            continue;
        };
        let entry = by_ticket.entry(ticket).or_default();
        entry.0 |=
            !matches!(node.state, NodeState::Done | NodeState::Failed) && !graph.stranded(node.id);
        if node.state == NodeState::Failed && matches!(node.kind, NodeKind::Plan | NodeKind::Pr) {
            entry.1 = Some(node);
        }
    }
    let mut out = Vec::new();
    for (ticket, (active, failed)) in by_ticket {
        let Some(failed) = failed.filter(|_| !active) else {
            continue;
        };
        if !reported.insert(failed.id) {
            continue;
        }
        let reason = graph
            .runs(failed.id)
            .ok()
            .and_then(|runs| runs.last().map(|run| run.issue.clone()))
            .unwrap_or_else(|| "failed".to_owned());
        out.push(Abandoned {
            ticket: ticket.to_owned(),
            node: failed.id,
            reason,
            streak: super::relaunch::Streak::of(graph, ticket),
        });
    }
    out
}

/// The tracked tickets `doing` (as `is_doing` reads the backlog) the graph worked on and on which
/// no node works any more, whose last plan or PR neither failed nor delivered: the daemon stopped in the middle, or the node was
/// lost. They go back to `todo` and no longer hold a place under the limit of items in progress.
/// The tracked items `is_doing` says in progress whose PR waits for the person (a merge to
/// decide) while no session works on them: they wait in `test`, not in `doing`.
fn waiting_person(graph: &TaskGraph, is_doing: impl Fn(&str) -> bool) -> Vec<String> {
    // (a PR waits for the person, a PR runs)
    let mut by_ticket: BTreeMap<&str, (bool, bool)> = BTreeMap::new();
    for node in graph.nodes().filter(|node| node.kind == NodeKind::Pr) {
        let Some(ticket) = node
            .ticket
            .as_deref()
            .filter(|ticket| super::pilot::tracked_item(ticket).is_some())
        else {
            continue;
        };
        let entry = by_ticket.entry(ticket).or_default();
        entry.0 |= node.state == NodeState::WaitingDecision;
        entry.1 |= matches!(node.state, NodeState::Running | NodeState::Parked);
    }
    by_ticket
        .into_iter()
        .filter(|(_, (waits, runs))| *waits && !runs)
        .map(|(ticket, _)| ticket)
        .filter(|ticket| is_doing(ticket))
        .map(str::to_owned)
        .collect()
}

/// The items in test (`reviewed`: each ticket, and whether its sheet asks the person something)
/// for which no decision waits: back in progress while a node works on it, else to start again.
fn unwaited_reviews(graph: &TaskGraph, reviewed: &[(String, bool)]) -> Vec<(String, Change)> {
    reviewed
        .iter()
        .filter(|(_, asks)| !asks)
        .filter_map(|(ticket, _)| {
            let nodes: Vec<&TaskNode> = graph
                .nodes()
                .filter(|node| node.ticket.as_deref() == Some(ticket.as_str()))
                .collect();
            if nodes
                .iter()
                .any(|node| node.state == NodeState::WaitingDecision)
            {
                return None;
            }
            let live = nodes.iter().any(|node| {
                !matches!(node.state, NodeState::Done | NodeState::Failed)
                    && !graph.stranded(node.id)
            });
            let change = if live {
                Change::Status(Status::Doing)
            } else {
                Change::Abandoned(
                    "to review with no decision waiting for the person; it starts again".to_owned(),
                )
            };
            Some((ticket.clone(), change))
        })
        .collect()
}

fn orphans(graph: &TaskGraph, is_doing: impl Fn(&str) -> bool) -> Vec<String> {
    let mut by_ticket: BTreeMap<&str, (bool, bool)> = BTreeMap::new();
    for node in graph.nodes() {
        let Some(ticket) = node
            .ticket
            .as_deref()
            .filter(|ticket| super::pilot::tracked_item(ticket).is_some())
        else {
            continue;
        };
        let entry = by_ticket.entry(ticket).or_default();
        entry.0 |=
            !matches!(node.state, NodeState::Done | NodeState::Failed) && !graph.stranded(node.id);
        if matches!(node.kind, NodeKind::Plan | NodeKind::Pr) {
            // A failure is given back by `abandoned`, a delivered PR by the merge.
            entry.1 = node.state == NodeState::Failed
                || (node.state == NodeState::Done && node.kind == NodeKind::Pr);
        }
    }
    by_ticket
        .into_iter()
        .filter(|(_, (live, settled))| !live && !settled)
        .map(|(ticket, _)| ticket)
        .filter(|ticket| is_doing(ticket))
        .map(str::to_owned)
        .collect()
}

/// The worktree and the branch of a PR node: the handle of its item, with the node when another
/// node already took that branch; `pr-<node>` and `pr/<node>` without an item.
fn names_of(handle: Option<&str>, node: NodeId, taken: &[&str]) -> (String, String) {
    match handle {
        Some(handle) => {
            let name = if taken.contains(&handle) {
                format!("{handle}-{}", node.0)
            } else {
                handle.to_owned()
            };
            (name.clone(), name)
        }
        None => (format!("pr-{}", node.0), format!("pr/{}", node.0)),
    }
}

/// `17:40`, the local hour of `at` (Unix seconds).
fn hour(at: u64) -> String {
    i64::try_from(at)
        .ok()
        .and_then(|at| jiff::Timestamp::from_second(at).ok())
        .map(|at| {
            at.to_zoned_datetime(jiff::tz::TimeZone::system())
                .strftime("%H:%M")
                .to_string()
        })
        .unwrap_or_default()
}

/// Puts `--maxWorkers` into the arguments of jest when the command gave none: jest reads no
/// variable for its workers, and starts one per core but one.
const JEST_PRELOAD: &str = r#"// Written by tmrw: the commands of its pilot run jest with TMRW_JEST_WORKERS workers at most.
"use strict";
const workers = process.env.TMRW_JEST_WORKERS;
const main = process.argv[1] || "";
if (
  workers &&
  /(^|[\\/])(\.bin[\\/]jest|jest(-cli)?[\\/]bin[\\/]jest(\.js)?)$/.test(main) &&
  !process.argv
    .slice(2)
    .some((arg) => /^(-w|-i|--maxWorkers|--max-workers|--runInBand|--run-in-band)(=|$)/.test(arg))
) {
  process.argv.splice(2, 0, `--maxWorkers=${workers}`);
}
"#;

/// `vars` in `env`, each in place of the value it had.
fn bound(env: &mut Vec<(String, String)>, vars: Vec<(String, String)>) {
    env.retain(|(name, _)| !vars.iter().any(|(bound, _)| bound == name));
    env.extend(vars);
}

/// Which window the pilot waits for, how full, and when it reopens, in the zone of the machine:
/// `7d 96 % · 2026-12-16 18:00 UTC`.
fn pause(pace: &WindowPace) -> String {
    let reset = jiff::Timestamp::from_second(pace.reset() as i64)
        .map(|at| {
            at.to_zoned_datetime(jiff::tz::TimeZone::system())
                .strftime("%Y-%m-%d %H:%M %Z")
                .to_string()
        })
        .unwrap_or_default();
    format!(
        "{} {} % · {reset}",
        pace.window().label(),
        pace.used().percent()
    )
}

/// What the machine and the subscription say now.
fn sample(root: &std::path::Path, registry: &AccountRegistry) -> Load {
    let probe = Probe::new(root);
    let machine = probe.light();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    let windows = registry
        .load()
        .ok()
        .and_then(|loaded| {
            loaded
                .default_of(PACED_PROVIDER)
                .and_then(|account| account.quota.clone())
        })
        .map(|quota| WindowPace::of(&quota, now))
        .unwrap_or_default();
    Load {
        cores: machine.cpus(),
        load: probe.load_average(),
        total_mb: machine.memory().map(|memory| memory.total_mb()),
        available_mb: machine.memory().map(|memory| memory.available_mb()),
        free_disk_mb: probe.disk().map(|disk| disk.free_mb()),
        windows,
        nodes: Vec::new(),
    }
}

/// The reference of `ticket` in the backlog `source`: as a user cites it (`#87`, `fp:…`), or as
/// the pilot files it (`<source>#<reference>`).
fn ticket_reference(ticket: &str, source: &str) -> Option<tmrw_work::TicketRef> {
    let ticket = ticket.trim();
    let reference = ticket
        .strip_prefix(source)
        .and_then(|rest| rest.strip_prefix('#'))
        .unwrap_or(ticket);
    tmrw_work::TicketRef::parse(reference)
}

/// The first line of `title` that says something: the headings of a card (`# Task`) and the
/// blank lines are skipped.
/// `title` cut to the first words a list can show: `Réintégrer les fonctions…`.
fn short_title(title: &str) -> String {
    const CHARS: usize = 32;
    let title = title.trim();
    if title.chars().count() <= CHARS {
        return title.to_owned();
    }
    let cut: String = title.chars().take(CHARS).collect();
    let cut = cut.rsplit_once(' ').map_or(cut.as_str(), |(head, _)| head);
    format!("{}…", cut.trim_end())
}

pub(super) fn node_subject(title: &str) -> String {
    title
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with('#'))
        .unwrap_or_else(|| title.lines().next().unwrap_or_default().trim())
        .to_owned()
}

/// In autopilot, the questions of `pending` that can be taken back and carry a recommendation
/// take it, as a delay would have; the others are returned, still waiting.
fn taken_alone(
    journal: &Journal,
    pending: Vec<InboxEntry>,
) -> Result<Vec<InboxEntry>, tmrw_store::Error> {
    let now = now_secs() * 1000;
    let mut left = Vec::new();
    for entry in pending {
        match (&entry.recommendation, entry.reversible, entry.kind) {
            (Some(answer), true, InboxKind::Question) => journal.record_inbox(&InboxEntry {
                state: InboxState::Settled,
                answer: Some(answer.clone()),
                settled_by: Some(tmrw_core::SettledBy::Delay),
                updated_at: now,
                ..entry.clone()
            })?,
            _ => left.push(entry),
        }
    }
    Ok(left)
}

/// The model of the executor of an item: `executorModel`, else the model of the subagents
/// (`CLAUDE_CODE_SUBAGENT_MODEL`), else the default `model` of the settings; `None` leaves it to
/// the engine.
fn executor_of(
    executor: Option<&str>,
    vars: &std::collections::HashMap<String, String>,
    settings: &crate::model_settings::ModelSettings,
) -> Option<String> {
    executor
        .map(str::to_owned)
        .or_else(|| {
            crate::session::SubagentDefaults::from_vars(vars)
                .model()
                .map(str::to_owned)
        })
        .or_else(|| settings.default_model().map(str::to_owned))
}

/// Settles the merge question still pending for the PR node `pr`, if any, and forgets it: the
/// merge it asked for happened, or a new question replaces it (3buz: « Deliver …? » came back).
fn close_merge_question(journal: &Path, pr: NodeId) {
    let side = review::side_file(journal, "merge", pr.0);
    let Ok(question) = std::fs::read_to_string(&side) else {
        return;
    };
    let _ = std::fs::remove_file(&side);
    let Ok(journal) = Journal::open(journal) else {
        return;
    };
    if let Ok(Some(mut entry)) = journal.inbox_entry(&question)
        && entry.state == InboxState::Pending
    {
        entry.state = InboxState::Settled;
        entry.updated_at = SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_millis() as i64);
        let _ = journal.record_inbox(&entry);
    }
}

/// How long an item stays held by the same thing before « À toi » says it.
const STALL_AFTER: Duration = Duration::from_secs(3600);

/// The items of `root` still to do whose dependency does not move: each with a readable reason
/// (« DA attend khto, qui attend 4 décisions de fusion introuvables »). A dependency moves while a
/// step of it runs or a question of it waits for the person.
fn stalled_items(
    graph: &TaskGraph,
    journal: &Path,
    root: &Path,
    items: &[tmrw_work::Item],
) -> Vec<(String, String)> {
    let lost: BTreeSet<NodeId> = lost_waits(graph, journal)
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    let hold = |id: &str| -> Option<String> {
        let ticket = format!("tracked:{}#item:{id}", root.display());
        let open: Vec<&TaskNode> = graph
            .nodes()
            .filter(|node| node.ticket.as_deref() == Some(ticket.as_str()))
            .filter(|node| !matches!(node.state, NodeState::Done | NodeState::Failed))
            .filter(|node| !graph.stranded(node.id))
            .collect();
        let gone = open.iter().filter(|node| lost.contains(&node.id)).count();
        if gone > 0 {
            return Some(format!(
                "attend {gone} décision(s) de fusion introuvable(s)"
            ));
        }
        open.is_empty()
            .then(|| "n'avance pas : aucune étape en cours".to_owned())
    };
    items
        .iter()
        .filter(|item| matches!(item.status, Status::Todo | Status::Ready))
        .filter_map(|item| {
            let (dep, why) = item.after.iter().find_map(|after| {
                let dep = items
                    .iter()
                    .find(|other| &other.id == after && other.status != Status::Done)?;
                Some((dep, hold(&dep.id)?))
            })?;
            Some((
                item.id.clone(),
                format!("{} attend {}, qui {why}", item.id, dep.id),
            ))
        })
        .collect()
}

/// The newest commit of `branch` that the checked-out branch of `root` (the main one) lacks.
fn commit_off_main(root: &Path, branch: &str) -> Option<String> {
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["log", "-1", "--format=%H", &format!("HEAD..{branch}"), "--"])
        .output()
        .ok()?;
    let head = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    (out.status.success() && !head.is_empty()).then_some(head)
}

/// What a step the person closed by hand ends with.
const CLOSED_BY_PERSON: &str = "the person closed its item";

/// The unfinished steps of the item `id` of `root`, whatever spelling of `root` their ticket has.
fn closed_steps(graph: &TaskGraph, root: &Path, id: &str) -> Vec<TaskNode> {
    let same = |other: &str| {
        let other = Path::new(other);
        other == root || other.canonicalize().is_ok_and(|other| other == root)
    };
    graph
        .nodes()
        .filter(|node| !matches!(node.state, NodeState::Done | NodeState::Failed))
        .filter(|node| {
            node.ticket
                .as_deref()
                .and_then(super::pilot::tracked_item)
                .is_some_and(|(other, item)| item == id && same(other))
        })
        .cloned()
        .collect()
}

/// Cancels the questions the step `pr` left in the inbox, whatever their kind.
fn close_questions(journal: &Path, pr: NodeId) {
    let store = Journal::open(journal).ok();
    for side in ["merge", "ask", "decision"] {
        let file = review::side_file(journal, side, pr.0);
        let Ok(text) = std::fs::read_to_string(&file) else {
            continue;
        };
        let _ = std::fs::remove_file(&file);
        let id = text.lines().next().unwrap_or_default().trim();
        if let Some(store) = &store
            && let Ok(Some(entry)) = store.inbox_entry(id)
            && entry.state == InboxState::Pending
        {
            let _ = store.record_inbox(&InboxEntry {
                state: InboxState::Cancelled,
                ..entry
            });
        }
    }
}

/// The PR node a review or a supervision node decides for, from its title.
fn decided_by(node: &TaskNode) -> Option<i64> {
    match node.kind {
        NodeKind::Review => review::reviewed(&node.title),
        NodeKind::Supervision => node
            .title
            .lines()
            .next()?
            .strip_prefix(SUPERVISION_OF)?
            .trim()
            .parse()
            .ok(),
        _ => None,
    }
}

/// The PR nodes waiting for a decision that no longer waits for anyone, each with the kind of
/// question it had (`merge` when none is left): no open question of it in the inbox, no review
/// nor supervision of it still running that would decide for it, nor a plan of its ticket. The
/// review of another step of the ticket decides nothing for it.
fn lost_waits(graph: &TaskGraph, journal: &Path) -> Vec<(NodeId, &'static str)> {
    let store = Journal::open(journal).ok();
    let open = |side: &Path| {
        let Ok(text) = std::fs::read_to_string(side) else {
            return false;
        };
        let id = text.lines().next().unwrap_or_default().trim();
        store
            .as_ref()
            .and_then(|store| store.inbox_entry(id).ok().flatten())
            .is_some_and(|entry| matches!(entry.state, InboxState::Pending | InboxState::Settled))
    };
    graph
        .nodes()
        .filter(|node| node.kind == NodeKind::Pr && node.state == NodeState::WaitingDecision)
        .filter(|node| {
            !graph.nodes().any(|other| {
                !matches!(other.state, NodeState::Done | NodeState::Failed)
                    && match other.kind {
                        NodeKind::Review | NodeKind::Supervision => {
                            decided_by(other) == Some(node.id.0)
                        }
                        NodeKind::Plan => other.ticket.is_some() && other.ticket == node.ticket,
                        _ => false,
                    }
            })
        })
        .filter_map(|node| {
            let mut kind = "merge";
            for side in ["merge", "ask", "decision"] {
                let file = review::side_file(journal, side, node.id.0);
                if open(&file) {
                    return None;
                }
                if file.exists() {
                    kind = side;
                }
            }
            Some((node.id, kind))
        })
        .collect()
}

/// The merge answers a person gave that nothing applied (the daemon restarted, or the step was
/// left waiting without its question): each PR node `waits` for gets its question back so the
/// answer is applied, the others are marked applied. The nodes recovered.
fn recover_merge_answers(journal: &Path, waits: impl Fn(i64) -> bool) -> Vec<i64> {
    let Ok(store) = Journal::open(journal) else {
        return Vec::new();
    };
    let Ok(settled) = store.inbox_settled_of(InboxKind::Merge, 200) else {
        return Vec::new();
    };
    let mut recovered = Vec::new();
    for entry in settled {
        let Some(node) = entry.question["node"].as_i64() else {
            continue;
        };
        let side = review::side_file(journal, "merge", node);
        let asked = std::fs::read_to_string(&side).ok();
        if asked.as_deref() == Some(entry.id.as_str()) {
            continue;
        }
        if waits(node) && asked.is_none() && entry.answer.is_some() {
            if std::fs::write(&side, &entry.id).is_ok() {
                recovered.push(node);
            }
            continue;
        }
        let _ = store.record_inbox(&InboxEntry {
            state: InboxState::Applied,
            ..entry
        });
    }
    recovered
}

/// The description of a pull request from the sheet of the item `handle`.
fn sheet_body(
    handle: &str,
    goal: Option<&str>,
    criteria: &[tmrw_work::Criterion],
    verify: Option<&str>,
) -> String {
    let mut body = format!("Ticket {handle} (tmrw stays the reference).\n");
    if let Some(goal) = goal {
        body.push_str(&format!("\n{goal}\n"));
    }
    if !criteria.is_empty() {
        body.push_str("\n## Criteria\n");
        for criterion in criteria {
            body.push_str(&format!("- {}", criterion.text));
            if let Some(proof) = &criterion.proof {
                body.push_str(&format!(" (`{proof}`)"));
            }
            body.push('\n');
        }
    }
    if let Some(verify) = verify {
        body.push_str(&format!("\n## Proof\n`{verify}`\n"));
    }
    body
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stop_of_the_pilot_is_told_once_and_put_away_when_it_lifts() {
        use super::super::pilot::Stop;
        let bench = super::bench::DeliveryBench::new();
        let executor = &bench.executor;
        let root = bench.root().to_path_buf();
        executor.notice_pilot_stop(&root, &Stop::Question, &Stop::Question.reason());
        let journal = Journal::open(&bench.journal).unwrap();
        assert!(journal.inbox_pending(0, 10).unwrap().entries.is_empty());
        let failing = Stop::Failures("t".into());
        executor.notice_pilot_stop(&root, &failing, &failing.reason());
        executor.notice_stop(&root, "backlog update: x");
        assert_eq!(journal.inbox_pending(0, 10).unwrap().entries.len(), 2);
        executor.settle_stop_notices(&root);
        let waiting = journal.inbox_pending(0, 10).unwrap().entries;
        assert_eq!(waiting.len(), 1);
        assert!(waiting[0].question.get("stop").is_none());
    }

    #[test]
    fn the_outline_of_a_card_reads_no_file_outside_the_project() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("p");
        std::fs::create_dir(&project).unwrap();
        std::fs::write(project.join("lib.rs"), "fn inside() {}\n").unwrap();
        std::fs::write(dir.path().join("secret.rs"), "fn secret() {}\n").unwrap();
        let absolute = dir.path().join("secret.rs");
        let card = format!(
            "Task\n## Files\n- `lib.rs`\n- `../secret.rs`\n- `{}`\n",
            absolute.display()
        );
        let outline = files_outline(&card, &project);
        assert!(outline.contains("L1: fn inside()"), "{outline}");
        assert!(!outline.contains("fn secret()"), "{outline}");
        assert_eq!(outline.matches("outside the project, not read").count(), 2);
    }

    #[test]
    fn a_pull_request_is_described_from_the_sheet_of_its_item() {
        let criteria = [
            tmrw_work::Criterion {
                text: "Exports CSV".into(),
                proof: Some("cargo test csv".into()),
            },
            tmrw_work::Criterion {
                text: "Shows a toast".into(),
                proof: None,
            },
        ];
        let body = sheet_body(
            "zimk",
            Some("Export the board"),
            &criteria,
            Some("cargo test"),
        );
        assert!(body.starts_with("Ticket zimk"));
        assert!(body.contains("Export the board"));
        assert!(body.contains("- Exports CSV (`cargo test csv`)\n- Shows a toast\n"));
        assert!(body.contains("## Proof\n`cargo test`"));
    }

    fn merge_entry(node: NodeId) -> InboxEntry {
        InboxEntry {
            id: "q".into(),
            session: SessionId("s".into()),
            project: "/p".into(),
            kind: InboxKind::Merge,
            question: json!({ "node": node.0 }),
            recommendation: None,
            reversible: false,
            due_at: None,
            state: InboxState::Pending,
            answer: None,
            settled_by: None,
            created_at: 1,
            updated_at: 1,
        }
    }

    #[test]
    fn a_step_whose_merge_question_was_cancelled_with_its_session_is_lost() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("journal.db");
        let mut graph = TaskGraph::open(&path).unwrap();
        let journal = Journal::open(&path).unwrap();
        let ticket = "tracked:/p#item:khto";
        let pr = node(&mut graph, NodeKind::Pr, ticket);
        graph.wait_for_decision(pr).unwrap();
        assert_eq!(
            lost_waits(&graph, &path),
            [(pr, "merge")],
            "no question at all"
        );
        let mut entry = merge_entry(pr);
        journal.record_inbox(&entry).unwrap();
        std::fs::write(review::side_file(&path, "merge", pr.0), "q").unwrap();
        assert!(lost_waits(&graph, &path).is_empty(), "the question waits");
        entry.state = InboxState::Cancelled;
        journal.record_inbox(&entry).unwrap();
        assert_eq!(lost_waits(&graph, &path), [(pr, "merge")]);
        let other = node(&mut graph, NodeKind::Pr, ticket);
        let review_of = |graph: &mut TaskGraph, pr: NodeId| {
            graph
                .add(NewNode {
                    kind: NodeKind::Review,
                    title: review::review_title(pr.0, "scope"),
                    ticket: Some(ticket.to_owned()),
                    depends_on: vec![],
                    branch: None,
                    worktree: None,
                })
                .unwrap()
        };
        review_of(&mut graph, other);
        assert_eq!(
            lost_waits(&graph, &path),
            [(pr, "merge")],
            "the review of another step of the ticket decides nothing for it"
        );
        let review = review_of(&mut graph, pr);
        assert!(
            lost_waits(&graph, &path).is_empty(),
            "its own review decides for it"
        );
        graph.finish(review, true, run(review, "exited")).unwrap();
        assert_eq!(lost_waits(&graph, &path), [(pr, "merge")]);
    }

    #[test]
    fn an_item_the_person_closed_lets_go_of_its_steps_and_questions() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("journal.db");
        let mut graph = TaskGraph::open(&path).unwrap();
        let journal = Journal::open(&path).unwrap();
        let root = dir.path().canonicalize().unwrap();
        let ticket = format!("tracked:{}#item:khto", root.display());
        let pr = node(&mut graph, NodeKind::Pr, &ticket);
        let next = node(&mut graph, NodeKind::Pr, &ticket);
        let other = node(&mut graph, NodeKind::Pr, "tracked:/q#item:khto");
        graph.wait_for_decision(pr).unwrap();
        journal.record_inbox(&merge_entry(pr)).unwrap();
        std::fs::write(review::side_file(&path, "merge", pr.0), "q").unwrap();
        let steps: Vec<NodeId> = closed_steps(&graph, &root, "khto")
            .iter()
            .map(|node| node.id)
            .collect();
        assert_eq!(steps, [pr, next]);
        assert!(!steps.contains(&other));
        close_questions(&path, pr);
        assert_eq!(
            journal.inbox_entry("q").unwrap().unwrap().state,
            InboxState::Cancelled
        );
        for step in steps {
            graph
                .finish(step, true, run(step, CLOSED_BY_PERSON))
                .unwrap();
        }
        assert!(
            !unmerged_done(&graph, |_| true)
                .iter()
                .any(|(item, _)| *item == ticket),
            "never pulled back to test"
        );
    }

    #[test]
    fn an_item_held_by_a_dependency_with_lost_merges_says_what_holds_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("journal.db");
        let mut graph = TaskGraph::open(&path).unwrap();
        let root = dir.path().join("p");
        let store = tmrw_work::TrackedStore::open(&root);
        let new = |title: &str| {
            store
                .create_item(tmrw_work::NewItem {
                    title: title.into(),
                    ..tmrw_work::NewItem::default()
                })
                .unwrap()
                .id
        };
        let dep = new("Socle");
        let da = new("DA");
        store.set_after(&da, std::slice::from_ref(&dep)).unwrap();
        store.set_status(&da, Status::Todo).unwrap();
        store.set_status(&dep, Status::Test).unwrap();
        let items = store.items().unwrap();
        assert_eq!(
            stalled_items(&graph, &path, &root, &items),
            [(
                da.clone(),
                format!("{da} attend {dep}, qui n'avance pas : aucune étape en cours")
            )]
        );
        let ticket = format!("tracked:{}#item:{dep}", root.display());
        let pr = node(&mut graph, NodeKind::Pr, &ticket);
        graph.wait_for_decision(pr).unwrap();
        let held = stalled_items(&graph, &path, &root, &items);
        assert!(
            held[0]
                .1
                .ends_with("attend 1 décision(s) de fusion introuvable(s)"),
            "{held:?}"
        );
    }

    #[test]
    fn a_merge_answer_nothing_applied_comes_back_to_its_waiting_node() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("journal.db");
        let journal = Journal::open(&path).unwrap();
        let entry = |id: &str, node: i64| InboxEntry {
            id: id.into(),
            session: SessionId("s".into()),
            project: "/p".into(),
            kind: InboxKind::Merge,
            question: json!({ "subject": "Task", "node": node }),
            recommendation: Some(json!("merge")),
            reversible: false,
            due_at: None,
            state: InboxState::Settled,
            answer: Some(json!({ "choice": "merge" })),
            settled_by: Some(tmrw_core::SettledBy::Person),
            created_at: 1,
            updated_at: 1,
        };
        journal.record_inbox(&entry("waits", 1443)).unwrap();
        journal.record_inbox(&entry("gone", 9)).unwrap();
        assert_eq!(recover_merge_answers(&path, |id| id == 1443), vec![1443]);
        assert_eq!(
            std::fs::read_to_string(review::side_file(&path, "merge", 1443)).unwrap(),
            "waits"
        );
        let gone = journal.inbox_entry("gone").unwrap().unwrap();
        assert_eq!(gone.state, InboxState::Applied);
        assert!(recover_merge_answers(&path, |id| id == 1443).is_empty());
    }

    #[test]
    fn the_cause_of_a_failed_session_is_never_empty() {
        let rejected = Some("the plan was rejected: the key a is used twice".to_owned());
        assert_eq!(
            Executor::end_cause(rejected, Some("boom")),
            "the plan was rejected: the key a is used twice"
        );
        assert_eq!(Executor::end_cause(None, Some("boom")), "boom");
        for card in [None, Some(""), Some("  ")] {
            assert!(!Executor::end_cause(None, card).is_empty());
        }
    }

    #[test]
    fn an_answer_that_waits_names_the_item_it_waits_for() {
        let item = |id: &str, title: &str, status: &str| {
            tmrw_work::Item::parse(&format!(
                "---\nid: {id}\ntitle: \"{title}\"\nstatus: {status}\nrank: n\n---\n"
            ))
            .unwrap()
        };
        let items = [
            item("qrov", "Valider la saisie", "doing"),
            item("sjwu", "Créer l'API des tâches", "test"),
            item("ukyw", "Monter le dépôt", "done"),
        ];
        let answer = "Attendre que « Créer l'API des tâches » soit fusionnée, puis relancer";
        assert_eq!(waited_item(answer, &items, "qrov").as_deref(), Some("sjwu"));
        assert_eq!(
            waited_item("wait for sjwu", &items, "qrov").as_deref(),
            Some("sjwu")
        );
        assert_eq!(
            waited_item("Fusionner Créer l'API des tâches ici", &items, "qrov"),
            None
        );
        assert_eq!(
            waited_item("attendre ukyw", &items, "qrov"),
            None,
            "done already"
        );
    }

    #[test]
    fn a_merge_question_left_by_a_node_that_no_longer_waits_is_settled() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("journal.db");
        let journal = Journal::open(&path).unwrap();
        let entry = InboxEntry {
            id: "m1".into(),
            session: SessionId("s".into()),
            project: "/p".into(),
            kind: InboxKind::Merge,
            question: json!({ "subject": "Task" }),
            recommendation: Some(json!("merge")),
            reversible: false,
            due_at: None,
            state: InboxState::Pending,
            answer: None,
            settled_by: None,
            created_at: 1,
            updated_at: 1,
        };
        journal.record_inbox(&entry).unwrap();
        std::fs::write(review::side_file(&path, "merge", 7), "m1").unwrap();
        close_merge_question(&path, NodeId(7));
        let settled = journal.inbox_entry("m1").unwrap().unwrap();
        assert_eq!(settled.state, InboxState::Settled);
        assert!(!review::side_file(&path, "merge", 7).exists());
        assert!(journal.inbox_pending(0, 10).unwrap().entries.is_empty());
    }

    #[test]
    fn a_node_is_named_by_its_words_never_by_the_heading_of_its_card() {
        assert_eq!(
            node_subject("# Task\n\nAdd the login page\n## Files"),
            "Add the login page"
        );
        assert_eq!(node_subject("Fix the build"), "Fix the build");
        assert_eq!(node_subject("# Task"), "# Task");
    }

    #[test]
    fn in_autopilot_a_reversible_question_takes_its_recommendation_and_an_irreversible_waits() {
        let dir = tempfile::tempdir().unwrap();
        let journal = Journal::open(dir.path().join("journal.db")).unwrap();
        let entry = |id: &str, reversible: bool| InboxEntry {
            id: id.into(),
            session: SessionId("s".into()),
            project: "/p".into(),
            kind: InboxKind::Question,
            question: json!({ "questions": [{ "question": id }] }),
            recommendation: Some(json!("a")),
            reversible,
            due_at: None,
            state: InboxState::Pending,
            answer: None,
            settled_by: None,
            created_at: 1,
            updated_at: 1,
        };
        for pending in [entry("undo", true), entry("drop", false)] {
            journal.record_inbox(&pending).unwrap();
        }
        let left = taken_alone(&journal, vec![entry("undo", true), entry("drop", false)]).unwrap();
        assert_eq!(
            left.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(),
            ["drop"]
        );
        let taken = journal.inbox_entry("undo").unwrap().unwrap();
        assert_eq!(taken.state, InboxState::Settled);
        assert_eq!(taken.answer, Some(json!("a")));
    }

    #[test]
    fn the_model_of_the_settings_writes_the_code_and_the_light_model_judges_it() {
        let project = tempfile::tempdir().unwrap();
        let tmrw = tempfile::tempdir().unwrap();
        std::fs::write(tmrw.path().join("tmrw.jsonc"), r#"{ "model": "opus" }"#).unwrap();
        let vars = std::collections::HashMap::from([(
            "CLAUDE_CONFIG_DIR".to_owned(),
            project.path().join("none").display().to_string(),
        )]);
        let settings =
            crate::model_settings::ModelSettings::read_in(project.path(), tmrw.path(), &vars);
        let executor = executor_of(None, &vars, &settings);
        assert_eq!(executor.as_deref(), Some("opus"));
        let models = tmrw_core::RoleModels::default().overridden(executor.as_deref(), None);
        assert_eq!(models.tier(tmrw_core::Role::Executor, 0).model, "opus");
        for role in [
            tmrw_core::Role::Planner,
            tmrw_core::Role::Reviewer,
            tmrw_core::Role::Closing,
            tmrw_core::Role::Show,
        ] {
            assert_eq!(
                models.tier(role, 0).model,
                tmrw_core::LIGHT_MODEL,
                "{role:?}"
            );
        }
        // `lightModel` set back to the model of the settings: every session runs on it again.
        let back = models.with_light(executor.as_deref());
        for role in [tmrw_core::Role::Reviewer, tmrw_core::Role::Closing] {
            assert_eq!(back.tier(role, 0).model, "opus", "{role:?}");
        }
        let mut subagents = vars.clone();
        subagents.insert("CLAUDE_CODE_SUBAGENT_MODEL".into(), "haiku".into());
        assert_eq!(
            executor_of(None, &subagents, &settings).as_deref(),
            Some("haiku")
        );
        assert_eq!(
            executor_of(Some("sonnet"), &subagents, &settings).as_deref(),
            Some("sonnet")
        );
    }

    fn node(graph: &mut TaskGraph, kind: NodeKind, ticket: &str) -> NodeId {
        graph
            .add(NewNode {
                kind,
                title: "x".into(),
                ticket: Some(ticket.into()),
                depends_on: vec![],
                branch: None,
                worktree: None,
            })
            .unwrap()
    }

    #[test]
    fn a_ready_pr_of_a_paused_project_starts_only_once_it_resumes_or_the_person_starts_it() {
        let dir = tempfile::tempdir().unwrap();
        let mut graph = TaskGraph::open(dir.path().join("journal.db")).unwrap();
        let ticket = "tracked:/p#item:k7m2";
        let pr = node(&mut graph, NodeKind::Pr, ticket);
        let pr = graph.node(pr).unwrap().clone();
        assert!(graph.ready().iter().any(|node| node.id == pr.id));
        let file = super::super::autopilot::ModesFile::new(dir.path());
        let none = BTreeSet::new();
        file.set_pilot("/p", tmrw_web_types::Pilot::Off).unwrap();
        assert!(held(&file.load(), "/p", &pr, &none), "paused");
        assert!(
            !held(
                &file.load(),
                "/p",
                &pr,
                &BTreeSet::from([ticket.to_owned()])
            ),
            "started by the person"
        );
        file.set_pilot("/p", tmrw_web_types::Pilot::Always).unwrap();
        assert!(!held(&file.load(), "/p", &pr, &none), "resumed");
        file.set_global(false).unwrap();
        assert!(held(&file.load(), "/p", &pr, &none), "every project paused");
    }

    #[test]
    fn an_item_whose_steps_are_all_merged_is_delivered_even_after_a_failed_attempt() {
        let dir = tempfile::tempdir().unwrap();
        let mut graph = TaskGraph::open(dir.path().join("journal.db")).unwrap();
        let ticket = "tracked:/p#item:k7m2";
        let failed = node(&mut graph, NodeKind::Pr, ticket);
        graph
            .finish(failed, false, run(failed, "crash loop"))
            .unwrap();
        assert!(
            merged_through(&graph, |_| true).is_empty(),
            "last attempt failed"
        );
        // The item starts again from a new plan, whose steps redo the failed one.
        let plan = node(&mut graph, NodeKind::Plan, ticket);
        graph.finish(plan, true, run(plan, "planned")).unwrap();
        let first = node(&mut graph, NodeKind::Pr, ticket);
        let second = node(&mut graph, NodeKind::Pr, ticket);
        graph.finish(first, true, run(first, "merged")).unwrap();
        assert!(
            merged_through(&graph, |_| true).is_empty(),
            "a step still runs"
        );
        graph.finish(second, true, run(second, "merged")).unwrap();
        assert!(last_pr(&graph, graph.node(second).unwrap()));
        assert_eq!(merged_through(&graph, |_| true), [ticket.to_owned()]);
        assert!(merged_through(&graph, |_| false).is_empty(), "already done");
    }

    /// Validated means merged: every step of an item lands on the main branch, its branch goes,
    /// and the item is delivered only then. A step whose merge fails keeps the item out of done.
    #[test]
    fn a_validated_item_is_merged_whole_then_done_and_never_done_when_its_merge_fails() {
        let dir = tempfile::tempdir().unwrap();
        let git = |cwd: &Path, args: &[&str]| {
            let out = std::process::Command::new("git")
                .args(["-c", "user.name=t", "-c", "user.email=t@t"])
                .args(args)
                .current_dir(cwd)
                .output()
                .unwrap();
            assert!(out.status.success(), "git {args:?}");
            String::from_utf8_lossy(&out.stdout).into_owned()
        };
        let root = dir.path().join("project");
        std::fs::create_dir_all(&root).unwrap();
        git(&root, &["init", "-q", "-b", "main"]);
        git(&root, &["config", "user.name", "t"]);
        git(&root, &["config", "user.email", "t@t"]);
        std::fs::write(root.join("app.ts"), "base\n").unwrap();
        git(&root, &["add", "."]);
        git(&root, &["commit", "-qm", "base"]);
        let mut graph = TaskGraph::open(dir.path().join("journal.db")).unwrap();
        let ticket = "tracked:/p#item:k7m2";
        let step = |graph: &mut TaskGraph, name: &str| {
            let worktree = dir.path().join(name);
            git(
                &root,
                &[
                    "worktree",
                    "add",
                    "-q",
                    "-b",
                    name,
                    worktree.to_str().unwrap(),
                ],
            );
            let id = graph
                .add(NewNode {
                    kind: NodeKind::Pr,
                    title: name.into(),
                    ticket: Some(ticket.into()),
                    depends_on: vec![],
                    branch: Some(name.into()),
                    worktree: Some(worktree.to_string_lossy().into_owned()),
                })
                .unwrap();
            (id, worktree)
        };
        let (first, first_tree) = step(&mut graph, "k7m2-item");
        let (second, second_tree) = step(&mut graph, "k7m2-item-2");
        // The executor of each step leaves its work uncommitted.
        std::fs::write(first_tree.join("api.ts"), "api\n").unwrap();
        std::fs::write(second_tree.join("app.ts"), "front\n").unwrap();
        std::fs::write(root.join("app.ts"), "changed on main\n").unwrap();
        git(&root, &["commit", "-qam", "main moved"]);

        // Validated: the first step merges, the item is not done while the second is not merged.
        review::merge(&first_tree, &root, Some("k7m2: api"), None, None).unwrap();
        graph.finish(first, true, run(first, "merged")).unwrap();
        for left in merged_leftovers(&graph, graph.node(first).unwrap()) {
            review::discard(
                Path::new(left.worktree.as_deref().unwrap()),
                &root,
                left.branch.as_deref().unwrap(),
            );
        }
        assert!(git(&root, &["branch", "--list", "k7m2-item"]).is_empty());
        assert!(
            merged_through(&graph, |_| true).is_empty(),
            "a step is not merged"
        );

        // The second step conflicts: no merge, its node never finishes, the item is never done.
        assert!(review::merge(&second_tree, &root, Some("k7m2: front"), None, None).is_err());
        graph.wait_for_decision(second).unwrap();
        assert!(merged_through(&graph, |_| true).is_empty());
        assert_eq!(
            unmerged_done(&graph, |_| true),
            [(ticket.to_owned(), Change::Status(Status::Test))],
            "back to the person, never done"
        );

        // Once its conflict is settled, it merges: the item is delivered with all its work on main.
        git(
            &second_tree,
            &["merge", "-q", "-X", "theirs", "main", "-m", "settle"],
        );
        std::fs::write(second_tree.join("app.ts"), "front\n").unwrap();
        review::merge(&second_tree, &root, Some("k7m2: front"), None, None).unwrap();
        graph.finish(second, true, run(second, "merged")).unwrap();
        assert_eq!(merged_through(&graph, |_| true), [ticket.to_owned()]);
        let main = git(&root, &["ls-tree", "--name-only", "main"]);
        assert!(main.contains("api.ts"));
        assert_eq!(
            std::fs::read_to_string(root.join("app.ts")).unwrap(),
            "front\n"
        );
    }

    #[test]
    fn an_item_is_never_done_before_its_work_is_merged() {
        let dir = tempfile::tempdir().unwrap();
        let mut graph = TaskGraph::open(dir.path().join("journal.db")).unwrap();
        let ticket = "tracked:/p#item:k7m2";
        let pr = node(&mut graph, NodeKind::Pr, ticket);
        assert_eq!(
            unmerged_done(&graph, |_| true),
            [(ticket.to_owned(), Change::Status(Status::Doing))],
            "marked done while its PR runs"
        );
        assert!(unmerged_done(&graph, |_| false).is_empty(), "not done");
        graph.wait_for_decision(pr).unwrap();
        assert_eq!(
            unmerged_done(&graph, |_| true),
            [(ticket.to_owned(), Change::Status(Status::Test))]
        );
        let next = node(&mut graph, NodeKind::Pr, ticket);
        assert_eq!(
            unmerged_done(&graph, |_| true),
            [(ticket.to_owned(), Change::Status(Status::Doing))],
            "a held step with steps still to run is not ready to review"
        );
        graph.finish(next, false, run(next, "crash loop")).unwrap();
        graph.finish(pr, false, run(pr, "crash loop")).unwrap();
        assert!(matches!(
            unmerged_done(&graph, |_| true).as_slice(),
            [(_, Change::Blocked(_))]
        ));
        let merged = node(&mut graph, NodeKind::Pr, ticket);
        graph.finish(merged, true, run(merged, "merged")).unwrap();
        assert!(unmerged_done(&graph, |_| true).is_empty(), "merged");
    }

    #[test]
    fn an_item_whose_last_attempt_failed_goes_back_to_todo_once() {
        let dir = tempfile::tempdir().unwrap();
        let mut graph = TaskGraph::open(dir.path().join("journal.db")).unwrap();
        let ticket = "tracked:/p#item:k7m2";
        let plan = node(&mut graph, NodeKind::Plan, ticket);
        let pr = node(&mut graph, NodeKind::Pr, ticket);
        let mut reported = BTreeSet::new();
        graph.finish(plan, true, run(plan, "exited")).unwrap();
        assert!(abandoned(&graph, &mut reported).is_empty(), "a PR is open");
        graph
            .finish(pr, false, run(pr, "attempts exhausted"))
            .unwrap();
        assert_eq!(
            abandoned(&graph, &mut reported),
            [Abandoned {
                ticket: ticket.to_owned(),
                node: pr,
                reason: "attempts exhausted".to_owned(),
                streak: super::super::relaunch::Streak::of(&graph, ticket),
            }]
        );
        assert!(abandoned(&graph, &mut reported).is_empty(), "told once");
        let other = node(
            &mut graph,
            NodeKind::Plan,
            "backlog:/p/docs/backlog.md#fp:1",
        );
        graph.finish(other, false, run(other, "x")).unwrap();
        assert!(abandoned(&graph, &mut reported).is_empty(), "tracked only");
    }

    #[test]
    fn an_item_whose_pr_keeps_failing_counts_its_failures_to_be_blocked_after_three() {
        let dir = tempfile::tempdir().unwrap();
        let mut graph = TaskGraph::open(dir.path().join("journal.db")).unwrap();
        let ticket = "tracked:/p#item:k7m2";
        let mut reported = BTreeSet::new();
        let mut counts = Vec::new();
        for _ in 0..3 {
            let pr = node(&mut graph, NodeKind::Pr, ticket);
            graph.finish(pr, false, run(pr, "crash loop")).unwrap();
            counts.extend(
                abandoned(&graph, &mut reported)
                    .iter()
                    .map(|out| out.streak.failures()),
            );
        }
        assert_eq!(counts, [1, 2, 3]);
        assert!(counts.last().is_some_and(|count| *count >= ATTEMPTS));
    }

    #[test]
    fn a_doing_item_whose_pr_waits_for_a_merge_decision_waits_in_test() {
        let dir = tempfile::tempdir().unwrap();
        let mut graph = TaskGraph::open(dir.path().join("journal.db")).unwrap();
        let ticket = "tracked:/p#item:k7m2";
        let doing = |_: &str| true;
        let plan = node(&mut graph, NodeKind::Plan, ticket);
        let pr = node(&mut graph, NodeKind::Pr, ticket);
        node(&mut graph, NodeKind::Pr, ticket);
        graph.finish(plan, true, run(plan, "exited")).unwrap();
        assert!(
            waiting_person(&graph, doing).is_empty(),
            "nothing waits yet"
        );
        graph.wait_for_decision(pr).unwrap();
        assert_eq!(waiting_person(&graph, doing), [ticket.to_owned()]);
        assert!(orphans(&graph, doing).is_empty(), "never given back");
        assert!(waiting_person(&graph, |_| false).is_empty());
    }

    #[test]
    fn an_item_to_review_with_no_decision_waiting_is_taken_back() {
        let dir = tempfile::tempdir().unwrap();
        let mut graph = TaskGraph::open(dir.path().join("journal.db")).unwrap();
        let (asked, waits, runs, idle) = (
            "tracked:/p#item:a",
            "tracked:/p#item:b",
            "tracked:/p#item:c",
            "tracked:/p#item:d",
        );
        let pr = node(&mut graph, NodeKind::Pr, waits);
        graph.wait_for_decision(pr).unwrap();
        node(&mut graph, NodeKind::Pr, runs);
        let reviewed: Vec<(String, bool)> =
            [(asked, true), (waits, false), (runs, false), (idle, false)]
                .map(|(ticket, asks)| (ticket.to_owned(), asks))
                .into();
        let back = unwaited_reviews(&graph, &reviewed);
        assert_eq!(back.len(), 2, "{back:?}");
        assert_eq!(back[0].0, runs);
        assert!(matches!(back[0].1, Change::Status(Status::Doing)));
        assert_eq!(back[1].0, idle);
        assert!(matches!(back[1].1, Change::Abandoned(_)));
    }

    #[test]
    fn a_doing_item_nothing_works_on_goes_back_to_todo() {
        let dir = tempfile::tempdir().unwrap();
        let mut graph = TaskGraph::open(dir.path().join("journal.db")).unwrap();
        let ticket = "tracked:/p#item:k7m2";
        let doing = |_: &str| true;
        assert!(
            orphans(&graph, doing).is_empty(),
            "never worked on by the pilot"
        );
        let plan = node(&mut graph, NodeKind::Plan, ticket);
        let pr = node(&mut graph, NodeKind::Pr, ticket);
        graph.finish(plan, true, run(plan, "exited")).unwrap();
        assert!(orphans(&graph, doing).is_empty(), "its PR is ready");
        graph.park(pr).unwrap();
        assert!(
            orphans(&graph, doing).is_empty(),
            "parked, it is taken back first"
        );
        graph.finish(pr, false, run(pr, "crash loop")).unwrap();
        assert!(orphans(&graph, doing).is_empty(), "a failure is given back");
        let lone = "tracked:/p#item:a1b2";
        let plan = node(&mut graph, NodeKind::Plan, lone);
        graph.finish(plan, true, run(plan, "exited")).unwrap();
        assert_eq!(
            orphans(&graph, doing),
            [lone.to_owned()],
            "the daemon stopped in between"
        );
        assert!(orphans(&graph, |_| false).is_empty(), "not doing any more");
        let merged = node(&mut graph, NodeKind::Pr, lone);
        graph.finish(merged, true, run(merged, "merged")).unwrap();
        assert!(orphans(&graph, doing).is_empty(), "delivered");
    }

    #[test]
    fn only_real_failures_without_progress_block_an_item() {
        let dir = tempfile::tempdir().unwrap();
        let mut graph = TaskGraph::open(dir.path().join("journal.db")).unwrap();
        let ticket = "tracked:/p#item:k7m2";
        let mut reported = BTreeSet::new();
        let mut last = None;
        let stopped = super::super::relaunch::Interruption::Person.issue();
        for issue in [stopped, "crash loop", stopped, "crash loop", stopped] {
            let pr = node(&mut graph, NodeKind::Pr, ticket);
            graph.finish(pr, false, run(pr, issue)).unwrap();
            last = abandoned(&graph, &mut reported).pop();
        }
        let gone = last.take().unwrap();
        assert_eq!(gone.streak.failures(), 2);
        assert!(!gone.streak.blocks(), "the stops of the person never count");
        let merged = node(&mut graph, NodeKind::Pr, ticket);
        graph.finish(merged, true, run(merged, "merged")).unwrap();
        for _ in 0..2 {
            let pr = node(&mut graph, NodeKind::Pr, ticket);
            graph.finish(pr, false, run(pr, "crash loop")).unwrap();
            last = abandoned(&graph, &mut reported).pop();
        }
        assert!(
            !last.unwrap().streak.blocks(),
            "a delivery starts the count again"
        );
        let pr = node(&mut graph, NodeKind::Pr, ticket);
        graph.finish(pr, false, run(pr, "crash loop")).unwrap();
        assert!(
            abandoned(&graph, &mut reported)
                .pop()
                .unwrap()
                .streak
                .blocks()
        );
    }

    fn run(node: NodeId, issue: &str) -> TaskRun {
        TaskRun {
            node,
            session_id: "s".into(),
            issue: issue.into(),
            cost_micro_usd: None,
            proofs: vec![],
        }
    }

    #[test]
    fn only_the_last_pr_of_an_item_delivers_it_with_the_proofs_that_ran() {
        let dir = tempfile::tempdir().unwrap();
        let journal = dir.path().join("journal.db");
        let mut graph = TaskGraph::open(&journal).unwrap();
        let ticket = "tracked:/p#item:k7m2";
        let (a, b) = (
            node(&mut graph, NodeKind::Pr, ticket),
            node(&mut graph, NodeKind::Pr, ticket),
        );
        graph.finish(a, true, run(a, "merged")).unwrap();
        let (first, second) = (
            graph.node(a).unwrap().clone(),
            graph.node(b).unwrap().clone(),
        );
        assert!(!last_pr(&graph, &first), "the other PR is still open");
        assert!(last_pr(&graph, &second));

        let ledger = MissionLedger::open(&journal).unwrap();
        for (id, text, command, passes) in [
            ("a-1", "it shows", Some("cargo test shows"), true),
            ("a-2", "it hides", None, true),
            ("a-3", "it fails", Some("cargo test fails"), false),
        ] {
            ledger
                .set_criterion(
                    ticket,
                    &Criterion {
                        id: id.into(),
                        text: text.into(),
                        proof_command: command.map(str::to_owned),
                        passes,
                    },
                )
                .unwrap();
        }
        assert_eq!(
            proofs_of(&journal, ticket),
            [("it shows".to_owned(), "cargo test shows".to_owned())]
        );
    }

    #[test]
    fn the_last_pr_of_an_item_merges_alone_only_when_every_criterion_has_a_proof_that_ran() {
        let dir = tempfile::tempdir().unwrap();
        let journal = dir.path().join("journal.db");
        let mut graph = TaskGraph::open(&journal).unwrap();
        let ticket = "tracked:/p#item:k7m2";
        let first = node(&mut graph, NodeKind::Pr, ticket);
        let last = node(&mut graph, NodeKind::Pr, ticket);
        let (first, last) = (
            graph.node(first).unwrap().clone(),
            graph.node(last).unwrap().clone(),
        );
        let ledger = MissionLedger::open(&journal).unwrap();
        let set = |id: &str, command: Option<&str>, passes: bool| {
            ledger
                .set_criterion(
                    ticket,
                    &Criterion {
                        id: id.into(),
                        text: id.into(),
                        proof_command: command.map(str::to_owned),
                        passes,
                    },
                )
                .unwrap();
        };
        assert!(
            unproven(&journal, &graph, &first).is_none(),
            "not the last PR"
        );
        graph
            .finish(first.id, true, run(first.id, "merged"))
            .unwrap();
        assert!(unproven(&journal, &graph, &last).is_some(), "no criteria");
        set("a-1", Some("cargo test a"), true);
        assert!(unproven(&journal, &graph, &last).is_none(), "all proven");
        set("a-2", None, true);
        assert!(
            unproven(&journal, &graph, &last).is_some(),
            "passing without a command is no proof"
        );
        set("a-2", Some("cargo test b"), false);
        assert!(unproven(&journal, &graph, &last).is_some(), "a red proof");
        let other = node(&mut graph, NodeKind::Pr, "backlog:/p/docs/backlog.md#fp:1");
        let other = graph.node(other).unwrap().clone();
        assert!(
            unproven(&journal, &graph, &other).is_none(),
            "tracked items only"
        );
    }

    #[test]
    fn an_unproven_delivery_waits_for_the_person_except_at_the_autopilot_level() {
        let why = Some("has a criterion no test or command proved");
        assert_eq!(held_for_test(why, tmrw_config::Level::Autopilot), None);
        assert_eq!(
            held_for_test(why, tmrw_config::Level::ValidateDeliveries),
            why
        );
        assert_eq!(held_for_test(None, tmrw_config::Level::ValidateAll), None);
    }

    #[test]
    fn the_branch_and_the_worktree_of_an_item_carry_its_id() {
        assert_eq!(
            names_of(Some("k7m2-add-login"), NodeId(5), &["pr/1"]),
            ("k7m2-add-login".to_owned(), "k7m2-add-login".to_owned())
        );
        assert_eq!(
            names_of(Some("k7m2-add-login"), NodeId(6), &["k7m2-add-login"]).1,
            "k7m2-add-login-6"
        );
        assert_eq!(
            names_of(None, NodeId(5), &[]),
            ("pr-5".to_owned(), "pr/5".to_owned())
        );
    }

    #[test]
    fn the_office_context_renders_the_map_and_the_skills() {
        let context = OfficeContext {
            dirs: vec!["crates".into(), "crates/tmrw".into()],
            skills: vec!["commit".into()],
        };
        assert_eq!(
            context.render(),
            "\n\n## Repository map\ncrates\ncrates/tmrw\n\n## Project skills\nLoad with the Skill tool the one that fits a step: commit."
        );
    }

    #[test]
    fn the_neighbours_are_the_tickets_in_progress_and_the_last_merged() {
        let dir = tempfile::tempdir().unwrap();
        let store = tmrw_work::TrackedStore::open(dir.path());
        let new = |title: &str| {
            store
                .create_item(tmrw_work::NewItem {
                    title: title.into(),
                    ..tmrw_work::NewItem::default()
                })
                .unwrap()
        };
        let own = new("Own");
        let doing = new("Doing");
        let merged = new("Merged");
        let _idle = new("Idle");
        store.set_status(&own.id, tmrw_work::Status::Doing).unwrap();
        store
            .set_status(&doing.id, tmrw_work::Status::Doing)
            .unwrap();
        let items = store.items().unwrap();
        let section = neighbours_section(&items, &own.id, &[&merged.id, &own.id, &merged.id]);
        assert_eq!(
            section,
            format!(
                "\n\n## Tickets in progress next to this one\n- {} Doing\n\n## Tickets merged last\n- {} Merged",
                doing.id, merged.id
            )
        );
        assert_eq!(neighbours_section(&items[..0], &own.id, &[]), "");
    }

    #[test]
    fn the_pr_of_a_tracked_item_is_titled_with_its_handle() {
        let dir = tempfile::tempdir().unwrap();
        let store = tmrw_work::TrackedStore::open(dir.path());
        let item = store
            .create_item(tmrw_work::NewItem {
                title: "Add the login page".into(),
                ..tmrw_work::NewItem::default()
            })
            .unwrap();
        let node = |ticket: String| TaskNode {
            id: NodeId(1),
            kind: NodeKind::Pr,
            title: "Login form\nmore".into(),
            ticket: Some(ticket),
            state: NodeState::Ready,
            attempt: 0,
            branch: None,
            worktree: None,
            session_id: None,
        };
        let ticket = format!("tracked:{}#item:{}", dir.path().display(), item.id);
        assert_eq!(
            Executor::pr_title(&node(ticket)),
            Some(format!("{}-add-the-login-page: Login form", item.id))
        );
        let card = TaskNode {
            title: "# Task\n".into(),
            ..node(format!("tracked:{}#item:{}", dir.path().display(), item.id))
        };
        assert_eq!(
            Executor::pr_title(&card),
            Some(format!(
                "{}-add-the-login-page: Add the login page",
                item.id
            ))
        );
        assert_eq!(Executor::subject_of(&card), "Add the login page");
        assert_eq!(Executor::pr_title(&node("backlog:/x#fp:1".into())), None);
    }

    #[test]
    fn a_reversible_recommendation_of_the_engine_is_due_after_the_inbox_delay() {
        assert_eq!(due(1_000, tmrw_core::DEFAULT_DELAY), Some(1_000 + 900_000));
        assert_eq!(due(1_000, Duration::ZERO), None);
    }

    #[test]
    fn the_questions_an_executor_parked_are_read_for_the_supervisor() {
        let entry = |kind, question: serde_json::Value| tmrw_core::InboxEntry {
            id: "e".to_owned(),
            session: SessionId("s".to_owned()),
            project: "/p".to_owned(),
            kind,
            question,
            recommendation: None,
            reversible: true,
            due_at: None,
            state: tmrw_core::InboxState::Pending,
            answer: None,
            settled_by: None,
            created_at: 0,
            updated_at: 0,
        };
        let pending = [
            entry(
                tmrw_core::InboxKind::Question,
                json!({"questions": [{"question": "SQLite ?"}, {"question": "Migrer ?"}]}),
            ),
            entry(tmrw_core::InboxKind::Notice, json!({"notice": "n"})),
        ];
        assert_eq!(Executor::unanswered(&pending), "SQLite ? / Migrer ?");
        assert_eq!(Executor::unanswered(&[]), "");
    }

    #[test]
    fn the_budget_of_a_ticket_reads_the_reference_the_pilot_files() {
        let source = "backlog:/p/docs/backlog.md";
        let reference = |ticket: &str| {
            ticket_reference(ticket, source).map(|reference| reference.as_str().to_owned())
        };
        assert_eq!(reference("#87").as_deref(), Some("#87"));
        assert_eq!(
            reference("backlog:/p/docs/backlog.md#fp:0123456789abcdef").as_deref(),
            Some("fp:0123456789abcdef")
        );
        assert_eq!(
            reference("backlog:/p/docs/backlog.md##12").as_deref(),
            Some("#12")
        );
        assert_eq!(reference("backlog:/autre.md#fp:0123456789abcdef"), None);
    }

    #[test]
    fn the_budget_of_an_issue_reads_the_github_source() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".tmrw")).unwrap();
        std::fs::write(
            dir.path().join(".tmrw/tmrw.jsonc"),
            r#"{ "tickets": { "source": "github:me/project" } }"#,
        )
        .unwrap();
        let source = super::super::source_id(dir.path()).unwrap();
        assert_eq!(source, "github:me/project");
        assert_eq!(
            ticket_reference("github:me/project##12", &source)
                .map(|reference| reference.as_str().to_owned())
                .as_deref(),
            Some("#12")
        );
    }
}

#[path = "step_outputs.rs"]
mod outputs;

#[cfg(any(test, feature = "delivery-bench"))]
#[path = "delivery_bench.rs"]
pub(super) mod bench;

#[cfg(test)]
#[path = "pilot_scenarios.rs"]
mod scenarios;
