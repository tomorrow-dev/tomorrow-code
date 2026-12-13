//! Proofs in the background while an agent works (ADR 0023, « preuves en continu »): each time the
//! worktree of a running step changes, the proof commands of its criteria run again off the beat
//! and their outcome lands in the ledger, so the card shows the criteria turn green as they pass.
//! The tests of the packages the diff touches run after them, so the guard finds a warm build and
//! a failure shows in the log before the agent hands its work in.
//! Nothing runs while the worktree stays as it was or while a run of the same step is going; the
//! complete proof still runs once, at the guard, before the merge.

use std::collections::{BTreeMap, BTreeSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

use super::review::{BranchView, Proof};
use tmrw_store::{Criterion, MissionLedger};

/// One run of the proofs of a step: where it runs and what it proves.
pub(super) struct ProofRun {
    pub journal: PathBuf,
    pub mission: String,
    pub worktree: PathBuf,
    pub criteria: Vec<Criterion>,
    pub env: Vec<(String, String)>,
    /// The test commands of the packages the diff touches.
    pub tests: Vec<String>,
}

/// The background proofs of the running steps, keyed by node.
#[derive(Default)]
pub(super) struct LiveProofs {
    /// The state of the worktree each step was last proven on.
    seen: BTreeMap<i64, u64>,
    /// The steps whose proofs run now.
    running: Arc<Mutex<BTreeSet<i64>>>,
}

impl LiveProofs {
    /// Starts the proofs of `node` in the background when its worktree changed since the last run
    /// and none runs; returns whether a run started.
    pub(super) fn watch(&mut self, node: i64, run: ProofRun) -> bool {
        if run.tests.is_empty() && !run.criteria.iter().any(|c| c.proof_command.is_some()) {
            return false;
        }
        let Some(state) = fingerprint(&run.worktree) else {
            return false;
        };
        if self.seen.get(&node) == Some(&state) {
            return false;
        }
        {
            let mut running = self.running.lock().unwrap_or_else(|e| e.into_inner());
            if !running.insert(node) {
                return false;
            }
        }
        self.seen.insert(node, state);
        let running = Arc::clone(&self.running);
        std::thread::spawn(move || {
            run.prove();
            running
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&node);
        });
        true
    }

    /// Forgets the steps that no longer run.
    pub(super) fn keep(&mut self, live: &BTreeSet<i64>) {
        self.seen.retain(|node, _| live.contains(node));
    }
}

impl ProofRun {
    fn prove(self) {
        let Ok(ledger) = MissionLedger::open(&self.journal) else {
            return;
        };
        let view = BranchView::of(&self.worktree);
        for criterion in self.criteria {
            let Some(command) = &criterion.proof_command else {
                continue;
            };
            let script = BranchView::script(view.as_ref(), command);
            let outcome = Proof::run(&script, &self.worktree, &self.env);
            let _ = ledger.record_proof(&self.mission, &criterion.id, outcome == Proof::Passes);
        }
        if let Some(command) = super::review::first_failing(&self.tests, &self.worktree, &self.env)
        {
            tracing::info!(mission = %self.mission, %command, "background tests fail");
        }
    }
}

/// The files `worktree` changed since `base`, committed or not, tracked or not.
pub(super) fn touched_files(worktree: &Path, base: &str) -> Vec<String> {
    let git = |args: &[&str]| {
        Command::new("git")
            .arg("-C")
            .arg(worktree)
            .args(args)
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
            .unwrap_or_default()
    };
    let mut files: BTreeSet<String> = git(&["diff", "--name-only", base])
        .lines()
        .map(str::to_owned)
        .collect();
    files.extend(
        git(&["ls-files", "--others", "--exclude-standard"])
            .lines()
            .map(str::to_owned),
    );
    files.into_iter().collect()
}

/// The state of `worktree`: its commit, its diff and the content of its untracked files.
fn fingerprint(worktree: &Path) -> Option<u64> {
    let git = |args: &[&str]| {
        let output = Command::new("git")
            .arg("-C")
            .arg(worktree)
            .args(args)
            .output()
            .ok()?;
        output.status.success().then_some(output.stdout)
    };
    let mut hasher = DefaultHasher::new();
    git(&["rev-parse", "HEAD"])?.hash(&mut hasher);
    git(&["diff", "HEAD"])?.hash(&mut hasher);
    let untracked = git(&["ls-files", "-z", "--others", "--exclude-standard"])?;
    for file in untracked.split(|b| *b == 0).filter(|f| !f.is_empty()) {
        file.hash(&mut hasher);
        if let Ok(text) = std::fs::read(worktree.join(String::from_utf8_lossy(file).as_ref())) {
            text.hash(&mut hasher);
        }
    }
    Some(hasher.finish())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let git = |args: &[&str]| {
            assert!(
                Command::new("git")
                    .arg("-C")
                    .arg(dir.path())
                    .args(args)
                    .output()
                    .unwrap()
                    .status
                    .success()
            );
        };
        git(&["init", "-q"]);
        git(&[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "0",
        ]);
        dir
    }

    #[test]
    fn a_change_of_the_worktree_changes_its_state_and_nothing_else_does() {
        let dir = repo();
        let before = fingerprint(dir.path()).unwrap();
        assert_eq!(fingerprint(dir.path()), Some(before));
        std::fs::write(dir.path().join("a"), "1").unwrap();
        let after = fingerprint(dir.path()).unwrap();
        assert_ne!(before, after);
        std::fs::write(dir.path().join("a"), "2").unwrap();
        assert_ne!(fingerprint(dir.path()), Some(after));
    }

    #[test]
    fn the_proofs_of_a_step_run_once_per_state_of_its_worktree_and_mark_its_criteria() {
        let dir = repo();
        let store = tempfile::tempdir().unwrap();
        let journal = store.path().join("journal.db");
        let ledger = MissionLedger::open(&journal).unwrap();
        let criterion = Criterion {
            id: "c1".into(),
            text: "a exists".into(),
            proof_command: Some("test -f a".into()),
            passes: false,
        };
        ledger.set_criterion("m", &criterion).unwrap();
        std::fs::write(dir.path().join("a"), "1").unwrap();
        let run = || ProofRun {
            journal: journal.clone(),
            mission: "m".into(),
            worktree: dir.path().to_path_buf(),
            criteria: vec![criterion.clone()],
            env: vec![],
            tests: vec![],
        };
        let mut live = LiveProofs::default();
        assert!(live.watch(1, run()));
        while live.running.lock().unwrap().contains(&1) {
            std::thread::yield_now();
        }
        assert!(ledger.criteria("m").unwrap()[0].passes);
        assert!(!live.watch(1, run()), "same worktree, no new run");
    }

    #[test]
    fn the_touched_files_hold_the_commits_the_diff_and_the_untracked_files() {
        let dir = repo();
        let base = String::from_utf8(
            Command::new("git")
                .arg("-C")
                .arg(dir.path())
                .args(["rev-parse", "HEAD"])
                .output()
                .unwrap()
                .stdout,
        )
        .unwrap();
        std::fs::create_dir(dir.path().join("p")).unwrap();
        std::fs::write(dir.path().join("p/new"), "1").unwrap();
        assert_eq!(touched_files(dir.path(), base.trim()), ["p/new"]);
    }
}
