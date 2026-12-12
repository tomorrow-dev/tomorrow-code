//! The cold reviewers before delivery (`tomorrow.role`, spec 3): when the main conversation ends
//! a turn that did work, the agents of role `reviewer` (then `security`) judge the diff in a fresh
//! context. A `VERDICT: block`, or a report that opens on no verdict, sends the model back to work
//! with the report.

use std::sync::Weak;

use tmrw_tools::{APPROVER, CALLER, Caller, REQUESTS, Steering};

use crate::agent::Session;
use crate::subagent::carried;

/// How many times in a row reviewers may send the model back before the turn ends anyway.
const ROUNDS: u32 = 3;

pub const TASK: &str = "Review the change made in this repository since its base: the diff from the \
merge-base with the target branch (`git diff $(git merge-base HEAD origin/main)`, plus untracked \
files). You know nothing of how it was made. Your final report starts with one line, \
`VERDICT: ok` or `VERDICT: block`, followed by the findings.";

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

/// The cold review of the diff as it stood after the last change of the turn, started while the
/// model writes its answer. Dropping it stops the reviewers: a change that follows makes it stale.
pub(crate) struct ReviewAhead(tokio::task::JoinHandle<Vec<String>>);

impl ReviewAhead {
    /// The blocking reports, or `None` when the review did not finish (it is run again then).
    async fn blocking(mut self) -> Option<Vec<String>> {
        (&mut self.0).await.ok()
    }
}

impl Drop for ReviewAhead {
    fn drop(&mut self) {
        self.0.abort();
    }
}

impl Session {
    /// The review of the diff by every judge, as a task of its own: the blocking reports. `None`
    /// when no judge applies.
    fn judging(&self) -> Option<impl Future<Output = Vec<String>> + Send + 'static> {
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
        Some(carried(async move {
            let mut blocking = Vec::new();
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
                            TASK.into(),
                            Steering::default(),
                        ),
                    ),
                );
                let report = match &approver {
                    Some(approver) => APPROVER.scope(approver.clone(), run).await,
                    None => run.await,
                };
                match report {
                    Ok(report) if approves(&report) => {}
                    Ok(report) => blocking.push(format!("The `{judge}` agent reported:\n{report}")),
                    Err(error) => blocking.push(format!("The `{judge}` agent failed: {error}")),
                }
            }
            blocking
        }))
    }

    /// A call that may have changed the worktree just ended: the cold reviewers start on the diff
    /// now, beside the model's next answer, and a review of an older diff stops.
    pub(crate) fn review_ahead(&mut self) {
        self.ahead = None;
        if self.depth > 0 || self.reviews >= ROUNDS {
            return;
        }
        self.ahead = self
            .judging()
            .map(|review| ReviewAhead(tokio::spawn(review)));
    }

    /// The reports that block delivery, `None` when every judge approves or none applies. A
    /// review started ahead on the same diff gives its verdict; otherwise the judges run now.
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
        let blocking = match ahead {
            Some(ahead) => match ahead.blocking().await {
                Some(blocking) => blocking,
                None => review.await,
            },
            None => review.await,
        };
        if blocking.is_empty() {
            self.reviews = 0;
            self.wrote = false;
            return None;
        }
        self.reviews += 1;
        Some(format!(
            "Before delivery, cold reviewers blocked the change. Fix what they found, then finish.\n\n{}",
            blocking.join("\n\n")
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
