//! The `bwrap` arguments that confine a command: a read-only view of the host, writable roots,
//! hidden or read-only carve-outs, and no network but the proxy relay.

use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use crate::protected::names_directory;
use crate::repository::Repository;
use crate::scope::FilesystemScope;

/// What the arguments need besides the scope.
pub(crate) struct Layout<'a> {
    /// Private directory holding the proxy socket and the helper.
    pub runtime: &'a Path,
    /// The helper executable, mounted at `runtime/helper`.
    pub helper: &'a Path,
}

/// Empty files `bwrap` creates on the host to mount over a protected path that does not exist
/// yet, and the empty directories made for a protected directory. Dropping them removes the ones
/// still empty, so that nothing is left in the project when the command ends, fails or is
/// cancelled.
#[derive(Default)]
pub(crate) struct Stubs {
    files: Vec<PathBuf>,
    /// The `info/exclude` of the repository as git reads it in the sandbox, removed with it.
    git_exclude: Option<tempfile::TempPath>,
    /// Where `files` are listed in the runtime folder, for [`sweep`] to remove them when the
    /// process dies before dropping them: `bwrap` dies with it, its stubs would stay.
    ledger: Option<PathBuf>,
}

impl Stubs {
    #[cfg(test)]
    pub fn as_slice(&self) -> &[PathBuf] {
        &self.files
    }

    /// Lists the stubs in `runtime`, the folder of this process's sandbox.
    fn record(&mut self, runtime: &Path) {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        if self.files.is_empty() {
            return;
        }
        let ledger = runtime.join(format!("{LEDGER}{}", NEXT.fetch_add(1, Ordering::Relaxed)));
        let listed = self
            .files
            .iter()
            .map(|file| file.as_os_str().as_encoded_bytes())
            .collect::<Vec<_>>()
            .join(&0);
        if std::fs::write(&ledger, listed).is_ok() {
            self.ledger = Some(ledger);
        }
    }

    fn remove(files: &[PathBuf]) {
        for stub in files {
            if is_empty_file(stub) {
                let _ = std::fs::remove_file(stub);
            } else if is_empty_dir(stub) {
                let _ = std::fs::remove_dir(stub);
            }
        }
    }
}

impl Drop for Stubs {
    fn drop(&mut self) {
        Self::remove(&self.files);
        if let Some(ledger) = &self.ledger {
            let _ = std::fs::remove_file(ledger);
        }
    }
}

/// The name of a list of stubs in a runtime folder, followed by a number.
const LEDGER: &str = "stubs-";
/// The file of a runtime folder that names the process of its sandbox.
pub(crate) const OWNER: &str = "pid";

/// How long a runtime folder may go without naming its process: the time its sandbox takes to
/// start. One older belongs to a sandbox that died first, or to a tmrw older than the `pid` file.
const UNNAMED_GRACE: Duration = Duration::from_secs(10 * 60);

/// Removes what the sandboxes of dead processes left in `temp`: the stubs their commands still
/// held, then their runtime folders (`tmrw-sandbox-*`). A folder whose owner still runs, that does
/// not name it yet, or that a live process uses (a socket, an open file, its working folder) is
/// left alone.
pub(crate) fn sweep(temp: &Path) -> usize {
    let used = used_paths();
    let now = SystemTime::now();
    let Ok(me) = std::fs::metadata("/proc/self").map(|meta| meta.uid()) else {
        return 0;
    };
    sweep_owned(temp, |owner, runtime| {
        let gone = match owner {
            Some(pid) => !Path::new("/proc").join(pid.to_string()).exists(),
            // Only a real folder of this user, never through a link.
            None => std::fs::symlink_metadata(runtime).is_ok_and(|meta| {
                meta.is_dir()
                    && meta.uid() == me
                    && meta
                        .modified()
                        .is_ok_and(|at| now.duration_since(at).unwrap_or_default() > UNNAMED_GRACE)
            }),
        };
        gone && !used.iter().any(|path| path.starts_with(runtime))
    })
}

