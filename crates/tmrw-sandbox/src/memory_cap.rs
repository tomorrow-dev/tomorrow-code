//! The memory cap of the commands of a session (`CLAUDE_CODE_TOOL_MEMORY_LIMIT`), as Claude Code
//! sets it on Linux: one memory cgroup that every Bash and Monitor command joins before it runs,
//! so that one runaway build cannot take the memory the rest of the session needs. The kernel
//! kills a command that cannot stay under it. Under cgroup v2, to hand the memory controller
//! down, every process of the cgroup the session started in (the terminal's, often) moves to a
//! child cgroup. Under cgroup v1, or on a hybrid system that keeps the memory controller in a v1
//! hierarchy, the cgroup of the commands goes in the `memory` hierarchy, and nothing moves.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use tokio::process::Command;

/// The child cgroup the processes of the cgroup the session started in move to: cgroup v2 lets a
/// cgroup hand the memory controller to its children only once it holds no process itself. The
/// service of the daemon starts in it directly (`DelegateSubgroup=`), so that the commands left
/// running by a stopped daemon never keep systemd from starting the next one.
pub const KEEPER: &str = "tmrw-keeper";
/// The cgroups of the commands are named after this, and the process of the session.
const COMMANDS: &str = "tmrw-bash-";
/// How many times the processes are moved to the keeper when one starts meanwhile.
const MOVES: usize = 5;
/// Moves the shell into the cgroup named by `$0`, then runs the command in it: what it starts
/// stays in the cgroup. A move that fails leaves the command without the cap.
const JOIN: &str = "{ echo 0 >\"$0\"; } 2>/dev/null; exec \"$@\"";

/// The cap of the session's commands, all of them together.
#[derive(Debug)]
pub struct MemoryCap {
    /// `cgroup.procs` of the cgroup of the commands.
    procs: PathBuf,
    /// The file of the cgroup that counts the processes the kernel killed under the cap.
    events: PathBuf,
    bytes: u64,
}

/// The first setup holds until the process ends, as in Claude Code: a changed value takes effect
/// at the next launch.
static SETUP: OnceLock<Result<Option<Arc<MemoryCap>>, String>> = OnceLock::new();

/// The classes of processes that stay out of the cap, set with it.
static EXCLUDED: OnceLock<Vec<ProcessClass>> = OnceLock::new();

/// The processes beside the commands that Claude Code 2.1.330 may put under the same cap, by the
/// names `CLAUDE_CODE_TOOL_MEMORY_CGROUP_EXCLUDE` gives them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcessClass {
    Mcp,
    Lsp,
    Hooks,
    Plugin,
    Tmux,
    Helper,
    Agent,
}

impl ProcessClass {
    const ALL: [Self; 7] = [
        Self::Mcp,
        Self::Lsp,
        Self::Hooks,
        Self::Plugin,
        Self::Tmux,
        Self::Helper,
        Self::Agent,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Mcp => "mcp",
            Self::Lsp => "lsp",
            Self::Hooks => "hooks",
            Self::Plugin => "plugin",
            Self::Tmux => "tmux",
            Self::Helper => "helper",
            Self::Agent => "agent",
        }
    }

    /// The classes left out of the cap, as Claude Code reads them: those `exclude` names (comma
    /// separated, `all-new` for all of them, unknown names ignored), all of them when it is unset
    /// or blank; `mcp` too when `CLAUDE_CODE_MCP_MEMORY_CGROUP` (`mcp_cgroup`) is off or `none`.
    pub fn excluded(exclude: Option<&str>, mcp_cgroup: Option<&str>) -> Vec<Self> {
        let mut excluded = match exclude.map(str::trim).filter(|value| !value.is_empty()) {
            None => Self::ALL.to_vec(),
            Some(names) => {
                let mut classes = Vec::new();
                for name in names.split(',').map(|name| name.trim().to_lowercase()) {
                    let named: &[Self] = if name == "all-new" { &Self::ALL } else { &[] };
                    let found = Self::ALL.into_iter().filter(|class| class.name() == name);
                    for class in named.iter().copied().chain(found) {
                        if !classes.contains(&class) {
                            classes.push(class);
                        }
                    }
                }
                classes
            }
        };
        let mcp_off = mcp_cgroup
            .map(|value| value.trim().to_lowercase())
            .is_some_and(|value| matches!(value.as_str(), "0" | "off" | "false" | "no" | "none"));
        if mcp_off && !excluded.contains(&Self::Mcp) {
            excluded.push(Self::Mcp);
        }
        excluded
    }
}

