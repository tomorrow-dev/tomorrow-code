use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use tmrw_hooks::{Fire, HookEvent, Hooks};

use crate::git::{git, repository};
use crate::overlap::{Overlap, Overlaps};
use crate::pool::{self, Slot};
use crate::settings::{BaseRef, WorktreeSettings};

/// Where the worktrees were made before they left the project, under the root of the repository:
/// only read now, to recognise and move them.
pub const WORKTREES: &str = ".tmrw/worktrees";

/// Where the worktrees of the repository at `root` live, out of it so that the tools of the
/// project never walk into them: `<data of tmrw>/worktrees/<name>-<hash of the path>`. A
/// repository in the temporary folder (a throwaway clone, a test's) keeps them there too, under
/// `<tmp>/tmrw-data`, so that it never leaves folders in tmrw's data. In the project only when
/// tmrw has no data folder.
pub fn home(root: &Path) -> PathBuf {
    if let Some(temporary) = temporary_data(root) {
        return home_in(&temporary, root);
    }
    match tmrw_config::Dirs::from_env() {
        Ok(dirs) => home_in(dirs.data(), root),
        Err(_) => root.join(WORKTREES),
    }
}

/// `<tmp>/tmrw-data` when `root` lies in the temporary folder of the machine.
fn temporary_data(root: &Path) -> Option<PathBuf> {
    let temporary = std::env::temp_dir();
    let temporary = std::fs::canonicalize(&temporary).unwrap_or(temporary);
    let root = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    (root.starts_with(&temporary) && root != temporary).then(|| temporary.join("tmrw-data"))
}

/// [`home`] under the data folder `data`.
pub fn home_in(data: &Path, root: &Path) -> PathBuf {
    let root = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let hash = root
        .as_os_str()
        .as_encoded_bytes()
        .iter()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
        });
    let name = root
        .file_name()
        .map_or_else(|| "root".into(), |name| name.to_string_lossy());
    data.join("worktrees")
        .join(format!("{name}-{:08x}", hash & 0xffff_ffff))
}

/// Moves the worktrees still under `<root>/.tmrw/worktrees/` to [`home`], with `git worktree
/// move`, which keeps their branch and every commit. Returns each move, old path then new; one git
/// refuses stays where it is.
pub async fn migrate(root: &Path) -> Vec<(PathBuf, PathBuf)> {
    migrate_to(root, &home(root)).await
}

/// [`migrate`] into the folder `home`.
pub async fn migrate_to(root: &Path, home: &Path) -> Vec<(PathBuf, PathBuf)> {
    let old = root.join(WORKTREES);
    if !old.is_dir() {
        return Vec::new();
    }
    let Ok(list) = git(root, &["worktree", "list", "--porcelain"]).await else {
        return Vec::new();
    };
    let mut moved = Vec::new();
    for path in list
        .lines()
        .filter_map(|line| line.strip_prefix("worktree "))
    {
        let path = PathBuf::from(path);
        let Ok(name) = path.strip_prefix(&old) else {
            continue;
        };
        let target = home.join(name);
        if target.exists() {
            tracing::warn!("{} stays: {} exists", path.display(), target.display());
            continue;
        }
        if let Some(parent) = target.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let (from, to) = (path.to_string_lossy(), target.to_string_lossy());
        match git(root, &["worktree", "move", &from, &to]).await {
            Ok(_) => moved.push((path, target)),
            Err(error) => tracing::warn!("{} stays: {error}", path.display()),
        }
    }
    let _ = std::fs::remove_dir(&old);
    moved
}

/// Removes, under `<data>/worktrees`, the worktrees whose repository is gone (a project deleted,
/// a folder erased by hand): nothing can reach their branch any more. Then the folders of
/// repositories left empty. Returns what was removed.
pub fn prune_orphans(data: &Path) -> Vec<PathBuf> {
    let Ok(homes) = std::fs::read_dir(data.join("worktrees")) else {
        return Vec::new();
    };
    let mut removed = Vec::new();
    for home in homes.flatten().map(|entry| entry.path()) {
        for tree in std::fs::read_dir(&home).into_iter().flatten().flatten() {
            let tree = tree.path();
            if repository_gone(&tree) && std::fs::remove_dir_all(&tree).is_ok() {
                removed.push(tree);
            }
        }
        // Fails while anything is left in it, a worktree being made included.
        if std::fs::remove_dir(&home).is_ok() {
            removed.push(home);
        }
    }
    removed
}