/// [`sweep`] of the runtime folders that `gone` says have ended, given the process they name
/// (`None`: none is written); returns how many went.
pub(crate) fn sweep_owned(temp: &Path, gone: impl Fn(Option<u32>, &Path) -> bool) -> usize {
    let Ok(entries) = std::fs::read_dir(temp) else {
        return 0;
    };
    let mut removed = 0;
    for runtime in entries.flatten().map(|entry| entry.path()) {
        let named = runtime
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("tmrw-sandbox-"));
        if !named {
            continue;
        }
        let owner = std::fs::read_to_string(runtime.join(OWNER))
            .ok()
            .and_then(|pid| pid.trim().parse::<u32>().ok());
        if !gone(owner, &runtime) {
            continue;
        }
        for ledger in std::fs::read_dir(&runtime).into_iter().flatten().flatten() {
            let listed = ledger
                .file_name()
                .to_str()
                .is_some_and(|name| name.starts_with(LEDGER));
            if let Some(bytes) = listed.then(|| std::fs::read(ledger.path()).ok()).flatten() {
                let files = bytes
                    .split(|byte| *byte == 0)
                    .map(|path| PathBuf::from(OsStr::from_bytes(path)))
                    .collect::<Vec<_>>();
                Stubs::remove(&files);
            }
        }
        if std::fs::remove_dir_all(&runtime).is_ok() {
            removed += 1;
        }
    }
    removed
}

/// What the live processes of the machine use: the Unix sockets, then the working folder and the
/// open files of each process this user may read.
fn used_paths() -> Vec<PathBuf> {
    let mut used: Vec<PathBuf> = std::fs::read_to_string("/proc/net/unix")
        .unwrap_or_default()
        .lines()
        .skip(1)
        .filter_map(|line| line.split_whitespace().nth(7))
        .map(PathBuf::from)
        .collect();
    for process in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
        if !process
            .file_name()
            .to_string_lossy()
            .bytes()
            .all(|b| b.is_ascii_digit())
        {
            continue;
        }
        let process = process.path();
        used.extend(std::fs::read_link(process.join("cwd")));
        for fd in std::fs::read_dir(process.join("fd"))
            .into_iter()
            .flatten()
            .flatten()
        {
            used.extend(std::fs::read_link(fd.path()));
        }
    }
    used
}

/// Removes the stubs left at `paths` that no live command holds: empty files `bwrap` made
/// read-only, from a process that died before listing them in its runtime folder, or from a tmrw
/// older than these lists. The ledgers of the live runtime folders of `temp` name the stubs in use.
/// Returns how many went.
pub(crate) fn sweep_orphans<'a>(temp: &Path, paths: impl Iterator<Item = &'a PathBuf>) -> usize {
    let held = held_stubs(temp);
    let mut removed = 0;
    for path in paths {
        if is_bwrap_stub(path) && !held.contains(path) && std::fs::remove_file(path).is_ok() {
            removed += 1;
        }
    }
    removed
}

/// The stubs the ledgers of the runtime folders of live processes in `temp` list.
fn held_stubs(temp: &Path) -> Vec<PathBuf> {
    let mut held = Vec::new();
    for runtime in std::fs::read_dir(temp).into_iter().flatten().flatten() {
        let runtime = runtime.path();
        let live = std::fs::read_to_string(runtime.join(OWNER))
            .ok()
            .and_then(|pid| pid.trim().parse::<u32>().ok())
            .is_some_and(|pid| Path::new("/proc").join(pid.to_string()).exists());
        if !live {
            continue;
        }
        for ledger in std::fs::read_dir(&runtime).into_iter().flatten().flatten() {
            if !ledger.file_name().to_string_lossy().starts_with(LEDGER) {
                continue;
            }
            let bytes = std::fs::read(ledger.path()).unwrap_or_default();
            held.extend(
                bytes
                    .split(|byte| *byte == 0)
                    .map(|path| PathBuf::from(OsStr::from_bytes(path))),
            );
        }
    }
    held
}

pub(crate) struct Plan {
    pub args: Vec<OsString>,
    pub stubs: Stubs,
    /// The paths `/dev/null` is mounted over.
    nulled: Vec<PathBuf>,
}

