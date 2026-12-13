//! The cold reviewers before delivery (`tomorrow.role`, spec 3): when the main conversation ends
//! a turn that changed something risky, the agents of role `reviewer` (then `security`) judge the
//! diff in a fresh context. A `VERDICT: block`, or a report that opens on no verdict, sends the
//! model back to work with the report; the answer never leaves without the verdict.
//!
//! The review is proportionate: it runs when the diff touches security or authentication, data
//! or a migration, is large, changes source without tests, when the verification run ahead is
//! absent or red, or when `TMRW_REVIEW=always`; it is skipped otherwise (the `Review` tool stays).
//! `TMRW_REVIEW=never` turns the gate off: the phases of a workflow run with it, their script
//! reviews the work itself, once, instead of a judge started again at each write of each phase.
//! The judges run on the light model (`lightModel`, Sonnet by default) when the session runs on
//! Claude: they read and judge, they write nothing.
//! `TMRW_REVIEW_LINES` sets what is large (300 changed lines by default). Without a working copy
//! to read, it always runs. It reads the result of the verification that ran on this exact state
//! and does not run it again. Each decision is journaled ([`ColdReview`]).
//!
//! Only a turn that delivers code is reviewed: a change of the working copy or a commit outside
//! `.tmrw/` since the first write the gate has not judged yet ([`Base`]). A question, an answer,
//! git maintenance (worktrees, branches) are not. The gate sends the model back once per turn: a
//! second `block`, or a `block` on code it already blocked unchanged, is a warning for the person
//! and the turn ends. A report about something outside the diff (no remote, no code) is a remark.

use std::path::Path;
use std::sync::Weak;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tmrw_tools::{APPROVER, CALLER, Caller, REQUESTS, Steering};

use crate::Event;
use crate::agent::Session;
use crate::subagent::carried;
use crate::verification::{self, Checked};

/// How many times in a turn the reviewers may send the model back: the next `block` is a warning.
const ROUNDS: u32 = 1;
/// How long one judge may take: a judge that never answers (a prompt nobody sees, a hung tool) must
/// not hold the turn forever. It counts as a judge that failed, which blocks like one.
/// What the line that waits says while the reviewers judge: a key the web translates.
pub const REVIEWING: &str = "session.cold_review";
const JUDGE_LIMIT: Duration = Duration::from_secs(600);

/// The task of a cold reviewer on the diff of the working copy since `base` (a ref): from its
/// merge-base with HEAD, plus the untracked files; with no base, the uncommitted changes alone.
pub fn task(base: Option<&str>) -> String {
    let diff = match base {
        Some(base) => format!(
            "the diff from the merge-base with `{base}` (`git diff $(git merge-base HEAD {base})`, plus untracked files)"
        ),
        None => "the uncommitted changes (`git diff HEAD`, plus untracked files)".to_owned(),
    };
    format!(
        "Review the change made in this repository since its base: {diff}. You know nothing of how it \
was made. Read the diff and the code it touches; do not build nor run the tests: the verification \
below already ran on this exact state of the files. Your final report starts with one line, \
`VERDICT: ok` or `VERDICT: block`, followed by the findings. Block only on what the diff does: \
with no change to judge, or about the repository itself (its remote, its setup), answer \
`VERDICT: ok` and say it as a remark."
    )
}

/// The ref the diff of `root` starts from: the default branch of `origin`, else `origin/main` or
/// `origin/master`, else the local `main` or `master`; `None` when none exists. A repository
/// without remote has no `origin/main` (1 250 « Not a valid object name origin/main » in the
/// reviews of the VPS when the task named it).
pub async fn diff_base(root: &Path) -> Option<String> {
    if let Some(head) = git_text(
        root,
        &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"],
    )
    .await
    .map(|text| text.trim().to_owned())
    .filter(|name| !name.is_empty())
    {
        return Some(head);
    }
    for candidate in ["origin/main", "origin/master", "main", "master"] {
        if git_text(root, &["rev-parse", "--verify", "--quiet", candidate])
            .await
            .is_some()
        {
            return Some(candidate.to_owned());
        }
    }
    None
}

/// The task of a cold reviewer of the working copy `root`, on the diff since its base.
pub async fn cold_review_task(root: &Path) -> String {
    task(diff_base(root).await.as_deref())
}

