//! The changes of the fields of an item or a milestone that the person (or the pilot) asks for:
//! each one is checked, then written to the one file it touches.

use std::collections::BTreeMap;

use crate::Error;

use super::item::{FIELD_PREFIX, Item, Priority, Status, is_iteration};
use super::milestone::{Health, Milestone};
use super::sheet::Sheet;
use super::store::{NewItem, TrackedStore};

/// A change of the dates and links of a milestone; an empty text clears a field.
#[derive(Debug, Clone, Default)]
pub struct MilestonePatch {
    pub start: Option<String>,
    pub due: Option<String>,
    pub after: Option<Vec<String>>,
    pub goal: Option<String>,
}

fn invalid(why: impl Into<String>) -> Error {
    Error::Invalid(why.into())
}

fn date(text: &str) -> Result<(), Error> {
    let bytes = text.as_bytes();
    let shaped = bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes
            .iter()
            .enumerate()
            .all(|(i, b)| i == 4 || i == 7 || b.is_ascii_digit());
    let (month, day) = (
        text.get(5..7).and_then(|m| m.parse::<u8>().ok()),
        text.get(8..10).and_then(|d| d.parse::<u8>().ok()),
    );
    if shaped
        && month.is_some_and(|m| (1..=12).contains(&m))
        && day.is_some_and(|d| (1..=31).contains(&d))
    {
        Ok(())
    } else {
        Err(invalid(format!("`{text}` is not a date (YYYY-MM-DD)")))
    }
}

/// Whether `from` waits, directly or not, for `target` through `waits` (an id to the ids it
/// waits for).
fn waits_for(waits: &BTreeMap<String, Vec<String>>, from: &str, target: &str) -> bool {
    let mut seen = vec![from.to_owned()];
    let mut stack = vec![from.to_owned()];
    while let Some(id) = stack.pop() {
        for next in waits.get(&id).into_iter().flatten() {
            if next == target {
                return true;
            }
            if !seen.contains(next) {
                seen.push(next.clone());
                stack.push(next.clone());
            }
        }
    }
    false
}

impl TrackedStore {
    /// Sets and clears the fields of the item `id`: `priority`, `estimate`, `labels` (comma
    /// separated), `iteration`, `lane`, `parent`, `milestone` and `field.<name>`.
    pub fn set_fields(
        &self,
        id: &str,
        set: &BTreeMap<String, String>,
        unset: &[String],
    ) -> Result<Item, Error> {
        let items = self.items()?;
        let mut item = items
            .iter()
            .find(|item| item.id == id)
            .cloned()
            .ok_or_else(|| Error::UnknownTicket(id.to_owned()))?;
        let milestones = self.milestones()?;
        for key in unset {
            apply(&mut item, &items, &milestones, key, None)?;
        }
        for (key, value) in set {
            apply(&mut item, &items, &milestones, key, Some(value.trim()))?;
        }
        self.update_item(id, |stored| *stored = item)
    }

    /// Sets what the item `id` waits for; a cycle is refused.
    pub fn set_after(&self, id: &str, after: &[String]) -> Result<Item, Error> {
        let items = self.items()?;
        let mut waits: BTreeMap<String, Vec<String>> = items
            .iter()
            .map(|item| (item.id.clone(), item.after.clone()))
            .collect();
        if !waits.contains_key(id) {
            return Err(Error::UnknownTicket(id.to_owned()));
        }
        let mut list: Vec<String> = Vec::new();
        for before in after {
            if !waits.contains_key(before) {
                return Err(Error::UnknownTicket(before.clone()));
            }
            if before == id || waits_for(&waits, before, id) {
                return Err(invalid(format!(
                    "`{id}` and `{before}` would wait for each other"
                )));
            }
            if !list.contains(before) {
                list.push(before.clone());
            }
        }
        waits.insert(id.to_owned(), list.clone());
        self.update_item(id, |item| item.after = list)
    }

