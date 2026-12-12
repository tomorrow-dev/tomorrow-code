//! What the provider repaired in the requests of a session ([`tmrw_provider::check`]): told to the
//! host once each, and to the model in one line at its next request.

use std::collections::HashSet;

use tmrw_provider::Repair;

/// The repairs a session was told of, and the line the model has yet to read.
#[derive(Default)]
pub(crate) struct Repairs {
    told: HashSet<Repair>,
    notice: Option<String>,
}

impl Repairs {
    /// The repairs of `repairs` not told before, now told; `None` when there are none. The
    /// conversation the session holds keeps what was repaired, so each request repeats them.
    pub(crate) fn fresh(&mut self, repairs: Vec<Repair>) -> Option<Vec<Repair>> {
        let fresh: Vec<Repair> = repairs
            .into_iter()
            .filter(|repair| self.told.insert(*repair))
            .collect();
        if fresh.is_empty() {
            return None;
        }
        let what = fresh
            .iter()
            .map(Repair::to_string)
            .collect::<Vec<_>>()
            .join("; ");
        self.notice = Some(format!(
            "The previous request was repaired before the API took it: {what}."
        ));
        Some(fresh)
    }

    /// The line the model is to read at its next request, once.
    pub(crate) fn take_notice(&mut self) -> Option<String> {
        self.notice.take()
    }
}

#[cfg(test)]
mod tests {
    use tmrw_provider::RepairKind;

    use super::*;

    #[test]
    fn a_repair_is_told_once_and_the_model_reads_one_line() {
        let moved = Repair {
            kind: RepairKind::SystemMoved,
            index: 26,
        };
        let mut repairs = Repairs::default();
        assert_eq!(repairs.fresh(vec![moved]), Some(vec![moved]));
        assert_eq!(repairs.fresh(vec![moved]), None);
        let line = repairs.take_notice().unwrap();
        assert!(line.contains("message 26"), "{line}");
        assert_eq!(repairs.take_notice(), None);
    }
}
