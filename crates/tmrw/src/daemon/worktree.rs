//! The git worktree a background session worked in, removed with its card when that loses
//! nothing the person did not agree to lose.

use std::path::{Path, PathBuf};
use std::process::Command;

fn git(cwd: &Path, args: &[&str]) -> Option<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(cwd)
        .args(args)
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// The worktree to remove, if `cwd` is a linked one and removing it is safe.
///
/// # Errors
/// What would be lost, and the option that agrees to it.
pub fn check(cwd: &Path, discard_unpushed: bool, force: bool) -> Result<Option<PathBuf>, String> {
    if !cwd.join(".git").is_file() {
        return Ok(None);
    }
    if !force && git(cwd, &["status", "--porcelain"]).is_none_or(|status| !status.is_empty()) {
        return Err(format!(
            "the worktree {} has changes that are not committed. Use --force-remove-worktree to remove it anyway.",
            cwd.display()
        ));
    }
    if !discard_unpushed
        && git(
            cwd,
            &["log", "--branches", "--not", "--remotes", "--oneline"],
        )
        .is_none_or(|log| !log.is_empty())
    {
        return Err(format!(
            "the worktree {} has commits that are not pushed. Use --discard-unpushed to remove it anyway.",
            cwd.display()
        ));
    }
    Ok(Some(cwd.to_owned()))
}

/// Removes a worktree `check` accepted.
pub fn remove(worktree: &Path) -> Result<(), String> {
    let common = git(
        worktree,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )
    .ok_or_else(|| "cannot find the repository of the worktree".to_owned())?;
    let output = Command::new("git")
        .arg(format!("--git-dir={common}"))
        .args(["worktree", "remove", "--force"])
        .arg(worktree)
        .output()
        .map_err(|error| error.to_string())?;
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
    }
}

/// Stages all the work of `worktree` for a commit of the engine, but the empty files the sandbox
/// mounts `/dev/null` over: while a command still runs there, each protected path that did not
/// exist (`.bashrc`, `.mcp.json`, `.idea`...) is an empty file on the host, and committed it
/// would land on the branch. Whether git staged.
pub(super) fn stage_work(worktree: &Path) -> bool {
    if git(worktree, &["add", "-A"]).is_none() {
        return false;
    }
    let stubs = sandbox_stubs(worktree);
    if !stubs.is_empty() {
        let mut reset = vec!["--literal-pathspecs", "reset", "-q", "--"];
        reset.extend(stubs.iter().map(String::as_str));
        let _ = git(worktree, &reset);
    }
    true
}

/// The files staged as new in `worktree` that are mount points of the sandbox.
fn sandbox_stubs(worktree: &Path) -> Vec<String> {
    let added = git(
        worktree,
        &["diff", "--cached", "--name-only", "--diff-filter=A", "-z"],
    )
    .unwrap_or_default();
    let stub = StubTest::of(worktree);
    added
        .split('\0')
        .filter(|file| stub.is_stub(file))
        .map(str::to_owned)
        .collect()
}

/// Whether `worktree` holds a change or an untracked file, other than the mount points of the
/// sandbox: those a command killed before its end leaves behind are no work.
fn changed(worktree: &Path) -> bool {
    let Some(status) = git(worktree, &["status", "--porcelain", "-uall", "-z"]) else {
        return true;
    };
    let stub = StubTest::of(worktree);
    status
        .split('\0')
        .filter(|entry| !entry.is_empty())
        .any(|entry| {
            entry
                .strip_prefix("?? ")
                .is_none_or(|file| !stub.is_stub(file))
        })
}

/// Tells the mount points of the sandbox in a worktree: empty files on protected paths, which no
/// command in the sandbox can write.
struct StubTest {
    top: PathBuf,
    protected: Option<tmrw_sandbox::ProtectedPaths>,
}

impl StubTest {
    fn of(worktree: &Path) -> Self {
        let top = git(worktree, &["rev-parse", "--show-toplevel"])
            .map_or_else(|| worktree.to_owned(), PathBuf::from);
        let protected = tmrw_sandbox::ProtectedPaths::for_project(&top, None, None).ok();
        Self { top, protected }
    }

