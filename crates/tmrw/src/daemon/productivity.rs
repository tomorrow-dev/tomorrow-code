//! The productivity journal of the pilot: `productivity.jsonl` beside the journal holds, for each
//! backlog item, when its work started and when it was delivered, with whether it passed at the
//! first try, what it cost and which model finished it. The evening summary reads the throughput
//! and the idle time of the machine from it; the engine reads the first-try rate of a model to
//! choose it.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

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
}

/// What a stretch of the journal says, as the evening summary tells it (not built yet: only the
/// tests read it).
#[allow(dead_code)]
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
}

pub(super) struct Productivity(PathBuf);

impl Productivity {
    pub(super) fn new(data: &Path) -> Self {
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

    #[allow(dead_code)]
    /// The summary of `from..to`: items delivered in it, the machine idle when nothing was in flight.
    pub(super) fn summary(&self, from: i64, to: i64) -> Summary {
        let records = self.read();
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
                        if let Some(start) = starts.get(ticket.as_str()) {
                            delays.push(at - start);
                        }
                    }
                }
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

    #[allow(dead_code)]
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
}
