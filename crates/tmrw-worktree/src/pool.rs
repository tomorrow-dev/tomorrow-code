//! The warm pool: `pool-<n>` places in the worktrees folder of the repository (`service::home`), which stay between two branches.
//! A place is taken with `git switch -f -C <branch> <base>` and `git clean -fd`, so tracked and
//! untracked files are gone but the ignored ones (`target`, `node_modules`) stay warm.

use std::collections::HashMap;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

use fs4::{FileExt, TryLockError};

use crate::git::git;

/// One place of the pool, for the Système page and `tmrw doctor`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Slot {
    pub path: PathBuf,
    pub taken: bool,
    /// What the place weighs on disk, warm files included.
    pub bytes: u64,
}

fn place(home: &Path, number: usize) -> PathBuf {
    home.join(format!("pool-{number}"))
}

/// The number of a place from its path, if it is one of the pool's.
fn number(home: &Path, path: &Path) -> Option<usize> {
    let name = path.strip_prefix(home).ok()?;
    name.to_str()?.strip_prefix("pool-")?.parse().ok()
}

fn marker(git_dir: &Path, number: usize) -> PathBuf {
    git_dir.join("tmrw-pool").join(number.to_string())
}

/// The places this process holds, each by an exclusive `flock` on its marker: the lock goes with
/// the file, closed when the place is given back or when the process ends, so two agents never
/// share a place and a crashed one leaves none taken.
static HELD: LazyLock<Mutex<HashMap<PathBuf, File>>> = LazyLock::new(Mutex::default);

fn held() -> std::sync::MutexGuard<'static, HashMap<PathBuf, File>> {
    HELD.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The marker, opened without touching what it holds; `None` when it cannot be.
fn open(marker: &Path) -> Option<File> {
    if let Some(dir) = marker.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(marker)
        .ok()
}

/// A place is taken while a process, this one included, holds the lock of its marker.
fn taken(marker: &Path) -> bool {
    let Some(file) = open(marker) else {
        return false;
    };
    match FileExt::try_lock(&file) {
        Err(TryLockError::WouldBlock) => true,
        Err(_) => false,
        Ok(()) => {
            unlock(&file);
            false
        }
    }
}

/// Unlocks before the file closes. A `flock` belongs to the open file description, which a child
/// forked by another thread shares until its `exec`: closing our descriptor alone would leave the
/// place locked for that instant.
fn unlock(file: &File) {
    let _ = FileExt::unlock(file);
}

/// Locks the marker for this process, which keeps it until [`release`]; its pid is written in it
/// for whoever looks.
fn claim(marker: &Path) -> bool {
    use std::io::Write;
    let Some(mut file) = open(marker) else {
        return false;
    };
    if FileExt::try_lock(&file).is_err() {
        return false;
    }
    let _ = file
        .set_len(0)
        .and_then(|()| write!(file, "{}", std::process::id()));
    held().insert(marker.to_path_buf(), file);
    true
}

/// Unlocks the marker. The file stays: removing it would let another process lock a file no one
/// else can open again.
fn release(marker: &Path) {
    if let Some(file) = held().remove(marker) {
        unlock(&file);
    }
}

/// Takes a free place of `size` on `branch`, from `base`; `None` when all are taken.
pub(crate) async fn take(
    root: &Path,
    home: &Path,
    git_dir: &Path,
    size: usize,
    branch: &str,
    base: &str,
) -> Result<Option<PathBuf>, String> {
    for number in 1..=size {
        let marker = marker(git_dir, number);
        if !claim(&marker) {
            continue;
        }
        let path = place(home, number);
        return match prepare(root, &path, branch, base).await {
            Ok(()) => Ok(Some(path)),
            Err(error) => {
                release(&marker);
                Err(error)
            }
        };
    }
    Ok(None)
}

async fn prepare(root: &Path, path: &Path, branch: &str, base: &str) -> Result<(), String> {
    if !path.join(".git").exists() {
        let target = path.to_string_lossy().into_owned();
        git(root, &["worktree", "add", "--detach", &target, base]).await?;
    }
    git(path, &["switch", "-f", "-C", branch, base]).await?;
    git(path, &["clean", "-fdq"]).await.map(drop)
}

/// Gives the place at `path` back, off its branch and clean; false when it is not the pool's.
pub(crate) async fn give_back(home: &Path, git_dir: &Path, path: &Path) -> bool {
    let Some(number) = number(home, path) else {
        return false;
    };
    let left = git(path, &["switch", "-f", "--detach", "HEAD"]).await;
    let clean = git(path, &["clean", "-fdq"]).await;
    if let Err(error) = left.and(clean) {
        tracing::warn!("the pool place {} stays taken: {error}", path.display());
        return true;
    }
    release(&marker(git_dir, number));
    true
}

/// What each of the `size` places is.
pub(crate) async fn slots(home: &Path, git_dir: &Path, size: usize) -> Vec<Slot> {
    let mut found = Vec::new();
    for number in 1..=size {
        let path = place(home, number);
        if !path.join(".git").exists() {
            continue;
        }
        let bytes = {
            let path = path.clone();
            tokio::task::spawn_blocking(move || weight(&path))
                .await
                .unwrap_or(0)
        };
        found.push(Slot {
            taken: taken(&marker(git_dir, number)),
            path,
            bytes,
        });
    }
    found
}

/// Deletes the ignored files of the free places when the pool weighs more than `limit` bytes.
/// Returns how many places were purged.
pub(crate) async fn purge(home: &Path, git_dir: &Path, size: usize, limit: u64) -> usize {
    let all = slots(home, git_dir, size).await;
    if all.iter().map(|slot| slot.bytes).sum::<u64>() <= limit {
        return 0;
    }
    let mut purged = 0;
    for slot in all.iter().filter(|slot| !slot.taken) {
        match git(&slot.path, &["clean", "-fdxq"]).await {
            Ok(_) => purged += 1,
            Err(error) => tracing::warn!("cannot purge {}: {error}", slot.path.display()),
        }
    }
    purged
}

fn weight(path: &Path) -> u64 {
    let mut total = 0;
    let mut pending = vec![path.to_path_buf()];
    while let Some(dir) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => pending.push(entry.path()),
                Ok(kind) if kind.is_file() => {
                    total += entry.metadata().map_or(0, |meta| meta.len());
                }
                _ => {}
            }
        }
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_claimed_place_stays_taken_until_given_back() {
        let dir = tempfile::tempdir().unwrap();
        let marker = marker(dir.path(), 1);
        assert!(!taken(&marker));
        assert!(claim(&marker));
        assert!(taken(&marker));
        assert!(!claim(&marker), "a second agent never gets the same place");
        release(&marker);
        assert!(!taken(&marker));
        assert!(claim(&marker));
        release(&marker);
    }
}
