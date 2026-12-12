//! The conflicts of priority the person is told about, never settled by the engine: the order is
//! theirs. A dependency inverted is an item ranked before an item it waits for.

use super::item::{Item, Status};
use super::milestone::Milestone;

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

const DAY: i64 = 86_400;

/// A milestone whose appetite is spent while items remain: it will overrun.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppetiteConflict {
    pub milestone: String,
    pub title: String,
    pub appetite_days: u32,
    /// Whole days since its first item was taken.
    pub days_taken: u32,
    pub open: u32,
}

impl AppetiteConflict {
    /// What to propose: the person cuts scope or extends the appetite.
    pub fn proposal(&self) -> String {
        format!(
            "« {} » will exceed its appetite ({} days, {} taken, {} items left): cut its scope or extend it",
            self.title, self.appetite_days, self.days_taken, self.open
        )
    }

    /// The milestones of `milestones` past their appetite at `now` (Unix seconds); `taken` gives
    /// when the work of an item started. A milestone with no item taken, or none left, conflicts
    /// with nothing.
    pub fn scan(
        milestones: &[Milestone],
        items: &[Item],
        taken: impl Fn(&str) -> Option<i64>,
        now: i64,
    ) -> Vec<Self> {
        milestones
            .iter()
            .filter_map(|milestone| {
                let appetite = milestone.appetite?;
                let mine = || {
                    items
                        .iter()
                        .filter(|item| item.milestone.as_deref() == Some(&milestone.id))
                };
                let open = mine().filter(|item| item.status != Status::Done).count();
                let start = mine().filter_map(|item| taken(&item.id)).min()?;
                let spent = (now - start) / DAY;
                (open > 0 && spent > i64::from(appetite)).then(|| Self {
                    milestone: milestone.id.clone(),
                    title: milestone.title.clone(),
                    appetite_days: appetite,
                    days_taken: u32::try_from(spent).unwrap_or(u32::MAX),
                    open: u32::try_from(open).unwrap_or(u32::MAX),
                })
            })
            .collect()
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
            parent: None,
            priority: None,
            estimate: None,
            labels: vec![],
            iteration: None,
            lane: None,
            fields: Default::default(),
            sheet: Default::default(),
            layout: Default::default(),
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

    #[test]
    fn a_milestone_past_its_appetite_with_items_left_is_a_conflict() {
        let milestone = |appetite| Milestone {
            appetite,
            ..Milestone::new(
                "m".to_owned(),
                "Launch".to_owned(),
                super::super::milestone::Horizon::Now,
            )
        };
        let mut a = item("a", Status::Todo, &[]);
        a.milestone = Some("m".to_owned());
        let taken = |id: &str| (id == "a").then_some(0);
        let late = 11 * DAY;
        let found = AppetiteConflict::scan(&[milestone(Some(10))], &[a.clone()], taken, late);
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].days_taken, found[0].open), (11, 1));
        assert!(
            AppetiteConflict::scan(&[milestone(Some(10))], &[a.clone()], taken, 9 * DAY).is_empty()
        );
        assert!(AppetiteConflict::scan(&[milestone(None)], &[a.clone()], taken, late).is_empty());
        a.status = Status::Done;
        assert!(AppetiteConflict::scan(&[milestone(Some(10))], &[a], taken, late).is_empty());
    }
}
