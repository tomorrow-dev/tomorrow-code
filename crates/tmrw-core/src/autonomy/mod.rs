//! Admission control of the autonomy engine: before a node of the task graph starts, the machine
//! and the subscription windows must have room for it. A node that is refused stays ready, and
//! the reason is what the person reads ("waits: 3 GB free disk").

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::gauge::WindowPace;

mod estimate;
mod mechanics;
mod method;
mod planner;
mod roles;
mod supervisor;

pub use estimate::{Estimate, Phase, PhaseEstimate};
pub use mechanics::Mechanics;
pub use method::{Hub, Method, MethodPhase, PluginMethod};
pub use planner::{
    CARD_MAX_BYTES, GoalPlan, NodeCard, PlanError, PlannedCriterion, PlannedPr, PlannedQuestion,
    choices,
};
pub use roles::{BUILD_MODEL, FAILURES_BEFORE_STRONG, LIGHT_MODEL, ModelTier, Role, RoleModels};
pub use supervisor::{
    SupervisorBrief, SupervisorDecision, SupervisorDecisionError, SupervisorEvent,
};

/// Load of one core above which no node starts (share of the cores busy over one minute).
const MAX_LOAD_PER_CORE: f64 = 0.8;
/// The places `maxConcurrent: auto` keeps on a machine that is not saturated.
const AUTO_FLOOR: usize = 3;
/// Memory the first node needs free to start, and what a node of a project never seen running is
/// expected to take, in megabytes.
const NODE_MB: u64 = 4 * 1024;
/// The least a node is expected to take, in megabytes.
const MIN_NODE_MB: u64 = 1024;
/// Memory left free beside the nodes, for the person and the system, in megabytes.
const MARGIN_MB: u64 = 2 * 1024;
/// The RAM of one node: never more nodes at once than the RAM holds of them, less one.
const RAM_PER_NODE_MB: u64 = 4 * 1024;
/// How many of the last nodes of a project the memory a next one takes is drawn from.
const RECENT_NODES: usize = 20;
/// How long the peak of a node counts, in seconds.
const PEAK_LIFE_SECS: i64 = 14 * 24 * 3600;
/// Free disk a node needs to start, in megabytes.
const MIN_FREE_DISK_MB: u64 = 30 * 1024;

/// The memory one worker of a test runner or of a build takes, in megabytes.
const WORKER_MB: u64 = 1536;
/// The memory the nodes leave to the person and the system, in megabytes.
const KEPT_MB: u64 = 4 * 1024;
/// The least memory the commands of a node get, in megabytes.
const MIN_COMMANDS_MB: u64 = 2 * 1024;

/// What the commands of one node may take of a machine that `nodes` nodes share: how many
/// workers a test runner or a build starts at once, and the memory all its commands share.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bounds {
    workers: usize,
    memory_mb: Option<u64>,
}

impl Bounds {
    /// The share of one of `nodes` nodes of a machine of `cores` cores and `total_mb` of RAM
    /// (`None` when it could not be read: no memory cap then).
    pub fn of(cores: usize, total_mb: Option<u64>, nodes: usize) -> Self {
        let nodes = nodes.max(1);
        let share = total_mb.map(|total| {
            (total.saturating_sub(KEPT_MB) / nodes as u64)
                .min(total / 2)
                .max(MIN_COMMANDS_MB)
        });
        let by_memory = share.map_or(usize::MAX, |mb| (mb / WORKER_MB) as usize);
        Self {
            workers: (cores.max(1) / nodes).min(by_memory).max(1),
            memory_mb: share,
        }
    }

    pub fn workers(&self) -> usize {
        self.workers
    }

    /// The memory all the commands of the node share, in megabytes.
    pub fn memory_mb(&self) -> Option<u64> {
        self.memory_mb
    }

    /// The variables that carry the bounds to the tools the commands run: builds (cargo, make,
    /// cmake, node-gyp), test runners (pytest-xdist, vitest; jest through `TMRW_JEST_WORKERS`,
    /// which a preload of node puts into its arguments) and the memory cap of the commands of
    /// the session.
    pub fn env(&self) -> Vec<(String, String)> {
        let workers = self.workers.to_string();
        let mut env: Vec<(String, String)> = [
            ("CARGO_BUILD_JOBS", workers.clone()),
            ("MAKEFLAGS", format!("-j{workers}")),
            ("CMAKE_BUILD_PARALLEL_LEVEL", workers.clone()),
            ("npm_config_jobs", workers.clone()),
            ("UV_THREADPOOL_SIZE", self.workers.clamp(2, 4).to_string()),
            ("PYTEST_XDIST_AUTO_NUM_WORKERS", workers.clone()),
            ("VITEST_MAX_THREADS", workers.clone()),
            ("VITEST_MAX_FORKS", workers.clone()),
            ("TMRW_JEST_WORKERS", workers),
        ]
        .into_iter()
        .map(|(name, value)| (name.to_owned(), value))
        .collect();
        if let Some(mb) = self.memory_mb {
            env.push(("CLAUDE_CODE_TOOL_MEMORY_LIMIT".to_owned(), format!("{mb}M")));
        }
        env
    }
}