impl MemoryCap {
    /// The cap that `value` of `CLAUDE_CODE_TOOL_MEMORY_LIMIT` asks for, set up the first time.
    /// `Ok(None)`: no cap asked for, or a value that is not a size. The first call decides for
    /// the process: the later ones get its result, whatever their `value`.
    ///
    /// # Errors
    /// The cgroup could not be set up: commands run without a cap, and the error says why.
    pub fn from_env(value: Option<&str>) -> Result<Option<Arc<Self>>, String> {
        SETUP
            .get_or_init(|| match value.and_then(limit) {
                Some(bytes) => Self::set_up(bytes).map(|cap| Some(Arc::new(cap))),
                None => Ok(None),
            })
            .clone()
    }

    #[cfg(target_os = "linux")]
    fn set_up(bytes: u64) -> Result<Self, String> {
        Hierarchy::of_self()?.commands(bytes, std::process::id())
    }

    #[cfg(not(target_os = "linux"))]
    fn set_up(_bytes: u64) -> Result<Self, String> {
        Err("memory cgroups are Linux only".into())
    }

    /// Stops the commands left by sessions that are gone, in the cgroups of commands beside this
    /// process's own: a stop of the daemon's service leaves them running (`KillMode=process`,
    /// which keeps the sessions), and nobody else would ever stop a dev server that holds its
    /// port. The commands of a session still running are its own and stay. Returns how many
    /// cgroups were stopped.
    #[cfg(target_os = "linux")]
    pub fn stop_orphans() -> usize {
        Hierarchy::of_self().map_or(0, |hierarchy| hierarchy.stop_orphans())
    }

    #[cfg(not(target_os = "linux"))]
    pub fn stop_orphans() -> usize {
        0
    }

    /// Sets which classes of processes stay out of the cap ([`ProcessClass::excluded`]): the
    /// first call decides for the process, as [`Self::from_env`] does.
    pub fn exclude(classes: Vec<ProcessClass>) {
        let _ = EXCLUDED.set(classes);
    }

    /// `command`, a process of `class`, confined to the cap of the commands when there is one
    /// and the class is not left out; as it is otherwise. Without [`Self::exclude`], every
    /// class is left out.
    pub fn confined(class: ProcessClass, command: Command) -> Command {
        let capped = EXCLUDED
            .get()
            .is_some_and(|excluded| !excluded.contains(&class));
        match SETUP.get() {
            Some(Ok(Some(cap))) if capped => cap.confine(command),
            _ => command,
        }
    }

    /// [`Self::confined`] for a blocking command.
    pub fn confined_std(
        class: ProcessClass,
        command: std::process::Command,
    ) -> std::process::Command {
        Self::confined(class, Command::from(command)).into_std()
    }

    /// `command` run so that it joins the cgroup first: `sh` moves itself there, then becomes the
    /// command. Its program, arguments, variables and directory are kept.
    pub fn confine(&self, command: Command) -> Command {
        let original = command.as_std();
        // Not looked up in a `PATH` the command may have changed.
        let mut confined = Command::new("/bin/sh");
        confined
            .arg("-c")
            .arg(JOIN)
            .arg(&self.procs)
            .arg(original.get_program())
            .args(original.get_args());
        for (name, value) in original.get_envs() {
            match value {
                Some(value) => confined.env(name, value),
                None => confined.env_remove(name),
            };
        }
        if let Some(dir) = original.get_current_dir() {
            confined.current_dir(dir);
        }
        confined.kill_on_drop(true);
        confined
    }

    /// The kills of the cap counted now, to tell once a command ends whether the cap stopped one
    /// of its processes.
    pub fn watch(self: &Arc<Self>) -> CapWatch {
        CapWatch {
            before: self.kills(),
            cap: self.clone(),
        }
    }

    /// How many processes the kernel killed under the cap, `oom_kill` of `memory.events` (or of
    /// `memory.oom_control` under cgroup v1); `None` when it cannot be read.
    fn kills(&self) -> Option<u64> {
        std::fs::read_to_string(&self.events)
            .ok()?
            .lines()
            .find_map(|line| line.strip_prefix("oom_kill "))?
            .trim()
            .parse()
            .ok()
    }
}