/// The visual mode of the cold reviewer, for a change of the interface: it judges the captures of
/// the result, in a fresh context, with the card and the reference mockup only.
pub const VISUAL_TASK: &str = "Judge the rendering of the screens in the captures below, as a demanding \
designer who knows nothing of how they were made: open each capture and read the card; when the \
card names a reference mockup, compare to it. Do not read the code. Grade each point of this grid: \
hierarchy, alignment, spacing, contrast, consistency, states (empty, loading, error, hover), raw \
native controls, density, mobile, dark theme. Your final report starts with one line, \
`VERDICT: ok` or `VERDICT: brut` (raw: the rendering is not at the level of a finished product), \
followed by one remark per point to fix, each saying where and what to change.";

/// What a report says when it judges something outside the diff: a remark, never a block.
const BESIDE: &[&str] = &[
    "no origin",
    "no remote",
    "has no code",
    "no code change",
    "contains no code",
    "no diff",
    "diff is empty",
    "empty diff",
    "nothing to review",
    "brings no code",
    "adds no code",
];

/// Whether `report` blocks on something outside the diff (a repository without remote, a change
/// without code): read on its opening, where the reason stands.
pub fn beside_the_diff(report: &str) -> bool {
    let opening = report.chars().take(400).collect::<String>().to_lowercase();
    BESIDE.iter().any(|phrase| opening.contains(phrase))
}

/// The code before the first write the gate has not judged: `HEAD` and the state of the files
/// outside `.tmrw/`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Base {
    head: Option<String>,
    state: Option<u64>,
}

impl Base {
    pub(crate) async fn of(root: &Path) -> Self {
        Self {
            head: head(root).await,
            state: code_state(root).await,
        }
    }

    /// Whether `root` holds code delivered since this base: a commit touching a path outside
    /// `.tmrw/`, or files outside it that changed.
    pub(crate) async fn delivered(&self, root: &Path) -> bool {
        if let Some(base) = &self.head
            && head(root).await.as_ref() != Some(base)
        {
            let range = format!("{base}..HEAD");
            let touched = git_text(
                root,
                &[
                    "log",
                    "--format=",
                    "--name-only",
                    &range,
                    "--",
                    ".",
                    OUTSIDE,
                ],
            )
            .await
            .unwrap_or_default();
            if touched.lines().any(|line| !line.trim().is_empty()) {
                return true;
            }
        }
        let now = code_state(root).await;
        now != self.state && !code_paths(root).await.is_empty()
    }
}

/// The pathspec that leaves tmrw's own files out.
const OUTSIDE: &str = ":(exclude).tmrw";

async fn head(root: &Path) -> Option<String> {
    git_text(root, &["rev-parse", "HEAD"])
        .await
        .map(|text| text.trim().to_owned())
}

/// The paths changed in the working copy outside `.tmrw/`.
async fn code_paths(root: &Path) -> Vec<String> {
    verification::changed(root)
        .await
        .unwrap_or_default()
        .into_iter()
        .filter(|path| !path.starts_with(".tmrw/"))
        .collect()
}

/// A hash of the code as it stands outside `.tmrw/`: `HEAD`, its diff and the untracked files.
pub(crate) async fn code_state(root: &Path) -> Option<u64> {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let diff = git_text(root, &["diff", "HEAD", "--binary", "--", ".", OUTSIDE]).await?;
    let mut hasher = DefaultHasher::new();
    head(root).await.hash(&mut hasher);
    diff.hash(&mut hasher);
    for path in code_paths(root).await {
        path.hash(&mut hasher);
        tokio::fs::read(root.join(&path))
            .await
            .ok()
            .hash(&mut hasher);
    }
    Some(hasher.finish())
}

/// Paths whose change touches security or authentication.
const SENSITIVE: &[&str] = &[
    "auth",
    "security",
    "secret",
    "crypt",
    "token",
    "password",
    "credential",
    "permission",
    "sandbox",
    "policy",
    "oauth",
    "login",
];
/// Paths whose change touches data or its schema.
const DATA: &[&str] = &["migration", ".sql", "schema"];
/// Extensions of source files, which a change should come with tests for.
const SOURCE: &[&str] = &[
    "rs", "ts", "tsx", "js", "jsx", "py", "go", "java", "kt", "rb", "php", "cs", "swift", "c",
    "cc", "cpp", "h",
];

