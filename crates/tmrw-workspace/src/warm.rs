//! Warm build layers of a Tomorrow Source workspace (ADR 0021): each `[[build.layer]]` of
//! `tsrc.toml` is built once per content of its key files, in the background under `nice`, and
//! shared read-only under every workspace on top of which agents rebuild only what differs.
//!
//! Same cache layout as `tsrc_ws::warm`, but the build runs through [`tsrc_ws::Workspace::command`]
//! (this binary as helper) instead of an external `tsrc` binary.

use std::collections::HashSet;
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, PoisonError};

use crate::tsrc::git;

/// The warm layers of a repository seeded into a git worktree, so the proofs the autopilot runs
/// there rebuild only what differs from the main commit (`worktree.tomorrowSource`).
pub struct WarmSeed {
    layers: Vec<tsrc_ws::Layer>,
}

impl WarmSeed {
    /// The layers warm for the `HEAD` of `root`; the missing ones start warming for the next
    /// worktrees. Empty when `root` is not a repository.
    #[must_use]
    pub fn of(root: &Path) -> Self {
        let layers = (|| {
            let git_dir = PathBuf::from(
                git(
                    root,
                    &["rev-parse", "--path-format=absolute", "--git-common-dir"],
                )
                .ok()?,
            );
            let sha = git(root, &["rev-parse", "--verify", "HEAD^{commit}"]).ok()?;
            let home = root.join(crate::tsrc::HOME);
            Some(WarmCache::new(root, &git_dir, &home, &sha, Path::new(crate::tsrc::FUSE)).layers())
        })()
        .unwrap_or_default();
        Self { layers }
    }

    /// Copies each warm layer the worktree lacks into it, in the background under `nice`
    /// (reflinked where the filesystem allows), never over a build already there.
    pub fn seed(self, worktree: &Path) {
        let worktree = worktree.to_path_buf();
        if self.layers.is_empty() {
            return;
        }
        std::thread::spawn(move || {
            for layer in self.layers {
                let into = worktree.join(&layer.dir);
                if into.exists() {
                    continue;
                }
                let status = Command::new("nice")
                    .args(["-n", "19", "cp", "-a", "--reflink=auto"])
                    .arg(&layer.base)
                    .arg(&into)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
                if !status.is_ok_and(|s| s.success()) {
                    tracing::warn!("seeding {} from its warm layer failed", into.display());
                    let _ = fs::remove_dir_all(&into);
                }
            }
        });
    }
}

/// Warm builds kept per repository; the least recently used beyond are removed.
const KEEP: usize = 4;

/// Warm builds in progress in this process, so one key is built once.
static BUILDING: Mutex<Option<HashSet<PathBuf>>> = Mutex::new(None);

/// The warm-build cache of one repository.
pub(crate) struct WarmCache {
    root: PathBuf,
    git_dir: PathBuf,
    cache: PathBuf,
    snapshot: PathBuf,
    sha: String,
    fuse: PathBuf,
}

