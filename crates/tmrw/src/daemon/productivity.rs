//! The productivity journal of the pilot: `productivity.jsonl` beside the journal holds, for each
//! backlog item, when its work started and when it was delivered, with whether it passed at the
//! first try, what it cost and which model finished it. The evening summary reads the throughput
//! and the idle time of the machine from it; the engine reads the first-try rate of a model to
//! choose it.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The hour the evening summary comes at unless the person sets another.
const DEFAULT_AT: &str = "18:00";
/// What a delivered item is worth in human time at least, in seconds, and how many times the
/// machine delay a person would have taken: the estimate of the time saved.
const HUMAN_MIN_SECS: i64 = 30 * 60;
const HUMAN_FACTOR: i64 = 6;

/// `evening.json`: the hour of the summary, the day it went out, the decisions put back.
#[derive(Debug, Serialize, Deserialize)]
struct Schedule {
    at: Option<String>,
    #[serde(default)]
    last: Option<String>,
    #[serde(default)]
    undone: Vec<String>,
}

impl Default for Schedule {
    fn default() -> Self {
        Self {
            at: Some(DEFAULT_AT.to_owned()),
            last: None,
            undone: Vec::new(),
        }
    }
}

/// Minutes since midnight of an `HH:MM` hour.
fn minutes_of(at: &str) -> Option<u32> {
    let (hours, minutes) = at.split_once(':')?;
    let (hours, minutes): (u32, u32) = (hours.parse().ok()?, minutes.parse().ok()?);
    (hours < 24 && minutes < 60).then_some(hours * 60 + minutes)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
enum Record {
    Started {
        ticket: String,
        at: i64,
    },
    Delivered {
        ticket: String,
        at: i64,
        first_try: bool,
        cost_micro_usd: i64,
        model: String,
    },
    /// The person moved the item to done: the day of its delivery, outside of the pilot's figures.
    Done {
        ticket: String,
        at: i64,
    },
}

/// What a stretch of the journal says, as the evening summary tells it.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Summary {
    /// The items delivered in the stretch.
    pub(super) delivered: usize,
    /// How many of them passed at the first try.
    pub(super) first_try: usize,
    /// The median delay, in seconds, from the start of the work to the delivery.
    pub(super) median_delay: Option<i64>,
    pub(super) cost_micro_usd: i64,
    /// The seconds of the stretch with no item in flight.
    pub(super) idle: i64,
    /// The items delivered by each model.
    pub(super) models: BTreeMap<String, usize>,
    /// The estimated human time of the items delivered, in seconds.
    pub(super) saved: i64,
}

/// The items over which the journal tunes, and the fewest that make a trend.
const TUNING_WINDOW: usize = 8;
const TUNING_MIN: usize = 4;

/// What the engine changes after what the journal says.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Tuning {
    /// Nodes fewer at once.
    pub(super) cut: usize,
    /// Whether the executor starts on the strong model.
    pub(super) promote_executor: bool,
}

/// The deliveries of the journal and the starts of the work, read once for a pass over the
/// milestones.
#[derive(Debug, Default)]
pub(super) struct Flow {
    pub(super) deliveries: Vec<tmrw_work::flow::Delivery>,
    starts: BTreeMap<String, i64>,
    /// When the journal begins: no trend is told from less than two weeks of it.
    pub(super) since: Option<i64>,
}

impl Flow {
    /// When the work of `ticket` started.
    pub(super) fn started(&self, ticket: &str) -> Option<i64> {
        self.starts.get(ticket).copied()
    }
}

pub(crate) struct Productivity(PathBuf);

impl Productivity {
    pub(crate) fn new(data: &Path) -> Self {
        Self(data.join("productivity.jsonl"))
    }

    /// The work of `ticket` starts at `at` (seconds since the epoch); once only.
    pub(super) fn started(&self, ticket: &str, at: i64) {
        if !self.read().iter().any(
            |record| matches!(record, Record::Started { ticket: other, .. } if other == ticket),
        ) {
            self.append(&Record::Started {
                ticket: ticket.to_owned(),
                at,
            });
        }
    }

    /// When the work of `ticket` first started, in seconds since the epoch.
    pub(super) fn taken_at(&self, ticket: &str) -> Option<i64> {
        self.read().into_iter().find_map(|record| match record {
            Record::Started { ticket: other, at } if other == ticket => Some(at),
            _ => None,
        })
    }

    pub(super) fn delivered(
        &self,
        ticket: &str,
        at: i64,
        first_try: bool,
        cost_micro_usd: i64,
        model: &str,
    ) {
        self.append(&Record::Delivered {
            ticket: ticket.to_owned(),
            at,
            first_try,
            cost_micro_usd,
            model: model.to_owned(),
        });
    }

