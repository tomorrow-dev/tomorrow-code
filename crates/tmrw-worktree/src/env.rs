//! The environment of a project, prepared once in its main checkout and shared by every worktree
//! (ADR 0023, « Productivité, suite »): the declared tools (mise) and the dependencies (pnpm, npm)
//! are installed at ignition and again only when a lockfile changes; the worktrees link to them.

use std::path::{Path, PathBuf};

/// The stamp, under the worktrees' home, that keeps the key of the last preparation.
const STAMP: &str = ".env-stamp";

/// One step of the preparation: a tool, the files that key it, what installs, what is shared.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Step {
    tool: &'static str,
    keys: Vec<PathBuf>,
    install: &'static [&'static str],
    shared: Option<&'static str>,
}

/// What a preparation did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Prepared {
    /// The declared tools absent from `PATH`: their steps were skipped.
    pub missing: Vec<&'static str>,
    /// Whether anything was installed (the key had changed).
    pub ran: bool,
    /// The step that failed and what it said.
    pub failed: Option<String>,
}

/// The shared environment of the main checkout at `root`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharedEnv {
    root: PathBuf,
    steps: Vec<Step>,
}

impl SharedEnv {
    /// Reads which tools and lockfiles `root` declares.
    #[must_use]
    pub fn of(root: &Path) -> Self {
        let present = |names: &[&str]| -> Vec<PathBuf> {
            names
                .iter()
                .map(|name| root.join(name))
                .filter(|path| path.is_file())
                .collect()
        };
        let mut steps = Vec::new();
        let mise = present(&["mise.toml", ".mise.toml", ".tool-versions"]);
        if !mise.is_empty() {
            steps.push(Step {
                tool: "mise",
                keys: mise,
                install: &["mise", "install"],
                shared: None,
            });
        }
        let pnpm = present(&["pnpm-lock.yaml"]);
        let npm = present(&["package-lock.json"]);
        if !pnpm.is_empty() {
            steps.push(Step {
                tool: "pnpm",
                keys: pnpm,
                install: &["pnpm", "install", "--frozen-lockfile"],
                shared: Some("node_modules"),
            });
        } else if !npm.is_empty() {
            steps.push(Step {
                tool: "npm",
                keys: npm,
                install: &["npm", "ci"],
                shared: Some("node_modules"),
            });
        }
        Self {
            root: root.to_path_buf(),
            steps,
        }
    }

    /// Whether the project declares nothing to prepare.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    /// The declared tools that `PATH` does not hold.
    #[must_use]
    pub fn missing(&self) -> Vec<&'static str> {
        self.steps
            .iter()
            .map(|step| step.tool)
            .filter(|tool| !on_path(tool))
            .collect()
    }

    /// A stable digest of every key file (FNV-1a), which changes with any lockfile.
    #[must_use]
    pub fn key(&self) -> String {
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for path in self.steps.iter().flat_map(|step| &step.keys) {
            let bytes = std::fs::read(path).unwrap_or_default();
            for byte in path.as_os_str().as_encoded_bytes().iter().chain(&bytes) {
                hash ^= u64::from(*byte);
                hash = hash.wrapping_mul(0x0100_0000_01b3);
            }
        }
        format!("{hash:016x}")
    }

    fn stamp(&self) -> PathBuf {
        crate::home(&self.root).join(STAMP)
    }

    /// Whether the environment is ready for the current lockfiles.
    #[must_use]
    pub fn fresh(&self) -> bool {
        std::fs::read_to_string(self.stamp()).is_ok_and(|stamp| stamp.trim() == self.key())
    }

    /// Installs the tools and dependencies in the main checkout when the lockfiles changed since
    /// the last preparation; a missing tool skips its step and is reported.
    pub async fn prepare(&self) -> Prepared {
        let mut prepared = Prepared {
            missing: self.missing(),
            ..Prepared::default()
        };
        if self.is_empty() || self.fresh() {
            return prepared;
        }
        for step in self
            .steps
            .iter()
            .filter(|step| !prepared.missing.contains(&step.tool))
        {
            prepared.ran = true;
            let output = tokio::process::Command::new(step.install[0])
                .args(&step.install[1..])
                .current_dir(&self.root)
                .stdin(std::process::Stdio::null())
                .output()
                .await;
            let error = match output {
                Ok(output) if output.status.success() => continue,
                Ok(output) => String::from_utf8_lossy(&output.stderr).trim().to_owned(),
                Err(error) => error.to_string(),
            };
            prepared.failed = Some(format!("{}: {error}", step.install.join(" ")));
            return prepared;
        }
        if prepared.missing.is_empty() {
            let stamp = self.stamp();
            if let Some(parent) = stamp.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(stamp, self.key());
        }
        prepared
    }

    /// Links each shared directory of the main checkout into the worktree at `path`, when the
    /// worktree has none of its own. The link is left out of git: `node_modules/` in a
    /// `.gitignore` matches a directory, not a link, and the worktree would look changed forever
    /// and commit it.
    pub fn link(&self, path: &Path) {
        for dir in self.steps.iter().filter_map(|step| step.shared) {
            let (source, target) = (self.root.join(dir), path.join(dir));
            if !source.is_dir() || target.symlink_metadata().is_ok() {
                continue;
            }
            if let Err(error) = crate::service::exclude(&self.root.join(".git"), &format!("/{dir}"))
            {
                tracing::warn!(dir, %error, "shared environment: link not left out of git");
            }
            if let Err(error) = std::os::unix::fs::symlink(&source, &target) {
                tracing::warn!(dir, %error, "shared environment: link not made");
            }
        }
    }
}