impl Plan {
    pub fn build(scope: &FilesystemScope, layout: &Layout) -> Self {
        let mut plan = Self {
            args: Vec::new(),
            stubs: Stubs::default(),
            nulled: Vec::new(),
        };
        plan.isolate_namespaces();
        plan.mount_root(scope);
        if scope.isolated {
            let roots = writable_roots(scope);
            plan.mask_reads(scope);
            plan.bind_writable(&roots);
            plan.hide_reads_in_roots(scope, &roots);
            plan.protect_writes(scope, &roots);
            plan.exclude_from_git(scope, layout, &roots);
        }
        plan.mount_runtime(scope, layout);
        // Last, so that no writable bind brings a credential back.
        for (real, copy) in &scope.masked_files {
            plan.args
                .extend(["--ro-bind-try".into(), copy.into(), real.into()]);
        }
        plan.stubs.record(layout.runtime);
        plan
    }

    fn isolate_namespaces(&mut self) {
        self.args.extend(
            [
                "--die-with-parent",
                "--new-session",
                "--unshare-user",
                "--unshare-pid",
                "--unshare-ipc",
                "--unshare-net",
            ]
            .map(OsString::from),
        );
    }

    fn mount_root(&mut self, scope: &FilesystemScope) {
        let root = if scope.isolated {
            "--ro-bind"
        } else {
            "--bind"
        };
        self.args.extend([root.into(), "/".into(), "/".into()]);
        self.args
            .extend(["--dev", "/dev", "--proc", "/proc"].map(OsString::from));
    }

    fn mask_reads(&mut self, scope: &FilesystemScope) {
        for (path, hide) in read_masks(scope) {
            match hide {
                true => self.hide(&path),
                false => self.bind("--ro-bind-try", &path),
            }
        }
    }

    fn bind_writable(&mut self, roots: &[PathBuf]) {
        for path in roots {
            self.bind("--bind-try", path);
        }
    }

    /// A read-denied path inside a writable root: the bind of the root brought it back.
    fn hide_reads_in_roots(&mut self, scope: &FilesystemScope, roots: &[PathBuf]) {
        for path in existing(&scope.deny_read) {
            if roots
                .iter()
                .any(|root| path.starts_with(root) && path != *root)
            {
                self.hide(&path);
            }
        }
    }

    fn protect_writes(&mut self, scope: &FilesystemScope, roots: &[PathBuf]) {
        let denied: Vec<&PathBuf> = scope
            .deny_write
            .iter()
            .chain(scope.protected.iter())
            .collect();
        for &path in &denied {
            if !roots.iter().any(|root| path.starts_with(root)) {
                continue;
            }
            match path.canonicalize().ok() {
                // A directory a session reads (`.claude/settings.local.json`) stays one: the file
                // a tmrw older than its masks left in its place gives way to an empty directory.
                Some(real)
                    if names_directory(&real)
                        && is_bwrap_stub(&real)
                        && std::fs::remove_file(&real).is_ok()
                        && std::fs::create_dir(&real).is_ok() =>
                {
                    self.empty_read_only(real);
                }
                // An empty file may be the stub of a concurrent command, removed when it ends:
                // `/dev/null` is mounted over it rather than binding a source that may vanish.
                // Left by a command that is gone, it is this one's to remove as well.
                Some(real) if is_empty_file(&real) => {
                    if is_bwrap_stub(&real) {
                        self.stubs.files.push(real.clone());
                    }
                    self.null_over(real);
                }
                Some(real) => self.bind("--ro-bind-try", &real),
                // Mounting `/dev/null` there keeps a command from creating the path. The
                // directory it lives in must exist, or `bwrap` would create that one too.
                // Under a read-only directory, a missing path is protected already, and `bwrap`
                // could not create its mount point there.
                None if Self::under_read_only(path, &denied, roots) => {}
                // A missing directory is masked by an empty read-only one, never by a file.
                None if names_directory(path) && path.parent().is_some_and(Path::is_dir) => {
                    match std::fs::create_dir(path) {
                        Ok(()) => self.empty_read_only(path.clone()),
                        Err(_) => self.bind("--ro-bind-try", path),
                    }
                }
                None if path.parent().is_some_and(Path::is_dir) => {
                    self.null_over(path.clone());
                    self.stubs.files.push(path.clone());
                }
                None => {}
            }
        }
        // Last, over the read-only `.tmrw`: what the engine's workflow writes there.
        for path in existing(&scope.protected.engine_outputs()) {
            if roots.iter().any(|root| path.starts_with(root)) {
                self.bind("--bind-try", &path);
            }
        }
    }