/// What the machine and the subscription say now. A figure that could not be read is `None` and
/// never refuses a node.
#[derive(Debug, Clone, Default)]
pub struct Load {
    pub cores: usize,
    /// The one minute load average.
    pub load: Option<f64>,
    /// Megabytes of RAM.
    pub total_mb: Option<u64>,
    pub available_mb: Option<u64>,
    /// Free megabytes of the disk that holds the worktrees.
    pub free_disk_mb: Option<u64>,
    pub windows: Vec<WindowPace>,
    /// The nodes that run on this machine, by their memory.
    pub nodes: Vec<NodeMemory>,
}

/// What a node that runs takes of the memory now, with what started under it, and what its
/// project is expected to take, in megabytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NodeMemory {
    pub resident_mb: u64,
    pub expected_mb: u64,
}

/// The memory a node waits for: what is free now and what a node of its project takes, in
/// megabytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryShort {
    pub free_mb: u64,
    pub need_mb: u64,
}

/// Why a node does not start yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wait {
    reason: String,
    memory: Option<MemoryShort>,
}

impl Wait {
    fn because(reason: impl fmt::Display) -> Self {
        Self {
            reason: format!("waits: {reason}"),
            memory: None,
        }
    }

    fn short_of_memory(reason: impl fmt::Display, short: MemoryShort) -> Self {
        Self {
            memory: Some(short),
            ..Self::because(reason)
        }
    }

    /// The memory the node waits for, when the machine lacks it.
    pub fn memory(&self) -> Option<MemoryShort> {
        self.memory
    }
}

impl fmt::Display for Wait {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.reason)
    }
}

/// `2.1 GB`.
fn gigabytes(mb: u64) -> String {
    format!("{:.1} GB", mb as f64 / 1024.0)
}

/// The peak memory of the last nodes of each project: a next node of a project is expected to
/// take as much as the most its recent ones took.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Footprints {
    projects: BTreeMap<String, Vec<Peak>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Peak {
    node: i64,
    /// When the node was last seen, in seconds since the epoch.
    at: i64,
    mb: u64,
}

impl Footprints {
    /// Notes that node `node` of `project` takes `mb` at `now` (seconds); whether its peak grew
    /// or the node is new, so that what is kept changed.
    pub fn observe(&mut self, project: &str, node: i64, mb: u64, now: i64) -> bool {
        let peaks = self.projects.entry(project.to_owned()).or_default();
        match peaks.iter_mut().find(|peak| peak.node == node) {
            Some(peak) => {
                peak.at = now;
                let grew = mb > peak.mb;
                peak.mb = peak.mb.max(mb);
                grew
            }
            None => {
                peaks.push(Peak { node, at: now, mb });
                let over = peaks.len().saturating_sub(RECENT_NODES);
                peaks.drain(..over);
                true
            }
        }
    }

    /// What a next node of `project` is expected to take at `now`, in megabytes: the most its
    /// recent nodes took, as much as a node takes by default when none was seen.
    pub fn expected_mb(&self, project: &str, now: i64) -> u64 {
        self.projects
            .get(project)
            .into_iter()
            .flatten()
            .filter(|peak| now.saturating_sub(peak.at) < PEAK_LIFE_SECS)
            .map(|peak| peak.mb)
            .max()
            .map_or(NODE_MB, |mb| mb.max(MIN_NODE_MB))
    }
}

/// What a node takes once it runs, in the load average (one core busy).
const NODE_LOAD: f64 = 1.0;

