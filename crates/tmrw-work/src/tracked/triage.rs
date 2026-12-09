//! The triage of the `proposed` items: accept, put off, reject, merge a duplicate.

use std::collections::HashSet;
use std::str::FromStr;

use crate::Error;

use super::item::{Item, Status};
use super::rank::between;
use super::store::TrackedStore;

/// What the person decides about a proposed item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// The item becomes `todo`, at its rank.
    Accept,
    /// The item becomes `todo` at the end of the backlog.
    Later,
    /// The item goes to the trash, where `restore_item` finds it.
    Reject,
}

impl FromStr for Verdict {
    type Err = ();

    fn from_str(text: &str) -> Result<Self, ()> {
        match text {
            "accept" => Ok(Self::Accept),
            "later" => Ok(Self::Later),
            "reject" => Ok(Self::Reject),
            _ => Err(()),
        }
    }
}

/// Share of the words of the shorter title that the other one has too, above which two titles
/// name the same thing.
const SAME: f64 = 0.6;

fn words(title: &str) -> HashSet<String> {
    title
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| word.chars().count() > 1)
        .map(str::to_owned)
        .collect()
}

/// The other items whose title shares at least 60 % of its words with that of `item`, the closest
/// first.
pub fn duplicates<'a>(item: &Item, others: &'a [Item]) -> Vec<&'a Item> {
    let mine = words(&item.title);
    let mut found = others
        .iter()
        .filter(|other| other.id != item.id)
        .filter_map(|other| {
            let theirs = words(&other.title);
            let shorter = mine.len().min(theirs.len());
            if shorter == 0 {
                return None;
            }
            let share = mine.intersection(&theirs).count() as f64 / shorter as f64;
            (share >= SAME).then_some((share, other))
        })
        .collect::<Vec<_>>();
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    found.into_iter().map(|(_, other)| other).collect()
}

impl TrackedStore {
    /// Applies `verdict` to the item `id`.
    pub fn triage(&self, id: &str, verdict: Verdict) -> Result<Item, Error> {
        match verdict {
            Verdict::Accept => self.set_status(id, Status::Todo),
            Verdict::Reject => self.remove_item(id),
            Verdict::Later => {
                let last = self
                    .items()?
                    .into_iter()
                    .filter(|other| other.id != id)
                    .map(|other| other.rank)
                    .next_back();
                self.update_item(id, |item| {
                    item.status = Status::Todo;
                    item.rank = between(last.as_deref(), None);
                })
            }
        }
    }

    /// Folds the duplicate `from` into `into`: its criteria and links not already there are added,
    /// its body is appended, and its file goes to the trash.
    pub fn merge_item(&self, from: &str, into: &str) -> Result<Item, Error> {
        if from == into {
            return Err(Error::Invalid(
                "an item cannot be merged into itself".into(),
            ));
        }
        let source = self
            .items()?
            .into_iter()
            .find(|item| item.id == from)
            .ok_or_else(|| Error::UnknownTicket(from.to_owned()))?;
        let merged = self.update_item(into, |target| {
            for criterion in &source.criteria {
                if !target.criteria.iter().any(|c| c.text == criterion.text) {
                    target.criteria.push(criterion.clone());
                }
            }
            for link in &source.links {
                if !target.links.contains(link) {
                    target.links.push(link.clone());
                }
            }
            if !source.body.trim().is_empty() {
                if !target.body.is_empty() && !target.body.ends_with('\n') {
                    target.body.push('\n');
                }
                target.body.push_str(&source.body);
            }
        })?;
        self.remove_item(from)?;
        Ok(merged)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tracked::item::Criterion;
    use crate::tracked::store::NewItem;

    fn new(title: &str) -> NewItem {
        NewItem {
            title: title.into(),
            ..NewItem::default()
        }
    }

    #[test]
    fn accepts_puts_off_and_rejects() {
        let dir = tempfile::tempdir().unwrap();
        let store = TrackedStore::open(dir.path());
        let a = store.create_item(new("Alpha")).unwrap();
        let b = store.create_item(new("Beta")).unwrap();
        let c = store.create_item(new("Gamma")).unwrap();
        assert_eq!(
            store.triage(&a.id, Verdict::Accept).unwrap().status,
            Status::Todo
        );
        let later = store.triage(&a.id, Verdict::Later).unwrap();
        assert_eq!(later.status, Status::Todo);
        assert!(later.rank > c.rank);
        store.triage(&b.id, Verdict::Reject).unwrap();
        let ids = store
            .items()
            .unwrap()
            .into_iter()
            .map(|i| i.id)
            .collect::<Vec<_>>();
        assert_eq!(ids, [c.id.clone(), a.id.clone()]);
        assert!(store.restore_item(&b.id).is_ok());
    }

    #[test]
    fn merges_a_duplicate_into_its_target() {
        let dir = tempfile::tempdir().unwrap();
        let store = TrackedStore::open(dir.path());
        let target = store.create_item(new("Export CSV")).unwrap();
        let dup = store
            .create_item(NewItem {
                criteria: vec![Criterion {
                    text: "has a header".into(),
                    proof: None,
                }],
                body: "More.\n".into(),
                ..new("Export CSV file")
            })
            .unwrap();
        let merged = store.merge_item(&dup.id, &target.id).unwrap();
        assert_eq!(merged.criteria.len(), 1);
        assert!(merged.body.contains("More."));
        assert_eq!(store.items().unwrap().len(), 1);
        assert!(store.merge_item(&target.id, &target.id).is_err());
    }

    #[test]
    fn finds_titles_that_share_most_of_their_words() {
        let dir = tempfile::tempdir().unwrap();
        let store = TrackedStore::open(dir.path());
        let a = store.create_item(new("Export CSV file")).unwrap();
        store.create_item(new("Add the login page")).unwrap();
        let b = store.create_item(new("Export CSV")).unwrap();
        let items = store.items().unwrap();
        let found = duplicates(&a, &items);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, b.id);
    }
}