    /// The person moved `ticket` to done at `at` (seconds since the epoch).
    pub(super) fn done(&self, ticket: &str, at: i64) {
        self.append(&Record::Done {
            ticket: ticket.to_owned(),
            at,
        });
    }

    /// The items delivered since `from`, newest first, as (ticket, seconds since the epoch).
    pub(super) fn delivered_since(&self, from: i64) -> Vec<(String, i64)> {
        let mut found: Vec<(String, i64)> = self
            .read()
            .into_iter()
            .filter_map(|record| match record {
                Record::Delivered { ticket, at, .. } if at >= from => Some((ticket, at)),
                _ => None,
            })
            .collect();
        found.sort_by_key(|(_, at)| std::cmp::Reverse(*at));
        found
    }

    /// What the journal says of the flow of the work: each ticket delivered, with the start of its
    /// work when known, and when the journal begins.
    pub(super) fn flow(&self) -> Flow {
        let records = self.read();
        let mut starts: BTreeMap<String, i64> = BTreeMap::new();
        let mut ends: BTreeMap<String, i64> = BTreeMap::new();
        let mut since: Option<i64> = None;
        for record in records {
            match record {
                Record::Started { ticket, at } => {
                    since = Some(since.map_or(at, |first| first.min(at)));
                    starts.entry(ticket).or_insert(at);
                }
                Record::Delivered { ticket, at, .. } | Record::Done { ticket, at } => {
                    since = Some(since.map_or(at, |first| first.min(at)));
                    ends.insert(ticket, at);
                }
            }
        }
        Flow {
            deliveries: ends
                .into_iter()
                .map(|(ticket, delivered)| tmrw_work::flow::Delivery {
                    started: starts.get(&ticket).copied(),
                    item: ticket,
                    delivered,
                })
                .collect(),
            starts,
            since,
        }
    }

    /// The summary of `from..to`: items delivered in it, the machine idle when nothing was in flight.
    pub(super) fn summary(&self, from: i64, to: i64) -> Summary {
        self.summary_of(from, to, |_| true)
    }

    /// The summary of `from..to` over the tickets `keep` holds.
    fn summary_of(&self, from: i64, to: i64, keep: impl Fn(&str) -> bool) -> Summary {
        let records: Vec<Record> = self
            .read()
            .into_iter()
            .filter(|record| match record {
                Record::Started { ticket, .. } | Record::Delivered { ticket, .. } => keep(ticket),
                Record::Done { .. } => false,
            })
            .collect();
        let mut starts: BTreeMap<&str, i64> = BTreeMap::new();
        let mut ends: BTreeMap<&str, i64> = BTreeMap::new();
        let mut summary = Summary::default();
        let mut delays = Vec::new();
        for record in &records {
            match record {
                Record::Started { ticket, at } => {
                    starts.entry(ticket).or_insert(*at);
                }
                Record::Delivered {
                    ticket,
                    at,
                    first_try,
                    cost_micro_usd,
                    model,
                } => {
                    ends.insert(ticket, *at);
                    if (from..to).contains(at) {
                        summary.delivered += 1;
                        summary.first_try += usize::from(*first_try);
                        summary.cost_micro_usd += cost_micro_usd;
                        *summary.models.entry(model.clone()).or_default() += 1;
                        let delay = starts.get(ticket.as_str()).map(|start| at - start);
                        delays.extend(delay);
                        summary.saved += HUMAN_MIN_SECS.max(delay.unwrap_or(0) * HUMAN_FACTOR);
                    }
                }
                Record::Done { .. } => {}
            }
        }
        delays.sort_unstable();
        summary.median_delay = delays.get(delays.len() / 2).copied();
        let mut spans: Vec<(i64, i64)> = starts
            .iter()
            .map(|(ticket, start)| {
                (
                    (*start).max(from),
                    ends.get(ticket).copied().unwrap_or(to).min(to),
                )
            })
            .filter(|(start, end)| start < end)
            .collect();
        spans.sort_unstable();
        let (mut busy, mut reach) = (0, from);
        for (start, end) in spans {
            let start = start.max(reach);
            if end > start {
                busy += end - start;
                reach = end;
            }
        }
        summary.idle = (to - from) - busy;
        summary
    }

    /// The share of the items a model delivered that passed at the first try, over the whole
    /// journal.
    pub(super) fn first_try_rate(&self, model: &str) -> Option<f64> {
        let (mut done, mut first) = (0u32, 0u32);
        for record in self.read() {
            if let Record::Delivered {
                model: other,
                first_try,
                ..
            } = record
                && other == model
            {
                done += 1;
                first += u32::from(first_try);
            }
        }
        (done > 0).then(|| f64::from(first) / f64::from(done))
    }