/// Why the cold review runs on a diff.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewTrigger {
    /// `TMRW_REVIEW=always`.
    Asked,
    /// No working copy to assess the diff in.
    Unassessed,
    Security,
    Data,
    Large,
    Untested,
    /// No verification ran on the current state of the files.
    Unverified,
    /// The verification of the current state failed.
    Red,
}

impl ReviewTrigger {
    /// Why the diff of `root` calls for a review, given the verification `checked` of its
    /// current state; `None` when nothing does.
    async fn of(root: &Path, checked: Option<&Checked>) -> Option<Self> {
        if std::env::var("TMRW_REVIEW").is_ok_and(|mode| mode == "always") {
            return Some(Self::Asked);
        }
        let paths = verification::changed(root).await?;
        let lowered = paths
            .iter()
            .map(|path| path.to_lowercase())
            .collect::<Vec<_>>();
        let any = |words: &[&str]| {
            lowered
                .iter()
                .any(|path| words.iter().any(|word| path.contains(word)))
        };
        if any(SENSITIVE) {
            return Some(Self::Security);
        }
        if any(DATA) {
            return Some(Self::Data);
        }
        let diff = git_text(root, &["diff", "HEAD"]).await.unwrap_or_default();
        let mut changed = diff
            .lines()
            .filter(|line| {
                (line.starts_with('+') && !line.starts_with("+++"))
                    || (line.starts_with('-') && !line.starts_with("---"))
            })
            .count();
        let untracked = git_text(root, &["ls-files", "--others", "--exclude-standard"])
            .await
            .unwrap_or_default();
        let mut added_tests = diff
            .lines()
            .any(|line| line.starts_with('+') && line.contains("#[") && line.contains("test"));
        for path in untracked.lines() {
            let text = tokio::fs::read_to_string(root.join(path))
                .await
                .unwrap_or_default();
            changed += text.lines().count();
            added_tests |= text.contains("#[test]") || text.contains("#[tokio::test]");
        }
        let large = std::env::var("TMRW_REVIEW_LINES")
            .ok()
            .and_then(|lines| lines.parse().ok())
            .unwrap_or(300);
        if changed > large {
            return Some(Self::Large);
        }
        let tested = added_tests
            || lowered
                .iter()
                .any(|path| path.contains("test") || path.contains("spec"));
        let source = lowered.iter().any(|path| {
            Path::new(path)
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| SOURCE.contains(&ext))
        });
        if source && !tested {
            return Some(Self::Untested);
        }
        match checked {
            None => Some(Self::Unverified),
            Some(checked) if !checked.passed() => Some(Self::Red),
            Some(_) => None,
        }
    }
}

async fn git_text(root: &Path, args: &[&str]) -> Option<String> {
    let output = tokio::process::Command::new("git")
        .arg("--no-optional-locks")
        .arg("-C")
        .arg(root)
        .args(args)
        .kill_on_drop(true)
        .output()
        .await
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

/// One decision of the cold review, as the journal keeps it: what triggered it (`None`: skipped),
/// its verdict, whether it judged the correction of a change a review blocked, and how long it
/// took, verification included.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColdReview {
    pub trigger: Option<ReviewTrigger>,
    /// `ok`, `block`, or `skipped`.
    pub verdict: String,
    pub after_block: bool,
    pub ms: u64,
}

/// What a review found: why it ran, and the reports that block delivery.
struct Judged {
    trigger: Option<ReviewTrigger>,
    blocking: Vec<String>,
    ms: u64,
}

/// The cold review of the diff as it stood after the last change of the turn, started while the
/// model writes its answer. Dropping it stops the reviewers: a change that follows makes it stale.
pub(crate) struct ReviewAhead(tokio::task::JoinHandle<Judged>);

impl ReviewAhead {
    /// What it found, or `None` when it did not finish (it is run again then).
    async fn judged(mut self) -> Option<Judged> {
        (&mut self.0).await.ok()
    }
}

