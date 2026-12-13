//! Progress in percent (spec 5 § 7 bis): a ticket advances by its proven criteria, a milestone
//! or a project by the mean of its tickets weighted by their framing estimate. An unframed
//! ticket has no known size, so the aggregate is a range with the framed share, never a false
//! precise figure.

use super::item::{Item, Status};

/// The progress of one ticket and what it weighs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TicketProgress {
    ratio: f64,
    weight: Option<u64>,
}

impl TicketProgress {
    /// The progress of `item`, `proven` of its criteria having a green proof; `real_cost` is
    /// what the ticket cost once delivered, in tokens, which replaces its estimate.
    pub fn of(item: &Item, proven: usize, real_cost: Option<u64>) -> Self {
        let total = item.criteria.len();
        let ratio = if item.status == Status::Done {
            1.0
        } else if total == 0 {
            0.0
        } else {
            proven.min(total) as f64 / total as f64
        };
        Self {
            ratio,
            weight: Self::weight(item, real_cost),
        }
    }

    /// The progress of `item` from its sheet: a criterion is proven once a proof is attached.
    pub fn proven(item: &Item) -> Self {
        Self::proven_at(item, None)
    }

    /// As [`Self::proven`], the weight recalibrated on `real_cost`, the tokens the journal
    /// counted for the ticket.
    pub fn proven_at(item: &Item, real_cost: Option<u64>) -> Self {
        let proven = item.criteria.iter().filter(|c| c.proof.is_some()).count();
        Self::of(item, proven, real_cost)
    }

    /// The estimate of the framing (`budget_tokens`, else the steps of its plan), recalibrated
    /// on the real cost once delivered; `None` for a ticket not framed yet.
    fn weight(item: &Item, real_cost: Option<u64>) -> Option<u64> {
        let sheet = &item.sheet;
        sheet.goal.as_ref()?;
        let estimate = sheet
            .budget_tokens
            .or_else(|| u64::try_from(sheet.subtasks.len()).ok().filter(|&n| n > 0))
            .unwrap_or(1);
        match (item.status, real_cost, sheet.budget_tokens) {
            (Status::Done, Some(cost), Some(_)) if cost > 0 => Some(cost),
            _ => Some(estimate.max(1)),
        }
    }

    pub fn ratio(&self) -> f64 {
        self.ratio
    }

    pub fn is_framed(&self) -> bool {
        self.weight.is_some()
    }
}

/// The progress of a milestone or a project: a central figure, its range and the framed share,
/// each between 0 and 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Progress {
    pub value: f64,
    pub low: f64,
    pub high: f64,
    pub framed: f64,
}

impl Progress {
    /// Aggregates `tickets`: unframed ones weigh the mean framed weight for the central figure,
    /// the largest and the smallest framed weights for the bounds.
    pub fn of(tickets: &[TicketProgress]) -> Self {
        let framed: Vec<u64> = tickets.iter().filter_map(|t| t.weight).collect();
        if tickets.is_empty() {
            return Self {
                value: 0.0,
                low: 0.0,
                high: 0.0,
                framed: 1.0,
            };
        }
        let (min, max, mean) = match (framed.iter().min(), framed.iter().max()) {
            (Some(&min), Some(&max)) => {
                let mean = framed.iter().sum::<u64>() as f64 / framed.len() as f64;
                (min as f64, max as f64, mean)
            }
            _ => (1.0, 1.0, 1.0),
        };
        let mean_at = |unframed: f64| {
            let (done, total) = tickets.iter().fold((0.0, 0.0), |(done, total), t| {
                let w = t.weight.map_or(unframed, |w| w as f64);
                (done + t.ratio * w, total + w)
            });
            done / total
        };
        let (a, b) = (mean_at(max), mean_at(min));
        let framed_weight: f64 = framed.iter().map(|&w| w as f64).sum();
        let unframed = (tickets.len() - framed.len()) as f64;
        Self {
            value: mean_at(mean),
            low: a.min(b),
            high: a.max(b),
            framed: framed_weight / (framed_weight + unframed * mean).max(f64::MIN_POSITIVE),
        }
    }

    /// « 42 % (35 à 50 %) · 60 % cadré », or « 42 % » when everything is framed.
    pub fn label(&self) -> String {
        let pct = |v: f64| (v * 100.0).round() as u32;
        if self.framed >= 1.0 {
            return format!("{} %", pct(self.value));
        }
        format!(
            "{} % ({} à {} %) · {} % cadré",
            pct(self.value),
            pct(self.low),
            pct(self.high),
            pct(self.framed)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(status: &str, criteria: usize, sheet: &str) -> Item {
        let list: String = (0..criteria).map(|i| format!("  - \"c{i}\"\n")).collect();
        let criteria = if list.is_empty() {
            String::new()
        } else {
            format!("criteria:\n{list}")
        };
        Item::parse(&format!(
            "---\nid: a\ntitle: t\nstatus: {status}\nrank: n\n{criteria}{sheet}---\n"
        ))
        .unwrap()
    }

    #[test]
    fn a_ticket_advances_by_its_proven_criteria_and_weighs_its_estimate() {
        let framed = item("doing", 4, "goal: g\nbudget_tokens: 3000\n");
        let t = TicketProgress::of(&framed, 1, None);
        assert_eq!((t.ratio(), t.weight), (0.25, Some(3000)));
        let done = item("done", 4, "goal: g\nbudget_tokens: 3000\n");
        assert_eq!(TicketProgress::of(&done, 0, Some(5000)).weight, Some(5000));
        assert!(!TicketProgress::of(&item("todo", 2, ""), 2, None).is_framed());
    }

    #[test]
    fn criteria_with_a_proof_count_as_proven() {
        let text = "---\nid: a\ntitle: t\nstatus: doing\nrank: n\ncriteria:\n  - {\"text\":\"x\",\"proof\":\"p.png\"}\n  - \"y\"\n---\n";
        assert_eq!(
            TicketProgress::proven(&Item::parse(text).unwrap()).ratio(),
            0.5
        );
    }

    #[test]
    fn unframed_tickets_widen_the_range_and_lower_the_framed_share() {
        let small = TicketProgress {
            ratio: 1.0,
            weight: Some(1),
        };
        let big = TicketProgress {
            ratio: 0.5,
            weight: Some(3),
        };
        let all = Progress::of(&[small, big]);
        assert_eq!((all.value, all.framed), (0.625, 1.0));
        assert_eq!(all.label(), "63 %");
        let unknown = TicketProgress {
            ratio: 0.0,
            weight: None,
        };
        let p = Progress::of(&[small, big, unknown]);
        assert!(p.low < p.value && p.value < p.high);
        assert_eq!((p.low, p.high), (2.5 / 7.0, 2.5 / 5.0));
        assert_eq!(p.framed, 4.0 / 6.0);
        assert_eq!(p.label(), "42 % (36 à 50 %) · 67 % cadré");
    }
}
