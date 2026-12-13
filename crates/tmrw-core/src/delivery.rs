//! The cold reviewers before delivery (`tomorrow.role`, spec 3): when the main conversation ends
//! a turn that changed something risky, the agents of role `reviewer` (then `security`) judge the
//! diff in a fresh context. A `VERDICT: block`, or a report that opens on no verdict, sends the
//! model back to work with the report; the answer never leaves without the verdict.
//!
//! The review is proportionate: it runs when the diff touches security or authentication, data
//! or a migration, is large, changes source without tests, when the verification run ahead is
//! absent or red, or when `TMRW_REVIEW=always`; it is skipped otherwise (the `Review` tool stays).
//! `TMRW_REVIEW_LINES` sets what is large (300 changed lines by default). Without a working copy
//! to read, it always runs. It reads the result of the verification that ran on this exact state
//! and does not run it again. Each decision is journaled ([`ColdReview`]).

use std::path::Path;
use std::sync::Weak;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tmrw_tools::{APPROVER, CALLER, Caller, REQUESTS, Steering};

use crate::agent::Session;
use crate::subagent::carried;
use crate::verification::{self, Checked};

/// How many times in a row reviewers may send the model back before the turn ends anyway.
const ROUNDS: u32 = 3;
/// How long one judge may take: a judge that never answers (a prompt nobody sees, a hung tool) must
/// not hold the turn forever. It counts as a judge that failed, which blocks like one.
const JUDGE_LIMIT: Duration = Duration::from_secs(600);

pub const TASK: &str = "Review the change made in this repository since its base: the diff from the \
merge-base with the target branch (`git diff $(git merge-base HEAD origin/main)`, plus untracked \
files). You know nothing of how it was made. Read the diff and the code it touches; do not build \
nor run the tests: the verification below already ran on this exact state of the files. Your \
final report starts with one line, `VERDICT: ok` or `VERDICT: block`, followed by the findings.";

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

impl Session {
    /// The review of the diff by every judge, as a task of its own, once the verification of the
    /// current state settled. `None` when no judge applies.
    fn judging(&self) -> Option<impl Future<Output = Judged> + Send + 'static> {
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
                let task = match &checked {
                    Some(checked) => format!(
                        "{TASK}\n\nVerification `{}` on this state: {}.\n{}",
                        checked.command(),
                        if checked.passed() { "passed" } else { "failed" },
                        checked.tail()
                    ),
                    None => format!(
                        "{TASK}\n\nNo verification is available for this state: do not run one, judge the diff."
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
                                Steering::default(),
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
                        Ok(Ok(report)) if approves(&report) => {}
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
        if self.depth > 0 || self.reviews >= ROUNDS {
            return;
        }
        self.ahead = self
            .judging()
            .map(|review| ReviewAhead(tokio::spawn(review)));
    }

    /// The reports that block delivery, `None` when every judge approves, none applies or the
    /// diff calls for no review. A review started ahead on the same diff gives its verdict;
    /// otherwise the judges run now.
    pub(crate) async fn cold_review(&mut self, worked: bool) -> Option<String> {
        let ahead = self.ahead.take();
        if self.depth > 0 || !worked || !self.wrote {
            self.reviews = 0;
            return None;
        }
        let review = self.judging()?;
        if self.reviews >= ROUNDS {
            self.reviews = 0;
            return None;
        }
        let judged = match ahead {
            Some(ahead) => match ahead.judged().await {
                Some(judged) => judged,
                None => review.await,
            },
            None => review.await,
        };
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
            self.reviews = 0;
            self.wrote = false;
            return None;
        }
        self.reviews += 1;
        Some(format!(
            "Before delivery, cold reviewers blocked the change. Fix what they found, then finish.\n\n{}",
            judged.blocking.join("\n\n")
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::approves;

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
