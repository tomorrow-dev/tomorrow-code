//! What the router of skills achieved over a period (ADR 0025): the candidates it scored, crossed
//! with the skills the sessions then invoked. A pure calculation, apart from the journal and from
//! the report of `/skill-doctor`, which only prints it.

use std::collections::{BTreeMap, HashSet};

use tmrw_store::{SkillInvocation, SkillRouteRow};

/// Below this many proposals, the figures say nothing yet.
const MIN_PROPOSALS: usize = 20;

pub(super) struct RouterMeasure {
    threshold: f64,
    proposed: usize,
    loaded: usize,
    useful: usize,
    tokens: u64,
    missed: usize,
    advised: Option<f64>,
}

impl RouterMeasure {
    /// The measure of `routes` against `invocations` since `since_ms`, at the current `threshold`.
    ///
    /// A candidate is loaded when its skill is invoked in its session after it and before the next
    /// prompt the router scored in that session; useful when a tool call followed in the turn.
    pub(super) fn new(
        routes: &[SkillRouteRow],
        invocations: &[SkillInvocation],
        since_ms: i64,
        threshold: f64,
    ) -> Self {
        let invocations = invocations
            .iter()
            .filter(|invocation| invocation.at_ms >= since_ms)
            .collect::<Vec<_>>();
        let mut prompts = BTreeMap::<&str, Vec<i64>>::new();
        for route in routes {
            prompts
                .entry(&route.session_id)
                .or_default()
                .push(route.at_ms);
        }
        for times in prompts.values_mut() {
            times.sort_unstable();
            times.dedup();
        }
        let window_end = |route: &SkillRouteRow| {
            prompts[route.session_id.as_str()]
                .iter()
                .copied()
                .find(|at| *at > route.at_ms)
                .unwrap_or(i64::MAX)
        };
        // The invocation each candidate led to, if any.
        let led = routes
            .iter()
            .map(|route| {
                let end = window_end(route);
                invocations.iter().position(|invocation| {
                    invocation.session_id == route.session_id
                        && invocation.skill == route.skill
                        && invocation.at_ms >= route.at_ms
                        && invocation.at_ms < end
                })
            })
            .collect::<Vec<_>>();
        let (mut proposed, mut loaded, mut useful, mut tokens) = (0, 0, 0, 0);
        let mut matched = HashSet::new();
        for (route, led) in routes.iter().zip(&led) {
            if !route.proposed {
                continue;
            }
            proposed += 1;
            if let Some(at) = led {
                loaded += 1;
                useful += usize::from(invocations[*at].followed_by_tool);
                tokens += invocations[*at].tokens;
                matched.insert(*at);
            }
        }
        let routed_sessions = prompts.keys().copied().collect::<HashSet<_>>();
        let missed = invocations
            .iter()
            .enumerate()
            .filter(|(at, invocation)| {
                routed_sessions.contains(invocation.session_id.as_str()) && !matched.contains(at)
            })
            .count();
        Self {
            threshold,
            proposed,
            loaded,
            useful,
            tokens,
            missed,
            advised: advise(routes, &led),
        }
    }

    #[cfg(test)]
    pub(super) fn proposed(&self) -> usize {
        self.proposed
    }

    #[cfg(test)]
    pub(super) fn loaded(&self) -> usize {
        self.loaded
    }

    #[cfg(test)]
    pub(super) fn useful(&self) -> usize {
        self.useful
    }

    #[cfg(test)]
    pub(super) fn tokens(&self) -> u64 {
        self.tokens
    }

    #[cfg(test)]
    pub(super) fn missed(&self) -> usize {
        self.missed
    }

    /// Loaded over proposed.
    pub(super) fn precision(&self) -> Option<f64> {
        (self.proposed > 0).then(|| self.loaded as f64 / self.proposed as f64)
    }

    /// Loaded over loaded and missed.
    pub(super) fn recall(&self) -> Option<f64> {
        let wanted = self.loaded + self.missed;
        (wanted > 0).then(|| self.loaded as f64 / wanted as f64)
    }

    /// The threshold that gives the best F1, when there are enough proposals to tell.
    pub(super) fn advised(&self) -> Option<f64> {
        self.advised.filter(|_| self.proposed >= MIN_PROPOSALS)
    }

    /// The section of the report.
    pub(super) fn render(&self) -> Vec<String> {
        if self.proposed < MIN_PROPOSALS {
            return vec![format!(
                "Router (7 days): not enough data ({} of {MIN_PROPOSALS} proposals), threshold {}",
                self.proposed, self.threshold
            )];
        }
        let percent = |ratio: Option<f64>| {
            ratio.map_or("-".to_owned(), |ratio| format!("{:.0}%", ratio * 100.0))
        };
        vec![
            "Router (7 days):".to_owned(),
            format!(
                "  proposed {} · loaded {} (precision {}) · useful {} · ~{} tokens",
                self.proposed,
                self.loaded,
                percent(self.precision()),
                self.useful,
                self.tokens
            ),
            format!(
                "  missed {} (recall {})",
                self.missed,
                percent(self.recall())
            ),
            format!(
                "  threshold {} · advised {}",
                self.threshold,
                self.advised()
                    .map_or("none yet, nothing was loaded".to_owned(), |advised| {
                        format!("{advised} (set skillRouter.threshold)")
                    })
            ),
        ]
    }
}