impl Load {
    /// How many more nodes the cores, the memory, the disk and the windows hold, `cut` fewer
    /// than they would; unbounded when none could be read.
    fn room(&self, cut: usize) -> usize {
        let cores = self.load.map_or(usize::MAX, |current| {
            let free = MAX_LOAD_PER_CORE * self.cores.max(1) as f64 - current;
            (free / NODE_LOAD).max(0.0) as usize
        });
        let memory = self
            .spare_mb()
            .map_or(usize::MAX, |mb| (mb / NODE_MB) as usize);
        let disk = match self.free_disk_mb {
            Some(mb) if mb < MIN_FREE_DISK_MB => 0,
            _ => usize::MAX,
        };
        let quota = if self.windows.iter().any(WindowPace::spent) {
            0
        } else {
            usize::MAX
        };
        cores.min(memory).min(disk).min(quota).saturating_sub(cut)
    }

    /// The share of its places the pilot keeps for the subscription windows: 1 at their pace,
    /// less when one would run out before its reset, 0 once one is spent.
    pub fn quota_share(&self) -> f64 {
        self.windows
            .iter()
            .map(WindowPace::share_to_keep)
            .fold(1.0, f64::min)
    }

    /// Whether the disk holding the worktrees is under the free room a node needs to start.
    pub fn disk_short(&self) -> bool {
        self.free_disk_mb.is_some_and(|mb| mb < MIN_FREE_DISK_MB)
    }

    /// The memory a new node may take: the available memory less the margin and what the nodes
    /// that run may still grow by, up to what their project takes.
    fn spare_mb(&self) -> Option<u64> {
        let growth: u64 = self
            .nodes
            .iter()
            .map(|node| node.expected_mb.saturating_sub(node.resident_mb))
            .sum();
        self.available_mb
            .map(|mb| mb.saturating_sub(MARGIN_MB.saturating_add(growth)))
    }

    /// The most nodes the RAM holds at once: one per 4 GB, less one, never fewer than one.
    fn node_ceiling(&self) -> Option<usize> {
        self.total_mb
            .map(|mb| ((mb / RAM_PER_NODE_MB) as usize).saturating_sub(1).max(1))
    }

    /// Counts a node that just started, expected to take `expected_mb`, before the next sample
    /// sees it: the nodes started in one pass do not all read the same free room.
    pub fn reserve(&mut self, expected_mb: u64) {
        if let Some(current) = &mut self.load {
            *current += NODE_LOAD;
        }
        self.nodes.push(NodeMemory {
            resident_mb: 0,
            expected_mb,
        });
    }
}

/// The rule that lets a node start: the room of the machine and the subscription windows, under
/// the ceiling the person may set.
#[derive(Debug, Clone, Copy)]
pub struct Admission {
    ceiling: Option<usize>,
    /// Nodes fewer than the room, set from what the productivity journal says.
    cut: usize,
}

impl Admission {
    /// `configured` (`maxConcurrent`) caps the nodes that run at once; without it, only the room
    /// of the machine and the windows do. Never 0.
    pub fn new(configured: Option<usize>) -> Self {
        Self {
            ceiling: configured.map(|count| count.max(1)),
            cut: 0,
        }
    }

    /// The same rule with `cut` nodes fewer at once (never below one running).
    #[must_use]
    pub fn with_cut(self, cut: usize) -> Self {
        Self { cut, ..self }
    }

    fn ceiling(&self) -> Option<usize> {
        self.ceiling
            .map(|ceiling| ceiling.saturating_sub(self.cut).max(1))
    }

    /// How many nodes may run at once while `running` run under `load`: the ceiling when the
    /// person set one, else those running and as many more as the machine holds; never more than
    /// the RAM holds, never 0.
    pub fn capacity(&self, running: usize, load: &Load) -> usize {
        // Without a ceiling, a machine whose load stays under its cores keeps at least
        // `AUTO_FLOOR` places: three agents in parallel is what autopilot is for.
        let idle = load
            .load
            .is_none_or(|current| current < load.cores.max(1) as f64)
            && !load.disk_short()
            && !load.windows.iter().any(|pace| pace.runs_out());
        let full = self
            .ceiling()
            .unwrap_or_else(|| {
                let room = running.saturating_add(load.room(self.cut));
                if idle { room.max(AUTO_FLOOR) } else { room }
            })
            .min(load.node_ceiling().unwrap_or(usize::MAX))
            .max(1);
        paced(full, load.quota_share())
    }

    /// Whether one more node of a project never seen running may start while `running` run.
    ///
    /// # Errors
    /// What the node waits for.
    pub fn admit(&self, running: usize, load: &Load) -> Result<(), Wait> {
        self.admit_taking(running, load, NODE_MB)
    }