impl WarmCache {
    pub(crate) fn new(root: &Path, git_dir: &Path, home: &Path, sha: &str, fuse: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
            git_dir: git_dir.to_path_buf(),
            cache: home.join("warm"),
            snapshot: home.join("snapshots").join(sha),
            sha: sha.to_owned(),
            fuse: fuse.to_path_buf(),
        }
    }

    /// The layers already warm for this commit; the missing ones start warming in the
    /// background and serve the next workspaces.
    pub(crate) fn layers(self) -> Vec<tsrc_ws::Layer> {
        let Ok(config) = tsrc_config::Config::load(&self.root) else {
            return Vec::new();
        };
        let mut ready = Vec::new();
        let mut missing = Vec::new();
        for layer in config.build.layer {
            let Some(out) = self.output(&layer) else {
                continue;
            };
            if out.is_dir() {
                let _ = File::open(&out).and_then(|f| f.set_modified(std::time::SystemTime::now()));
                ready.push(tsrc_ws::Layer {
                    dir: layer.dir.into(),
                    base: out,
                });
            } else if claim(&out) {
                missing.push((layer, out));
            }
        }
        if !missing.is_empty() {
            std::thread::spawn(move || {
                for (layer, out) in missing {
                    if let Err(error) = self.build(&layer, &out) {
                        tracing::warn!("tsrc warm build of {}: {error}", layer.dir);
                    }
                    release(&out);
                }
                self.gc();
            });
        }
        ready
    }

    /// Where the warm build of `layer` lives, keyed by its command and the content of its keys.
    fn output(&self, layer: &tsrc_config::BuildLayer) -> Option<PathBuf> {
        let mut id = format!("{}\0{}\0", layer.dir, layer.warm);
        for key in &layer.key {
            let blob = git(&self.root, &["rev-parse", &format!("{}:{key}", self.sha)])
                .unwrap_or_else(|_| "-".to_owned());
            let _ = writeln!(id, "{key}\0{blob}");
        }
        let hash = hash(&id)?;
        Some(
            self.cache
                .join(format!("{}-{}", layer.dir.replace('/', "_"), &hash[..16])),
        )
    }

    fn build(&self, layer: &tsrc_config::BuildLayer, out: &Path) -> Result<(), String> {
        fs::create_dir_all(&self.cache).map_err(|e| e.to_string())?;
        let name = out.file_name().unwrap_or_default().to_string_lossy();
        let seed = self
            .cache
            .join(format!(".seed-{}-{name}", std::process::id()));
        let ws = tsrc_ws::Workspace::create(
            &self.git_dir,
            &self.sha,
            &self.snapshot,
            &seed,
            Path::new(tsrc_ws::DEFAULT_WORK),
        )
        .map_err(|e| format!("{e:#}"))?;
        let status = ws
            .command(
                &[],
                &["nice", "-n", "19", "sh", "-c", layer.warm.as_str()],
                &self.fuse,
            )
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        let result = match status {
            Ok(s) if s.success() => {
                let produced = ws.dir.join("u").join(&layer.dir);
                if !produced.is_dir() {
                    Err(format!("`{}` did not produce {}", layer.warm, layer.dir))
                } else if fs::rename(&produced, out).is_err() && !out.is_dir() {
                    Err(format!(
                        "could not move the warm build to {}",
                        out.display()
                    ))
                } else {
                    Ok(())
                }
            }
            Ok(s) => Err(format!("`{}` failed: {s}", layer.warm)),
            Err(e) => Err(e.to_string()),
        };
        let _ = ws.destroy_command().status();
        result
    }

    /// Removes the seeds of dead processes and the warm builds beyond the [`KEEP`] most recent.
    fn gc(&self) {
        let Ok(entries) = fs::read_dir(&self.cache) else {
            return;
        };
        let mut warm = Vec::new();
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if let Some(rest) = name.strip_prefix(".seed-") {
                let pid = rest.split('-').next().unwrap_or_default();
                if !Path::new("/proc").join(pid).exists() {
                    let ws = tsrc_ws::Workspace::open(entry.path(), tsrc_ws::DEFAULT_WORK);
                    let _ = ws.destroy_command().status();
                }
            } else if let Ok(modified) = entry.metadata().and_then(|m| m.modified()) {
                warm.push((modified, entry.path()));
            }
        }
        warm.sort_by_key(|w| std::cmp::Reverse(w.0));
        for (_, path) in warm.into_iter().skip(KEEP) {
            if BUILDING
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .as_ref()
                .is_some_and(|b| b.contains(&path))
            {
                continue;
            }
            let _ = fs::remove_dir_all(&path);
        }
    }
}

fn claim(out: &Path) -> bool {
    let mut building = BUILDING.lock().unwrap_or_else(PoisonError::into_inner);
    building
        .get_or_insert_with(HashSet::new)
        .insert(out.to_path_buf())
}

fn release(out: &Path) {
    let mut building = BUILDING.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(set) = building.as_mut() {
        set.remove(out);
    }
}

fn hash(text: &str) -> Option<String> {
    let mut child = Command::new("git")
        .args(["hash-object", "--stdin"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    child.stdin.take()?.write_all(text.as_bytes()).ok()?;
    let out = child.wait_with_output().ok()?;
    let hash = String::from_utf8(out.stdout).ok()?.trim().to_owned();
    (out.status.success() && hash.len() >= 16).then_some(hash)
}
