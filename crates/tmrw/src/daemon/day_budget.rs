//! The day budget of the Autopilot (ADR 0023): from midnight, the pilot of a project spends at
//! most `autopilot.dayBudget`; at 80 % a note warns the person, at 100 % it pauses until the
//! next day and says so, losing nothing.

use jiff::Timestamp;
use jiff::tz::TimeZone;
use tmrw_web_types::PaceCode;

use super::pilot::Why;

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

    /// The note left for the person: the live spending under 80 %, a warning from there, the
    /// pause at 100 %; `None` without a budget.
    pub(super) fn note(self) -> Option<String> {
        if self.dollars == 0 {
            return None;
        }
        let spent = self.spent as f64 / 1e6;
        let dollars = self.dollars;
        if self.spent.saturating_mul(100) < self.limit().saturating_mul(WARN_AT) {
            return Some(format!("day budget: ${spent:.2} spent of ${dollars}"));
        }
        Some(if self.spent_out() {
            format!(
                "paused: ${spent:.2} spent, the ${dollars} day budget is reached; it starts again tomorrow"
            )
        } else {
            format!("day budget at 80 %: ${spent:.2} spent of ${dollars}")
        })
    }

    /// The pause of a spent budget: the dollars spent, then the budget.
    pub(super) fn why(self) -> Why {
        Why::new(PaceCode::DayBudget, self.note().unwrap_or_default()).with([
            format!("{:.2}", self.spent as f64 / 1e6),
            self.dollars.to_string(),
        ])
    }
}

/// Where the default account's fullest window stands against `autopilot.quotaBudget`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct QuotaBudget {
    fullest: f64,
    percent: u64,
}

impl QuotaBudget {
    /// `fullest` from 0 to 1, `percent` the budget; 0 is no budget.
    pub(super) fn new(fullest: f64, percent: u64) -> Self {
        Self { fullest, percent }
    }

    /// Whether the window is past the budget: the pilot starts nothing until it reopens.
    pub(super) fn spent_out(self) -> bool {
        self.percent > 0 && self.fullest * 100.0 >= self.percent as f64
    }

    pub(super) fn note(self) -> String {
        let used = (self.fullest * 100.0).round() as u64;
        format!(
            "paused: the default account's window is at {used} %, past the {} % quota budget; it starts again when it reopens",
            self.percent
        )
    }

    /// The pause past the budget: the share of the window used, then the budget, in %.
    pub(super) fn why(self) -> Why {
        let used = (self.fullest * 100.0).round() as u64;
        Why::new(PaceCode::QuotaBudget, self.note())
            .with([used.to_string(), self.percent.to_string()])
    }
}

/// The hours `(from, to)` in which a pilot may start work (`autopilot.hours`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Hours {
    from: u8,
    to: u8,
}

impl Hours {
    pub(super) fn new((from, to): (u8, u8)) -> Self {
        Self { from, to }
    }

    /// Whether the local hour `hour` is within, `to` excluded, across midnight when `to < from`.
    pub(super) fn holds(self, hour: u8) -> bool {
        if self.from < self.to {
            (self.from..self.to).contains(&hour)
        } else {
            hour >= self.from || hour < self.to
        }
    }

    /// The local hour now.
    pub(super) fn now() -> u8 {
        let hour = TimeZone::system().to_datetime(Timestamp::now()).hour();
        u8::try_from(hour).unwrap_or(0)
    }

    /// The note left for the person while outside the hours.
    pub(super) fn note(self) -> String {
        format!(
            "paused outside its hours ({}-{}); it starts again at {}:00",
            self.from, self.to, self.from
        )
    }

    /// The pause outside the hours: the hour it starts, then the hour it stops.
    pub(super) fn why(self) -> Why {
        Why::new(PaceCode::Hours, self.note()).with([self.from.to_string(), self.to.to_string()])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quota_budget_pauses_past_its_percent() {
        assert!(!QuotaBudget::new(0.9, 0).spent_out());
        assert!(!QuotaBudget::new(0.59, 60).spent_out());
        assert!(QuotaBudget::new(0.6, 60).spent_out());
        assert!(QuotaBudget::new(0.6, 60).note().contains("60 %"));
    }

    #[test]
    fn hours_hold_within_and_across_midnight() {
        let day = Hours::new((8, 20));
        assert!(day.holds(8) && day.holds(19));
        assert!(!day.holds(20) && !day.holds(7));
        let night = Hours::new((22, 6));
        assert!(night.holds(23) && night.holds(0) && night.holds(5));
        assert!(!night.holds(6) && !night.holds(21));
    }

    #[test]
    fn warns_at_eighty_percent_and_pauses_at_the_budget() {
        assert_eq!(DayBudget::new(u64::MAX, 0).note(), None);
        assert!(!DayBudget::new(u64::MAX, 0).spent_out());
        assert_eq!(
            DayBudget::new(7_999_999, 10).note().as_deref(),
            Some("day budget: $8.00 spent of $10")
        );
        let warned = DayBudget::new(8_000_000, 10);
        assert!(!warned.spent_out());
        assert!(warned.note().unwrap().starts_with("day budget at 80 %"));
        let spent = DayBudget::new(10_000_000, 10);
        assert!(spent.spent_out());
        assert!(spent.note().unwrap().starts_with("paused"));
    }
}
