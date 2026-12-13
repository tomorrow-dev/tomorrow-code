//! How full a gauge is and how loud it shows: the quota windows of the subscription and the
//! context window. The core decides, the hosts draw: grey from 70 %, amber from 85 %, red from
//! 95 %, and a quota window amber as soon as its pace reaches the limit before the reset.

use serde::{Deserialize, Serialize};
use tmrw_provider::{Quota, Window};

/// How loud a gauge shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    /// Below 70 %: nothing to show.
    Quiet,
    /// From 70 %: shown, in grey.
    Shown,
    /// From 85 %, or a pace that reaches the limit before the reset: amber.
    Warning,
    /// From 95 %: red.
    Critical,
}

/// A share of something full at 1.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Gauge {
    used: f64,
}

impl Gauge {
    /// `used` of 1, held between 0 and 1.
    pub fn of(used: f64) -> Self {
        Self {
            used: if used.is_finite() {
                used.clamp(0.0, 1.0)
            } else {
                0.0
            },
        }
    }

    /// `used` of `total`; `None` when `total` is 0.
    pub fn share(used: u64, total: u64) -> Option<Self> {
        (total > 0).then(|| Self::of(used as f64 / total as f64))
    }

    /// Rounded down.
    pub fn percent(&self) -> u8 {
        (self.used * 100.0).floor() as u8
    }

    pub fn severity(&self) -> Severity {
        match self.percent() {
            95.. => Severity::Critical,
            85.. => Severity::Warning,
            70.. => Severity::Shown,
            _ => Severity::Quiet,
        }
    }
}

/// How a quota window reads against its time, as syacode's quota bars: red when spent or
/// nearly, or used twice as fast as its time past half of it; amber from 80 %, or used 1.5 times
/// as fast past 30 %. Under a tenth of the window gone, the pace is too noisy to judge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
#[serde(rename_all = "snake_case")]
pub enum PaceLevel {
    Ok,
    Warning,
    Error,
}

/// The use of a window past which work waits for its reset; under it, work only slows down.
pub const SPENT_AT: f64 = 0.95;

/// Which window of the subscription.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuotaWindow {
    FiveHour,
    SevenDay,
}

impl QuotaWindow {
    /// Its length, in seconds.
    fn length(self) -> u64 {
        match self {
            QuotaWindow::FiveHour => 5 * 3600,
            QuotaWindow::SevenDay => 7 * 24 * 3600,
        }
    }

    /// `5h`, `7d`.
    pub fn label(self) -> &'static str {
        match self {
            QuotaWindow::FiveHour => "5h",
            QuotaWindow::SevenDay => "7d",
        }
    }
}

/// Where a window of the subscription stands: what it used, where it would be at an even pace,
/// and when the limit comes at the pace so far.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WindowPace {
    window: QuotaWindow,
    used: Gauge,
    /// The share of the window's time gone since it opened.
    expected: Gauge,
    /// Unix seconds: when the window opens again.
    reset: u64,
    /// Unix seconds: when the use reaches the limit at the pace so far; `None` when nothing is
    /// used yet.
    limit_at: Option<u64>,
    /// The provider refuses the window now.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    limited: bool,
}

impl WindowPace {
    /// The windows `quota` reports, at `now` (Unix seconds). A window without its reset has no
    /// pace; one whose reset has passed is open again, whatever the last response said of it,
    /// refused or full: it is left out until a response says where the new one stands.
    pub fn of(quota: &Quota, now: u64) -> Vec<Self> {
        [
            (QuotaWindow::FiveHour, &quota.five_hour),
            (QuotaWindow::SevenDay, &quota.seven_day),
        ]
        .into_iter()
        .filter_map(|(window, reported)| Self::reported(window, reported.as_ref()?, now))
        .collect()
    }

    fn reported(window: QuotaWindow, reported: &Window, now: u64) -> Option<Self> {
        let reset = reported.reset.filter(|reset| *reset > now)?;
        let length = window.length();
        let opened = reset.saturating_sub(length);
        let gone = now.saturating_sub(opened).min(length);
        let used = Gauge::of(reported.utilization);
        let limit_at = (reported.utilization > 0.0 && gone > 0)
            .then(|| opened + (gone as f64 / reported.utilization.min(1.0)) as u64);
        Some(Self {
            window,
            used,
            expected: Gauge::share(gone, length)?,
            reset,
            limit_at,
            // `allowed_warning` only warns: the provider still serves the window.
            limited: reported.status.as_deref() == Some("rejected"),
        })
    }

    pub fn window(&self) -> QuotaWindow {
        self.window
    }

    pub fn used(&self) -> Gauge {
        self.used
    }

    /// Where the use would be at an even pace.
    pub fn expected(&self) -> Gauge {
        self.expected
    }

