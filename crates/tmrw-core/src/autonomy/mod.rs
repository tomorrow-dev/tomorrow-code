//! Admission control of the autonomy engine: before a node of the task graph starts, the machine
//! and the subscription windows must have room for it. A node that is refused stays ready, and
//! the reason is what the person reads ("waits: 3 GB free disk").

use std::fmt;

use crate::gauge::WindowPace;

mod estimate;
mod mechanics;
mod method;
mod planner;
mod roles;
mod supervisor;

pub use estimate::{Estimate, Phase, PhaseEstimate};
pub use mechanics::Mechanics;
pub use method::{Method, MethodPhase, PluginMethod};
pub use planner::{
    CARD_MAX_BYTES, GoalPlan, NodeCard, PlanError, PlannedCriterion, PlannedPr, PlannedQuestion,
    choices,
};
pub use roles::{FAILURES_BEFORE_STRONG, ModelTier, Role, RoleModels};
pub use supervisor::{
    SupervisorBrief, SupervisorDecision, SupervisorDecisionError, SupervisorEvent,
};

/// Load of one core above which no node starts (share of the cores busy over one minute).
const MAX_LOAD_PER_CORE: f64 = 0.8;
/// Memory a node needs to start, in megabytes.
const MIN_AVAILABLE_MB: u64 = 4 * 1024;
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
    pub available_mb: Option<u64>,
    /// Free megabytes of the disk that holds the worktrees.
    pub free_disk_mb: Option<u64>,
    pub windows: Vec<WindowPace>,
}

/// Why a node does not start yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wait(String);

impl Wait {
    fn because(reason: impl fmt::Display) -> Self {
        Self(format!("waits: {reason}"))
    }
}

impl fmt::Display for Wait {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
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
            .available_mb
            .map_or(usize::MAX, |mb| (mb / MIN_AVAILABLE_MB) as usize);
        let disk = match self.free_disk_mb {
            Some(mb) if mb < MIN_FREE_DISK_MB => 0,
            _ => usize::MAX,
        };
        let quota = if self.windows.iter().any(|pace| pace.runs_out()) {
            0
        } else {
            usize::MAX
        };
        cores.min(memory).min(disk).min(quota).saturating_sub(cut)
    }

    /// Whether the disk holding the worktrees is under the free room a node needs to start.
    pub fn disk_short(&self) -> bool {
        self.free_disk_mb.is_some_and(|mb| mb < MIN_FREE_DISK_MB)
    }

    /// Counts a node that just started, before the next sample sees it: the nodes started in one
    /// pass do not all read the same free room.
    pub fn reserve(&mut self) {
        if let Some(current) = &mut self.load {
            *current += NODE_LOAD;
        }
        if let Some(mb) = &mut self.available_mb {
            *mb = mb.saturating_sub(MIN_AVAILABLE_MB);
        }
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
    /// person set one, else those running and as many more as the machine holds; never 0.
    pub fn capacity(&self, running: usize, load: &Load) -> usize {
        self.ceiling()
            .unwrap_or_else(|| running.saturating_add(load.room(self.cut)))
            .max(1)
    }

    /// Whether one more node may start while `running` run.
    ///
    /// # Errors
    /// What the node waits for.
    pub fn admit(&self, running: usize, load: &Load) -> Result<(), Wait> {
        if let Some(ceiling) = self.ceiling()
            && running >= ceiling
        {
            return Err(Wait::because(format_args!(
                "{running} of {ceiling} running"
            )));
        }
        if let Some(current) = load.load
            && current + (self.cut as f64) * NODE_LOAD
                >= MAX_LOAD_PER_CORE * load.cores.max(1) as f64
        {
            return Err(Wait::because(format_args!(
                "load {current:.1} on {} cores",
                load.cores
            )));
        }
        if let Some(mb) = load.available_mb.filter(|mb| *mb < MIN_AVAILABLE_MB) {
            return Err(Wait::because(format_args!("{} GB free memory", mb / 1024)));
        }
        if let Some(mb) = load.free_disk_mb.filter(|mb| *mb < MIN_FREE_DISK_MB) {
            return Err(Wait::because(format_args!("{} GB free disk", mb / 1024)));
        }
        if let Some(pace) = load.windows.iter().find(|pace| pace.runs_out()) {
            return Err(Wait::because(format_args!(
                "the {} window reaches its limit before the reset",
                pace.window().label()
            )));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roomy() -> Load {
        Load {
            cores: 16,
            load: Some(1.0),
            available_mb: Some(32 * 1024),
            free_disk_mb: Some(100 * 1024),
            windows: vec![],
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

    #[test]
    fn without_a_ceiling_the_nodes_scale_with_the_free_cores_and_memory() {
        let admission = Admission::new(None);
        let mut load = roomy();
        // 16 cores at 0.8 less a load of 1: 11 more; 32 GB by 4 GB: 8 more.
        assert_eq!(admission.capacity(2, &load), 10);
        let mut started = 0;
        while admission.admit(started, &load).is_ok() {
            load.reserve();
            started += 1;
        }
        assert_eq!(started, 8);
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
        assert_eq!(admission.capacity(0, &roomy()), 8);
        assert_eq!(admission.with_cut(3).capacity(0, &roomy()), 5);
        assert_eq!(Admission::new(Some(4)).with_cut(9).capacity(0, &roomy()), 1);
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
