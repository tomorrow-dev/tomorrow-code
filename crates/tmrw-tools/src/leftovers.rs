//! The folders a process leaves in the temporary folder: its scratch folder (`tmrw-<pid>`, see
//! [`crate::scratch_dir`]) and the runtime folders of its sandboxes (`tmrw-sandbox-*`, which name
//! their process in a `pid` file). A process removes its own as it exits; the daemon, as it
//! starts, removes those whose process is gone (a session killed, a crash).

use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::time::{Duration, SystemTime};

/// A sandbox folder of an older tmrw, which does not name its process, older than this and
/// without a live proxy socket belongs to a session that is gone.
const UNNAMED_AGE: Duration = Duration::from_secs(24 * 3600);

/// Removes the scratch folder and the sandbox folders of this process: a session takes its files
/// with it.
pub fn remove_own() {
    let me = std::process::id();
    sweep(&std::env::temp_dir(), |owner| owner == Owner::Process(me));
    tmrw_sandbox::remove_own_runtimes();
}

/// Removes the folders of the processes that are gone; returns how many went.
pub fn sweep_dead() -> usize {
    let listening = listening_sockets();
    let now = SystemTime::now();
    let scratch = sweep(&std::env::temp_dir(), |owner| match owner {
        Owner::Process(pid) => !Path::new("/proc").join(pid.to_string()).exists(),
        Owner::Unnamed { path, modified } => {
            now.duration_since(modified).unwrap_or_default() > UNNAMED_AGE
                && !listening.iter().any(|socket| socket.starts_with(path))
        }
    });
    scratch + tmrw_sandbox::sweep_runtimes()
}

#[derive(Debug, PartialEq)]
enum Owner<'a> {
    /// A scratch folder, named after its process.
    Process(u32),
    /// A sandbox folder of an older tmrw: nothing names its process.
    Unnamed {
        path: &'a Path,
        modified: SystemTime,
    },
}

/// The process a scratch folder belongs to: `tmrw-<pid>`, or `tmrw-<pid>-<n>` when the first name
/// was taken.
fn owner_of(name: &str) -> Option<u32> {
    let pid = |text: &str| {
        (!text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()))
            .then(|| text.parse().ok())
            .flatten()
    };
    let rest = name.strip_prefix("tmrw-")?;
    match rest.split_once('-') {
        Some((head, attempt)) => pid(attempt).and(pid(head)),
        None => pid(rest),
    }
}

/// Whether `path` (named `name`) is a sandbox folder of an older tmrw: no `pid` file names its
/// process.
fn unnamed_sandbox(name: &str, path: &Path) -> bool {
    name.starts_with("tmrw-sandbox-") && !path.join("pid").exists()
}

fn sweep(base: &Path, remove: impl Fn(Owner<'_>) -> bool) -> usize {
    let Ok(entries) = std::fs::read_dir(base) else {
        return 0;
    };
    let Ok(me) = std::fs::metadata("/proc/self").map(|meta| meta.uid()) else {
        return 0;
    };
    let mut removed = 0;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        let path = entry.path();
        // Only a real folder of this user: never one another user made, never through a link.
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if !meta.is_dir() || meta.uid() != me {
            continue;
        }
        let owner = match owner_of(name) {
            Some(pid) => Owner::Process(pid),
            None if unnamed_sandbox(name, &path) => Owner::Unnamed {
                path: &path,
                modified: meta.modified().unwrap_or_else(|_| SystemTime::now()),
            },
            None => continue,
        };
        if remove(owner) && std::fs::remove_dir_all(&path).is_ok() {
            removed += 1;
        }
    }
    removed
}

/// The paths of the Unix sockets someone listens on.
fn listening_sockets() -> Vec<std::path::PathBuf> {
    std::fs::read_to_string("/proc/net/unix")
        .unwrap_or_default()
        .lines()
        .skip(1)
        .filter_map(|line| line.split_whitespace().nth(7))
        .map(std::path::PathBuf::from)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scratch_folder_names_its_process() {
        assert_eq!(owner_of("tmrw-4242"), Some(4242));
        assert_eq!(owner_of("tmrw-4242-1"), Some(4242));
        for other in [
            "tmrw-sandbox-a1B2c3",
            "tmrw-e2e-x1",
            "tmrw-voice-12.wav",
            "tmrw-apply-12.index",
            "tmrw-perf-devices-12",
            "tmrw-",
            "tmrw-12-x",
            "other-12",
        ] {
            assert_eq!(owner_of(other), None, "{other}");
        }
    }

    #[test]
    fn the_folders_of_a_process_gone_go_those_of_a_live_one_stay() {
        let base = tempfile::tempdir().unwrap();
        let gone = gone_pid();
        let me = std::process::id();
        let dirs = [
            format!("tmrw-{gone}"),
            format!("tmrw-{gone}-1"),
            format!("tmrw-{me}"),
            "tmrw-sandbox-abcdef".to_owned(),
            "tmrw-sandbox-named".to_owned(),
            "tmrw-e2e-abc".to_owned(),
        ];
        for dir in &dirs {
            std::fs::create_dir(base.path().join(dir)).unwrap();
            std::fs::write(base.path().join(dir).join("file"), "x").unwrap();
        }
        // A sandbox folder that names its process is the sandbox's own to sweep.
        std::fs::write(base.path().join("tmrw-sandbox-named/pid"), gone.to_string()).unwrap();
        std::fs::write(base.path().join(format!("tmrw-{gone}0")), "a file").unwrap();
        let unnamed = std::cell::RefCell::new(Vec::new());
        let gone_only = |owner: Owner<'_>| match owner {
            Owner::Process(pid) => pid == gone,
            Owner::Unnamed { path, .. } => {
                unnamed.borrow_mut().push(path.to_path_buf());
                false
            }
        };
        assert_eq!(sweep(base.path(), gone_only), 2);
        let left: Vec<bool> = dirs
            .iter()
            .map(|dir| base.path().join(dir).exists())
            .collect();
        assert_eq!(left, [false, false, true, true, true, true]);
        assert_eq!(
            unnamed.into_inner(),
            [base.path().join("tmrw-sandbox-abcdef")]
        );
        assert_eq!(
            sweep(base.path(), |owner| owner == Owner::Process(me)),
            1,
            "a process takes its own folder as it exits"
        );
        assert!(base.path().join(format!("tmrw-{gone}0")).is_file());
    }

    /// A process id no process has: a child that ended.
    fn gone_pid() -> u32 {
        let mut child = std::process::Command::new("true").spawn().unwrap();
        let pid = child.id();
        child.wait().unwrap();
        pid
    }
}