    pub fn reset(&self) -> u64 {
        self.reset
    }

    /// When the limit comes, if it comes before the reset at the pace so far.
    pub fn limit_before_reset(&self) -> Option<u64> {
        self.limit_at.filter(|at| *at < self.reset)
    }

    /// Whether work should wait for the reset: the limit comes before it at the pace so far, and
    /// the pace is a worry (see [`PaceLevel`]). A window just opened, or barely used, projects
    /// its first few percent to a limit that never comes: that alone pauses nothing.
    pub fn runs_out(&self) -> bool {
        self.limit_before_reset().is_some() && self.level() >= PaceLevel::Warning
    }

    /// Whether work waits for the reset: the provider refuses the window, or it is used past
    /// [`SPENT_AT`]. Short of that, work slows down ([`Self::share_to_keep`]), it never stops.
    /// It lasts until [`Self::reset`] only: past it, [`Self::of`] no longer reports the window.
    pub fn spent(&self) -> bool {
        self.limited || self.used.used >= SPENT_AT
    }

    /// The provider refuses the window now.
    pub fn limited(&self) -> bool {
        self.limited
    }

    /// The share of its places work keeps so that the use reaches [`SPENT_AT`] of the window
    /// right at its reset, at the pace so far: 1 while the limit comes after the reset, 0 once
    /// [`Self::spent`].
    pub fn share_to_keep(&self) -> f64 {
        if self.spent() {
            return 0.0;
        }
        let (used, gone) = (self.used.used, self.expected.used);
        // Under a tenth of the window gone, the pace is too noisy to slow anything down.
        if self.limit_before_reset().is_none() || used <= 0.0 || gone < 0.1 {
            return 1.0;
        }
        let left = (1.0 - gone).max(f64::EPSILON);
        ((SPENT_AT - used) / left / (used / gone)).clamp(0.0, 1.0)
    }

    /// How the use reads against the time gone (see [`PaceLevel`]).
    pub fn level(&self) -> PaceLevel {
        let used = self.used.used;
        let elapsed = self.expected.used;
        let ratio = (elapsed >= 0.1).then(|| used / elapsed);
        let faster = |least: f64, times: f64| used >= least && ratio.is_some_and(|r| r >= times);
        if self.limited || used >= 0.9 || faster(0.5, 2.0) {
            PaceLevel::Error
        } else if used >= 0.8 || faster(0.3, 1.5) {
            PaceLevel::Warning
        } else {
            PaceLevel::Ok
        }
    }

    /// Whether a host shows the window unasked: used from 70 %, or a pace that warns.
    pub fn alarming(&self) -> bool {
        self.severity() >= Severity::Shown || self.level() >= PaceLevel::Warning
    }

    /// `███████░░░░|░░░░`: `cells` cells filled as the use, and a `|` where the use would be at an
    /// even pace.
    pub fn bar(&self, cells: usize) -> String {
        let filled = (self.used.used * cells as f64).round() as usize;
        let marker = ((self.expected.used * cells as f64).round() as usize).min(cells);
        let mut bar = String::with_capacity(cells * 3 + 1);
        for cell in 0..=cells {
            if cell == marker {
                bar.push('|');
            }
            if cell < cells {
                bar.push(if cell < filled { '█' } else { '░' });
            }
        }
        bar
    }

