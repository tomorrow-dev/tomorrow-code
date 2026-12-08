//! `tmrw backlog import`: the tickets of a backlog file become items of `.tmrw/backlog`, one
//! milestone per section.

use crate::{Error, Snapshot};

use super::item::Status;
use super::milestone::{Horizon, Milestone};
use super::store::{NewItem, TrackedStore};

/// What an import wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Imported {
    pub items: usize,
    pub done: usize,
    pub milestones: Vec<String>,
}

impl TrackedStore {
    /// Writes the tickets of `snapshot`, in its order: delivered ones `done`, the others `todo`;
    /// a milestone for each objective that has a ticket, the first `now`, the others `next`. A
    /// store that already holds items is left as it is.
    pub fn import(&self, snapshot: &Snapshot) -> Result<Imported, Error> {
        let existing = self.items()?.len();
        if existing > 0 {
            return Err(Error::Invalid(format!(
                ".tmrw/backlog already holds {existing} items: nothing imported"
            )));
        }
        let taken = self
            .milestones()?
            .into_iter()
            .map(|milestone| milestone.id)
            .collect::<Vec<_>>();
        let mut milestones: Vec<(String, String)> = Vec::new();
        for objective in snapshot.objectives() {
            let used = snapshot
                .tickets()
                .iter()
                .any(|ticket| ticket.objective() == Some(objective.name()));
            if !used || milestones.iter().any(|(_, name)| name == objective.name()) {
                continue;
            }
            let id = fresh_id(
                objective.name(),
                taken.iter().chain(milestones.iter().map(|(id, _)| id)),
            );
            let horizon = if milestones.is_empty() {
                Horizon::Now
            } else {
                Horizon::Next
            };
            self.create_milestone(&Milestone {
                id: id.clone(),
                title: objective.name().to_owned(),
                horizon,
                appetite: None,
                due: None,
                pilot: None,
            })?;
            milestones.push((id, objective.name().to_owned()));
        }
        let mut done = 0;
        for ticket in snapshot.tickets() {
            let status = if ticket.is_delivered() {
                done += 1;
                Status::Done
            } else {
                Status::Todo
            };
            self.create_item(NewItem {
                title: ticket.title().to_owned(),
                status: Some(status),
                milestone: milestones
                    .iter()
                    .find(|(_, name)| Some(name.as_str()) == ticket.objective())
                    .map(|(id, _)| id.clone()),
                body: context(snapshot, ticket),
                ..NewItem::default()
            })?;
        }
        Ok(Imported {
            items: snapshot.tickets().len(),
            done,
            milestones: milestones.into_iter().map(|(_, name)| name).collect(),
        })
    }
}

/// What the line of the file said besides its text: the section it stood in and the item it was
/// nested under, so that the migration loses no information.
fn context(snapshot: &Snapshot, ticket: &crate::Ticket) -> String {
    let mut body = String::new();
    if let Some(section) = ticket.section() {
        body.push_str(&format!("Section: {section}\n"));
    }
    let parent = ticket.parent().and_then(|parent| {
        snapshot
            .tickets()
            .iter()
            .find(|other| other.reference() == parent)
    });
    if let Some(parent) = parent {
        body.push_str(&format!("Nested under: {}\n", parent.title()));
    }
    body
}

/// The slug of `name`, made unique among `taken`.
fn fresh_id<'a>(name: &str, taken: impl Iterator<Item = &'a String> + Clone) -> String {
    let mut slug = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            slug.push(c);
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let slug = slug.trim_end_matches('-');
    let slug = &slug[..slug.len().min(24)];
    let slug = if slug.is_empty() {
        "m"
    } else {
        slug.trim_end_matches('-')
    };
    let mut id = slug.to_owned();
    let mut n = 1;
    while taken.clone().any(|other| *other == id) {
        n += 1;
        id = format!("{slug}-{n}");
    }
    id
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::BacklogFile;

    #[test]
    fn a_backlog_file_becomes_items_and_milestones() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("docs")).unwrap();
        std::fs::write(
            dir.path().join("docs/backlog.md"),
            "# Backlog\n\n- [ ] Loose\n\n## Launch lot\n\n### Part A\n\n- [x] Shipped\n  - [ ] Child\n- [ ] Next one\n\n## Later\n\n- [ ] Far\n",
        )
        .unwrap();
        let snapshot = BacklogFile::at(dir.path().join("docs/backlog.md"))
            .read()
            .unwrap();
        let store = TrackedStore::open(dir.path());
        let summary = store.import(&snapshot).unwrap();
        assert_eq!(
            summary,
            Imported {
                items: 5,
                done: 1,
                milestones: vec!["Launch lot".into(), "Later".into()],
            }
        );
        let items = store.items().unwrap();
        let titles = items.iter().map(|i| i.title.as_str()).collect::<Vec<_>>();
        assert_eq!(titles, ["Loose", "Shipped", "Child", "Next one", "Far"]);
        assert_eq!(items[0].milestone, None);
        assert_eq!(items[1].status, Status::Done);
        assert!(items[2].body.contains("Section: Part A"));
        assert!(items[2].body.contains("Nested under: Shipped"));
        assert_eq!(items[3].milestone.as_deref(), Some("launch-lot"));
        let milestones = store.milestones().unwrap();
        assert_eq!(milestones[0].horizon, Horizon::Now);
        assert_eq!(milestones[1].horizon, Horizon::Next);
        assert!(crate::check(dir.path()).is_empty());
        assert!(store.import(&snapshot).is_err(), "no second import");
    }
}