impl Drop for ReviewAhead {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Whether a report opens on `VERDICT: ok`.
pub fn approves(report: &str) -> bool {
    report
        .lines()
        .find(|line| !line.trim().is_empty())
        .map(|line| line.trim_matches(|c: char| c.is_whitespace() || "*`#>_".contains(c)))
        .and_then(|line| line.strip_prefix("VERDICT:"))
        .is_some_and(|word| {
            word.trim_matches(|c: char| c.is_whitespace() || "*`_.".contains(c))
                .eq_ignore_ascii_case("ok")
        })
}

/// Whether `TMRW_REVIEW` turns the gate off.
fn gate_off(mode: Option<&str>) -> bool {
    mode == Some("never")
}

/// What steers the judges: the light model of the settings of `root` (`lightModel`, else
/// [`crate::LIGHT_MODEL`]) at medium effort, when the session runs on another Claude model; a
/// session on another provider, or already on it, leaves its judges as they are.
fn judge_steering(root: Option<&Path>, session_model: &str) -> Steering {
    let light = root
        .and_then(|root| {
            let dirs = tmrw_config::Dirs::from_env().ok()?;
            tmrw_config::Config::load(root, dirs.config())
                .light_model()
                .ok()
                .flatten()
                .map(str::to_owned)
        })
        .unwrap_or_else(|| crate::LIGHT_MODEL.to_owned());
    match crate::steering::other_claude_model(session_model, &light) {
        Some(model) => Steering {
            model: Some(model),
            effort: Some(tmrw_provider::Effort::Medium),
        },
        None => Steering::default(),
    }
}

impl Session {
    /// The review of the diff by every judge, as a task of its own, once the verification of the
    /// current state settled. `None` when no judge applies or `TMRW_REVIEW=never`.
    fn judging(&self) -> Option<impl Future<Output = Judged> + Send + 'static> {
        if gate_off(std::env::var("TMRW_REVIEW").ok().as_deref()) {
            return None;
        }
        let forker = self.forker.as_ref().and_then(Weak::upgrade)?;
        let judges = forker.judges();
        if judges.is_empty() {
            return None;
        }
        let caller = Caller {
            session: self.caller.0.clone(),
            model: self.caller.1.clone(),
            depth: self.depth,
            call: "".into(),
            prompt_id: self.hooks.prompt_id().cloned(),
            effort: self.effort.in_force(),
            agent_type: self.hooks.agent_type().map(Into::into),
        };
        let (requests, approver) = (self.requests.clone(), self.approver.clone());
        let (settled, root) = match &self.verification {
            Some(verification) => (Some(verification.settled()), verification.root()),
            None => (None, None),
        };
        let steering = judge_steering(root.as_deref(), &self.caller.1);
        Some(carried(async move {
            let started = Instant::now();
            // A verification that does not settle in time is no verification: the judges read the
            // diff alone rather than hold the turn.
            let checked = match settled {
                Some(settled) => tokio::time::timeout(JUDGE_LIMIT, settled)
                    .await
                    .ok()
                    .flatten(),
                None => None,
            };
            let trigger = match &root {
                Some(root) => ReviewTrigger::of(root, checked.as_ref()).await,
                None => Some(ReviewTrigger::Unassessed),
            };
            let mut blocking = Vec::new();
            if trigger.is_some() {
                let task = match &root {
                    Some(root) => cold_review_task(root).await,
                    None => self::task(None),
                };
                let task = match &checked {
                    Some(checked) => format!(
                        "{task}\n\nVerification `{}` on this state: {}.\n{}",
                        checked.command(),
                        if checked.passed() { "passed" } else { "failed" },
                        checked.tail()
                    ),
                    None => format!(
                        "{task}\n\nNo verification is available for this state: do not run one, judge the diff."
                    ),
                };
                for judge in judges {
                    let caller = Caller {
                        call: format!("delivery-{judge}").into(),
                        ..caller.clone()
                    };
                    let run = CALLER.scope(
                        caller,
                        REQUESTS.scope(
                            requests.clone(),
                            forker.fork(
                                &judge,
                                "Review before delivery",
                                task.clone(),
                                steering.clone(),
                            ),
                        ),
                    );
                    let report = match &approver {
                        Some(approver) => {
                            tokio::time::timeout(JUDGE_LIMIT, APPROVER.scope(approver.clone(), run))
                                .await
                        }
                        None => tokio::time::timeout(JUDGE_LIMIT, run).await,
                    };
                    match report {
                        Ok(Ok(report)) if approves(&report) || beside_the_diff(&report) => {}
                        Ok(Ok(report)) => {
                            blocking.push(format!("The `{judge}` agent reported:\n{report}"))
                        }
                        Ok(Err(error)) => {
                            blocking.push(format!("The `{judge}` agent failed: {error}"))
                        }
                        Err(_) => blocking.push(format!(
                            "The `{judge}` agent did not answer within {} minutes.",
                            JUDGE_LIMIT.as_secs() / 60
                        )),
                    }
                }
            }
            Judged {
                trigger,
                blocking,
                ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
            }
        }))
    }

