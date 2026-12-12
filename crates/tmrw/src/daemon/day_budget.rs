//! The day budget of the Autopilot (ADR 0023): from midnight, the pilot of a project spends at
//! most `autopilot.dayBudget`; at 80 % a note warns the person, at 100 % it pauses until the
//! next day and says so, losing nothing.

use jiff::Timestamp;
use jiff::tz::TimeZone;

/// The share of the budget at which the person is warned, in percent.
const WARN_AT: u64 = 80;

/// Where the spending of one day stands against a budget of `dollars`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct DayBudget {
    spent: u64,
    dollars: u64,
}

impl DayBudget {
    /// `spent` in millionths of a dollar, `dollars` the budget; 0 is no budget.
    pub(super) fn new(spent: u64, dollars: u64) -> Self {
        Self { spent, dollars }
    }

    /// The local midnight that starts the day of `now`, in seconds.
    pub(super) fn day_start() -> i64 {
        let zone = TimeZone::system();
        let now = zone.to_datetime(Timestamp::now());
        zone.to_timestamp(now.date().to_datetime(jiff::civil::Time::midnight()))
            .map_or_else(|_| Timestamp::now().as_second(), Timestamp::as_second)
    }

    fn limit(self) -> u64 {
        self.dollars.saturating_mul(1_000_000)
    }

    /// Whether the budget is spent: the pilot starts nothing more today.
    pub(super) fn spent_out(self) -> bool {
        self.dollars > 0 && self.spent >= self.limit()
    }

    /// The note left for the person, once 80 % of the budget is spent; `None` before.
    pub(super) fn note(self) -> Option<String> {
        if self.dollars == 0
            || self.spent.saturating_mul(100) < self.limit().saturating_mul(WARN_AT)
        {
            return None;
        }
        let spent = self.spent as f64 / 1e6;
        let dollars = self.dollars;
        Some(if self.spent_out() {
            format!(
                "paused: ${spent:.2} spent, the ${dollars} day budget is reached; it starts again tomorrow"
            )
        } else {
            format!("day budget at 80 %: ${spent:.2} spent of ${dollars}")
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warns_at_eighty_percent_and_pauses_at_the_budget() {
        assert_eq!(DayBudget::new(u64::MAX, 0).note(), None);
        assert!(!DayBudget::new(u64::MAX, 0).spent_out());
        assert_eq!(DayBudget::new(7_999_999, 10).note(), None);
        let warned = DayBudget::new(8_000_000, 10);
        assert!(!warned.spent_out());
        assert!(warned.note().unwrap().starts_with("day budget at 80 %"));
        let spent = DayBudget::new(10_000_000, 10);
        assert!(spent.spent_out());
        assert!(spent.note().unwrap().starts_with("paused"));
    }
}
