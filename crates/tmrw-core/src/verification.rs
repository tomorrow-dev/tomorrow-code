//! The verification of the current state of the files. The last one the model ran (a command
//! that only verifies) is kept with the state it ran on. With `TMRW_PRECHECK=1`, it also runs
//! ahead: after each change of the main conversation, the project's declared
//! verification (`delivery.check`), else `cargo check` of the crates touched in a Rust project,
//! starts in the background under `nice`, one at a time, stopped by the next change. Its result
//! is kept with the state of the files it ran on, and only ever given for that exact state: to
//! the model when it runs the same command ([`tmrw_tools::PRECHECKED`]), and to the cold reviewers.

use std::collections::BTreeSet;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use tokio::process::Command;
use tokio::sync::watch;

use crate::checkout::Repository;

/// A verification that ran from `root` on the files in state `state`.
#[derive(Debug, Clone)]
pub(crate) struct Checked {
    command: String,
    root: PathBuf,
    state: u64,
    result: Result<String, String>,
}

impl Checked {
    pub(crate) fn command(&self) -> &str {
        &self.command
    }

    pub(crate) fn passed(&self) -> bool {
        self.result.is_ok()
    }

    /// The end of its output, where the verdict is.
    pub(crate) fn tail(&self) -> String {
        let output = match &self.result {
            Ok(text) | Err(text) => text.trim_end(),
        };
        let start = output
            .char_indices()
            .rev()
            .nth(2000)
            .map_or(0, |(at, _)| at);
        output[start..].to_owned()
    }

    pub(crate) fn prechecked(&self) -> tmrw_tools::Prechecked {
        tmrw_tools::Prechecked::new(self.command.clone(), self.root.clone(), self.result.clone())
    }
}

/// The run in progress; dropped, it stops, its process with it.
struct Running(tokio::task::JoinHandle<()>);

impl Drop for Running {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// The verification of one session's working copy.
pub(crate) struct Verification {
    repository: Arc<dyn Repository>,
    running: Option<Running>,
    /// Turns true when the run in progress ends, whatever it found.
    finished: Option<watch::Receiver<bool>>,
    done: Arc<Mutex<Option<Checked>>>,
}

impl Verification {
    pub(crate) fn new(repository: Arc<dyn Repository>) -> Self {
        Self {
            repository,
            running: None,
            finished: None,
            done: Arc::default(),
        }
    }

    /// A file may have changed: what ran is stale, and the verification starts again.
    pub(crate) fn changed(&mut self) {
        self.running = None;
        self.finished = None;
        *self.done.lock().unwrap_or_else(PoisonError::into_inner) = None;
        let Some(root) = self.repository.root().filter(|_| ahead()) else {
            return;
        };
        let done = self.done.clone();
        let (finish, finished) = watch::channel(false);
        self.finished = Some(finished);
        self.running = Some(Running(tokio::spawn(async move {
            let _finish = Finish(finish);
            let Some(command) = command_for(&root).await else {
                return;
            };
            let Some(before) = state(&root).await else {
                return;
            };
            let result = run(&command, &root).await;
            // A file that changed while it ran makes it say nothing of either state.
            if state(&root).await != Some(before) {
                return;
            }
            *done.lock().unwrap_or_else(PoisonError::into_inner) = Some(Checked {
                command,
                root,
                state: before,
                result,
            });
        })));
    }

    /// The model ran `command`, which only verifies, and got `result`: it is kept for the files
    /// as they are now, for the reviewers and the next identical call.
    pub(crate) async fn ran(&mut self, command: &str, result: Result<String, String>) {
        let Some(root) = self.repository.root() else {
            return;
        };
        let Some(state) = state(&root).await else {
            return;
        };
        *self.done.lock().unwrap_or_else(PoisonError::into_inner) = Some(Checked {
            command: command.to_owned(),
            root,
            state,
            result,
        });
    }

    /// What ran on the files as they are now, once the run in progress ended; `None` when
    /// nothing did (no verification applies, or a file changed since).
    pub(crate) fn settled(&self) -> impl Future<Output = Option<Checked>> + Send + 'static {
        let (finished, done) = (self.finished.clone(), self.done.clone());
        async move {
            if let Some(mut finished) = finished {
                let _ = finished.wait_for(|finished| *finished).await;
            }
            fresh(done).await
        }
    }

    /// What ran on the files as they are now, without waiting for the run in progress.
    pub(crate) fn current(&self) -> impl Future<Output = Option<Checked>> + Send + 'static {
        fresh(self.done.clone())
    }

    /// Where the working copy is, for the reviewers.
    pub(crate) fn root(&self) -> Option<PathBuf> {
        self.repository.root()
    }
}

/// Whether the verification runs ahead of the model: opt-in, `TMRW_PRECHECK=1`.
fn ahead() -> bool {
    std::env::var("TMRW_PRECHECK").is_ok_and(|on| on == "1")
}

/// Tells that the run ended, however it did.
struct Finish(watch::Sender<bool>);

impl Drop for Finish {
    fn drop(&mut self) {
        self.0.send_replace(true);
    }
}

/// What `done` holds, if the files are still in the state it ran on.
async fn fresh(done: Arc<Mutex<Option<Checked>>>) -> Option<Checked> {
    let done = done
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()?;
    (state(&done.root).await? == done.state).then_some(done)
}