/// Whether `tree` is a linked worktree whose repository no longer exists: its `.git` file names
/// `<common dir>/worktrees/<name>`, and the common dir is gone.
fn repository_gone(tree: &Path) -> bool {
    let Ok(pointer) = std::fs::read_to_string(tree.join(".git")) else {
        return false;
    };
    let Some(admin) = pointer.trim().strip_prefix("gitdir: ").map(PathBuf::from) else {
        return false;
    };
    admin
        .parent()
        .and_then(Path::parent)
        .is_some_and(|common| admin.is_absolute() && !common.exists())
}

/// Where `path`, under a worktree that was in `<project>/.tmrw/worktrees/`, is now: the same place
/// in [`home`]; `None` when `path` is not under such a worktree.
pub fn relocated(path: &Path) -> Option<PathBuf> {
    let parts: Vec<_> = path.components().collect();
    let at = parts
        .windows(2)
        .position(|pair| pair[0].as_os_str() == ".tmrw" && pair[1].as_os_str() == "worktrees")?;
    let root: PathBuf = parts[..at].iter().collect();
    let rest: PathBuf = parts.get(at + 2..)?.iter().collect();
    (!rest.as_os_str().is_empty()).then(|| home(&root).join(rest))
}

/// What a worktree is asked for.
pub struct Request<'a> {
    /// Who works in it: a session id or a subagent id. Overlaps are told to owners.
    pub owner: &'a str,
    /// The session the hooks see.
    pub session: &'a str,
    /// The directory the session was launched in: the repository root must lie in it.
    pub launch: &'a Path,
    /// The name under [`home`], and what a `WorktreeCreate` hook receives.
    pub name: &'a str,
    pub branch: &'a str,
    /// What the error messages call it: `worktree`, `agent worktree`.
    pub what: &'a str,
    /// May take a place of the warm pool: only for the worktrees nobody names.
    pub pooled: bool,
}

/// A worktree that was made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Made {
    pub path: PathBuf,
    /// The root of the main checkout; the launch directory for a worktree a hook made.
    pub root: PathBuf,
    /// `None` when a hook made it out of any git repository.
    pub git_dir: Option<PathBuf>,
    pub branch: Option<String>,
    /// The commit it was made from, to count what was done in it.
    pub base: Option<String>,
    /// It was a hook that made it.
    pub hooked: bool,
}

struct Inner {
    hooks: Hooks,
    settings: WorktreeSettings,
    pool: AtomicUsize,
    overlaps: Overlaps,
}

/// The one service that makes and removes worktrees. Cheap to clone.
#[derive(Clone)]
pub struct Worktrees(Arc<Inner>);

impl Worktrees {
    pub fn new(hooks: Hooks, settings: WorktreeSettings) -> Self {
        let pool = AtomicUsize::new(settings.pool.unwrap_or(0));
        Self(Arc::new(Inner {
            hooks,
            settings,
            pool,
            overlaps: Overlaps::default(),
        }))
    }

    /// `worktree.tomorrowSource`: isolated subagents may get a Tomorrow Source workspace.
    pub fn tomorrow_source(&self) -> bool {
        self.0.settings.tomorrow_source
    }

    /// The size of the warm pool when `worktree.pool` says `auto`: the engine's concurrency cap.
    pub fn auto_pool(&self, size: usize) {
        if self.0.settings.pool.is_none() {
            self.0.pool.store(size, Ordering::Relaxed);
        }
    }

    /// The pool is off when a `WorktreeCreate` hook makes the worktrees, as in Claude Code.
    fn pool_size(&self) -> usize {
        match self.0.hooks.listens(HookEvent::WorktreeCreate) {
            true => 0,
            false => self.0.pool.load(Ordering::Relaxed),
        }
    }

    /// Makes a worktree: by the `WorktreeCreate` hooks when the settings have some, else by git
    /// in [`home`]`/<name>`, on a new branch from `worktree.baseRef`.
    ///
    /// # Errors
    /// Why it cannot be made, as Claude Code words it.
    pub async fn create(&self, request: Request<'_>) -> Result<Made, String> {
        let what = request.what;
        let made = if self.0.hooks.listens(HookEvent::WorktreeCreate) {
            self.by_hook(&request).await
        } else {
            self.by_git(&request).await
        }
        .map_err(|error| format!("Cannot create {what}: {error}"))?;
        if let Some(base) = &made.base {
            self.0
                .overlaps
                .add(&made.path, request.owner, &made.root, base);
        }
        Ok(made)
    }