    /// Whether one more node, expected to take `expected_mb`, may start while `running` run. The
    /// first one needs 4 GB free; the next ones what they take, beside the margin and what the
    /// nodes that run may still grow by.
    ///
    /// # Errors
    /// What the node waits for.
    pub fn admit_taking(&self, running: usize, load: &Load, expected_mb: u64) -> Result<(), Wait> {
        if let Some(ceiling) = self.ceiling()
            && running >= ceiling
        {
            return Err(Wait::because(format_args!(
                "{running} of {ceiling} running"
            )));
        }
        let short = |free_mb| MemoryShort {
            free_mb,
            need_mb: expected_mb,
        };
        if let (Some(most), Some(total)) = (load.node_ceiling(), load.total_mb)
            && running >= most
        {
            return Err(Wait::short_of_memory(
                format_args!(
                    "{running} running, as many as {} of RAM hold",
                    gigabytes(total)
                ),
                short(load.available_mb.unwrap_or_default()),
            ));
        }
        // The load of the other programs of the machine (builds, other agents) never starves the
        // pilot: its first node starts whatever the load, the next ones when the cores have room.
        if running > 0
            && let Some(current) = load.load
            && current + (self.cut as f64) * NODE_LOAD
                >= MAX_LOAD_PER_CORE * load.cores.max(1) as f64
        {
            return Err(Wait::because(format_args!(
                "load {current:.1} on {} cores",
                load.cores
            )));
        }
        let spare = if running == 0 {
            load.available_mb.map(|mb| (mb, NODE_MB))
        } else {
            load.spare_mb().map(|mb| (mb, expected_mb))
        };
        if let (Some((room, need)), Some(free)) = (spare, load.available_mb)
            && room < need
        {
            return Err(Wait::short_of_memory(
                format_args!(
                    "the machine is short of memory ({} free, a node takes up to {})",
                    gigabytes(free),
                    gigabytes(expected_mb)
                ),
                short(free),
            ));
        }
        if let Some(mb) = load.free_disk_mb.filter(|mb| *mb < MIN_FREE_DISK_MB) {
            return Err(Wait::because(format_args!("{} GB free disk", mb / 1024)));
        }
        if let Some(pace) = load.windows.iter().find(|pace| pace.spent()) {
            return Err(Wait::because(format_args!(
                "the {} window is spent: it waits for the reset",
                pace.window().label()
            )));
        }
        if load.quota_share() < 1.0 {
            let places = self.capacity(running, load);
            if running >= places {
                return Err(Wait::because(format_args!(
                    "the quota is used faster than it resets: {places} place(s) until the reset"
                )));
            }
        }
        Ok(())
    }
}

