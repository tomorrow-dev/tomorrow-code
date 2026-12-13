//! The tracked backlog as a source of tickets. What the ticket model cannot carry (the `proposed`
//! status apart from `todo`, the rank, the criteria, the links) stays in the item's file.

use crate::{
    Error, NewTicket, Objective, Snapshot, Ticket, TicketEdit, TicketRef, TicketSource, TicketState,
};

use super::item::{Estimate, Item, Status};
use super::milestone::Milestone;
use super::store::{NewItem, TrackedStore};

fn state_of(status: Status) -> TicketState {
    match status {
        Status::Proposed | Status::Framing | Status::Ready | Status::Todo => TicketState::Todo,
        Status::Doing => TicketState::Working,
        Status::Test => TicketState::Waiting,
        Status::Done => TicketState::Delivered,
        Status::Blocked => TicketState::Paused,
    }
}

fn status_of(state: TicketState) -> Status {
    match state {
        TicketState::Todo => Status::Todo,
        TicketState::Working => Status::Doing,
        TicketState::Waiting => Status::Test,
        TicketState::Delivered => Status::Done,
        TicketState::Paused => Status::Blocked,
    }
}

fn ticket(item: Item, milestones: &[Milestone]) -> Ticket {
    let objective = item
        .milestone
        .as_deref()
        .and_then(|id| milestones.iter().find(|milestone| milestone.id == id))
        .map(|milestone| milestone.title.clone());
    let mut labels = vec![item.status.as_str().to_owned()];
    // Small (half a day at most) with no question open: the pilot may batch it with neighbours,
    // unless the item left its batch (`batch: solo`).
    if item.estimate.is_some_and(|e| e <= Estimate::from_halves(1))
        && item.sheet.review != Some(true)
        && item.fields.get("batch").map(String::as_str) != Some("solo")
    {
        labels.push("small".to_owned());
    }
    let mut ticket = Ticket::new(TicketRef::item(&item.id), item.title, state_of(item.status))
        .labelled(labels)
        .waiting_for(item.after.iter().map(|id| TicketRef::item(id)).collect())
        .with_untrusted_body(item.body);
    if let Some(objective) = objective {
        ticket = ticket.in_objective(objective);
    }
    ticket
}

fn id_of(reference: &TicketRef) -> Result<&str, Error> {
    reference
        .as_str()
        .strip_prefix("item:")
        .ok_or_else(|| Error::UnknownTicket(reference.to_string()))
}

impl TrackedStore {
    /// The id of the milestone an objective names, by its title or its id.
    fn milestone_named(&self, name: &str) -> Result<String, Error> {
        self.milestones()?
            .into_iter()
            .find(|milestone| milestone.title == name || milestone.id == name)
            .map(|milestone| milestone.id)
            .ok_or_else(|| Error::Invalid(format!("no milestone `{name}`")))
    }
}

impl TicketSource for TrackedStore {
    fn id(&self) -> &str {
        self.source_id()
    }

    async fn snapshot(&mut self) -> Result<Snapshot, Error> {
        let milestones = self.milestones()?;
        let tickets = self
            .items()?
            .into_iter()
            .map(|item| ticket(item, &milestones))
            .collect();
        let objectives = milestones
            .iter()
            .map(|milestone| Objective::new(&milestone.title))
            .collect();
        Ok(Snapshot::new(objectives, tickets))
    }

    async fn create(&mut self, ticket: NewTicket) -> Result<TicketRef, Error> {
        if ticket.parent.is_some() {
            return Err(Error::Invalid(
                "an item of the tracked backlog has no parent".to_owned(),
            ));
        }
        let milestone = ticket
            .objective
            .as_deref()
            .map(|name| self.milestone_named(name))
            .transpose()?;
        let item = self.create_item(NewItem {
            title: ticket.title,
            status: Some(Status::Todo),
            milestone,
            ..NewItem::default()
        })?;
        Ok(TicketRef::item(&item.id))
    }

    async fn set_state(&mut self, ticket: &TicketRef, state: TicketState) -> Result<(), Error> {
        let id = id_of(ticket)?;
        let (_, item) = self.find(id)?;
        if state_of(item.status) != state {
            self.set_status(id, status_of(state))?;
        }
        Ok(())
    }