    /// Whether a directory of `denied` holds `path` with no writable root between them.
    fn under_read_only(path: &Path, denied: &[&PathBuf], roots: &[PathBuf]) -> bool {
        denied.iter().any(|dir| {
            path != dir.as_path()
                && path.starts_with(dir)
                && dir.is_dir()
                && !roots
                    .iter()
                    .any(|root| root.starts_with(dir) && path.starts_with(root))
        })
    }

    fn mount_runtime(&mut self, scope: &FilesystemScope, layout: &Layout) {
        // The runtime directory is read-only: connecting to the socket needs no write access.
        self.bind("--ro-bind-try", layout.runtime);
        self.args.extend([
            "--ro-bind".into(),
            layout.helper.into(),
            layout.runtime.join("helper").into(),
            "--chdir".into(),
            scope.cwd.clone().into(),
        ]);
    }

    /// Binds a host path onto itself. `flag` is a `-try` variant: a path removed since the plan
    /// was built is skipped by `bwrap` instead of failing the command.
    fn bind(&mut self, flag: &str, path: &Path) {
        self.args.extend([flag.into(), path.into(), path.into()]);
    }

    fn hide(&mut self, path: &Path) {
        match path.is_dir() {
            true => self.args.extend(["--tmpfs".into(), path.into()]),
            false => self.null_over(path.to_path_buf()),
        }
    }

    /// An empty read-only directory at `path`, an empty directory on the host that goes with the
    /// command if it is still empty then.
    fn empty_read_only(&mut self, path: PathBuf) {
        self.args.extend([
            "--tmpfs".into(),
            path.clone().into(),
            "--remount-ro".into(),
            path.clone().into(),
        ]);
        self.stubs.files.push(path);
    }

    fn null_over(&mut self, path: PathBuf) {
        self.args
            .extend(["--ro-bind".into(), "/dev/null".into(), path.clone().into()]);
        self.nulled.push(path);
    }

    /// Git in the sandbox lists the paths `/dev/null` is mounted over as untracked files (their
    /// mount points are files on the host), and `git add -A` fails on them: "can only add
    /// regular files". The `info/exclude` of the repository is replaced, in the sandbox only, by
    /// a copy that excludes them, so that no project has to ignore them.
    fn exclude_from_git(&mut self, scope: &FilesystemScope, layout: &Layout, roots: &[PathBuf]) {
        let Some(repository) = Repository::holding(&scope.cwd) else {
            return;
        };
        let patterns = self
            .nulled
            .iter()
            .filter_map(|path| real_parent(path))
            .filter_map(|path| {
                let inside = path.strip_prefix(repository.top()).ok()?;
                Some(format!("/{}\n", glob_escape(&inside.to_string_lossy())))
            })
            .collect::<String>();
        if patterns.is_empty() {
            return;
        }
        let exclude = repository.common().join("info").join("exclude");
        let current = std::fs::read_to_string(&exclude).ok();
        // A missing file needs a mount point, which `bwrap` can only create in a writable root.
        let creatable = exclude.parent().is_some_and(Path::is_dir)
            && roots.iter().any(|root| exclude.starts_with(root));
        if current.is_none() && !creatable {
            return;
        }
        let mut text = current.clone().unwrap_or_default();
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str("# Mounted over by the sandbox of tmrw\n");
        text.push_str(&patterns);
        let Ok(copy) = tempfile::Builder::new()
            .prefix("git-exclude-")
            .tempfile_in(layout.runtime)
        else {
            return;
        };
        if std::fs::write(copy.path(), text).is_err() {
            return;
        }
        if current.is_none() {
            self.stubs.files.push(exclude.clone());
        }
        let copy = copy.into_temp_path();
        self.args.extend([
            "--ro-bind".into(),
            copy.to_path_buf().into(),
            exclude.into(),
        ]);
        self.stubs.git_exclude = Some(copy);
    }
}