    /// A call that may have changed the worktree just ended: the verification starts again, and
    /// the cold review with it, beside the model's next answer; a review of an older diff stops.
    pub(crate) fn changed(&mut self) {
        if let Some(verification) = self.verification.as_mut() {
            verification.changed(self.tools.verifier().cloned());
        }
        self.ahead = None;
        if self.depth > 0 {
            return;
        }
        self.ahead = self
            .judging()
            .map(|review| ReviewAhead(tokio::spawn(review)));
    }

    /// The code as it stands before a write, for the gate to tell what the turn delivered.
    pub(crate) async fn code_base(&self) -> Option<Base> {
        let root = self.verification.as_ref()?.root()?;
        Some(Base::of(&root).await)
    }

    /// Whether the turn delivered code since the first write the gate has not judged; without a
    /// working copy to read, nothing shows it did.
    async fn delivered(&self) -> bool {
        let Some(root) = self.verification.as_ref().and_then(|v| v.root()) else {
            return false;
        };
        match &self.base {
            Some(base) => base.delivered(&root).await,
            None => !code_paths(&root).await.is_empty(),
        }
    }

    /// The judged writes are behind: the next turn starts from a clean slate.
    fn judged_writes(&mut self) {
        self.reviews = 0;
        self.wrote = false;
        self.base = None;
    }