    async fn update(&mut self, ticket: &TicketRef, edit: TicketEdit) -> Result<(), Error> {
        let id = id_of(ticket)?;
        let milestone = match &edit.objective {
            Some(Some(name)) => Some(Some(self.milestone_named(name)?)),
            Some(None) => Some(None),
            None => None,
        };
        let (_, current) = self.find(id)?;
        self.update_item(id, |item| {
            if let Some(title) = edit.title.as_deref().map(str::trim) {
                title.clone_into(&mut item.title);
            }
            if let Some(state) = edit.state
                && state_of(current.status) != state
            {
                item.status = status_of(state);
            }
            if let Some(milestone) = milestone {
                item.milestone = milestone;
            }
        })
        .map(drop)
    }

    async fn reorder(&mut self, order: &[TicketRef]) -> Result<(), Error> {
        let ids = order.iter().map(id_of).collect::<Result<Vec<_>, _>>()?;
        let items = self.items()?;
        let mut ranks = Vec::new();
        for id in &ids {
            let item = items
                .iter()
                .find(|item| item.id == *id)
                .ok_or_else(|| Error::UnknownTicket((*id).to_owned()))?;
            ranks.push(item.rank.clone());
        }
        // The items listed take the places they held, in the order asked.
        ranks.sort();
        for (id, rank) in ids.into_iter().zip(ranks) {
            let current = items.iter().find(|item| item.id == id).map(|i| &i.rank);
            if current != Some(&rank) {
                self.update_item(id, |item| item.rank = rank)?;
            }
        }
        Ok(())
    }

    async fn assign(&mut self, _ticket: &TicketRef, _assignee: Option<&str>) -> Result<(), Error> {
        Err(Error::ReadOnly("the assignee of a tracked item"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn new(title: &str) -> NewItem {
        NewItem {
            title: title.into(),
            ..NewItem::default()
        }
    }

    #[tokio::test]
    async fn the_store_reads_and_writes_as_a_source() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".tmrw/roadmap")).unwrap();
        std::fs::write(
            dir.path().join(".tmrw/roadmap/m1.md"),
            "---\nid: m1\ntitle: Launch\nhorizon: now\n---\n",
        )
        .unwrap();
        let mut store = TrackedStore::open(dir.path());
        let a = store.create_item(new("First")).unwrap();
        let b = store
            .create_item(NewItem {
                after: vec![a.id.clone()],
                milestone: Some("m1".into()),
                status: Some(Status::Todo),
                ..new("Second")
            })
            .unwrap();
        let snapshot = store.snapshot().await.unwrap();
        let (ta, tb) = (TicketRef::item(&a.id), TicketRef::item(&b.id));
        assert_eq!(snapshot.ticket(&ta).unwrap().state(), TicketState::Todo);
        assert_eq!(snapshot.ticket(&ta).unwrap().labels(), ["proposed"]);
        assert_eq!(
            snapshot.ticket(&tb).unwrap().after(),
            std::slice::from_ref(&ta)
        );
        assert_eq!(snapshot.ticket(&tb).unwrap().objective(), Some("Launch"));

        // Todo on a proposed item changes nothing: the file keeps what the model cannot say.
        store.set_state(&ta, TicketState::Todo).await.unwrap();
        assert_eq!(store.items().unwrap()[0].status, Status::Proposed);
        for (state, status) in [
            (TicketState::Working, Status::Doing),
            (TicketState::Waiting, Status::Test),
            (TicketState::Paused, Status::Blocked),
            (TicketState::Delivered, Status::Done),
        ] {
            store.set_state(&ta, state).await.unwrap();
            assert_eq!(store.items().unwrap()[0].status, status);
        }

        store.reorder(&[tb.clone(), ta.clone()]).await.unwrap();
        let ids = |s: &TrackedStore| {
            s.items()
                .unwrap()
                .into_iter()
                .map(|i| i.id)
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(&store), [b.id.clone(), a.id.clone()]);

        store
            .update(
                &ta,
                TicketEdit {
                    title: Some("Renamed".into()),
                    objective: Some(Some("Launch".into())),
                    ..TicketEdit::default()
                },
            )
            .await
            .unwrap();
        let renamed = store
            .items()
            .unwrap()
            .into_iter()
            .find(|i| i.id == a.id)
            .unwrap();
        assert_eq!(
            (renamed.title.as_str(), renamed.milestone.as_deref()),
            ("Renamed", Some("m1"))
        );
        assert_eq!(store.items().unwrap().len(), 2, "the old file is gone");

        let made = store
            .create(NewTicket {
                title: "Third".into(),
                objective: None,
                parent: None,
            })
            .await
            .unwrap();
        assert_eq!(
            store
                .snapshot()
                .await
                .unwrap()
                .ticket(&made)
                .unwrap()
                .state(),
            TicketState::Todo
        );
        assert!(
            store
                .update(&TicketRef::item("zzzz"), TicketEdit::default())
                .await
                .is_err()
        );
    }
}