/// The working directory, the directories added to the session, the temporary directories and
/// `allowWrite`, as existing real paths.
fn writable_roots(scope: &FilesystemScope) -> Vec<PathBuf> {
    // A relative `TMPDIR` would not name the same directory in the sandbox.
    let temporary = [
        scope.slash_tmp.then_some(PathBuf::from("/tmp")),
        std::env::var_os("TMPDIR")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute() && scope.tmpdir),
    ];
    let mut roots = Vec::<PathBuf>::new();
    let temporary = temporary.into_iter().flatten().filter(|_| scope.temporary);
    let candidates = [scope.cwd.clone()]
        .into_iter()
        .filter(|_| scope.cwd_writable)
        .chain(scope.write_roots.iter().cloned())
        .chain(scope.allow_write.iter().cloned())
        .chain(temporary);
    for path in candidates {
        if let Ok(real) = path.canonicalize()
            && real.is_dir()
            && !roots.contains(&real)
        {
            roots.push(real);
        }
    }
    roots
}

/// `denyRead` and `allowRead` entries, narrowest last, so that the narrower rule wins. `true`
/// hides the path. An allow is ordered before a deny of the same depth: the deny holds.
fn read_masks(scope: &FilesystemScope) -> Vec<(PathBuf, bool)> {
    let mut masks = existing(&scope.deny_read)
        .into_iter()
        .map(|path| (path, true))
        .chain(
            existing(&scope.allow_read)
                .into_iter()
                .map(|path| (path, false)),
        )
        .collect::<Vec<_>>();
    masks.sort_by_key(|(path, hide)| (path.components().count(), *hide));
    masks
}

/// `path` with the symlinks of its directory resolved: it may not exist itself.
fn real_parent(path: &Path) -> Option<PathBuf> {
    Some(path.parent()?.canonicalize().ok()?.join(path.file_name()?))
}

/// `name` as a gitignore pattern that matches it alone.
fn glob_escape(name: &str) -> String {
    let mut escaped = String::with_capacity(name.len());
    for c in name.chars() {
        if matches!(c, '*' | '?' | '[' | '\\') {
            escaped.push('\\');
        }
        escaped.push(c);
    }
    escaped
}

fn is_empty_file(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|meta| meta.is_file() && meta.len() == 0)
}

fn is_empty_dir(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|meta| meta.is_dir())
        && std::fs::read_dir(path).is_ok_and(|mut entries| entries.next().is_none())
}

/// Whether `path` is a mount point `bwrap` made: an empty file nobody may write (mode 0444).
fn is_bwrap_stub(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    is_empty_file(path)
        && std::fs::symlink_metadata(path).is_ok_and(|meta| meta.permissions().mode() & 0o222 == 0)
}