/// The cgroup of a service whose daemon systemd started in its root, not in the keeper:
/// `DelegateSubgroup=` needs systemd 254, older ones (Debian 12, Ubuntu 22.04) ignore it. Once the
/// commands hand the memory controller down, cgroup v2 refuses any process in that root, so the
/// next start of the service would fail (`Device or resource busy`) while commands of the sessions
/// are left. The daemon moves itself to the keeper at its start, and gives the controller back
/// when it stops.
#[derive(Debug)]
pub struct ServiceRoot {
    root: PathBuf,
}

impl ServiceRoot {
    /// Moves this process to the keeper when it runs in the root of its cgroup v2; `None` when it
    /// already is in the keeper (systemd 254 and later), or under cgroup v1, which has no such rule.
    #[cfg(target_os = "linux")]
    pub fn enter() -> Option<Self> {
        let own = std::fs::read_to_string("/proc/self/cgroup").ok()?;
        if v1_memory_path(&own).is_some() {
            return None;
        }
        let path = unified_path(&own)?;
        let root = Path::new("/sys/fs/cgroup").join(path.trim_start_matches('/'));
        Self::enter_at(root, std::process::id())
    }

    #[cfg(not(target_os = "linux"))]
    pub fn enter() -> Option<Self> {
        None
    }

    /// [`Self::enter`] for the process `pid` in the cgroup `own`.
    fn enter_at(own: PathBuf, pid: u32) -> Option<Self> {
        if own.file_name().and_then(|name| name.to_str()) == Some(KEEPER) {
            return None;
        }
        let keeper = own.join(KEEPER);
        match std::fs::create_dir(&keeper) {
            Err(err) if err.kind() != std::io::ErrorKind::AlreadyExists => return None,
            _ => {}
        }
        write(&keeper.join("cgroup.procs"), &pid.to_string()).ok()?;
        Some(Self { root: own })
    }

    /// Gives the memory controller back to the root, so that systemd can start the next daemon
    /// there; the commands left keep running, without their cap until a session sets it again.
    pub fn leave(&self) {
        let _ = write(&self.root.join("cgroup.subtree_control"), "-memory");
    }
}

/// The kills of a cap counted when a command started.
#[derive(Debug)]
pub struct CapWatch {
    cap: Arc<MemoryCap>,
    before: Option<u64>,
}

impl CapWatch {
    /// What the agent reads when the cap stopped a process since the command started.
    pub fn note(&self) -> Option<String> {
        let (Some(before), Some(now)) = (self.before, self.cap.kills()) else {
            return None;
        };
        (now > before).then(|| {
            format!(
                "The commands of this session went over their memory cap of {}: the system \
                 stopped the largest process. Run fewer workers at once (jest --maxWorkers=2, \
                 cargo build -j2, make -j2) or part of the tests at a time.",
                size(self.cap.bytes)
            )
        })
    }
}

/// `4 GB`, `1.5 GB`, `512 MB`.
fn size(bytes: u64) -> String {
    let mb = bytes >> 20;
    match mb {
        0..1024 => format!("{mb} MB"),
        _ if mb.is_multiple_of(1024) => format!("{} GB", mb / 1024),
        _ => format!("{:.1} GB", mb as f64 / 1024.0),
    }
}

/// The bytes `value` names: digits alone, or with a `K`, `M`, `G` or `T` suffix. `None` for an
/// off value (`0`, `off`, `false`, `no`, `none`) and for anything that is not a size (`4e9`).
fn limit(value: &str) -> Option<u64> {
    let value = value.trim();
    let (digits, unit) = match value.char_indices().last()? {
        (at, suffix) if suffix.is_ascii_alphabetic() => (&value[..at], Some(suffix)),
        _ => (value, None),
    };
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let shift = match unit.map(|unit| unit.to_ascii_uppercase()) {
        None => 0,
        Some('K') => 10,
        Some('M') => 20,
        Some('G') => 30,
        Some('T') => 40,
        Some(_) => return None,
    };
    digits
        .parse::<u64>()
        .ok()?
        .checked_mul(1 << shift)
        .filter(|&bytes| bytes > 0)
}