/// The threshold that maximizes F1 over every candidate, the positive class being the loaded
/// skill; the highest on a tie. `None` when no candidate was ever loaded.
fn advise(routes: &[SkillRouteRow], led: &[Option<usize>]) -> Option<f64> {
    let positives = led.iter().filter(|led| led.is_some()).count();
    if positives == 0 {
        return None;
    }
    let tenth = |score: f64| (score * 10.0).floor() / 10.0;
    let mut candidates = routes
        .iter()
        .map(|route| tenth(route.score))
        .collect::<Vec<_>>();
    candidates.sort_by(f64::total_cmp);
    candidates.dedup();
    let mut best: Option<(f64, f64)> = None;
    for threshold in candidates {
        let (mut tp, mut fp) = (0usize, 0usize);
        for (route, led) in routes.iter().zip(led) {
            if route.score >= threshold {
                if led.is_some() {
                    tp += 1;
                } else {
                    fp += 1;
                }
            }
        }
        let fneg = positives - tp;
        let f1 = 2.0 * tp as f64 / (2 * tp + fp + fneg) as f64;
        if best.is_none_or(|(_, top)| f1 >= top) {
            best = Some((threshold, f1));
        }
    }
    best.map(|(threshold, _)| threshold)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn route(session: &str, skill: &str, score: f64, proposed: bool, at_ms: i64) -> SkillRouteRow {
        SkillRouteRow {
            session_id: session.into(),
            skill: skill.into(),
            score,
            proposed,
            at_ms,
        }
    }

    fn invoked(session: &str, skill: &str, at_ms: i64, tool: bool, tokens: u64) -> SkillInvocation {
        SkillInvocation {
            session_id: session.into(),
            cwd: "/w".into(),
            skill: skill.into(),
            at_ms,
            tokens,
            followed_by_tool: tool,
        }
    }

    /// 20 proposals at score 8 in session `a`, one per prompt; the skills `debug` at the first
    /// four prompts are loaded (two useful), and `commit` is loaded without a proposal.
    fn known() -> (Vec<SkillRouteRow>, Vec<SkillInvocation>) {
        let mut routes = (0..20)
            .map(|n| route("a", "debug", 8.0, true, 100 * (n + 1)))
            .collect::<Vec<_>>();
        routes.push(route("a", "commit", 3.0, false, 100));
        let invocations = vec![
            invoked("a", "debug", 110, true, 50),
            invoked("a", "debug", 210, true, 70),
            invoked("a", "debug", 310, false, 30),
            invoked("a", "debug", 410, false, 10),
            invoked("a", "commit", 130, true, 5),
            invoked("zzz", "debug", 110, true, 5),
        ];
        (routes, invocations)
    }

    #[test]
    fn precision_recall_useful_and_tokens_come_out_of_the_rows() {
        let (routes, invocations) = known();
        let measure = RouterMeasure::new(&routes, &invocations, 0, 6.5);
        assert_eq!(measure.proposed(), 20);
        assert_eq!(measure.loaded(), 4);
        assert_eq!(measure.useful(), 2);
        assert_eq!(measure.tokens(), 160);
        assert_eq!(measure.precision(), Some(0.2));
        // `commit` was loaded without a proposal; the session `zzz` was never routed.
        assert_eq!(measure.missed(), 1);
        assert_eq!(measure.recall(), Some(0.8));
    }

    #[test]
    fn the_advised_threshold_keeps_what_was_loaded_and_drops_the_noise() {
        let (mut routes, mut invocations) = known();
        // Loaded candidates score 8; the proposals nobody loaded score 7, below them the loaded
        // ones are out of reach at 8.1.
        for (n, row) in routes.iter_mut().enumerate().skip(4).take(16) {
            row.score = 7.0 + (n % 2) as f64 * 0.0;
        }
        let measure = RouterMeasure::new(&routes, &invocations, 0, 6.5);
        assert_eq!(measure.advised(), Some(8.0));
        invocations.clear();
        assert_eq!(
            RouterMeasure::new(&routes, &invocations, 0, 6.5).advised(),
            None
        );
    }

    #[test]
    fn an_invocation_older_than_the_period_is_not_counted() {
        let (routes, invocations) = known();
        let measure = RouterMeasure::new(&routes, &invocations, 300, 6.5);
        assert_eq!(measure.loaded(), 2);
        assert_eq!(measure.missed(), 0);
    }

    #[test]
    fn under_twenty_proposals_there_is_not_enough_data() {
        let (routes, invocations) = known();
        let measure = RouterMeasure::new(&routes[..19], &invocations, 0, 6.5);
        assert!(measure.render()[0].contains("not enough data (19 of 20"));
        assert_eq!(measure.advised(), None);
        let full = RouterMeasure::new(&routes, &invocations, 0, 6.5)
            .render()
            .join("\n");
        assert!(full.contains("precision 20%") && full.contains("recall 80%"));
    }
}
