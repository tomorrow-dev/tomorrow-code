//! The token of heavy builds: at most [`SLOTS`] commands such as `cargo build` or `docker build`
//! run at once on the machine, whatever the session that starts them. A slot is an advisory lock
//! on a file of a shared folder, so that it holds across processes and goes with its holder.

use std::fs::{File, OpenOptions};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use fs4::{FileExt, TryLockError};

/// How many heavy builds run at once.
pub const SLOTS: usize = 2;

/// What counts as a heavy build when the project says nothing (`delivery.heavyCommands`).
pub const DEFAULT_PATTERNS: [&str; 7] = [
    "cargo build",
    "cargo test",
    "cargo clippy",
    "cargo check",
    "cargo nextest",
    "docker build",
    "pnpm build",
];

const POLL: Duration = Duration::from_millis(250);

/// Words that only wrap the command that follows them, with the flags they take.
const WRAPPERS: [&str; 8] = [
    "nice", "ionice", "time", "env", "sudo", "command", "exec", "flock",
];

/// Which commands are heavy builds, and the slots they wait for.
#[derive(Debug, Clone)]
pub struct HeavyBuilds {
    dir: PathBuf,
    patterns: Arc<Vec<Vec<String>>>,
}

/// A slot, held until it is dropped.
#[derive(Debug)]
pub struct HeavyToken {
    _file: File,
    /// How long the command waited for it.
    waited: Duration,
}

impl HeavyToken {
    /// What to tell the model when the command had to wait, else `None`.
    pub fn note(&self) -> Option<String> {
        (self.waited >= Duration::from_secs(1)).then(|| {
            format!(
                "Waited {} s for a heavy-build slot ({SLOTS} at most at once on this machine).",
                self.waited.as_secs()
            )
        })
    }
}

impl HeavyBuilds {
    /// Slots kept in `dir`; `patterns` are command prefixes (`cargo test`), the defaults when
    /// empty.
    pub fn new(dir: PathBuf, patterns: &[String]) -> Self {
        let words = |pattern: &str| {
            pattern
                .split_whitespace()
                .map(str::to_owned)
                .collect::<Vec<_>>()
        };
        let patterns: Vec<Vec<String>> = if patterns.is_empty() {
            DEFAULT_PATTERNS.iter().map(|p| words(p)).collect()
        } else {
            patterns.iter().map(|p| words(p)).collect()
        };
        Self {
            dir,
            patterns: Arc::new(patterns.into_iter().filter(|p| !p.is_empty()).collect()),
        }
    }

    /// Whether a `script` (commands joined by `&&`, `;`, `|`, newlines) runs a heavy build.
    pub fn is_heavy(&self, script: &str) -> bool {
        script
            .split(['\n', ';', '&', '|', '(', ')', '`'])
            .any(|segment| self.matches(segment))
    }

    fn matches(&self, segment: &str) -> bool {
        let words = Self::command_words(segment);
        self.patterns.iter().any(|pattern| {
            let mut rest = words.iter();
            pattern.iter().enumerate().all(|(index, wanted)| {
                // Flags and `+toolchain` between the words (`cargo +nightly test`).
                rest.by_ref()
                    .find(|word| index == 0 || !(word.starts_with('-') || word.starts_with('+')))
                    .is_some_and(|word| word == wanted)
            })
        })
    }

    /// The words of a segment past the variable assignments and the wrappers.
    fn command_words(segment: &str) -> Vec<&str> {
        let mut words = segment.split_whitespace().peekable();
        while let Some(word) = words.peek().copied() {
            let assignment = word.split_once('=').is_some_and(|(name, _)| {
                !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            });
            if assignment {
                words.next();
            } else if WRAPPERS.contains(&word) {
                words.next();
                // Their flags, and the number or file they take.
                while let Some(next) = words.peek().copied() {
                    let flag = next.starts_with('-');
                    let value = next.chars().all(|c| c.is_ascii_digit())
                        || (word == "flock" && next.starts_with('/'));
                    if flag || value {
                        words.next();
                    } else {
                        break;
                    }
                }
            } else {
                break;
            }
        }
        words.collect()
    }

    /// Waits for a free slot. `None` when the slots cannot be kept (no folder): the command runs
    /// unguarded rather than not at all.
    pub async fn acquire(&self) -> Option<HeavyToken> {
        tokio::fs::create_dir_all(&self.dir).await.ok()?;
        let files: Vec<File> = (0..SLOTS)
            .map(|slot| {
                OpenOptions::new()
                    .create(true)
                    .truncate(false)
                    .write(true)
                    .open(self.dir.join(format!("slot-{slot}.lock")))
            })
            .collect::<Result<_, _>>()
            .ok()?;
        let started = Instant::now();
        loop {
            for file in &files {
                match FileExt::try_lock(file) {
                    Ok(()) => {
                        // The lock goes with the file: it is kept by the token, not the loop.
                        return Some(HeavyToken {
                            _file: file.try_clone().ok()?,
                            waited: started.elapsed(),
                        });
                    }
                    Err(TryLockError::WouldBlock) => {}
                    Err(TryLockError::Error(_)) => return None,
                }
            }
            tokio::time::sleep(POLL).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn builds(patterns: &[&str]) -> HeavyBuilds {
        let patterns: Vec<String> = patterns.iter().map(|p| (*p).to_owned()).collect();
        HeavyBuilds::new(std::env::temp_dir(), &patterns)
    }

    #[test]
    fn the_defaults_tell_a_heavy_build_through_wrappers_and_chains() {
        let heavy = builds(&[]);
        for command in [
            "cargo build --release",
            "cd x && cargo test -p a",
            "RUSTC_WRAPPER= flock /tmp/q.lock nice -n 19 cargo check -j 2 --all-targets",
            "cargo +nightly clippy",
            "docker build .",
            "ls | pnpm build",
        ] {
            assert!(heavy.is_heavy(command), "{command}");
        }
        for command in [
            "cargo fmt",
            "echo cargo build",
            "docker ps",
            "pnpm install",
            "ls",
        ] {
            assert!(!heavy.is_heavy(command), "{command}");
        }
    }

    #[test]
    fn a_project_list_replaces_the_defaults() {
        let heavy = builds(&["make all"]);
        assert!(heavy.is_heavy("make all -j4"));
        assert!(!heavy.is_heavy("cargo build"));
    }

    #[tokio::test]
    async fn two_slots_at_most_and_a_dropped_token_frees_one() {
        let dir = tempfile::tempdir().expect("dir");
        let heavy = HeavyBuilds::new(dir.path().to_path_buf(), &[]);
        let first = heavy.acquire().await.expect("first");
        let _second = heavy.acquire().await.expect("second");
        let third = tokio::time::timeout(Duration::from_millis(600), heavy.acquire()).await;
        assert!(third.is_err(), "no third slot");
        drop(first);
        let third = tokio::time::timeout(Duration::from_secs(2), heavy.acquire()).await;
        assert!(matches!(third, Ok(Some(_))));
    }
}