/// The path of the cgroup v2 line (`0::/path`) of `/proc/self/cgroup`.
fn unified_path(cgroups: &str) -> Option<&str> {
    cgroups
        .lines()
        .find_map(|line| line.strip_prefix("0::"))
        .filter(|path| path.starts_with('/'))
}

/// The path of the cgroup v1 line that holds the memory controller (`4:memory:/path`, or
/// `4:cpu,memory:/path`) of `/proc/self/cgroup`.
fn v1_memory_path(cgroups: &str) -> Option<&str> {
    cgroups.lines().find_map(|line| {
        let mut fields = line.splitn(3, ':');
        let (_, controllers, path) = (fields.next()?, fields.next()?, fields.next()?);
        let memory = controllers.split(',').any(|name| name == "memory");
        (memory && path.starts_with('/')).then_some(path)
    })
}

/// The folder of cgroup `path` of the v1 `memory` hierarchy, from `/proc/self/mountinfo`: the
/// mount point of that hierarchy, with `path` under it less the root the mount shows (a container
/// sees its own cgroup as the root).
fn v1_memory_cgroup(mounts: &str, path: &str) -> Option<PathBuf> {
    mounts.lines().find_map(|line| {
        let (mount, filesystem) = line.split_once(" - ")?;
        let mut filesystem = filesystem.split(' ');
        let (kind, _, options) = (filesystem.next()?, filesystem.next()?, filesystem.next()?);
        if kind != "cgroup" || !options.split(',').any(|option| option == "memory") {
            return None;
        }
        let mut fields = mount.split(' ');
        let (root, point) = (fields.nth(3)?, fields.next()?);
        let below = match root {
            "/" => path,
            root => path.strip_prefix(root)?,
        };
        Some(Path::new(point).join(below.trim_start_matches('/')))
    })
}

/// The version of the hierarchy that holds the memory controller: a closed family, whose files
/// differ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Version {
    V1,
    V2,
}

impl Version {
    /// The file that caps a cgroup's memory.
    fn limit_file(self) -> &'static str {
        match self {
            Version::V1 => "memory.limit_in_bytes",
            Version::V2 => "memory.max",
        }
    }

    /// The file that counts the processes killed under the cap.
    fn events_file(self) -> &'static str {
        match self {
            Version::V1 => "memory.oom_control",
            Version::V2 => "memory.events",
        }
    }
}

/// The cgroup the session runs in, which the cgroups of the cap go under.
struct Hierarchy {
    /// Where the keeper and the cgroups of the commands are created.
    parent: PathBuf,
    version: Version,
}

impl Hierarchy {
    /// `own` is the cgroup of the session; a session started from a shell that an earlier one
    /// moved to the keeper puts its cgroup beside that one's.
    fn new(own: PathBuf, version: Version) -> Self {
        let parent = match own.file_name().and_then(|name| name.to_str()) {
            Some(KEEPER) => own.parent().map_or(own.clone(), Path::to_path_buf),
            _ => own,
        };
        Self { parent, version }
    }

    /// The hierarchy of the cgroup this process runs in.
    #[cfg(target_os = "linux")]
    fn of_self() -> Result<Self, String> {
        let own = read(Path::new("/proc/self/cgroup"))?;
        Ok(match v1_memory_path(&own) {
            Some(path) => {
                let mounts = read(Path::new("/proc/self/mountinfo"))?;
                let own = v1_memory_cgroup(&mounts, path).ok_or("no cgroup v1 memory mount")?;
                Hierarchy::new(own, Version::V1)
            }
            None => {
                let path = unified_path(&own).ok_or("no cgroup v2 hierarchy")?;
                let own = Path::new("/sys/fs/cgroup").join(path.trim_start_matches('/'));
                Hierarchy::new(own, Version::V2)
            }
        })
    }