/// The preparations running in the background, one per main checkout, so that the caller never
/// waits for an install: it learns of a failure at its next look.
#[derive(Debug, Clone, Default)]
pub struct Preparations {
    state: std::sync::Arc<std::sync::Mutex<Running>>,
}

#[derive(Debug, Default)]
struct Running {
    roots: std::collections::BTreeSet<PathBuf>,
    failed: Vec<(PathBuf, String)>,
}

impl Preparations {
    /// Starts preparing `env` in the background unless it is fresh or already being prepared.
    pub fn start(&self, env: &SharedEnv) {
        if env.is_empty() || env.fresh() {
            return;
        }
        let Ok(mut running) = self.state.lock() else {
            return;
        };
        if !running.roots.insert(env.root.clone()) {
            return;
        }
        drop(running);
        let (env, state) = (env.clone(), self.state.clone());
        tokio::spawn(async move {
            let prepared = env.prepare().await;
            if let Ok(mut running) = state.lock() {
                running.roots.remove(&env.root);
                if let Some(failed) = prepared.failed {
                    running.failed.push((env.root.clone(), failed));
                }
            }
        });
    }

    /// Whether the preparation of `root` is still running.
    #[must_use]
    pub fn running(&self, root: &Path) -> bool {
        self.state
            .lock()
            .is_ok_and(|running| running.roots.contains(root))
    }

    /// The failures finished since the last call, with their main checkout.
    pub fn take_failures(&self) -> Vec<(PathBuf, String)> {
        self.state
            .lock()
            .map(|mut running| std::mem::take(&mut running.failed))
            .unwrap_or_default()
    }
}

/// A command run in the environment of the project at `root`: through `mise exec --` when mise is
/// found and the project declares tools, otherwise with the `PATH` of the user's login shell (read
/// once), since a daemon under systemd does not see the tools installed for the user.
#[must_use]
pub fn project_command(root: &Path, program: &str) -> std::process::Command {
    let declares = root.ancestors().any(|dir| {
        ["mise.toml", ".mise.toml", ".tool-versions"]
            .iter()
            .any(|name| dir.join(name).is_file())
    });
    let mut command = match find_mise().filter(|_| declares) {
        Some(mise) => {
            let mut command = std::process::Command::new(mise);
            command.args(["exec", "--", program]);
            command
        }
        None => std::process::Command::new(program),
    };
    if let Some(path) = login_path() {
        command.env("PATH", path);
    }
    command.current_dir(root);
    command
}

/// mise on `PATH` or where its installer puts it.
fn find_mise() -> Option<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let home = std::env::var_os("HOME").map(PathBuf::from);
    std::env::split_paths(&path)
        .chain(
            home.iter()
                .flat_map(|home| [home.join(".local/bin"), home.join(".local/share/mise/bin")]),
        )
        .map(|dir| dir.join("mise"))
        .find(|mise| mise.is_file())
}