    /// The summary of the last 24 hours up to `now` over the tickets `keep` holds, as the home
    /// card shows it, with the lines of the unread notes (`- ` bullets, one per line).
    pub(super) fn evening(
        &self,
        now: i64,
        notes: Option<&str>,
        keep: impl Fn(&str) -> bool,
    ) -> tmrw_web_types::EveningSummary {
        let summary = self.summary_of(now - 24 * 3600, now, keep);
        let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        tmrw_web_types::EveningSummary {
            delivered: count(summary.delivered),
            first_try: count(summary.first_try),
            median_delay_secs: summary
                .median_delay
                .map(|secs| u32::try_from(secs.max(0)).unwrap_or(u32::MAX)),
            idle_secs: u32::try_from(summary.idle.max(0)).unwrap_or(u32::MAX),
            cost_cents: u32::try_from(summary.cost_micro_usd.max(0) / 10_000).unwrap_or(u32::MAX),
            models: summary
                .models
                .into_iter()
                .map(|(model, delivered)| tmrw_web_types::ModelDelivered {
                    model,
                    count: count(delivered),
                })
                .collect(),
            in_progress: Vec::new(),
            waiting: Vec::new(),
            decided: Vec::new(),
            saved_secs: u32::try_from(summary.saved.max(0)).unwrap_or(u32::MAX),
            at: self.schedule().at,
            whats_new: notes
                .into_iter()
                .flat_map(str::lines)
                .map(|line| line.trim_start_matches(['-', '*', ' ']).to_owned())
                .filter(|line| !line.is_empty())
                .collect(),
            conflicts: Vec::new(),
            milestones: Vec::new(),
        }
    }

    /// The block of the TUI: what the last 24 hours delivered and the time saved; `None` when
    /// nothing was delivered.
    pub(crate) fn tui_block(&self, now: i64) -> Option<String> {
        let summary = self.summary(now - 24 * 3600, now);
        (summary.delivered > 0).then(|| {
            format!(
                "Résumé du jour : {} livrés ({} du premier coup), temps gagné estimé {} min",
                summary.delivered,
                summary.first_try,
                summary.saved / 60
            )
        })
    }

    fn schedule(&self) -> Schedule {
        std::fs::read_to_string(self.0.with_file_name("evening.json"))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    fn keep(&self, schedule: &Schedule) {
        if let Ok(text) = serde_json::to_string(schedule) {
            let _ = std::fs::write(self.0.with_file_name("evening.json"), text);
        }
    }

    /// Sets the hour of the summary (`HH:MM`), or turns it off.
    pub(super) fn set_at(&self, at: Option<&str>) -> Result<(), String> {
        if let Some(at) = at
            && minutes_of(at).is_none()
        {
            return Err(format!("{at} is not an hour (HH:MM)"));
        }
        let mut schedule = self.schedule();
        schedule.at = at.map(str::to_owned);
        schedule.last = None;
        self.keep(&schedule);
        Ok(())
    }

    /// Whether the summary is due: its hour has passed on `day` (`YYYY-MM-DD`) at `minutes` since
    /// midnight and it did not go out that day. True once a day.
    pub(super) fn due(&self, day: &str, minutes: u32) -> bool {
        let mut schedule = self.schedule();
        let reached = schedule
            .at
            .as_deref()
            .and_then(minutes_of)
            .is_some_and(|at| minutes >= at);
        let due = reached && schedule.last.as_deref() != Some(day);
        if due {
            schedule.last = Some(day.to_owned());
            self.keep(&schedule);
        }
        due
    }

    /// The decision `id` was put back to the person; once only.
    pub(super) fn undo(&self, id: &str) -> bool {
        let mut schedule = self.schedule();
        let fresh = !schedule.undone.iter().any(|done| done == id);
        if fresh {
            schedule.undone.push(id.to_owned());
            self.keep(&schedule);
        }
        fresh
    }

    pub(super) fn undone(&self, id: &str) -> bool {
        self.schedule().undone.iter().any(|done| done == id)
    }

    /// What the journal says to change: one node fewer at once when under half of the last items
    /// passed at the first try (the nodes get in each other's way), and the strong model from the
    /// start when `executor` rarely does and the strong one does better.
    pub(super) fn tuning(&self, executor: &str, strong: &str) -> Tuning {
        let records = self.read();
        let recent: Vec<bool> = records
            .iter()
            .rev()
            .filter_map(|record| match record {
                Record::Delivered { first_try, .. } => Some(*first_try),
                Record::Started { .. } | Record::Done { .. } => None,
            })
            .take(TUNING_WINDOW)
            .collect();
        let first = recent.iter().filter(|first_try| **first_try).count();
        let by_executor = records
            .iter()
            .filter(|record| matches!(record, Record::Delivered { model, .. } if model == executor))
            .count();
        let executor_rate = self.first_try_rate(executor);
        Tuning {
            cut: usize::from(recent.len() >= TUNING_MIN && first * 2 < recent.len()),
            promote_executor: by_executor >= TUNING_MIN
                && executor_rate.is_some_and(|rate| rate < 0.5)
                && self
                    .first_try_rate(strong)
                    .is_none_or(|rate| Some(rate) > executor_rate),
        }
    }

    fn read(&self) -> Vec<Record> {
        std::fs::read_to_string(&self.0)
            .unwrap_or_default()
            .lines()
            .filter_map(|line| serde_json::from_str(line).ok())
            .collect()
    }

    fn append(&self, record: &Record) {
        let Ok(line) = serde_json::to_string(record) else {
            return;
        };
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.0)
        {
            let _ = writeln!(file, "{line}");
        }
    }
}