    /// The reports that block delivery, `None` when every judge approves, none applies, the turn
    /// delivered no code or the reviewers already sent the model back this turn (their report is
    /// a warning then). A review started ahead on the same diff gives its verdict; otherwise the
    /// judges run now.
    pub(crate) async fn cold_review(&mut self, worked: bool) -> Option<String> {
        let ahead = self.ahead.take();
        if self.depth > 0 || !worked || !self.wrote {
            self.reviews = 0;
            return None;
        }
        if !self.delivered().await {
            self.judged_writes();
            return None;
        }
        let review = self.judging()?;
        let _ = self
            .emit(Event::HookStatus {
                session_id: self.id.clone(),
                message: Some(REVIEWING.into()),
            })
            .await;
        let judged = match ahead {
            Some(ahead) => match ahead.judged().await {
                Some(judged) => judged,
                None => review.await,
            },
            None => review.await,
        };
        let _ = self
            .emit(Event::HookStatus {
                session_id: self.id.clone(),
                message: None,
            })
            .await;
        let verdict = match (judged.trigger, judged.blocking.is_empty()) {
            (None, _) => "skipped",
            (Some(_), true) => "ok",
            (Some(_), false) => "block",
        };
        if let Some(journal) = &self.journal {
            let record = ColdReview {
                trigger: judged.trigger,
                verdict: verdict.into(),
                after_block: self.reviews > 0,
                ms: judged.ms,
            };
            journal.cold_review(&self.id, &record).await;
        }
        if judged.blocking.is_empty() {
            self.blocked = None;
            self.judged_writes();
            return None;
        }
        let root = self.verification.as_ref().and_then(|v| v.root());
        let state = match &root {
            Some(root) => code_state(root).await,
            None => None,
        };
        if self.reviews >= ROUNDS || (state.is_some() && state == self.blocked) {
            let _ = self
                .emit(Event::HookWarning {
                    session_id: self.id.clone(),
                    message: format!(
                        "Cold reviewers still block the change; delivered as is.\n\n{}",
                        judged.blocking.join("\n\n")
                    ),
                })
                .await;
            self.blocked = state;
            self.judged_writes();
            return None;
        }
        self.blocked = state;
        self.reviews += 1;
        Some(format!(
            "Before delivery, cold reviewers blocked the change. Fix what they found, then finish.\n\n{}",
            judged.blocking.join("\n\n")
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::{Base, approves, beside_the_diff, gate_off, judge_steering};
    use std::path::Path;
    use std::process::Command;

    fn git(root: &Path, args: &[&str]) {
        let status = Command::new("git")
            .arg("-C")
            .arg(root)
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args(args)
            .status()
            .unwrap();
        assert!(status.success());
    }

    fn repository() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        git(dir.path(), &["init", "-q"]);
        std::fs::write(dir.path().join("lib.rs"), "fn a() {}\n").unwrap();
        git(dir.path(), &["add", "."]);
        git(dir.path(), &["commit", "-qm", "init"]);
        dir
    }

    #[tokio::test]
    async fn a_turn_of_git_maintenance_or_tmrw_files_delivers_no_code() {
        let dir = repository();
        let root = dir.path();
        let base = Base::of(root).await;
        git(root, &["branch", "tidy"]);
        git(root, &["branch", "-D", "tidy"]);
        std::fs::create_dir_all(root.join(".tmrw/backlog")).unwrap();
        std::fs::write(root.join(".tmrw/backlog/x.md"), "item").unwrap();
        git(root, &["add", "."]);
        git(root, &["commit", "-qm", "backlog"]);
        assert!(!base.delivered(root).await);
    }

    #[tokio::test]
    async fn a_commit_or_a_change_of_code_is_delivered() {
        let dir = repository();
        let root = dir.path();
        let base = Base::of(root).await;
        std::fs::write(root.join("lib.rs"), "fn b() {}\n").unwrap();
        assert!(base.delivered(root).await);
        git(root, &["commit", "-qam", "b"]);
        assert!(base.delivered(root).await);
    }

    #[tokio::test]
    async fn code_dirty_before_the_turn_is_not_delivered_by_it() {
        let dir = repository();
        let root = dir.path();
        std::fs::write(root.join("lib.rs"), "fn c() {}\n").unwrap();
        let base = Base::of(root).await;
        assert!(!base.delivered(root).await);
    }

    #[test]
    fn a_verdict_about_the_repository_is_a_remark() {
        assert!(beside_the_diff(
            "VERDICT: block\nThe change has no code in it."
        ));
        assert!(beside_the_diff(
            "VERDICT: block\nThe repository has no origin."
        ));
        assert!(!beside_the_diff(
            "VERDICT: block\n`parse` panics on empty input."
        ));
    }

    #[tokio::test]
    async fn the_diff_of_a_repository_without_remote_starts_from_its_local_branch() {
        let dir = repository();
        let root = dir.path();
        git(root, &["branch", "-M", "main"]);
        git(root, &["checkout", "-qb", "step"]);
        assert_eq!(super::diff_base(root).await.as_deref(), Some("main"));
        let task = super::cold_review_task(root).await;
        assert!(task.contains("git merge-base HEAD main"), "{task}");
        assert!(!task.contains("origin/main"), "{task}");
        assert!(super::task(None).contains("git diff HEAD"));
    }

    #[test]
    fn the_phases_of_a_workflow_turn_the_gate_off() {
        assert!(gate_off(Some("never")));
        assert!(!gate_off(Some("always")));
        assert!(!gate_off(None));
    }

    #[test]
    fn the_judges_of_a_claude_session_run_on_the_light_model() {
        let steering = judge_steering(None, "claude-opus-5-5");
        assert_eq!(steering.model.as_deref(), Some(crate::LIGHT_MODEL));
        assert_eq!(steering.effort, Some(tmrw_provider::Effort::Medium));
        assert_eq!(
            judge_steering(None, "gpt-6").model,
            None,
            "another provider"
        );
        assert_eq!(
            judge_steering(None, crate::LIGHT_MODEL).model,
            None,
            "already on it"
        );
    }

    #[test]
    fn a_verdict_in_markdown_still_approves() {
        assert!(approves("VERDICT: ok\nnothing"));
        assert!(approves("\n**VERDICT: ok**\n"));
        assert!(approves("`VERDICT: OK.`"));
        assert!(approves("## VERDICT: ok"));
        assert!(!approves("**VERDICT: block**"));
        assert!(!approves("Looks fine.\nVERDICT: ok"));
    }
}