    /// Replaces the sheet of the item `id`. A decision that comes back without the session that asked it keeps it.
    pub fn set_sheet(&self, id: &str, mut sheet: Sheet) -> Result<Item, Error> {
        self.update_item(id, |item| {
            for decision in &mut sheet.decisions {
                if decision.asked_by.is_none() {
                    decision.asked_by = item
                        .sheet
                        .decisions
                        .iter()
                        .find(|stored| stored.question == decision.question)
                        .and_then(|stored| stored.asked_by.clone());
                }
            }
            let planned_goal = item.sheet.planned_goal.take();
            let decided_dependencies = std::mem::take(&mut item.sheet.decided_dependencies);
            item.sheet = Sheet {
                planned_goal,
                decided_dependencies,
                ..sheet
            };
        })
    }

    /// Changes the sheet of the item `id` as it stands under the lock of the backlog: what
    /// another process wrote meanwhile is kept, never replaced by an older read.
    pub fn update_sheet(&self, id: &str, change: impl FnOnce(&mut Sheet)) -> Result<Item, Error> {
        self.update_item(id, |item| change(&mut item.sheet))
    }

    /// Files the sub-tasks of the sheet of `id` as its sub-items, in order, each one waiting for
    /// the sub-tasks (by title) and the items (by id) its `after` names. A sub-task already filed
    /// under `id` with its title is kept, so a second run files only the new ones. A sub-item
    /// starts at the step of its parent while the parent is not started yet, `todo` otherwise.
    pub fn split(&self, id: &str) -> Result<Vec<Item>, Error> {
        let items = self.items()?;
        let parent = items
            .iter()
            .find(|item| item.id == id)
            .ok_or_else(|| Error::UnknownTicket(id.to_owned()))?;
        if parent.parent.is_some() {
            return Err(invalid(format!(
                "`{id}` is a sub-item: it cannot have its own"
            )));
        }
        let status = match parent.status {
            Status::Proposed | Status::Framing | Status::Ready => parent.status,
            _ => Status::Todo,
        };
        let mut filed: BTreeMap<String, String> = items
            .iter()
            .filter(|item| item.parent.as_deref() == Some(id))
            .map(|item| (item.title.clone(), item.id.clone()))
            .collect();
        let mut made = Vec::new();
        for subtask in &parent.sheet.subtasks {
            if filed.contains_key(&subtask.title) {
                continue;
            }
            let after = subtask
                .after
                .iter()
                .map(|before| {
                    filed
                        .get(before)
                        .cloned()
                        .or_else(|| items.iter().any(|i| i.id == *before).then(|| before.clone()))
                        .ok_or_else(|| {
                            invalid(format!(
                                "sub-task « {} » waits for « {before} », neither an earlier sub-task nor an item",
                                subtask.title
                            ))
                        })
                })
                .collect::<Result<Vec<_>, _>>()?;
            let item = self.create_item(NewItem {
                title: subtask.title.clone(),
                status: Some(status),
                milestone: parent.milestone.clone(),
                after,
                parent: Some(id.to_owned()),
                ..NewItem::default()
            })?;
            filed.insert(item.title.clone(), item.id.clone());
            made.push(item);
        }
        Ok(made)
    }

    /// Changes the milestone `id`; its file is rewritten with what it held.
    pub fn update_milestone(
        &self,
        id: &str,
        change: impl FnOnce(&mut Milestone),
    ) -> Result<Milestone, Error> {
        let mut milestone = self
            .milestones()?
            .into_iter()
            .find(|milestone| milestone.id == id)
            .ok_or_else(|| invalid(format!("no milestone `{id}`")))?;
        change(&mut milestone);
        self.create_milestone(&milestone)?;
        Ok(milestone)
    }