/// What the calls to the model cost over the 24 hours up to `now`, in cents, read in the journal
/// of `data` as the Capacity page reads it: every turn, delivered or not; `roots` keeps those of
/// these projects only.
pub(super) fn day_cost_cents(data: &Path, now: i64, roots: Option<&[PathBuf]>) -> u32 {
    let Ok(journal) = tmrw_store::Journal::open(data.join("journal.db")) else {
        return 0;
    };
    let since = (now - 24 * 3600) * 1000;
    let micro = match roots {
        None => journal
            .cost_since(since)
            .map_or(0, |cost| cost.cost_micro_usd),
        Some(roots) => roots
            .iter()
            .map(|root| {
                journal
                    .activity_since(&root.display().to_string(), since)
                    .map_or(0, |(_, cost)| cost)
            })
            .sum(),
    };
    u32::try_from(micro / 10_000).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_summary_gives_throughput_first_try_delay_cost_and_idle_time() {
        let dir = tempfile::tempdir().unwrap();
        let journal = Productivity::new(dir.path());
        journal.started("t:a", 100);
        journal.started("t:a", 150);
        journal.started("t:b", 200);
        journal.delivered("t:a", 300, true, 2_000_000, "sonnet");
        journal.delivered("t:b", 500, false, 5_000_000, "opus");

        let summary = journal.summary(0, 1000);

        assert_eq!(summary.delivered, 2);
        assert_eq!(summary.first_try, 1);
        assert_eq!(summary.median_delay, Some(300));
        assert_eq!(summary.cost_micro_usd, 7_000_000);
        assert_eq!(summary.idle, 1000 - 400, "busy from 100 to 500");
        assert_eq!(summary.models["opus"], 1);
        assert_eq!(journal.first_try_rate("sonnet"), Some(1.0));
        assert_eq!(journal.first_try_rate("haiku"), None);
    }

    #[test]
    fn a_weak_first_try_rate_cuts_a_node_and_moves_the_executor_up() {
        let dir = tempfile::tempdir().unwrap();
        let journal = Productivity::new(dir.path());
        assert_eq!(journal.tuning("sonnet", "opus"), Tuning::default());
        for at in 0..4 {
            journal.delivered(&format!("t:{at}"), at, at == 0, 0, "sonnet");
        }
        assert_eq!(
            journal.tuning("sonnet", "opus"),
            Tuning {
                cut: 1,
                promote_executor: true
            }
        );
        for at in 4..12 {
            journal.delivered(&format!("t:{at}"), at, true, 0, "opus");
        }
        assert_eq!(
            journal.tuning("sonnet", "opus").cut,
            0,
            "the last eight pass"
        );
    }

    #[test]
    fn the_summary_comes_once_a_day_at_its_hour_and_estimates_the_time_saved() {
        let dir = tempfile::tempdir().unwrap();
        let journal = Productivity::new(dir.path());
        assert!(!journal.due("2026-12-08", 17 * 60 + 59));
        assert!(journal.due("2026-12-08", 18 * 60));
        assert!(!journal.due("2026-12-08", 19 * 60));
        assert!(journal.due("2026-12-09", 18 * 60 + 1));
        journal.set_at(Some("20:30")).unwrap();
        assert!(!journal.due("2026-12-10", 19 * 60));
        assert!(journal.set_at(Some("25:00")).is_err());
        journal.set_at(None).unwrap();
        assert!(!journal.due("2026-12-11", 23 * 60));
        journal.started("t:a", 0);
        journal.delivered("t:a", 600, true, 0, "sonnet");
        journal.delivered("t:b", 700, true, 0, "sonnet");
        assert_eq!(journal.summary(0, 1000).saved, 3600 + 1800);
        assert!(journal.undo("d1"));
        assert!(!journal.undo("d1"));
    }
}
