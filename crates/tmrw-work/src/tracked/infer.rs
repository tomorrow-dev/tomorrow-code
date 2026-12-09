//! The values the pilot deduces so that nothing has to be set: the effective priority and
//! estimate of an item, and whether each one is set in the file or inferred.

use super::item::{Estimate, Item, Priority, Status};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provenance {
    Set,
    Inferred,
}

/// The values of an item once the defaults are applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Effective {
    pub priority: Priority,
    pub priority_from: Provenance,
    /// `None` when it is not set and the project has no median cycle time yet.
    pub estimate: Option<Estimate>,
    pub estimate_from: Provenance,
}

impl Effective {
    /// The values of `item` among `items`: a priority set wins; else an item that holds up an
    /// unfinished one is `high`, any other `normal`. An estimate set wins; else `median`, the
    /// median cycle time of the project.
    pub fn of(item: &Item, items: &[Item], median: Option<Estimate>) -> Self {
        let blocks = items.iter().any(|other| {
            other.status != Status::Done && other.after.iter().any(|before| *before == item.id)
        });
        let (priority, priority_from) = match item.priority {
            Some(priority) => (priority, Provenance::Set),
            None if blocks => (Priority::High, Provenance::Inferred),
            None => (Priority::Normal, Provenance::Inferred),
        };
        let (estimate, estimate_from) = match item.estimate {
            Some(estimate) => (Some(estimate), Provenance::Set),
            None => (median, Provenance::Inferred),
        };
        Self {
            priority,
            priority_from,
            estimate,
            estimate_from,
        }
    }

    /// The keys whose value is deduced, as the web lists them.
    pub fn inferred(&self) -> Vec<&'static str> {
        let mut keys = Vec::new();
        if self.priority_from == Provenance::Inferred {
            keys.push("priority");
        }
        if self.estimate_from == Provenance::Inferred && self.estimate.is_some() {
            keys.push("estimate");
        }
        keys
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tracked::NewItem;
    use crate::tracked::TrackedStore;

    #[test]
    fn what_is_not_set_is_deduced_and_said_so() {
        let dir = tempfile::tempdir().unwrap();
        let store = TrackedStore::open(dir.path());
        let first = store
            .create_item(NewItem {
                title: "First".into(),
                status: Some(Status::Todo),
                ..NewItem::default()
            })
            .unwrap();
        let second = store
            .create_item(NewItem {
                title: "Second".into(),
                status: Some(Status::Todo),
                after: vec![first.id.clone()],
                ..NewItem::default()
            })
            .unwrap();
        let items = store.items().unwrap();
        let median = Some(Estimate::from_halves(4));
        let one = Effective::of(&first, &items, median);
        assert_eq!((one.priority, one.estimate), (Priority::High, median));
        assert_eq!(one.inferred(), ["priority", "estimate"]);
        let two = Effective::of(&second, &items, None);
        assert_eq!((two.priority, two.estimate), (Priority::Normal, None));
        assert_eq!(two.inferred(), ["priority"]);
        let mut set = second;
        set.priority = Some(Priority::Low);
        set.estimate = Some(Estimate::from_halves(1));
        assert!(Effective::of(&set, &items, median).inferred().is_empty());
    }
}