    /// Sets the dates, the predecessors and the goal of the milestone `id`.
    pub fn set_milestone(&self, id: &str, patch: &MilestonePatch) -> Result<Milestone, Error> {
        let milestones = self.milestones()?;
        let mut waits: BTreeMap<String, Vec<String>> = milestones
            .iter()
            .map(|m| (m.id.clone(), m.after.clone()))
            .collect();
        if !waits.contains_key(id) {
            return Err(invalid(format!("no milestone `{id}`")));
        }
        for text in [&patch.start, &patch.due].into_iter().flatten() {
            if !text.is_empty() {
                date(text)?;
            }
        }
        if let Some(after) = &patch.after {
            for before in after {
                if !waits.contains_key(before) {
                    return Err(invalid(format!("no milestone `{before}`")));
                }
                if before == id || waits_for(&waits, before, id) {
                    return Err(invalid(format!(
                        "`{id}` and `{before}` would wait for each other"
                    )));
                }
            }
            waits.insert(id.to_owned(), after.clone());
        }
        let keep = |text: &Option<String>| text.clone().filter(|text| !text.is_empty());
        self.update_milestone(id, |milestone| {
            if patch.start.is_some() {
                milestone.start = keep(&patch.start);
            }
            if patch.due.is_some() {
                milestone.due = keep(&patch.due);
            }
            if patch.goal.is_some() {
                milestone.goal = keep(&patch.goal);
            }
            if let Some(after) = &patch.after {
                let mut list: Vec<String> = Vec::new();
                for before in after {
                    if !list.contains(before) {
                        list.push(before.clone());
                    }
                }
                milestone.after = list;
            }
        })
    }

    /// The pilot's word on a milestone: its health and the two lines that tell it.
    pub fn set_health(&self, id: &str, health: Health, note: &str) -> Result<Milestone, Error> {
        self.update_milestone(id, |milestone| {
            milestone.health = Some(health);
            milestone.health_note = Some(note.to_owned()).filter(|note| !note.is_empty());
        })
    }
}