    async fn by_hook(&self, request: &Request<'_>) -> Result<Made, String> {
        let fire = Fire::new(HookEvent::WorktreeCreate, request.session)
            .cwd(request.launch)
            .field("name", request.name);
        let outcome = self.0.hooks.fire(fire).await;
        if let Some(reason) = outcome.block_reasons().first() {
            return Err(format!("the WorktreeCreate hook failed: {reason}"));
        }
        let path = outcome
            .worktree_path()
            .map(PathBuf::from)
            .filter(|path| path.is_absolute() && path.is_dir())
            .ok_or("the WorktreeCreate hook did not print the path of a directory that exists")?;
        let repository = repository(&path).await;
        Ok(Made {
            path,
            root: request.launch.to_path_buf(),
            git_dir: repository.map(|(_, git_dir)| git_dir),
            branch: None,
            base: None,
            hooked: true,
        })
    }

    async fn by_git(&self, request: &Request<'_>) -> Result<Made, String> {
        let (root, git_dir) = repository(request.launch).await.ok_or(
            "not in a git repository and no WorktreeCreate hooks are configured. Configure \
             WorktreeCreate and WorktreeRemove hooks in settings.json for another version-control \
             system.",
        )?;
        let launch = std::fs::canonicalize(request.launch).map_err(|error| error.to_string())?;
        if !root.starts_with(&launch) {
            return Err(format!(
                "the root of the repository, {}, lies outside the folder this session was \
                 launched in, {}.",
                root.display(),
                launch.display()
            ));
        }
        let base = self.base(&root).await?;
        let taken = match request.pooled {
            true => {
                let size = self.pool_size();
                pool::take(&root, &home(&root), &git_dir, size, request.branch, &base).await?
            }
            false => None,
        };
        let path = match taken {
            Some(path) => path,
            None => {
                let path = home(&root).join(request.name);
                let target = path.to_string_lossy().into_owned();
                let sparse = !self.0.settings.sparse_paths.is_empty();
                let mut add = vec!["worktree", "add", "-b", request.branch];
                if sparse {
                    add.push("--no-checkout");
                }
                add.extend([target.as_str(), base.as_str()]);
                git(&root, &add).await?;
                path
            }
        };
        self.sparse(&path).await?;
        self.link(&root, &path);
        include(&root, &path).await;
        exclude_places(&git_dir);
        Ok(Made {
            path,
            root,
            git_dir: Some(git_dir),
            branch: Some(request.branch.to_owned()),
            base: Some(base),
            hooked: false,
        })
    }

    /// `worktree.symlinkDirectories`: each directory of the main checkout that the worktree does
    /// not have becomes a link to it. A path that leaves the repository is skipped.
    fn link(&self, root: &Path, path: &Path) {
        for dir in &self.0.settings.symlink_directories {
            let relative = Path::new(dir.trim_end_matches('/'));
            let inside = relative
                .components()
                .all(|part| matches!(part, std::path::Component::Normal(_)));
            let (source, target) = (root.join(relative), path.join(relative));
            if !inside || !source.is_dir() || target.symlink_metadata().is_ok() {
                continue;
            }
            if let Some(parent) = target.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Err(error) = std::os::unix::fs::symlink(&source, &target) {
                tracing::warn!(dir, %error, "worktree.symlinkDirectories: link not made");
            }
        }
    }

    /// `worktree.sparsePaths`: a cone sparse checkout of those directories, else the whole tree.
    async fn sparse(&self, path: &Path) -> Result<(), String> {
        let paths = &self.0.settings.sparse_paths;
        if paths.is_empty() {
            let _ = git(path, &["sparse-checkout", "disable"]).await;
            return Ok(());
        }
        let mut set = vec!["sparse-checkout", "set", "--cone", "--"];
        set.extend(paths.iter().map(String::as_str));
        git(path, &set).await?;
        git(path, &["reset", "--hard", "-q"]).await.map(drop)
    }

    /// The commit a new worktree starts from.
    async fn base(&self, root: &Path) -> Result<String, String> {
        if self.0.settings.base_ref == BaseRef::Fresh {
            let remote = ["rev-parse", "--verify", "--quiet", "origin/HEAD^{commit}"];
            if let Ok(commit) = git(root, &remote).await
                && !commit.is_empty()
            {
                return Ok(commit);
            }
        }
        git(root, &["rev-parse", "--verify", "HEAD^{commit}"]).await
    }