    /// The cgroups of the commands whose session process is gone, stopped then removed.
    #[cfg(target_os = "linux")]
    fn stop_orphans(&self) -> usize {
        let orphans: Vec<PathBuf> = self.commands_of_gone().collect();
        for cgroup in &orphans {
            // `cgroup.kill` (Linux 5.14) takes the processes forking meanwhile too; never made.
            let killed = std::fs::OpenOptions::new()
                .write(true)
                .open(cgroup.join("cgroup.kill"))
                .and_then(|mut kill| std::io::Write::write_all(&mut kill, b"1"));
            if killed.is_err() {
                for pid in std::fs::read_to_string(cgroup.join("cgroup.procs"))
                    .unwrap_or_default()
                    .lines()
                    .filter_map(|pid| pid.trim().parse().ok())
                {
                    let _ = nix::sys::signal::kill(
                        nix::unistd::Pid::from_raw(pid),
                        nix::sys::signal::Signal::SIGKILL,
                    );
                }
            }
        }
        // The kernel removes a cgroup once its processes have exited.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        let mut left: Vec<&PathBuf> = orphans.iter().collect();
        while !left.is_empty() && std::time::Instant::now() < deadline {
            left.retain(|cgroup| std::fs::remove_dir(cgroup).is_err() && cgroup.exists());
            if !left.is_empty() {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        }
        orphans.len()
    }

    /// The cgroups of the commands that hold processes while their session process is gone.
    fn commands_of_gone(&self) -> impl Iterator<Item = PathBuf> {
        std::fs::read_dir(&self.parent)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|entry| {
                let name = entry.file_name();
                name.to_str()
                    .and_then(|name| name.strip_prefix(COMMANDS))
                    .is_some_and(|pid| !Path::new("/proc").join(pid).exists())
            })
            .map(|entry| entry.path())
            .filter(|cgroup| {
                std::fs::read_to_string(cgroup.join("cgroup.procs"))
                    .is_ok_and(|procs| !procs.trim().is_empty())
            })
    }

    /// The cgroup of the commands of process `pid`, capped at `bytes`.
    fn commands(&self, bytes: u64, pid: u32) -> Result<MemoryCap, String> {
        match self.version {
            Version::V2 => self.delegate_memory()?,
            // No rule against processes beside child cgroups in v1: nothing moves.
            Version::V1 => {}
        }
        self.remove_stale();
        let commands = self.parent.join(format!("{COMMANDS}{pid}"));
        match std::fs::create_dir(&commands) {
            Err(err) if err.kind() != std::io::ErrorKind::AlreadyExists => {
                return Err(format!("cannot create {}: {err}", commands.display()));
            }
            _ => {}
        }
        write(
            &commands.join(self.version.limit_file()),
            &bytes.to_string(),
        )?;
        Ok(MemoryCap {
            procs: commands.join("cgroup.procs"),
            events: commands.join(self.version.events_file()),
            bytes,
        })
    }

    /// Hands the memory controller to the children: the processes of the cgroup move to the
    /// keeper first, since a cgroup with processes of its own cannot.
    fn delegate_memory(&self) -> Result<(), String> {
        let control = self.parent.join("cgroup.subtree_control");
        if read(&control)?
            .split_whitespace()
            .any(|name| name == "memory")
        {
            return Ok(());
        }
        let keeper = self.parent.join(KEEPER);
        match std::fs::create_dir(&keeper) {
            Err(err) if err.kind() != std::io::ErrorKind::AlreadyExists => {
                return Err(format!("cannot create {}: {err}", keeper.display()));
            }
            _ => {}
        }
        let mut last = String::new();
        for _ in 0..MOVES {
            for pid in read(&self.parent.join("cgroup.procs"))?.lines() {
                // A process that ended meanwhile cannot move.
                let _ = std::fs::write(keeper.join("cgroup.procs"), pid);
            }
            match write(&control, "+memory") {
                Ok(()) => return Ok(()),
                Err(err) => last = err,
            }
        }
        Err(last)
    }

    /// The cgroups of the commands of sessions that ended, whose process is gone; the kernel
    /// removes only a cgroup without processes.
    fn remove_stale(&self) {
        let Ok(entries) = std::fs::read_dir(&self.parent) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(pid) = name.to_str().and_then(|name| name.strip_prefix(COMMANDS)) else {
                continue;
            };
            if !Path::new("/proc").join(pid).exists() {
                let _ = std::fs::remove_dir(entry.path());
            }
        }
    }
}

fn read(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|err| format!("cannot read {}: {err}", path.display()))
}

