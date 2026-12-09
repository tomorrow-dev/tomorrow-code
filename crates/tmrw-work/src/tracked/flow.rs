//! How the work flows, read from what the journal of the pilot says: the velocity, the cycle time,
//! the burn-up of a milestone, the end it forecasts and its health. Pure functions over Unix
//! seconds, so the figures are tested on a fixed journal.

use super::milestone::Health;

pub const DAY: i64 = 86_400;
pub const WEEK: i64 = 7 * DAY;

/// How many full weeks the velocity averages.
const VELOCITY_WEEKS: i64 = 4;
/// The days over which the cycle time is told.
const CYCLE_DAYS: i64 = 30;
/// An item blocked for longer than this makes a milestone amber.
const BLOCKED_LIMIT: i64 = 2 * DAY;
/// What the milestone may run over its due date, as a share of its length, before it is red.
const SLACK: f64 = 0.2;

/// An item of the journal: when its work started, if known, and when it was delivered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Delivery {
    pub item: String,
    pub started: Option<i64>,
    pub delivered: i64,
}

/// Items delivered per week: the mean of the last four full weeks before `now`.
pub fn velocity(deliveries: &[i64], now: i64) -> f64 {
    let from = now - VELOCITY_WEEKS * WEEK;
    let count = deliveries
        .iter()
        .filter(|at| (from..=now).contains(at))
        .count();
    count as f64 / VELOCITY_WEEKS as f64
}

/// The delay from the start of the work to the delivery, over the last 30 days.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cycle {
    pub median_secs: i64,
    pub p85_secs: i64,
}

pub fn cycle(deliveries: &[Delivery], now: i64) -> Option<Cycle> {
    let mut delays: Vec<i64> = deliveries
        .iter()
        .filter(|d| d.delivered > now - CYCLE_DAYS * DAY && d.delivered <= now)
        .filter_map(|d| Some((d.delivered - d.started?).max(0)))
        .collect();
    delays.sort_unstable();
    let last = delays.len().checked_sub(1)?;
    let p85 = (last * 85).div_ceil(100);
    Some(Cycle {
        median_secs: delays[delays.len() / 2],
        p85_secs: delays[p85],
    })
}

/// One day of the burn-up: the items done at its end and the whole scope.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BurnPoint {
    /// The day, as days since the epoch.
    pub day: i64,
    pub done: u32,
    pub total: u32,
}

/// The `days` last days up to `now`: `done` is what is done now minus what was delivered after the
/// end of each day (an item finished outside the journal stays done); the scope is the present one.
pub fn burnup(
    done_now: u32,
    total: u32,
    deliveries: &[i64],
    now: i64,
    days: u32,
) -> Vec<BurnPoint> {
    let today = now.div_euclid(DAY);
    (0..i64::from(days))
        .rev()
        .map(|back| {
            let day = today - back;
            let end = (day + 1) * DAY;
            let after = deliveries.iter().filter(|at| **at >= end).count();
            let after = u32::try_from(after).unwrap_or(u32::MAX);
            BurnPoint {
                day,
                done: done_now.saturating_sub(after),
                total,
            }
        })
        .collect()
}

/// When the work left ends at the present velocity; `None` when nothing is delivered.
pub fn forecast(now: i64, remaining: u32, velocity: f64) -> Option<i64> {
    if remaining == 0 {
        return Some(now);
    }
    (velocity > 0.0).then(|| now + (f64::from(remaining) / velocity * WEEK as f64) as i64)
}

/// What the health of a milestone is read from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Gauge {
    pub now: i64,
    pub due: Option<i64>,
    /// The length of the milestone, in seconds, for the slack after its due date.
    pub length: i64,
    pub done: u32,
    pub total: u32,
    pub velocity: f64,
    /// Nothing was delivered for two weeks, and the journal goes back that far.
    pub stalled: bool,
    /// The longest an item has been blocked, in seconds.
    pub blocked_for: Option<i64>,
    /// The milestone is past its appetite with items left.
    pub over_appetite: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    pub health: Health,
    /// The date forecast for the end, Unix seconds.
    pub forecast: Option<i64>,
    /// Two lines: what is the case, what comes next.
    pub note: String,
}