    /// Whether `file`, relative to the worktree, is one.
    fn is_stub(&self, file: &str) -> bool {
        let path = self.top.join(file);
        !file.is_empty()
            && std::fs::symlink_metadata(&path).is_ok_and(|meta| meta.is_file() && meta.len() == 0)
            && self
                .protected
                .as_ref()
                .is_some_and(|protected| protected.covers(&path))
    }
}

/// Removes, with their branch, the worktrees of the agents of the repository at `root` (those
/// under `home`) whose work is already on the branch of the main checkout and that nothing uses:
/// no change nor untracked file (the mount points of the sandbox aside), no folder of `busy` in
/// them (a running node, a place, a session not ended), no process working in them. A dirty worktree is never touched. Returns the worktrees removed.
pub fn sweep_merged(root: &Path, home: &Path, busy: &[PathBuf]) -> Vec<PathBuf> {
    let Some(main) = git(root, &["symbolic-ref", "--short", "HEAD"]) else {
        return Vec::new();
    };
    let Some(listed) = git(root, &["worktree", "list", "--porcelain"]) else {
        return Vec::new();
    };
    let used = used_folders();
    let mut removed = Vec::new();
    for block in listed.split("\n\n") {
        let mut path = None;
        let mut branch = None;
        for line in block.lines() {
            if let Some(rest) = line.strip_prefix("worktree ") {
                path = Some(PathBuf::from(rest));
            } else if let Some(rest) = line.strip_prefix("branch refs/heads/") {
                branch = Some(rest.to_owned());
            }
        }
        let (Some(path), Some(branch)) = (path, branch) else {
            continue;
        };
        let pooled = path
            .file_name()
            .is_some_and(|name| name.to_string_lossy().starts_with("pool-"));
        if branch == main
            || pooled
            || !path.starts_with(home)
            || busy.iter().any(|busy| busy.starts_with(&path))
            || used.iter().any(|used| used.starts_with(&path))
            || changed(&path)
            || !on_main(root, &branch, &main)
            || remove(&path).is_err()
        {
            continue;
        }
        let _ = git(root, &["branch", "-D", &branch]);
        removed.push(path);
    }
    removed
}

/// Whether `branch` has commits of its own whose work is already on the branch of the main
/// checkout of `root` (merged by a squash, or by hand). A branch with no commit of its own did
/// no work: it is not delivered.
pub(super) fn branch_on_main(root: &Path, branch: &str) -> bool {
    git(root, &["symbolic-ref", "--short", "HEAD"]).is_some_and(|main| {
        main != branch
            && git(root, &["rev-list", "--count", &format!("{main}..{branch}")])
                .is_some_and(|ahead| ahead.trim() != "0")
            && on_main(root, branch, &main)
    })
}

/// Whether the work of `branch` is already on `main`: an ancestor of it, its commits all applied
/// there (`git cherry`), or each file it changed the same on both.
fn on_main(root: &Path, branch: &str, main: &str) -> bool {
    if git(root, &["merge-base", "--is-ancestor", branch, main]).is_some() {
        return true;
    }
    if git(root, &["cherry", main, branch])
        .is_some_and(|out| !out.lines().any(|l| l.starts_with('+')))
    {
        return true;
    }
    let Some(base) = git(root, &["merge-base", main, branch]) else {
        return false;
    };
    let Some(files) = git(root, &["diff", "--name-only", &base, branch]) else {
        return false;
    };
    let blob = |rev: &str, file: &str| {
        git(
            root,
            &["rev-parse", "-q", "--verify", &format!("{rev}:{file}")],
        )
    };
    files
        .lines()
        .filter(|file| !file.is_empty())
        .all(|file| blob(main, file) == blob(branch, file))
}