/// The `PATH` of the user's login shell, asked once.
fn login_path() -> Option<&'static str> {
    static PATH: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    PATH.get_or_init(|| {
        let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".to_owned());
        let output = std::process::Command::new(shell)
            .args(["-lc", "echo $PATH"])
            .stdin(std::process::Stdio::null())
            .output()
            .ok()?;
        let path = String::from_utf8_lossy(&output.stdout)
            .lines()
            .last()?
            .trim()
            .to_owned();
        (output.status.success() && !path.is_empty()).then_some(path)
    })
    .as_deref()
}

fn on_path(tool: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|paths| std::env::split_paths(&paths).any(|dir| dir.join(tool).is_file()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_project_command_without_mise_runs_with_the_login_path() {
        let dir = tempfile::tempdir().unwrap();
        let output = project_command(dir.path(), "sh")
            .args(["-c", "pwd"])
            .output()
            .unwrap();
        assert!(output.status.success());
        assert!(
            String::from_utf8_lossy(&output.stdout)
                .trim()
                .ends_with(dir.path().file_name().unwrap().to_str().unwrap())
        );
    }

    #[test]
    fn reads_the_declared_steps_and_keys_on_the_lockfiles() {
        let dir = tempfile::tempdir().unwrap();
        assert!(SharedEnv::of(dir.path()).is_empty());
        std::fs::write(dir.path().join("pnpm-lock.yaml"), "a").unwrap();
        std::fs::write(dir.path().join("package-lock.json"), "{}").unwrap();
        std::fs::write(dir.path().join("mise.toml"), "").unwrap();
        let env = SharedEnv::of(dir.path());
        let tools: Vec<_> = env.steps.iter().map(|step| step.tool).collect();
        assert_eq!(tools, ["mise", "pnpm"]);
        let key = env.key();
        assert_eq!(key, SharedEnv::of(dir.path()).key());
        std::fs::write(dir.path().join("pnpm-lock.yaml"), "b").unwrap();
        assert_ne!(key, env.key());
    }

    #[test]
    fn links_the_shared_directory_into_a_worktree_that_has_none_out_of_git() {
        let dir = tempfile::tempdir().unwrap();
        let (root, tree) = (dir.path().join("root"), dir.path().join("tree"));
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
        std::fs::create_dir_all(root.join("node_modules")).unwrap();
        std::fs::write(root.join(".gitignore"), "node_modules/\n").unwrap();
        std::fs::write(root.join("package-lock.json"), "{}").unwrap();
        git(&root, &["init", "-q", "-b", "main"]);
        git(&root, &["add", "-A"]);
        git(&root, &["commit", "-q", "-m", "base"]);
        let target = tree.to_str().unwrap();
        git(&root, &["worktree", "add", "-q", "-b", "step", target]);
        SharedEnv::of(&root).link(&tree);
        assert!(
            tree.join("node_modules")
                .symlink_metadata()
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(git(&tree, &["status", "--porcelain", "-uall"]), "");
    }

    #[tokio::test]
    async fn a_failed_background_preparation_is_reported_once() {
        let dir = tempfile::tempdir().unwrap();
        let env = SharedEnv {
            root: dir.path().to_path_buf(),
            steps: vec![Step {
                tool: "false",
                keys: vec![],
                install: &["false"],
                shared: None,
            }],
        };
        let preparations = Preparations::default();
        preparations.start(&env);
        while preparations.running(dir.path()) {
            tokio::task::yield_now().await;
        }
        let failures = preparations.take_failures();
        assert_eq!(failures.len(), 1);
        assert!(preparations.take_failures().is_empty());
    }

    #[test]
    fn a_missing_tool_is_reported() {
        let env = SharedEnv {
            root: PathBuf::from("/nonexistent"),
            steps: vec![Step {
                tool: "tmrw-no-such-tool",
                keys: vec![],
                install: &["x"],
                shared: None,
            }],
        };
        assert_eq!(env.missing(), ["tmrw-no-such-tool"]);
    }
}