impl Gauge {
    pub fn verdict(&self) -> Verdict {
        let remaining = self.total.saturating_sub(self.done);
        let forecast = forecast(self.now, remaining, self.velocity);
        let blocked = self.blocked_for.is_some_and(|secs| secs > BLOCKED_LIMIT);
        let slack = (self.length as f64 * SLACK) as i64;
        let late = self
            .due
            .zip(forecast)
            .filter(|(due, end)| end > due)
            .map(|(due, end)| end - due);
        let (health, next) = if remaining == 0 {
            (Health::Green, "Rien à faire, le jalon est fini.")
        } else if self.due.is_some_and(|due| self.now > due) {
            (
                Health::Red,
                "L'échéance est passée : la repousser ou réduire le reste.",
            )
        } else if self.stalled {
            (
                Health::Red,
                "Rien ne se livre depuis deux semaines : regarder ce qui bloque.",
            )
        } else if late.is_some_and(|late| late > slack) {
            (Health::Red, "Réduire le périmètre ou repousser l'échéance.")
        } else if late.is_some() || blocked {
            (
                Health::Amber,
                if blocked {
                    "Débloquer l'élément en attente."
                } else {
                    "Garder le rythme, la marge est courte."
                },
            )
        } else if self.over_appetite {
            (
                Health::Amber,
                "Le jalon dépasse son appétit : réduire ou assumer.",
            )
        } else {
            (Health::Green, "Rien à faire, on continue.")
        };
        let progress = format!("{} sur {} finis", self.done, self.total);
        let end = match forecast {
            _ if remaining == 0 => String::new(),
            Some(end) => format!(", fin prévue le {}", french_date(end)),
            None => ", pas assez de livraisons pour prévoir la fin".to_owned(),
        };
        let due = match self.due {
            Some(due) if remaining > 0 => format!(" (échéance le {})", french_date(due)),
            _ => String::new(),
        };
        Verdict {
            health,
            forecast,
            note: format!("{progress}{end}{due}.\n{next}"),
        }
    }
}

/// The Unix seconds of a `YYYY-MM-DD` date, at midnight UTC.
pub fn parse_day(text: &str) -> Option<i64> {
    let mut parts = text.splitn(3, '-');
    let year: i64 = parts.next()?.parse().ok()?;
    let month: i64 = parts.next()?.parse().ok()?;
    let day: i64 = parts.next()?.parse().ok()?;
    ((1..=12).contains(&month) && (1..=31).contains(&day))
        .then(|| days_from_civil(year, month, day) * DAY)
}

/// `YYYY-MM-DD` of Unix seconds.
pub fn iso_day(secs: i64) -> String {
    let (year, month, day) = civil_from_days(secs.div_euclid(DAY));
    format!("{year:04}-{month:02}-{day:02}")
}