/// The folders the processes of the machine work in: a worktree one of them stands in is in use.
fn used_folders() -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .bytes()
                .all(|b| b.is_ascii_digit())
        })
        .filter_map(|entry| std::fs::read_link(entry.path().join("cwd")).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(cwd: &Path, args: &[&str]) {
        let status = Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args(args)
            .current_dir(cwd)
            .status()
            .unwrap();
        assert!(status.success(), "git {args:?}");
    }

    #[test]
    fn only_clean_merged_and_unused_agent_worktrees_go() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("project");
        let home = dir.path().join("home");
        std::fs::create_dir_all(&root).unwrap();
        run(&root, &["init", "-q", "-b", "main"]);
        run(&root, &["commit", "-q", "--allow-empty", "-m", "base"]);
        let add = |name: &str| {
            let path = home.join(name);
            run(
                &root,
                &["worktree", "add", "-q", "-b", name, path.to_str().unwrap()],
            );
            path
        };
        // Merged by a squash: its commit is not an ancestor, the same file is on main.
        let squashed = add("a-squashed");
        std::fs::write(squashed.join("a.ts"), "a").unwrap();
        run(&squashed, &["add", "-A"]);
        run(&squashed, &["commit", "-q", "-m", "a"]);
        std::fs::write(root.join("a.ts"), "a").unwrap();
        run(&root, &["add", "-A"]);
        run(&root, &["commit", "-q", "-m", "a squashed"]);
        let merged_dirty = add("b-dirty");
        std::fs::write(merged_dirty.join("wip.ts"), "wip").unwrap();
        let unmerged = add("c-unmerged");
        std::fs::write(unmerged.join("c.ts"), "c").unwrap();
        run(&unmerged, &["add", "-A"]);
        run(&unmerged, &["commit", "-q", "-m", "c"]);
        let busy = add("d-busy");
        // A session not ended stands in a folder of it, its worker gone between two turns.
        let in_session = add("f-session");
        let session_cwd = in_session.join("crates").join("app");
        // A mount point a killed sandbox command left behind is no work.
        let stubbed = add("e-stubbed");
        std::fs::write(stubbed.join(".bashrc"), "").unwrap();
        let mut removed = sweep_merged(&root, &home, &[busy.clone(), session_cwd]);
        removed.sort();
        assert_eq!(removed, [squashed.clone(), stubbed.clone()]);
        assert!(!squashed.exists());
        assert!(merged_dirty.exists() && unmerged.exists() && busy.exists());
        assert!(in_session.exists());
        let branches = git(&root, &["branch", "--format=%(refname:short)"]).unwrap();
        assert_eq!(branches, "b-dirty\nc-unmerged\nd-busy\nf-session\nmain");
    }

    #[test]
    fn the_work_staged_leaves_out_the_mount_points_of_the_sandbox() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("project");
        std::fs::create_dir_all(&root).unwrap();
        run(&root, &["init", "-q", "-b", "main"]);
        run(&root, &["commit", "-q", "--allow-empty", "-m", "base"]);
        let tree = dir.path().join("home").join("step");
        run(
            &root,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                "step",
                tree.to_str().unwrap(),
            ],
        );
        // What a background command of the sandbox leaves on the host while it runs.
        for stub in [".bashrc", ".mcp.json", ".idea", ".claude"] {
            std::fs::write(tree.join(stub), "").unwrap();
        }
        std::fs::create_dir_all(tree.join("pkg")).unwrap();
        std::fs::write(tree.join("pkg/__init__.py"), "").unwrap();
        std::fs::write(tree.join("a.ts"), "a").unwrap();
        assert!(stage_work(&tree));
        run(&tree, &["commit", "-q", "-m", "work"]);
        let committed = git(&tree, &["show", "--name-only", "--format=", "HEAD"]).unwrap();
        assert_eq!(committed, "a.ts\npkg/__init__.py");
        assert!(
            tree.join(".bashrc").exists(),
            "the mount point stays the sandbox's"
        );
    }

    #[test]
    fn a_step_branch_is_on_main_once_its_content_is_there() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        run(root, &["init", "-q", "-b", "main"]);
        run(root, &["commit", "-q", "--allow-empty", "-m", "base"]);
        run(root, &["branch", "step"]);
        assert!(!branch_on_main(root, "main"), "the trunk is no step");
        assert!(!branch_on_main(root, "step"), "no work of its own");
        run(root, &["checkout", "-q", "step"]);
        std::fs::write(root.join("k.ts"), "k").unwrap();
        run(root, &["add", "-A"]);
        run(root, &["commit", "-q", "-m", "k"]);
        run(root, &["checkout", "-q", "main"]);
        assert!(!branch_on_main(root, "step"));
        std::fs::write(root.join("k.ts"), "k").unwrap();
        run(root, &["add", "-A"]);
        run(root, &["commit", "-q", "-m", "k squashed"]);
        assert!(branch_on_main(root, "step"));
    }
}