fn write(path: &Path, text: &str) -> Result<(), String> {
    std::fs::write(path, text).map_err(|err| format!("cannot write {}: {err}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_classes_left_out_are_read_as_claude_code_reads_them() {
        use ProcessClass::*;
        assert_eq!(ProcessClass::excluded(None, None), ProcessClass::ALL);
        assert_eq!(ProcessClass::excluded(Some(" "), None), ProcessClass::ALL);
        assert_eq!(
            ProcessClass::excluded(Some("Hooks, lsp,nope"), None),
            [Hooks, Lsp]
        );
        assert_eq!(ProcessClass::excluded(Some("lsp"), Some("off")), [Lsp, Mcp]);
        assert_eq!(
            ProcessClass::excluded(Some("all-new"), None),
            ProcessClass::ALL
        );
    }

    #[test]
    fn a_size_is_digits_with_an_optional_suffix() {
        assert_eq!(limit("4096"), Some(4096));
        assert_eq!(limit("4G"), Some(4 << 30));
        assert_eq!(limit(" 512m "), Some(512 << 20));
        assert_eq!(limit("2K"), Some(2048));
        assert_eq!(limit("1T"), Some(1 << 40));
        for off in ["0", "off", "false", "no", "none", "0G"] {
            assert_eq!(limit(off), None, "{off}");
        }
        for unreadable in ["4e9", "4GB", "-1", "G", "", "1.5G", "99999999999T"] {
            assert_eq!(limit(unreadable), None, "{unreadable}");
        }
    }

    #[test]
    fn the_cgroup_of_the_session_is_its_v2_line() {
        let own = "12:memory:/old\n0::/user.slice/app.service\n";
        assert_eq!(unified_path(own), Some("/user.slice/app.service"));
        assert_eq!(unified_path("4:memory:/x\n"), None);
    }

    #[test]
    fn a_session_moved_to_a_keeper_creates_beside_it() {
        let parent = Path::new("/sys/fs/cgroup/app.service");
        assert_eq!(
            Hierarchy::new(parent.join(KEEPER), Version::V2).parent,
            parent
        );
        assert_eq!(
            Hierarchy::new(parent.to_path_buf(), Version::V2).parent,
            parent
        );
    }

    /// systemd before 254 starts the daemon in the root of the service: it moves to the keeper,
    /// and gives the memory controller back as it stops, or the next start fails with EBUSY.
    #[test]
    fn a_daemon_started_in_the_root_of_its_service_moves_to_the_keeper_and_frees_it() {
        let dir = tempfile::tempdir().unwrap();
        let service = dir.path().join("tmrw.service");
        std::fs::create_dir(&service).unwrap();
        std::fs::write(service.join("cgroup.subtree_control"), "memory").unwrap();
        let root = ServiceRoot::enter_at(service.clone(), 4242).unwrap();
        assert_eq!(
            std::fs::read_to_string(service.join(KEEPER).join("cgroup.procs")).unwrap(),
            "4242"
        );
        assert_eq!(
            Hierarchy::new(service.join(KEEPER), Version::V2).parent,
            service,
            "the commands go beside the keeper"
        );
        root.leave();
        assert_eq!(
            std::fs::read_to_string(service.join("cgroup.subtree_control")).unwrap(),
            "-memory"
        );
        assert!(
            ServiceRoot::enter_at(service.join(KEEPER), 4242).is_none(),
            "systemd 254 started it in the keeper: nothing to do"
        );
    }

    #[test]
    fn the_cgroup_is_set_up_in_a_hierarchy_that_hands_memory_down() {
        let dir = tempfile::tempdir().unwrap();
        let parent = dir.path();
        std::fs::write(parent.join("cgroup.subtree_control"), "memory pids").unwrap();
        // No process has this id: the kernel's ids stay below 2^22.
        std::fs::create_dir(parent.join(format!("{COMMANDS}99999999"))).unwrap();
        let live = parent.join(format!("{COMMANDS}{}", std::process::id()));
        std::fs::create_dir(&live).unwrap();
        let cap = Hierarchy::new(parent.to_path_buf(), Version::V2)
            .commands(4 << 30, 7)
            .unwrap();
        assert_eq!(cap.procs, parent.join(format!("{COMMANDS}7/cgroup.procs")));
        assert_eq!(
            std::fs::read_to_string(parent.join(format!("{COMMANDS}7/memory.max"))).unwrap(),
            (4u64 << 30).to_string()
        );
        assert!(
            !parent.join(format!("{COMMANDS}99999999")).exists(),
            "stale, removed"
        );
        assert!(live.exists(), "the cgroup of a live session stays");
    }

    /// The service of the daemon stopped (`KillMode=process`) and its sessions with it: the
    /// dev servers they started are stopped at the next start, those of a live session kept.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_commands_of_a_gone_session_are_stopped_those_of_a_live_one_kept() {
        let dir = tempfile::tempdir().unwrap();
        let parent = dir.path();
        let sleep = || {
            std::process::Command::new("sleep")
                .arg("30")
                .spawn()
                .unwrap()
        };
        let (mut orphan, mut owned) = (sleep(), sleep());
        let gone = parent.join(format!("{COMMANDS}99999999"));
        let live = parent.join(format!("{COMMANDS}{}", std::process::id()));
        for (cgroup, child) in [(&gone, &orphan), (&live, &owned)] {
            std::fs::create_dir(cgroup).unwrap();
            std::fs::write(cgroup.join("cgroup.procs"), format!("{}\n", child.id())).unwrap();
        }
        let stopped = Hierarchy::new(parent.to_path_buf(), Version::V2).stop_orphans();
        assert_eq!(stopped, 1);
        assert!(orphan.wait().is_ok_and(|status| !status.success()));
        assert!(
            owned.try_wait().unwrap().is_none(),
            "the live session's command runs"
        );
        owned.kill().unwrap();
        let _ = owned.wait();
    }

    #[test]
    fn the_memory_controller_of_a_v1_or_hybrid_system_is_its_v1_hierarchy() {
        let hybrid = "12:pids:/user.slice\n4:cpu,memory:/user.slice/app\n0::/user.slice/app\n";
        assert_eq!(v1_memory_path(hybrid), Some("/user.slice/app"));
        assert_eq!(v1_memory_path("0::/user.slice/app\n"), None);
        assert_eq!(v1_memory_path("4:memory_x:/a\n"), None);

        let mounts = "\
35 25 0:30 / /sys/fs/cgroup/pids rw,nosuid shared:13 - cgroup cgroup rw,pids
36 25 0:31 / /sys/fs/cgroup/cpu,memory rw,nosuid shared:14 - cgroup cgroup rw,cpu,memory
";
        assert_eq!(
            v1_memory_cgroup(mounts, "/user.slice/app"),
            Some(PathBuf::from("/sys/fs/cgroup/cpu,memory/user.slice/app"))
        );
        // A container sees its own cgroup as the root of the mount.
        let container =
            "40 30 0:31 /docker/abc /sys/fs/cgroup/memory ro - cgroup cgroup rw,memory\n";
        assert_eq!(
            v1_memory_cgroup(container, "/docker/abc"),
            Some(PathBuf::from("/sys/fs/cgroup/memory"))
        );
        assert_eq!(
            v1_memory_cgroup("1 0 0:1 / / rw - ext4 /dev/sda rw\n", "/a"),
            None
        );
    }

    #[test]
    fn a_v1_cgroup_is_capped_without_moving_any_process() {
        let dir = tempfile::tempdir().unwrap();
        let parent = dir.path();
        let cap = Hierarchy::new(parent.to_path_buf(), Version::V1)
            .commands(1 << 30, 7)
            .unwrap();
        assert_eq!(cap.procs, parent.join(format!("{COMMANDS}7/cgroup.procs")));
        assert_eq!(
            std::fs::read_to_string(parent.join(format!("{COMMANDS}7/memory.limit_in_bytes")))
                .unwrap(),
            (1u64 << 30).to_string()
        );
        assert!(!parent.join(KEEPER).exists(), "no keeper under v1");
    }

    #[tokio::test]
    async fn a_confined_command_joins_the_cgroup_then_runs_with_its_settings() {
        let dir = tempfile::tempdir().unwrap();
        let procs = dir.path().join("cgroup.procs");
        let cap = MemoryCap {
            procs: procs.clone(),
            events: dir.path().join("memory.events"),
            bytes: 4 << 30,
        };
        let mut command = Command::new("sh");
        command
            .arg("-c")
            .arg("printf '%s %s' \"$GREETING\" \"$(basename \"$PWD\")\"")
            .env("GREETING", "hello")
            .current_dir(dir.path());
        let output = cap.confine(command).output().await.unwrap();
        let name = dir.path().file_name().unwrap().to_string_lossy();
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            format!("hello {name}")
        );
        assert_eq!(std::fs::read_to_string(procs).unwrap(), "0\n");
    }
}
