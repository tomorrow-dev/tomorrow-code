//! The build caches (`target`) of the worktrees nobody works in. One rule removes them: a cache
//! goes only when nothing wrote in it for as long as the rule says, and each removal is a row of
//! the journal (`build_cleanups`) with its size and its idle time. A cache of a running node, or
//! one younger than the rule, is never touched, whatever the disk says.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// Idle time that lets a cache go when the disk is short.
pub(super) const WHEN_SHORT: Duration = Duration::from_secs(2 * 3600);
/// Idle time that lets a cache go in the periodic sweep, short disk or not.
pub(super) const WHEN_STALE: Duration = Duration::from_secs(24 * 3600);
/// How often the periodic sweep looks.
pub(super) const SWEEP_EVERY: Duration = Duration::from_secs(3600);

/// The profiles cargo writes under `target`.
const PROFILES: [&str; 2] = ["debug", "release"];
/// What cargo adds files to while it builds.
const BUSY_DIRS: [&str; 3] = ["deps", ".fingerprint", "incremental"];

/// How long nothing wrote in the build cache `target`; `None` when it has no time to read.
pub(super) fn idle(target: &Path, now: SystemTime) -> Option<Duration> {
    let mut dirs = vec![target.to_path_buf()];
    for profile in PROFILES {
        let profile = target.join(profile);
        dirs.extend(BUSY_DIRS.iter().map(|dir| profile.join(dir)));
        dirs.push(profile);
    }
    let newest = dirs
        .iter()
        .filter_map(|dir| std::fs::metadata(dir).ok()?.modified().ok())
        .max()?;
    Some(now.duration_since(newest).unwrap_or_default())
}

fn weight(dir: &Path) -> u64 {
    let mut total = 0;
    let mut pending = vec![dir.to_path_buf()];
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

/// Removes the build cache of each of `trees` that has been idle for `min_idle` at least, and
/// writes each removal to the journal at `journal`. Returns the bytes freed.
pub(super) fn free(
    journal: &Path,
    trees: &[PathBuf],
    min_idle: Duration,
    reason: &str,
    now: SystemTime,
) -> u64 {
    let log = tmrw_store::Journal::open(journal).ok();
    let mut freed = 0;
    for tree in trees {
        let target = tree.join("target");
        if !target.is_dir() {
            continue;
        }
        let Some(idle) = idle(&target, now).filter(|idle| *idle >= min_idle) else {
            continue;
        };
        let bytes = weight(&target);
        if let Err(error) = std::fs::remove_dir_all(&target) {
            tracing::warn!("cannot remove {}: {error}", target.display());
            continue;
        }
        freed += bytes;
        if let Some(log) = &log {
            let _ =
                log.record_build_cleanup(&target.to_string_lossy(), bytes, idle.as_secs(), reason);
        }
    }
    freed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree_with_cache(root: &Path, name: &str, age: Duration, now: SystemTime) -> PathBuf {
        let tree = root.join(name);
        let deps = tree.join("target/debug/deps");
        std::fs::create_dir_all(&deps).unwrap();
        std::fs::write(deps.join("libx.rlib"), vec![0u8; 1000]).unwrap();
        let old = now - age;
        for dir in [&deps, &tree.join("target/debug"), &tree.join("target")] {
            std::fs::File::open(dir).unwrap().set_modified(old).unwrap();
        }
        tree
    }

    #[test]
    fn only_a_cache_idle_for_the_rule_goes_and_the_journal_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let now = SystemTime::now();
        let old = tree_with_cache(dir.path(), "old", Duration::from_secs(5 * 3600), now);
        let fresh = tree_with_cache(dir.path(), "fresh", Duration::from_secs(600), now);
        let journal = dir.path().join("journal.db");
        let freed = free(
            &journal,
            &[old.clone(), fresh.clone()],
            WHEN_SHORT,
            "disk short",
            now,
        );
        assert_eq!(freed, 1000);
        assert!(!old.join("target").exists());
        assert!(fresh.join("target").exists(), "a young cache stays");
        let rows = tmrw_store::Journal::open(&journal)
            .unwrap()
            .build_cleanups(10)
            .unwrap();
        assert_eq!(rows.len(), 1);
        assert!(rows[0].path.ends_with("old/target"));
        assert!(rows[0].idle_secs >= 5 * 3600);
        assert_eq!(rows[0].reason, "disk short");
    }
}