    /// Removes the worktree at `path`, and its `branch`: by the `WorktreeRemove` hooks when the
    /// settings have some, else back to the pool when it is a place of it, else by git.
    ///
    /// # Errors
    /// What git or the hook said.
    pub async fn remove(
        &self,
        session: &str,
        root: &Path,
        path: &Path,
        branch: Option<&str>,
    ) -> Result<(), String> {
        self.0.overlaps.forget(path);
        if self.0.hooks.listens(HookEvent::WorktreeRemove) {
            let fire = Fire::new(HookEvent::WorktreeRemove, session)
                .cwd(root)
                .field("worktree_path", path.display().to_string());
            let outcome = self.0.hooks.fire(fire).await;
            return match outcome.block_reasons().first() {
                Some(reason) => Err(format!("the WorktreeRemove hook failed: {reason}")),
                None => Ok(()),
            };
        }
        let git_dir = repository(root).await.map(|(_, git_dir)| git_dir);
        let pooled = match &git_dir {
            Some(git_dir) => pool::give_back(&home(root), git_dir, path).await,
            None => false,
        };
        if !pooled {
            let target = path.to_string_lossy().into_owned();
            git(root, &["worktree", "remove", "--force", &target]).await?;
        }
        if let Some(branch) = branch {
            let _ = git(root, &["branch", "-D", branch]).await;
        }
        Ok(())
    }

    /// The files the owner changed that another agent of the repository changed too, new since the
    /// last call: the notification to send to both, once per file and per pair.
    pub async fn overlaps(&self, owner: &str) -> Vec<Overlap> {
        self.0.overlaps.new_for(owner).await
    }

    /// The places of the warm pool of the repository at `root`.
    pub async fn slots(&self, root: &Path) -> Vec<Slot> {
        match repository(root).await {
            Some((root, git_dir)) => {
                let size = self.0.pool.load(Ordering::Relaxed);
                pool::slots(&home(&root), &git_dir, size).await
            }
            None => Vec::new(),
        }
    }

    /// `CleanWorktrees`: when the pool weighs more than `worktree.poolDiskGb`, the ignored files
    /// of its free places go. Returns how many places were purged.
    pub async fn clean(&self, root: &Path) -> usize {
        let Some((root, git_dir)) = repository(root).await else {
            return 0;
        };
        let limit = self.0.settings.pool_disk_gb.saturating_mul(1 << 30);
        let size = self.0.pool.load(Ordering::Relaxed);
        pool::purge(&home(&root), &git_dir, size, limit).await
    }
}

/// `.worktreeinclude` at the root of the main checkout (`.gitignore` syntax): the files it matches
/// that git ignores are copied into the new worktree, so a `.env` follows. Tracked files never
/// are; one the worktree already has stays.
async fn include(root: &Path, path: &Path) {
    let list = root.join(".worktreeinclude");
    if !list.is_file() {
        return;
    }
    let from = format!("--exclude-from={}", list.display());
    let Ok(matched) = git(root, &["ls-files", "-z", "--others", "--ignored", &from]).await else {
        return;
    };
    let candidates: Vec<&str> = matched
        .split('\0')
        .filter(|file| {
            !file.is_empty()
                && !file.starts_with(".tmrw/worktrees/")
                && !file.starts_with(".claude/worktrees/")
        })
        .collect();
    for chunk in candidates.chunks(256) {
        let mut args = vec!["check-ignore", "--"];
        args.extend(chunk);
        // Exit 1 when none is ignored.
        let ignored = git(root, &args).await.unwrap_or_default();
        for file in ignored.lines().filter(|file| !file.is_empty()) {
            let target = path.join(file);
            if target.symlink_metadata().is_ok() {
                continue;
            }
            if let Some(parent) = target.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Err(error) = std::fs::copy(root.join(file), &target) {
                tracing::warn!(file, %error, ".worktreeinclude: file not copied");
            }
        }
    }
}

/// Leaves the places of the worktrees out of the person's `git status`: `/.tmrw/worktrees/` in
/// the `info/exclude` of the repository, written once.
fn exclude_places(git_dir: &Path) {
    if let Err(error) = exclude(git_dir, &format!("/{WORKTREES}/")) {
        tracing::warn!(%error, "info/exclude: the worktrees stay visible to git status");
    }
}

