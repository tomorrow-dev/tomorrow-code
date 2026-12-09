//! What one PR of a plan is expected to cost, kept when the plan is cut: `node-budgets.json`
//! beside the journal maps a mission to the estimate of each of its PRs. A node that spends more
//! than `OVERRUN` times its estimate wakes the supervisor.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// A node past this many times its estimate is the supervisor's to look at.
pub(super) const OVERRUN: f64 = 2.0;

pub(super) struct NodeBudgets(PathBuf);

impl NodeBudgets {
    pub(super) fn new(data: &Path) -> Self {
        Self(data.join("node-budgets.json"))
    }

    fn load(&self) -> BTreeMap<String, f64> {
        std::fs::read_to_string(&self.0)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    /// Keeps the estimate in dollars of each PR of `mission`.
    pub(super) fn set(&self, mission: &str, per_pr_usd: f64) {
        let mut all = self.load();
        all.insert(mission.to_owned(), per_pr_usd);
        if let Ok(text) = serde_json::to_string(&all) {
            let _ = std::fs::write(&self.0, text);
        }
    }

    /// The dollars of the estimate of a PR of `mission`, and the spent from which it is over.
    pub(super) fn limit(&self, mission: &str) -> Option<(f64, f64)> {
        let estimate = *self.load().get(mission)?;
        (estimate > 0.0).then_some((estimate, estimate * OVERRUN))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mission_keeps_its_estimate_and_the_limit_is_twice_it() {
        let dir = tempfile::tempdir().unwrap();
        let budgets = NodeBudgets::new(dir.path());
        assert_eq!(budgets.limit("k7m2"), None);
        budgets.set("k7m2", 0.5);
        assert_eq!(budgets.limit("k7m2"), Some((0.5, 1.0)));
    }
}