/// The places of `full` the windows leave, `share` of them, never under one.
fn paced(full: usize, share: f64) -> usize {
    if share >= 1.0 {
        return full;
    }
    ((full as f64 * share).floor() as usize).clamp(1, full.max(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roomy() -> Load {
        Load {
            cores: 16,
            load: Some(1.0),
            total_mb: None,
            available_mb: Some(32 * 1024),
            free_disk_mb: Some(100 * 1024),
            windows: vec![],
            nodes: vec![],
        }
    }

    #[test]
    fn a_node_starts_when_everything_has_room_and_waits_with_its_reason_otherwise() {
        let admission = Admission::new(Some(4));
        assert_eq!(admission.capacity(0, &roomy()), 4);
        assert!(admission.admit(0, &roomy()).is_ok());
        let tight = Load {
            free_disk_mb: Some(3 * 1024),
            ..roomy()
        };
        assert_eq!(
            admission.admit(0, &tight).unwrap_err().to_string(),
            "waits: 3 GB free disk"
        );
        assert!(admission.admit(4, &roomy()).is_err());
    }

    /// Seen on the VPS: other builds kept the load at 29 on 8 cores, and the step of an item
    /// waited with nothing of the pilot running.
    #[test]
    fn a_loaded_machine_still_starts_the_first_node_and_holds_the_next() {
        let admission = Admission::new(None);
        let busy = Load {
            cores: 8,
            load: Some(29.0),
            ..roomy()
        };
        assert!(
            admission.admit(0, &busy).is_ok(),
            "nothing runs: one starts"
        );
        assert_eq!(
            admission.admit(1, &busy).unwrap_err().to_string(),
            "waits: load 29.0 on 8 cores"
        );
    }

    #[test]
    fn without_a_ceiling_the_nodes_scale_with_the_free_cores_and_memory() {
        let admission = Admission::new(None);
        let mut load = roomy();
        // 16 cores at 0.8 less a load of 1: 11 more; 32 GB less a margin of 2 by 4 GB: 7 more.
        assert_eq!(admission.capacity(2, &load), 9);
        let mut started = 0;
        while admission.admit(started, &load).is_ok() {
            load.reserve(NODE_MB);
            started += 1;
        }
        assert_eq!(started, 7);
        assert!(admission.admit(100, &roomy()).is_ok());
    }

    #[test]
    fn a_tight_disk_or_a_window_near_its_limit_leaves_no_room_and_a_cut_removes_nodes() {
        let admission = Admission::new(None);
        let tight = Load {
            free_disk_mb: Some(3 * 1024),
            ..roomy()
        };
        assert_eq!(
            admission.capacity(2, &tight),
            2,
            "no more than those running"
        );
        assert_eq!(admission.capacity(0, &roomy()), 7);
        assert_eq!(admission.with_cut(3).capacity(0, &roomy()), 4);
        assert_eq!(Admission::new(Some(4)).with_cut(9).capacity(0, &roomy()), 1);
    }

    #[test]
    fn a_next_node_waits_while_those_running_may_still_grow_to_what_their_project_took() {
        let admission = Admission::new(None);
        let machine = |resident_mb| Load {
            total_mb: Some(32 * 1024),
            available_mb: Some(10 * 1024),
            nodes: vec![NodeMemory {
                resident_mb,
                expected_mb: 6000,
            }],
            ..roomy()
        };
        // 10 GB less 2 of margin less the 5 GB the running node may still take: 3.1 GB.
        let wait = admission.admit_taking(1, &machine(1000), 4096).unwrap_err();
        assert_eq!(
            wait.memory(),
            Some(MemoryShort {
                free_mb: 10 * 1024,
                need_mb: 4096
            })
        );
        assert_eq!(
            wait.to_string(),
            "waits: the machine is short of memory (10.0 GB free, a node takes up to 4.0 GB)"
        );
        // Grown to what its project takes, it leaves 8 GB.
        assert!(admission.admit_taking(1, &machine(6000), 6000).is_ok());
        assert!(admission.admit_taking(1, &machine(6000), 9000).is_err());
        // The first node needs 4 GB, whatever its project took.
        assert!(
            admission
                .admit_taking(
                    0,
                    &Load {
                        nodes: vec![],
                        ..machine(0)
                    },
                    9000
                )
                .is_ok()
        );
    }

    #[test]
    fn never_more_nodes_than_the_ram_holds_of_4_gb_less_one() {
        let small = Load {
            total_mb: Some(15 * 1024),
            available_mb: Some(12 * 1024),
            ..roomy()
        };
        assert_eq!(Admission::new(None).capacity(0, &small), 2);
        assert_eq!(Admission::new(Some(6)).capacity(0, &small), 2);
        let wait = Admission::new(None)
            .admit_taking(2, &small, 1024)
            .unwrap_err();
        assert!(wait.memory().is_some(), "{wait}");
        let tiny = Load {
            total_mb: Some(4 * 1024),
            ..small
        };
        assert_eq!(Admission::new(None).capacity(0, &tiny), 1);
        assert!(Admission::new(None).admit_taking(0, &tiny, 1024).is_ok());
    }

    #[test]
    fn a_project_is_expected_to_take_the_most_its_recent_nodes_took() {
        let mut footprints = Footprints::default();
        assert_eq!(footprints.expected_mb("allo7", 0), NODE_MB, "never seen");
        assert!(footprints.observe("allo7", 1, 900, 0));
        assert!(footprints.observe("allo7", 1, 6500, 10));
        assert!(!footprints.observe("allo7", 1, 2000, 20), "the peak stays");
        assert!(footprints.observe("allo7", 2, 300, 30));
        assert_eq!(footprints.expected_mb("allo7", 30), 6500);
        assert_eq!(footprints.expected_mb("other", 30), NODE_MB);
        for node in 3..=22 {
            footprints.observe("allo7", node, 300, 40);
        }
        assert_eq!(
            footprints.expected_mb("allo7", 40),
            MIN_NODE_MB,
            "only the last twenty count"
        );
        assert_eq!(
            footprints.expected_mb("allo7", 40 + PEAK_LIFE_SECS),
            NODE_MB,
            "forgotten after two weeks"
        );
    }

    #[test]
    fn the_disk_is_short_under_the_room_a_node_needs_and_unknown_never_is() {
        let tight = Load {
            free_disk_mb: Some(3 * 1024),
            ..roomy()
        };
        assert!(tight.disk_short());
        assert!(!roomy().disk_short());
        assert!(!Load::default().disk_short());
    }
}