/// Adds `line` to the `info/exclude` of the repository whose common git directory is `git_dir`,
/// unless it is there already.
pub(crate) fn exclude(git_dir: &Path, line: &str) -> std::io::Result<()> {
    let file = git_dir.join("info/exclude");
    let text = std::fs::read_to_string(&file).unwrap_or_default();
    if text.lines().any(|known| known.trim() == line) {
        return Ok(());
    }
    std::fs::create_dir_all(git_dir.join("info"))?;
    let separator = if text.is_empty() || text.ends_with('\n') {
        ""
    } else {
        "\n"
    };
    std::fs::write(&file, format!("{text}{separator}{line}\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_places_are_excluded_once() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("info")).unwrap();
        std::fs::write(dir.path().join("info/exclude"), "# git ls-files\n*.log").unwrap();
        exclude_places(dir.path());
        exclude_places(dir.path());
        let text = std::fs::read_to_string(dir.path().join("info/exclude")).unwrap();
        assert_eq!(text, "# git ls-files\n*.log\n/.tmrw/worktrees/\n");
    }

    fn run(dir: &Path, args: &[&str]) -> String {
        let out = std::process::Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    }

    fn project() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("p");
        std::fs::create_dir_all(&root).unwrap();
        run(&root, &["init", "-q"]);
        run(&root, &["commit", "-q", "--allow-empty", "-m", "a"]);
        (dir, root.canonicalize().unwrap())
    }

    #[test]
    fn the_worktrees_live_out_of_the_project() {
        let (dir, root) = project();
        let home = home_in(&dir.path().join("data"), &root);
        assert!(!home.starts_with(&root));
        assert!(home.starts_with(dir.path().join("data/worktrees")));
        assert!(
            home.file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with("p-")
        );
        assert_eq!(home, home_in(&dir.path().join("data"), &root));
    }

    #[test]
    fn a_repository_in_the_temporary_folder_keeps_its_worktrees_there() {
        let (_dir, root) = project();
        let temporary = std::env::temp_dir().canonicalize().unwrap();
        assert_eq!(home(&root), home_in(&temporary.join("tmrw-data"), &root));
    }

    #[test]
    fn the_worktrees_of_a_repository_gone_are_pruned_and_the_others_stay() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        let (_live_dir, live) = project();
        let (gone_dir, gone) = project();
        let add = |root: &Path, name: &str| {
            let path = home_in(&data, root).join(name);
            run(
                root,
                &["worktree", "add", "-q", "-b", name, path.to_str().unwrap()],
            );
            path
        };
        let kept = add(&live, "kept");
        let orphan = add(&gone, "orphan");
        std::fs::create_dir_all(home_in(&data, &live).join("not-a-worktree")).unwrap();
        drop(gone_dir);
        let removed = prune_orphans(&data);
        assert_eq!(removed, [orphan.clone(), home_in(&data, &gone)]);
        assert!(kept.is_dir() && !orphan.exists());
        assert!(home_in(&data, &live).join("not-a-worktree").is_dir());
        assert!(prune_orphans(&data).is_empty());
    }

    #[tokio::test]
    async fn a_worktree_with_a_local_commit_moves_out_of_the_project() {
        let (dir, root) = project();
        let old = root.join(WORKTREES).join("ab12-x");
        run(
            &root,
            &["worktree", "add", "-q", "-b", "item", old.to_str().unwrap()],
        );
        std::fs::write(old.join("f"), "work").unwrap();
        run(&old, &["add", "f"]);
        run(&old, &["commit", "-q", "-m", "local"]);
        let head = run(&old, &["rev-parse", "HEAD"]);

        let home = home_in(&dir.path().join("data"), &root);
        let moved = migrate_to(&root, &home).await;

        let new = home.join("ab12-x");
        assert_eq!(moved, vec![(old.clone(), new.clone())]);
        assert!(!old.exists() && !root.join(WORKTREES).exists());
        assert_eq!(run(&new, &["rev-parse", "HEAD"]), head);
        assert_eq!(std::fs::read_to_string(new.join("f")).unwrap(), "work");
        assert_eq!(run(&new, &["branch", "--show-current"]), "item");
        assert!(migrate_to(&root, &home).await.is_empty());
    }
}
