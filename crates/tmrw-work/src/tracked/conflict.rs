//! The conflicts of priority the person is told about, never settled by the engine: the order is
//! theirs. A dependency inverted is an item ranked before an item it waits for.

use super::item::{Item, Status};

/// An item ranked before an item that must be done first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriorityConflict {
    pub item: String,
    pub title: String,
    pub before: String,
    pub before_title: String,
}

impl PriorityConflict {
    /// What to propose: the item goes after the one it waits for.
    pub fn proposal(&self) -> String {
        format!("Put « {} » after « {} »", self.title, self.before_title)
    }

    /// The inverted dependencies among `items` (in ranked order); an item done, or a predecessor
    /// done, conflicts with nothing.
    pub fn scan(items: &[Item]) -> Vec<Self> {
        let mut found = Vec::new();
        for (at, item) in items.iter().enumerate() {
            if item.status == Status::Done {
                continue;
            }
            for id in &item.after {
                let Some(later) = items[at + 1..]
                    .iter()
                    .find(|other| other.id == *id && other.status != Status::Done)
                else {
                    continue;
                };
                found.push(Self {
                    item: item.id.clone(),
                    title: item.title.clone(),
                    before: later.id.clone(),
                    before_title: later.title.clone(),
                });
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, status: Status, after: &[&str]) -> Item {
        Item {
            id: id.to_owned(),
            title: format!("title {id}"),
            status,
            milestone: None,
            rank: id.to_owned(),
            after: after.iter().map(|id| (*id).to_owned()).collect(),
            criteria: vec![],
            links: vec![],
            body: String::new(),
        }
    }

    #[test]
    fn an_item_ranked_before_its_predecessor_is_a_conflict_with_a_proposal() {
        let items = [
            item("a", Status::Todo, &["b"]),
            item("b", Status::Todo, &[]),
            item("c", Status::Todo, &["b"]),
        ];
        let found = PriorityConflict::scan(&items);
        assert_eq!(found.len(), 1);
        assert_eq!(
            (found[0].item.as_str(), found[0].before.as_str()),
            ("a", "b")
        );
        assert_eq!(found[0].proposal(), "Put « title a » after « title b »");
    }

    #[test]
    fn a_predecessor_done_or_an_item_done_is_no_conflict() {
        let items = [
            item("a", Status::Todo, &["b"]),
            item("b", Status::Done, &[]),
            item("c", Status::Done, &["d"]),
            item("d", Status::Todo, &[]),
        ];
        assert!(PriorityConflict::scan(&items).is_empty());
    }
}