/// The command that verifies the project at `root`: its declared one, else `cargo check` of the
/// crates its changes touch; `None` when none applies.
async fn command_for(root: &Path) -> Option<String> {
    let declared = tmrw_config::Dirs::from_env().ok().and_then(|dirs| {
        tmrw_config::Config::load(root, dirs.config())
            .delivery_check()
            .ok()
            .flatten()
            .map(str::to_owned)
    });
    if declared.is_some() {
        return declared;
    }
    if !root.join("Cargo.toml").is_file() {
        return None;
    }
    let crates = changed(root)
        .await?
        .iter()
        .filter_map(|path| crate_of(root, &root.join(path)))
        .collect::<BTreeSet<_>>();
    if crates.is_empty() {
        return None;
    }
    let packages = crates
        .iter()
        .map(|name| format!("-p {name}"))
        .collect::<Vec<_>>();
    Some(format!("cargo check {}", packages.join(" ")))
}

/// The paths the working copy changed, untracked ones included, relative to `root`.
pub(crate) async fn changed(root: &Path) -> Option<Vec<String>> {
    let status = git(root, &["status", "--porcelain=v1", "-uall", "-z"]).await?;
    Some(
        status
            .split(|byte| *byte == 0)
            .filter(|entry| entry.len() > 3)
            .map(|entry| String::from_utf8_lossy(&entry[3..]).into_owned())
            .collect(),
    )
}

/// The package of the nearest `Cargo.toml` above `path`, up to `root`.
fn crate_of(root: &Path, path: &Path) -> Option<String> {
    let mut dir = path.parent();
    while let Some(at) = dir.filter(|at| at.starts_with(root)) {
        if let Ok(manifest) = std::fs::read_to_string(at.join("Cargo.toml"))
            && let Some(package) = manifest.split("[package]").nth(1)
        {
            return package.lines().find_map(|line| {
                let value = line.trim().strip_prefix("name")?.trim().strip_prefix('=')?;
                Some(value.trim().trim_matches('"').to_owned())
            });
        }
        dir = at.parent();
    }
    None
}

/// A hash of the files as git sees them: the diff from `HEAD` and every untracked file.
pub(crate) async fn state(root: &Path) -> Option<u64> {
    let status = git(root, &["status", "--porcelain=v1", "-uall", "-z"]).await?;
    let diff = git(root, &["diff", "HEAD", "--binary"]).await?;
    let mut hasher = DefaultHasher::new();
    status.hash(&mut hasher);
    diff.hash(&mut hasher);
    for entry in status.split(|byte| *byte == 0) {
        if let Some(path) = entry.strip_prefix(b"?? ") {
            let path = root.join(String::from_utf8_lossy(path).as_ref());
            tokio::fs::read(&path).await.ok().hash(&mut hasher);
        }
    }
    Some(hasher.finish())
}

async fn git(root: &Path, args: &[&str]) -> Option<Vec<u8>> {
    let output = Command::new("git")
        .arg("--no-optional-locks")
        .arg("-C")
        .arg(root)
        .args(args)
        .kill_on_drop(true)
        .output()
        .await
        .ok()?;
    output.status.success().then_some(output.stdout)
}

/// Runs `command` from `root` at the lowest priority, as Bash would report it.
async fn run(command: &str, root: &Path) -> Result<String, String> {
    let output = Command::new("nice")
        .args(["-n", "19", "sh", "-c", command])
        .current_dir(root)
        .kill_on_drop(true)
        .output()
        .await
        .map_err(|error| format!("Failed to run command: {error}"))?;
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    let text = text.trim_end().to_owned();
    match output.status.code() {
        Some(0) => Ok(text),
        Some(code) => Err(format!("Exit code {code}\n{text}")),
        None => Err(format!("Command terminated by a signal\n{text}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_belongs_to_the_nearest_package() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("Cargo.toml"), "[workspace]\n").unwrap();
        std::fs::create_dir_all(root.join("crates/a/src")).unwrap();
        std::fs::write(
            root.join("crates/a/Cargo.toml"),
            "[package]\nname = \"alpha\"\nversion = \"0.1.0\"\n",
        )
        .unwrap();
        assert_eq!(
            crate_of(root, &root.join("crates/a/src/lib.rs")).as_deref(),
            Some("alpha")
        );
        assert_eq!(crate_of(root, &root.join("README.md")), None);
    }

    #[tokio::test]
    async fn a_result_is_given_only_for_the_state_it_ran_on() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        let git = |args: &[&str]| {
            std::process::Command::new("git")
                .args(["-c", "user.name=t", "-c", "user.email=t@t", "-C"])
                .arg(&root)
                .args(args)
                .output()
                .unwrap();
        };
        git(&["init", "-q"]);
        std::fs::write(root.join("a.txt"), "one").unwrap();
        git(&["add", "."]);
        git(&["commit", "-qm", "base"]);
        std::fs::write(root.join("b.txt"), "new").unwrap();
        let done = Arc::new(Mutex::new(Some(Checked {
            command: "check".into(),
            root: root.clone(),
            state: state(&root).await.unwrap(),
            result: Ok("fine".into()),
        })));
        assert!(fresh(done.clone()).await.is_some());
        // An untracked file that changes makes the result stale, as an edit does.
        std::fs::write(root.join("b.txt"), "newer").unwrap();
        assert!(fresh(done.clone()).await.is_none());
        std::fs::write(root.join("b.txt"), "new").unwrap();
        assert!(fresh(done.clone()).await.is_some());
        std::fs::write(root.join("a.txt"), "two").unwrap();
        assert!(fresh(done).await.is_none());
    }
}