    /// The fixed thresholds, raised to amber when the pace reaches the limit before the reset.
    pub fn severity(&self) -> Severity {
        match self.limit_before_reset() {
            Some(_) => self.used.severity().max(Severity::Warning),
            None => self.used.severity(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gauge_is_quiet_then_grey_then_amber_then_red() {
        let severity = |used| Gauge::of(used).severity();
        assert_eq!(severity(0.69), Severity::Quiet);
        assert_eq!(severity(0.70), Severity::Shown);
        assert_eq!(severity(0.85), Severity::Warning);
        assert_eq!(severity(0.951), Severity::Critical);
        assert_eq!(Gauge::of(f64::NAN).percent(), 0);
        assert_eq!(Gauge::share(1, 0), None);
    }

    fn quota(utilization: f64, reset: u64) -> Quota {
        Quota {
            updated_at: 0,
            status: "allowed".into(),
            claim: None,
            reset: None,
            five_hour: Some(Window {
                utilization,
                reset: Some(reset),
                status: None,
            }),
            seven_day: None,
            overage_status: None,
        }
    }

    #[test]
    fn a_window_used_faster_than_its_time_reaches_the_limit_before_the_reset() {
        // Two hours into the five: 40 % of the time gone, 60 % used.
        let now = 100_000;
        let reset = now + 3 * 3600;
        let [pace] = &WindowPace::of(&quota(0.6, reset), now)[..] else {
            panic!("one window");
        };

        assert_eq!((pace.used().percent(), pace.expected().percent()), (60, 40));
        // 60 % in two hours: the limit after 3h20, 1h40 before the reset.
        assert_eq!(pace.limit_before_reset(), Some(now - 2 * 3600 + 12_000));
        assert_eq!(pace.severity(), Severity::Warning);
    }

    #[test]
    fn a_window_used_at_its_pace_stays_quiet_below_the_thresholds() {
        let now = 100_000;
        let pace = &WindowPace::of(&quota(0.3, now + 3 * 3600), now)[0];

        assert_eq!(pace.limit_before_reset(), None);
        assert_eq!(pace.severity(), Severity::Quiet);
        assert!(
            WindowPace::of(&quota(0.0, now + 3600), now)[0]
                .limit_before_reset()
                .is_none()
        );
    }

    #[test]
    fn a_window_barely_used_early_on_does_not_pause_work() {
        let now = 100_000;
        // 3 % used 2.4 h into a 7-day window projects a limit before the reset: no worry yet.
        let early = Quota {
            seven_day: Some(Window {
                utilization: 0.03,
                reset: Some(now + 7 * 24 * 3600 - 8_640),
                status: None,
            }),
            ..quota(0.0, 0)
        };
        let pace = &WindowPace::of(&early, now)[0];
        assert!(pace.limit_before_reset().is_some());
        assert!(!pace.runs_out());
        assert_eq!(pace.share_to_keep(), 1.0);
        // 70 % used two hours into five: it does.
        assert!(WindowPace::of(&quota(0.7, now + 3 * 3600), now)[0].runs_out());
    }

    #[test]
    fn a_window_that_runs_out_slows_work_down_and_stops_it_only_past_95_percent() {
        let now = 10_000_000;
        let seven_day = |utilization, reset| Quota {
            seven_day: Some(Window {
                utilization,
                reset: Some(reset),
                status: None,
            }),
            ..quota(0.0, 0)
        };
        // 76 % used with three of seven days left (sam-token on 2026-12-13): a third of the
        // places brings the use to 95 % right at the reset.
        let pace = &WindowPace::of(&seven_day(0.76, now + 3 * 24 * 3600), now)[0];
        assert!(pace.limit_before_reset().is_some() && !pace.spent());
        let share = pace.share_to_keep();
        assert!((0.3..0.36).contains(&share), "{share}");
        // At its pace, nothing slows down; past 95 %, work waits for the reset.
        assert_eq!(
            WindowPace::of(&quota(0.3, now + 3 * 3600), now)[0].share_to_keep(),
            1.0
        );
        let spent = &WindowPace::of(&quota(0.96, now + 3600), now)[0];
        assert!(spent.spent());
        assert_eq!(spent.share_to_keep(), 0.0);
    }

    #[test]
    fn a_spent_or_refused_window_stops_work_only_until_its_reset() {
        let now = 10_000_000;
        let refused = |status: &str, reset| Quota {
            seven_day: Some(Window {
                utilization: 0.77,
                reset: Some(reset),
                status: Some(status.into()),
            }),
            ..quota(0.96, now - 60)
        };
        // sam-token on 2026-12-13: a 5h window spent before its reset, an hour ago, and a 7d
        // window that only warns. Nothing stops the work any more.
        let windows = WindowPace::of(&refused("allowed_warning", now + 3 * 24 * 3600), now);
        assert_eq!(windows.len(), 1);
        assert_eq!(windows[0].window(), QuotaWindow::SevenDay);
        assert!(!windows[0].spent() && !windows[0].limited());
        // A refusal holds until the reset, not after.
        assert!(WindowPace::of(&refused("rejected", now + 3600), now)[0].spent());
        assert!(WindowPace::of(&refused("rejected", now), now).is_empty());
    }

    #[test]
    fn the_bar_marks_the_even_pace_and_the_level_reads_the_use_against_it() {
        let now = 100_000;
        // Three of five hours gone, 30 % used: under the pace.
        let pace = &WindowPace::of(&quota(0.3, now + 2 * 3600), now)[0];
        assert_eq!(pace.bar(10), "███░░░|░░░░");
        assert_eq!(pace.level(), PaceLevel::Ok);
        assert!(!pace.alarming());
        // One hour of five, 40 % used: twice the pace, under half the window.
        let fast = &WindowPace::of(&quota(0.4, now + 4 * 3600), now)[0];
        assert_eq!(fast.level(), PaceLevel::Warning);
        assert!(fast.alarming());
        assert_eq!(
            WindowPace::of(&quota(0.92, now + 3600), now)[0].level(),
            PaceLevel::Error
        );
    }
}