fn french_date(secs: i64) -> String {
    const MONTHS: [&str; 12] = [
        "janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.",
        "déc.",
    ];
    let (_, month, day) = civil_from_days(secs.div_euclid(DAY));
    format!("{day} {}", MONTHS[usize::try_from(month - 1).unwrap_or(0)])
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let yoe = year - era * 400;
    let doy = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(month <= 2), month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2027-01-04 at midnight UTC.
    const NOW: i64 = 1_799_020_800;

    fn delivery(item: &str, started_days_ago: i64, delivered_days_ago: i64) -> Delivery {
        Delivery {
            item: item.to_owned(),
            started: Some(NOW - started_days_ago * DAY),
            delivered: NOW - delivered_days_ago * DAY,
        }
    }

    #[test]
    fn dates_go_both_ways() {
        assert_eq!(parse_day("2027-01-04"), Some(NOW));
        assert_eq!(iso_day(NOW), "2027-01-04");
        assert_eq!(french_date(NOW), "4 janv.");
        assert_eq!(parse_day("2027-13-01"), None);
    }

    #[test]
    fn velocity_is_the_mean_of_the_last_four_weeks() {
        let at: Vec<i64> = [1, 3, 8, 15, 20, 27, 29, 60]
            .map(|d| NOW - d * DAY)
            .to_vec();
        assert!((velocity(&at, NOW) - 1.5).abs() < 1e-9);
        assert_eq!(velocity(&[], NOW), 0.0);
    }

    #[test]
    fn cycle_time_is_the_median_and_the_85th_percentile_of_the_month() {
        let journal = [
            delivery("a", 3, 2),
            delivery("b", 6, 4),
            delivery("c", 10, 5),
            delivery("d", 20, 8),
            delivery("e", 40, 35),
            Delivery {
                item: "f".into(),
                started: None,
                delivered: NOW - DAY,
            },
        ];
        // Delays 1, 2, 5, 12 days (the 35-day-old delivery and the unstarted one are left out).
        let found = cycle(&journal, NOW).unwrap();
        assert_eq!(found.median_secs, 5 * DAY);
        assert_eq!(found.p85_secs, 12 * DAY);
        assert_eq!(cycle(&[], NOW), None);
    }

    #[test]
    fn burnup_counts_back_from_what_is_done_now() {
        let at = [NOW - 3 * DAY, NOW - DAY / 2];
        let points = burnup(5, 8, &at, NOW + DAY / 4, 4);
        let done: Vec<u32> = points.iter().map(|p| p.done).collect();
        assert_eq!(done, vec![4, 4, 5, 5]);
        assert!(points.iter().all(|p| p.total == 8));
        assert_eq!(points[3].day, NOW.div_euclid(DAY));
    }

    #[test]
    fn the_forecast_is_the_rest_over_the_velocity() {
        assert_eq!(forecast(NOW, 6, 3.0), Some(NOW + 2 * WEEK));
        assert_eq!(forecast(NOW, 0, 0.0), Some(NOW));
        assert_eq!(forecast(NOW, 2, 0.0), None);
    }

    fn gauge() -> Gauge {
        Gauge {
            now: NOW,
            due: Some(NOW + 28 * DAY),
            length: 50 * DAY,
            done: 4,
            total: 10,
            velocity: 3.0,
            stalled: false,
            blocked_for: None,
            over_appetite: false,
        }
    }

    #[test]
    fn health_is_green_when_the_end_is_forecast_before_the_due_date() {
        let verdict = gauge().verdict();
        assert_eq!(verdict.health, Health::Green);
        assert_eq!(verdict.forecast, Some(NOW + 2 * WEEK));
        assert_eq!(verdict.note.lines().count(), 2);
        assert!(
            verdict
                .note
                .starts_with("4 sur 10 finis, fin prévue le 18 janv.")
        );
        let open = Gauge {
            due: None,
            ..gauge()
        };
        assert_eq!(open.verdict().health, Health::Green);
    }

    #[test]
    fn health_is_amber_within_a_fifth_of_the_length_past_the_due_date() {
        // 6 left at 1.0 a week: 42 days, 14 past the due date, 10 days of slack: red.
        let late = Gauge {
            velocity: 1.0,
            ..gauge()
        };
        assert_eq!(late.verdict().health, Health::Red);
        // 6 left at 1.4 a week: 30 days, 2 past the due date: amber.
        let close = Gauge {
            velocity: 1.4,
            ..gauge()
        };
        assert_eq!(close.verdict().health, Health::Amber);
        let blocked = Gauge {
            blocked_for: Some(3 * DAY),
            ..gauge()
        };
        assert_eq!(blocked.verdict().health, Health::Amber);
        let fresh = Gauge {
            blocked_for: Some(DAY),
            ..gauge()
        };
        assert_eq!(fresh.verdict().health, Health::Green);
        let appetite = Gauge {
            over_appetite: true,
            ..gauge()
        };
        assert_eq!(appetite.verdict().health, Health::Amber);
    }

    #[test]
    fn health_is_red_past_the_due_date_or_when_nothing_is_delivered_for_two_weeks() {
        let past = Gauge {
            due: Some(NOW - DAY),
            ..gauge()
        };
        assert_eq!(past.verdict().health, Health::Red);
        let stalled = Gauge {
            velocity: 0.0,
            stalled: true,
            ..gauge()
        };
        assert_eq!(stalled.verdict().health, Health::Red);
        let done = Gauge {
            done: 10,
            due: Some(NOW - DAY),
            ..gauge()
        };
        assert_eq!(done.verdict().health, Health::Green);
    }
}