fn existing(paths: &[PathBuf]) -> Vec<PathBuf> {
    paths
        .iter()
        .filter_map(|path| path.canonicalize().ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protected::ProtectedPaths;

    #[test]
    fn the_proofs_of_the_engine_stay_writable_under_a_read_only_tmrw() {
        let cwd = tempfile::tempdir().unwrap();
        let cwd_path = cwd.path().canonicalize().unwrap();
        std::fs::create_dir_all(cwd_path.join(".tmrw/proofs/ab12/7")).unwrap();
        let mut scope = FilesystemScope::new(cwd_path.clone()).unwrap();
        scope.protected = ProtectedPaths::for_project(&cwd_path, None, None).unwrap();
        let runtime = tempfile::tempdir().unwrap();
        let layout = Layout {
            runtime: runtime.path(),
            helper: Path::new("/usr/bin/true"),
        };
        let args = Plan::build(&scope, &layout)
            .args
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        let at = |sequence: &[&str]| args.windows(sequence.len()).position(|w| w == sequence);
        let state = cwd_path.join(".tmrw").to_string_lossy().into_owned();
        let proofs = cwd_path.join(".tmrw/proofs").to_string_lossy().into_owned();
        let read_only = at(&["--ro-bind-try", &state, &state]).expect("`.tmrw` is protected");
        let writable = at(&["--bind-try", &proofs, &proofs]).expect("its proofs are not");
        assert!(read_only < writable, "{args:?}");
    }

    #[test]
    fn mounts_make_the_root_read_only_and_bind_the_writable_roots() {
        let cwd = tempfile::tempdir().unwrap();
        let cwd_path = cwd.path().canonicalize().unwrap();
        std::fs::write(cwd_path.join(".env"), "").unwrap();
        let mut scope = FilesystemScope::new(cwd_path.clone()).unwrap();
        scope.protected =
            ProtectedPaths::only(vec![cwd_path.join(".env"), cwd_path.join(".claude")]);
        let runtime = tempfile::tempdir().unwrap();
        let layout = Layout {
            runtime: runtime.path(),
            helper: Path::new("/usr/bin/true"),
        };
        let plan = Plan::build(&scope, &layout);
        let args = plan
            .args
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        let has = |sequence: &[&str]| args.windows(sequence.len()).any(|w| w == sequence);
        let path = cwd_path.to_string_lossy();
        assert!(has(&["--ro-bind", "/", "/"]));
        assert!(has(&["--unshare-net"]));
        assert!(has(&["--bind-try", &path, &path]));
        assert!(has(&["--ro-bind", "/dev/null", &format!("{path}/.env")]));
        // `.claude` does not exist: an empty read-only directory keeps a command from creating it.
        let claude = format!("{path}/.claude");
        assert!(has(&["--tmpfs", &claude, "--remount-ro", &claude]));
        assert_eq!(plan.stubs.as_slice(), [cwd_path.join(".claude")]);
        // The protected paths come after the bind of the working directory.
        let bind_at = args.iter().position(|arg| arg == "--bind-try").unwrap();
        let env_at = args
            .iter()
            .position(|arg| *arg == format!("{path}/.env"))
            .unwrap();
        assert!(bind_at < env_at);

        drop(plan);
        assert!(!cwd_path.join(".claude").exists());

        scope.isolated = false;
        let plan = Plan::build(&scope, &layout);
        assert!(plan.args.iter().any(|arg| arg == "--bind"));
        assert!(plan.stubs.as_slice().is_empty());
    }

    #[test]
    fn a_session_reads_its_claude_settings_while_a_mask_is_posed() {
        use std::os::unix::fs::PermissionsExt;
        let cwd = tempfile::tempdir().unwrap();
        let cwd_path = cwd.path().canonicalize().unwrap();
        let claude = cwd_path.join(".claude");
        let settings = claude.join("settings.local.json");
        let mut scope = FilesystemScope::new(cwd_path.clone()).unwrap();
        scope.protected = ProtectedPaths::only(vec![claude.clone(), cwd_path.join(".bashrc")]);
        let runtime = tempfile::tempdir().unwrap();
        let layout = Layout {
            runtime: runtime.path(),
            helper: Path::new("/usr/bin/true"),
        };
        // A command runs, masking the missing `.claude`: a session writes and reads its settings.
        let plan = Plan::build(&scope, &layout);
        assert!(claude.is_dir(), "the mask of a directory is a directory");
        std::fs::write(&settings, "{}").unwrap();
        assert_eq!(std::fs::read_to_string(&settings).unwrap(), "{}");
        drop(plan);
        assert!(settings.exists(), "what a session wrote stays");
        assert!(
            !cwd_path.join(".bashrc").exists(),
            "nothing is left in the project"
        );

        // The empty read-only file an older tmrw left in its place gives way to a directory.
        std::fs::remove_dir_all(&claude).unwrap();
        std::fs::write(&claude, "").unwrap();
        std::fs::set_permissions(&claude, std::fs::Permissions::from_mode(0o444)).unwrap();
        let plan = Plan::build(&scope, &layout);
        std::fs::write(&settings, "{}").unwrap();
        assert_eq!(std::fs::read_to_string(&settings).unwrap(), "{}");
        drop(plan);
        assert!(settings.exists());
    }

    #[test]
    fn a_stub_left_by_a_concurrent_command_is_never_a_bind_source() {
        let cwd = tempfile::tempdir().unwrap();
        let cwd_path = cwd.path().canonicalize().unwrap();
        std::fs::write(cwd_path.join(".claude"), "").unwrap();
        let mut scope = FilesystemScope::new(cwd_path.clone()).unwrap();
        scope.protected = ProtectedPaths::only(vec![cwd_path.join(".claude")]);
        let runtime = tempfile::tempdir().unwrap();
        let layout = Layout {
            runtime: runtime.path(),
            helper: Path::new("/usr/bin/true"),
        };
        let plan = Plan::build(&scope, &layout);
        assert!(
            plan.stubs.as_slice().is_empty(),
            "the stub is not ours to remove"
        );
        let args = plan
            .args
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        let claude = format!("{}/.claude", cwd_path.display());
        assert!(
            args.windows(3)
                .any(|w| w == ["--ro-bind", "/dev/null", claude.as_str()])
        );
        assert!(
            !args
                .windows(2)
                .any(|w| w[0].ends_with("bind-try") && w[1] == claude)
        );
        // Every other source is skipped by `bwrap` if it disappears.
        assert!(!args.windows(2).any(|w| w[0] == "--bind"));
    }

    #[test]
    fn git_in_the_sandbox_excludes_the_paths_mounted_over() {
        let cwd = tempfile::tempdir().unwrap();
        let cwd_path = cwd.path().canonicalize().unwrap();
        std::fs::create_dir_all(cwd_path.join(".git/info")).unwrap();
        std::fs::write(cwd_path.join(".git/info/exclude"), "target").unwrap();
        let mut scope = FilesystemScope::new(cwd_path.clone()).unwrap();
        scope.protected = ProtectedPaths::only(vec![cwd_path.join(".bashrc")]);
        let runtime = tempfile::tempdir().unwrap();
        let layout = Layout {
            runtime: runtime.path(),
            helper: Path::new("/usr/bin/true"),
        };
        let plan = Plan::build(&scope, &layout);
        let exclude = cwd_path.join(".git/info/exclude");
        let at = plan
            .args
            .iter()
            .position(|arg| *arg == *exclude.as_os_str())
            .expect("info/exclude is mounted over");
        let copy = PathBuf::from(&plan.args[at - 1]);
        assert!(copy.starts_with(runtime.path()));
        let text = std::fs::read_to_string(&copy).unwrap();
        assert!(text.starts_with("target\n"), "{text}");
        assert!(text.lines().any(|line| line == "/.bashrc"), "{text}");
        // The project's own file is left as it was, and the copy goes with the command.
        assert_eq!(std::fs::read_to_string(&exclude).unwrap(), "target");
        drop(plan);
        assert!(!copy.exists());
    }

    #[test]
    fn dropping_the_stubs_removes_the_empty_files_only() {
        let dir = tempfile::tempdir().unwrap();
        let (empty, written) = (dir.path().join("empty"), dir.path().join("written"));
        std::fs::write(&empty, "").unwrap();
        std::fs::write(&written, "data").unwrap();
        drop(Stubs {
            files: vec![empty.clone(), written.clone(), dir.path().join("missing")],
            git_exclude: None,
            ledger: None,
        });
        assert!(!empty.exists());
        assert!(written.exists());
    }

    #[test]
    fn the_stubs_of_a_dead_process_go_with_its_runtime_folder() {
        let temp = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        let (stub, written) = (project.path().join(".bashrc"), project.path().join(".env"));
        std::fs::write(&stub, "").unwrap();
        std::fs::write(&written, "data").unwrap();
        let folder = |name: &str, owner: &str| {
            let runtime = temp.path().join(name);
            std::fs::create_dir(&runtime).unwrap();
            std::fs::write(runtime.join(OWNER), owner).unwrap();
            let mut stubs = Stubs {
                files: vec![stub.clone(), written.clone()],
                git_exclude: None,
                ledger: None,
            };
            stubs.record(&runtime);
            // The process died: its stubs were never dropped.
            stubs.ledger = None;
            stubs.files.clear();
            runtime
        };
        // No process has this pid: above `pid_max`.
        let dead = folder("tmrw-sandbox-dead", "4194305");
        let live = folder("tmrw-sandbox-live", &std::process::id().to_string());
        sweep(temp.path());
        assert!(!dead.exists());
        assert!(live.exists(), "a running process keeps its folder");
        assert!(!stub.exists());
        assert!(written.exists(), "a file with content is never removed");
    }

    #[test]
    fn a_folder_that_names_no_process_goes_once_nothing_uses_it() {
        let temp = tempfile::tempdir().unwrap();
        let hour_ago = SystemTime::now() - Duration::from_secs(3600);
        let folder = |name: &str| {
            let runtime = temp.path().join(name);
            std::fs::create_dir(&runtime).unwrap();
            std::fs::write(runtime.join("helper"), b"").unwrap();
            runtime
        };
        let old = folder("tmrw-sandbox-old");
        let fresh = folder("tmrw-sandbox-fresh");
        let held = folder("tmrw-sandbox-held");
        // A live command still has a file of it open.
        let _open = std::fs::File::open(held.join("helper")).unwrap();
        let other = temp.path().join("tmrw-e2e-old");
        std::fs::create_dir(&other).unwrap();
        for dir in [&old, &held, &other] {
            std::fs::File::open(dir)
                .unwrap()
                .set_modified(hour_ago)
                .unwrap();
        }
        assert_eq!(sweep(temp.path()), 1);
        assert!(!old.exists());
        assert!(
            fresh.exists(),
            "a sandbox starting has not named its process yet"
        );
        assert!(held.exists(), "a folder a live process uses stays");
        assert!(other.exists(), "only the folders of the sandbox");
    }

    #[test]
    fn the_stubs_nothing_holds_go_those_a_live_command_holds_stay() {
        use std::os::unix::fs::PermissionsExt;
        let temp = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        let stub = |name: &str| {
            let path = project.path().join(name);
            std::fs::write(&path, "").unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o444)).unwrap();
            path
        };
        // Left on notes-cli by a tmrw that listed no stub.
        let (orphan, held) = (stub(".bashrc"), stub(".claude"));
        let (mine, written) = (project.path().join(".idea"), project.path().join(".env"));
        std::fs::write(&mine, "").unwrap();
        std::fs::write(&written, "KEY=1").unwrap();
        std::fs::set_permissions(&written, std::fs::Permissions::from_mode(0o444)).unwrap();
        let runtime = temp.path().join("tmrw-sandbox-live");
        std::fs::create_dir(&runtime).unwrap();
        std::fs::write(runtime.join(OWNER), std::process::id().to_string()).unwrap();
        let mut live = Stubs {
            files: vec![held.clone()],
            git_exclude: None,
            ledger: None,
        };
        live.record(&runtime);
        let paths = [orphan.clone(), held.clone(), mine.clone(), written.clone()];
        assert_eq!(sweep_orphans(temp.path(), paths.iter()), 1);
        assert!(!orphan.exists());
        assert!(held.exists(), "a live command still mounts over it");
        assert!(
            mine.exists(),
            "an empty file someone can write is not a stub"
        );
        assert!(written.exists());
    }

    #[test]
    fn a_session_in_a_worktree_writes_there_and_in_the_git_directory_only() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().canonicalize().unwrap();
        let worktree = repo.join(".claude/worktrees/w");
        std::fs::create_dir_all(repo.join(".git/hooks")).unwrap();
        std::fs::write(repo.join(".git/config"), "").unwrap();
        std::fs::create_dir_all(&worktree).unwrap();
        std::fs::write(worktree.join(".env"), "").unwrap();
        let scope = FilesystemScope::new(repo.clone())
            .unwrap()
            .in_worktree(&crate::Worktree::new(&worktree, &repo.join(".git")).unwrap());
        let runtime = tempfile::tempdir().unwrap();
        let layout = Layout {
            runtime: runtime.path(),
            helper: Path::new("/usr/bin/true"),
        };
        let args = Plan::build(&scope, &layout)
            .args
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        let has = |sequence: &[&str]| args.windows(sequence.len()).any(|w| w == sequence);
        let at = |path: PathBuf| path.to_string_lossy().into_owned();
        let (repo_s, tree, git) = (
            at(repo.clone()),
            at(worktree.clone()),
            at(repo.join(".git")),
        );

        assert!(has(&["--bind-try", &tree, &tree]));
        assert!(has(&["--bind-try", &git, &git]));
        assert!(
            !has(&["--bind-try", &repo_s, &repo_s]),
            "the launch directory"
        );
        let hooks = at(repo.join(".git/hooks"));
        assert!(has(&["--ro-bind-try", &hooks, &hooks]));
        let env = at(worktree.join(".env"));
        assert!(has(&["--ro-bind", "/dev/null", &env]));
        assert!(has(&["--chdir", &tree]));
    }
}
