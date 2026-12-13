//! The nights and weekends of the Autopilot (ADR 0023): from 22:00 to 07:00, and from Friday
//! 22:00 to Monday 07:00. The pilot of a project spends at most `autopilot.offHoursBudget`
//! over one of them, apart from the day budget, and leaves a report of it in the morning.

use jiff::Timestamp;
use jiff::civil::{Time, Weekday};
use jiff::tz::TimeZone;

/// The evening the off hours start and the morning they end, in hours.
const EVENING: i8 = 22;
const MORNING: i8 = 7;
/// The share of the person's usage window past which the pilot starts nothing more at night:
/// the rest stays for the sessions of the person.
const PERSON_SHARE: f64 = 0.5;

/// Where `now` falls: within off hours that started at `start` (seconds), or in the day.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct OffHours {
    start: Option<i64>,
}

impl OffHours {
    pub(super) fn now() -> Self {
        Self::at(Timestamp::now(), &TimeZone::system())
    }

    pub(super) fn at(instant: Timestamp, zone: &TimeZone) -> Self {
        let now = zone.to_datetime(instant);
        let weekend = |day: Weekday| matches!(day, Weekday::Saturday | Weekday::Sunday);
        let hour = now.hour();
        if !(hour >= EVENING || hour < MORNING || weekend(now.weekday())) {
            return Self { start: None };
        }
        let mut day = if hour >= EVENING {
            now.date()
        } else {
            now.date().yesterday().unwrap_or(now.date())
        };
        while weekend(day.weekday()) {
            day = day.yesterday().unwrap_or(day);
        }
        let start = zone
            .to_timestamp(day.to_datetime(Time::constant(EVENING, 0, 0, 0)))
            .map_or(instant.as_second(), Timestamp::as_second);
        Self { start: Some(start) }
    }

    /// The start of the off hours `now` falls in, in seconds; `None` in the day.
    pub(super) fn start(self) -> Option<i64> {
        self.start
    }

    /// Whether `spent` (millionths of a dollar) reaches a budget of `dollars`; 0 is no budget.
    pub(super) fn spent_out(spent: u64, dollars: u64) -> bool {
        dollars > 0 && spent >= dollars.saturating_mul(1_000_000)
    }

    /// Whether the person's account, its fullest window at `fullest`, needs what is left of
    /// its quota: the pilot then slows down until the morning.
    pub(super) fn person_needs(fullest: f64) -> bool {
        fullest >= PERSON_SHARE
    }

    /// The report left in the morning for off hours that ran `sessions`, landed `commits`,
    /// left the proofs `proofs` and cost `spent` (millionths of a dollar) against a budget of
    /// `dollars`.
    pub(super) fn report(
        sessions: u64,
        commits: u64,
        proofs: &[String],
        spent: u64,
        dollars: u64,
    ) -> String {
        let spent = spent as f64 / 1e6;
        let mut work =
            format!("night report: {sessions} sessions, {commits} commits, ${spent:.2} spent");
        if dollars > 0 {
            work.push_str(&format!(" of the ${dollars} night budget"));
        }
        if !proofs.is_empty() {
            work.push_str(&format!("; proofs: {}", proofs.join(", ")));
        }
        work
    }

    /// The proof folders under `.tmrw/proofs` of `root` written since `start` (seconds), sorted.
    pub(super) fn proofs_since(root: &std::path::Path, start: i64) -> Vec<String> {
        let since = std::time::UNIX_EPOCH + std::time::Duration::from_secs(start.max(0) as u64);
        let mut proofs: Vec<String> = std::fs::read_dir(root.join(".tmrw/proofs"))
            .into_iter()
            .flatten()
            .flatten()
            .filter(|entry| {
                entry
                    .metadata()
                    .and_then(|m| m.modified())
                    .is_ok_and(|t| t >= since)
            })
            .map(|entry| format!(".tmrw/proofs/{}", entry.file_name().to_string_lossy()))
            .collect();
        proofs.sort();
        proofs
    }

    /// The commits landed on the checked out branch of `root` since `start` (seconds).
    pub(super) fn commits_since(root: &std::path::Path, start: i64) -> u64 {
        std::process::Command::new("git")
            .arg("-C")
            .arg(root)
            .args(["rev-list", "--count", &format!("--since=@{start}"), "HEAD"])
            .output()
            .ok()
            .filter(|out| out.status.success())
            .and_then(|out| String::from_utf8_lossy(&out.stdout).trim().parse().ok())
            .unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> OffHours {
        OffHours::at(format!("{text}Z").parse().unwrap(), &TimeZone::UTC)
    }

    fn secs(text: &str) -> i64 {
        format!("{text}Z")
            .parse::<jiff::Timestamp>()
            .unwrap()
            .as_second()
    }

    #[test]
    fn a_weeknight_starts_at_ten_and_a_weekend_on_friday_evening() {
        // 2026-12-09 is a Wednesday.
        assert_eq!(at("2026-12-09T12:00:00").start(), None);
        assert_eq!(
            at("2026-12-09T23:00:00").start(),
            Some(secs("2026-12-09T22:00:00"))
        );
        assert_eq!(
            at("2026-12-10T06:59:00").start(),
            Some(secs("2026-12-09T22:00:00"))
        );
        assert_eq!(at("2026-12-10T07:00:00").start(), None);
        for weekend in [
            "2026-12-12T12:00:00",
            "2026-12-13T23:00:00",
            "2026-12-14T03:00:00",
        ] {
            assert_eq!(
                at(weekend).start(),
                Some(secs("2026-12-11T22:00:00")),
                "{weekend}"
            );
        }
        assert_eq!(at("2026-12-14T08:00:00").start(), None);
    }

    #[test]
    fn no_budget_never_runs_out() {
        assert!(!OffHours::spent_out(u64::MAX, 0));
        assert!(!OffHours::spent_out(4_999_999, 5));
        assert!(OffHours::spent_out(5_000_000, 5));
        assert!(!OffHours::person_needs(0.49));
        assert!(OffHours::person_needs(0.5));
        assert_eq!(
            OffHours::report(3, 2, &[], 1_500_000, 5),
            "night report: 3 sessions, 2 commits, $1.50 spent of the $5 night budget"
        );
        assert_eq!(
            OffHours::report(0, 0, &[], 0, 0),
            "night report: 0 sessions, 0 commits, $0.00 spent"
        );
        assert_eq!(
            OffHours::report(1, 1, &[".tmrw/proofs/backlog-k7m2".into()], 0, 0),
            "night report: 1 sessions, 1 commits, $0.00 spent; proofs: .tmrw/proofs/backlog-k7m2"
        );
    }
}