/// Sets (`Some`) or clears (`None`) the field `key` of `item`.
fn apply(
    item: &mut Item,
    items: &[Item],
    milestones: &[Milestone],
    key: &str,
    value: Option<&str>,
) -> Result<(), Error> {
    let value = value.filter(|value| !value.is_empty());
    match key {
        "priority" => {
            item.priority = value
                .map(|v| {
                    v.parse::<Priority>()
                        .map_err(|()| invalid(format!("invalid priority `{v}`")))
                })
                .transpose()?;
        }
        "estimate" => {
            item.estimate = value
                .map(|v| {
                    v.parse()
                        .map_err(|()| invalid(format!("invalid estimate `{v}`")))
                })
                .transpose()?;
        }
        "iteration" => {
            item.iteration = value
                .map(|v| {
                    if is_iteration(v) {
                        Ok(v.to_owned())
                    } else {
                        Err(invalid(format!("invalid iteration `{v}` (YYYY-Www)")))
                    }
                })
                .transpose()?;
        }
        "labels" => {
            item.labels = value
                .map(|v| {
                    v.split(',')
                        .map(str::trim)
                        .filter(|label| !label.is_empty())
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default();
        }
        "lane" => item.lane = value.map(str::to_owned),
        "milestone" => {
            if let Some(id) = value
                && !milestones.iter().any(|milestone| milestone.id == id)
            {
                return Err(invalid(format!("no milestone `{id}`")));
            }
            item.milestone = value.map(str::to_owned);
        }
        "parent" => {
            if let Some(parent) = value {
                let other = items
                    .iter()
                    .find(|other| other.id == parent)
                    .ok_or_else(|| Error::UnknownTicket(parent.to_owned()))?;
                if parent == item.id {
                    return Err(invalid("an item cannot be its own parent"));
                }
                if other.parent.is_some() {
                    return Err(invalid(format!(
                        "`{parent}` is a sub-item itself: one level only"
                    )));
                }
                if items
                    .iter()
                    .any(|child| child.parent.as_deref() == Some(&item.id))
                {
                    return Err(invalid(format!(
                        "`{}` has sub-items: one level only",
                        item.id
                    )));
                }
            }
            item.parent = value.map(str::to_owned);
        }
        _ => {
            let name = key
                .strip_prefix(FIELD_PREFIX)
                .filter(|name| {
                    !name.is_empty()
                        && name
                            .chars()
                            .all(|c| c.is_alphanumeric() || c == '_' || c == '-')
                })
                .ok_or_else(|| invalid(format!("unknown field `{key}`")))?;
            match value {
                Some(value) => item.fields.insert(name.to_owned(), value.to_owned()),
                None => item.fields.remove(name),
            };
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tracked::{Horizon, NewItem, Status};

    fn store() -> (tempfile::TempDir, TrackedStore) {
        let dir = tempfile::tempdir().unwrap();
        let store = TrackedStore::open(dir.path());
        (dir, store)
    }

    fn item(store: &TrackedStore, title: &str, status: Status) -> Item {
        store
            .create_item(NewItem {
                title: title.to_owned(),
                status: Some(status),
                ..NewItem::default()
            })
            .unwrap()
    }

    fn set(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect()
    }

    #[test]
    fn fields_are_set_checked_and_cleared() {
        let (_dir, store) = store();
        let a = item(&store, "A", Status::Todo);
        let set_ok = set(&[
            ("priority", "urgent"),
            ("estimate", "0.5"),
            ("labels", "api, front end"),
            ("iteration", "2026-W50"),
            ("lane", "web"),
            ("field.client", "Acme"),
        ]);
        let done = store.set_fields(&a.id, &set_ok, &[]).unwrap();
        assert_eq!(done.priority, Some(Priority::Urgent));
        assert_eq!(done.labels, ["api", "front end"]);
        let again = store.items().unwrap().remove(0);
        assert_eq!(again, done);
        assert_eq!(again.fields["client"], "Acme");
        let cleared = store
            .set_fields(
                &a.id,
                &BTreeMap::new(),
                &["priority".into(), "field.client".into()],
            )
            .unwrap();
        assert_eq!((cleared.priority, cleared.fields.len()), (None, 0));
        for bad in [
            ("priority", "soon"),
            ("iteration", "now"),
            ("nope", "x"),
            ("milestone", "zz"),
        ] {
            assert!(
                store.set_fields(&a.id, &set(&[bad]), &[]).is_err(),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn a_sub_item_has_one_level_only() {
        let (_dir, store) = store();
        let a = item(&store, "A", Status::Todo);
        let b = item(&store, "B", Status::Todo);
        let c = item(&store, "C", Status::Todo);
        store
            .set_fields(&b.id, &set(&[("parent", &a.id)]), &[])
            .unwrap();
        assert!(
            store
                .set_fields(&c.id, &set(&[("parent", &b.id)]), &[])
                .is_err()
        );
        assert!(
            store
                .set_fields(&a.id, &set(&[("parent", &c.id)]), &[])
                .is_err()
        );
        assert!(
            store
                .set_fields(&a.id, &set(&[("parent", &a.id)]), &[])
                .is_err()
        );
    }

    #[test]
    fn a_cycle_of_after_is_refused() {
        let (_dir, store) = store();
        let a = item(&store, "A", Status::Todo);
        let b = item(&store, "B", Status::Todo);
        let c = item(&store, "C", Status::Todo);
        store.set_after(&b.id, std::slice::from_ref(&a.id)).unwrap();
        store.set_after(&c.id, std::slice::from_ref(&b.id)).unwrap();
        let error = store
            .set_after(&a.id, std::slice::from_ref(&c.id))
            .unwrap_err()
            .to_string();
        assert!(error.contains("wait for each other"), "{error}");
        assert!(store.set_after(&a.id, std::slice::from_ref(&a.id)).is_err());
        assert!(store.set_after(&a.id, &["zzzz".into()]).is_err());
        assert!(
            store
                .items()
                .unwrap()
                .iter()
                .all(|i| i.id != a.id || i.after.is_empty())
        );
    }

    #[test]
    fn a_milestone_is_dated_and_linked_without_a_cycle() {
        let (_dir, store) = store();
        for id in ["m1", "m2"] {
            store
                .create_milestone(&Milestone::new(id.into(), id.into(), Horizon::Now))
                .unwrap();
        }
        let patch = MilestonePatch {
            start: Some("2027-01-05".into()),
            due: Some("2027-02-01".into()),
            after: Some(vec!["m1".into()]),
            goal: Some("g1".into()),
        };
        let m2 = store.set_milestone("m2", &patch).unwrap();
        assert_eq!(
            (m2.start.as_deref(), m2.after.clone()),
            (Some("2027-01-05"), vec!["m1".to_owned()])
        );
        let back = MilestonePatch {
            after: Some(vec!["m2".into()]),
            ..MilestonePatch::default()
        };
        assert!(store.set_milestone("m1", &back).is_err());
        let bad_date = MilestonePatch {
            due: Some("soon".into()),
            ..MilestonePatch::default()
        };
        assert!(store.set_milestone("m1", &bad_date).is_err());
        let clear = MilestonePatch {
            due: Some(String::new()),
            ..MilestonePatch::default()
        };
        assert_eq!(store.set_milestone("m2", &clear).unwrap().due, None);
        store
            .set_health("m2", Health::Red, "Late. Cut scope.")
            .unwrap();
        let read = store.milestones().unwrap();
        assert_eq!(read[1].health, Some(Health::Red));
        assert_eq!(read[1].goal.as_deref(), Some("g1"));
    }

    #[test]
    fn a_framed_item_files_its_subtasks_once_as_sub_items() {
        use crate::tracked::Subtask;
        let (_dir, store) = store();
        let other = item(&store, "Other", Status::Todo);
        let parent = item(&store, "Parent", Status::Proposed);
        store.set_status(&parent.id, Status::Framing).unwrap();
        let sub = |title: &str, after: &[&str]| Subtask {
            title: title.into(),
            after: after.iter().map(|a| (*a).to_owned()).collect(),
        };
        let mut sheet = Sheet {
            subtasks: vec![sub("One", &[&other.id]), sub("Two", &["One"])],
            ..Sheet::default()
        };
        store.set_sheet(&parent.id, sheet.clone()).unwrap();
        let made = store.split(&parent.id).unwrap();
        assert_eq!(made.len(), 2);
        assert!(
            made.iter()
                .all(|m| m.parent.as_deref() == Some(parent.id.as_str()))
        );
        assert!(made.iter().all(|m| m.status == Status::Framing));
        assert_eq!(made[0].after, std::slice::from_ref(&other.id));
        assert_eq!(made[1].after, [made[0].id.clone()]);
        sheet.subtasks.push(sub("Three", &["Two"]));
        store.set_sheet(&parent.id, sheet.clone()).unwrap();
        let again = store.split(&parent.id).unwrap();
        assert_eq!(again.len(), 1);
        assert_eq!(again[0].after, [made[1].id.clone()]);
        sheet.subtasks.push(sub("Four", &["nowhere"]));
        store.set_sheet(&parent.id, sheet).unwrap();
        assert!(store.split(&parent.id).is_err());
        assert!(store.split(&made[0].id).is_err());
    }

    #[test]
    fn a_status_move_out_of_order_is_refused() {
        let (_dir, store) = store();
        let a = item(&store, "A", Status::Proposed);
        assert!(store.set_status(&a.id, Status::Ready).is_err());
        store.set_status(&a.id, Status::Framing).unwrap();
        assert!(store.set_status(&a.id, Status::Doing).is_err());
        assert!(
            store.set_status(&a.id, Status::Ready).is_err(),
            "not framed"
        );
        store
            .update_item(&a.id, |item| {
                item.sheet.goal = Some("Do it".into());
                item.sheet.verify = Some("cargo test".into());
                item.criteria.push(crate::Criterion {
                    text: "It is done".into(),
                    proof: None,
                });
            })
            .unwrap();
        store.set_status(&a.id, Status::Ready).unwrap();
        assert_eq!(
            store.set_status(&a.id, Status::Doing).unwrap().status,
            Status::Doing
        );
    }
}
