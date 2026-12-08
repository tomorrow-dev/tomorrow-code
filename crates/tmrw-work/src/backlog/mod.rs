//! The backlog file of a project as a source of tickets, `docs/backlog.md`
//! when it exists, or the path `tickets.source` of `.tmrw/tmrw.jsonc`.

mod delivery;
mod identity;
mod parse;
mod write;

use std::path::{Path, PathBuf};

pub use delivery::DeliveryDates;

use crate::{Error, NewTicket, Snapshot, Ticket, TicketEdit, TicketRef, TicketSource, TicketState};

/// The backlog file of a project: `##` objectives, `- [ ]` and `- [x]` tickets.
#[derive(Debug, Clone)]
pub struct BacklogFile {
    id: String,
    path: PathBuf,
    /// The tickets of the last reading, which an edited line is matched against (D3).
    previous: Vec<Ticket>,
    dates: DeliveryDates,
}

impl BacklogFile {
    /// Where a project keeps its backlog when nothing says otherwise.
    pub const DEFAULT: &'static str = "docs/backlog.md";

    /// The backlog of the project at `root`: `configured` (the `tickets.source` setting, relative
    /// to the root), else `docs/backlog.md`, if the file exists.
    pub fn locate(root: &Path, configured: Option<&Path>) -> Option<Self> {
        let path = root.join(configured.unwrap_or(Path::new(Self::DEFAULT)));
        path.is_file().then(|| Self::at(path))
    }

    pub fn at(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        Self {
            id: format!("backlog:{}", path.display()),
            path,
            previous: Vec::new(),
            dates: DeliveryDates::default(),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The tickets last observed of this file, from the journal after a restart: an edited line
    /// keeps the reference it had.
    pub fn remember(&mut self, previous: Vec<Ticket>) {
        self.previous = previous;
    }

    /// Reads the file as it is now. A ticket checked in a commit carries that commit's date.
    pub fn read(&mut self) -> Result<Snapshot, Error> {
        let text = std::fs::read_to_string(&self.path).map_err(|source| Error::Io {
            path: self.path.display().to_string(),
            source,
        })?;
        self.dates.refresh(&self.path)?;
        let (objectives, lines) = parse::parse(&text);
        let tickets = lines
            .into_iter()
            .map(|line| match self.dates.of(&line.first_line) {
                Some(at) if line.ticket.is_delivered() => line.ticket.delivered_on(at),
                _ => line.ticket,
            })
            .collect();
        let tickets = identity::reconcile(&self.previous, tickets);
        self.previous.clone_from(&tickets);
        Ok(Snapshot::new(objectives, tickets))
    }
}

impl TicketSource for BacklogFile {
    fn id(&self) -> &str {
        &self.id
    }

    async fn snapshot(&mut self) -> Result<Snapshot, Error> {
        self.read()
    }

    async fn create(&mut self, ticket: NewTicket) -> Result<TicketRef, Error> {
        let text = self.text()?;
        let parent_at = match &ticket.parent {
            Some(parent) => Some(self.line_of(&text, parent)?),
            None => None,
        };
        let edited = write::with_line(&text, &ticket.title, ticket.objective.as_deref(), parent_at);
        self.store(&edited)?;
        let snapshot = self.read()?;
        snapshot
            .tickets()
            .iter()
            .rev()
            .find(|found| found.title() == ticket.title)
            .map(|found| found.reference().clone())
            .ok_or(Error::UnknownTicket(ticket.title))
    }

    async fn set_state(&mut self, ticket: &TicketRef, state: TicketState) -> Result<(), Error> {
        let text = self.text()?;
        if let Some(edited) = write::with_box(&text, &self.previous, ticket, state)? {
            self.store(&edited)?;
        }
        Ok(())
    }

    async fn update(&mut self, ticket: &TicketRef, edit: TicketEdit) -> Result<(), Error> {
        let mut text = self.text()?;
        let at = self.line_of(&text, ticket)?;
        if let Some(state) = edit.state
            && let Some(edited) = write::with_box(&text, &self.previous, ticket, state)?
        {
            text = edited;
        }
        if let Some(title) = edit.title.as_deref().map(str::trim) {
            text = write::with_title(&text, at, title);
        }
        if let Some(objective) = &edit.objective {
            text = write::with_objective(&text, at, objective.as_deref());
        }
        self.store(&text)?;
        self.read().map(drop)
    }

    async fn reorder(&mut self, order: &[TicketRef]) -> Result<(), Error> {
        let text = self.text()?;
        let lines = self.lines(&text);
        let ats = order
            .iter()
            .map(|reference| {
                lines
                    .iter()
                    .find(|(found, _)| found == reference)
                    .map(|(_, at)| *at)
                    .ok_or_else(|| Error::UnknownTicket(reference.to_string()))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let edited = write::reordered(&text, &ats);
        if edited != text {
            self.store(&edited)?;
        }
        Ok(())
    }

    async fn assign(&mut self, _ticket: &TicketRef, _assignee: Option<&str>) -> Result<(), Error> {
        Err(Error::ReadOnly("the assignee of a backlog line"))
    }
}

impl BacklogFile {
    fn text(&self) -> Result<String, Error> {
        std::fs::read_to_string(&self.path).map_err(|source| self.io(source))
    }

    /// Writes beside the file then renames over it, so a reader never sees half of it.
    fn store(&self, text: &str) -> Result<(), Error> {
        let mut temporary = self.path.clone().into_os_string();
        temporary.push(".tmrw-tmp");
        let temporary = PathBuf::from(temporary);
        std::fs::write(&temporary, text)
            .and_then(|()| std::fs::rename(&temporary, &self.path))
            .map_err(|source| self.io(source))
    }

    fn line_of(&self, text: &str, reference: &TicketRef) -> Result<usize, Error> {
        self.lines(text)
            .into_iter()
            .find(|(found, _)| found == reference)
            .map(|(_, at)| at)
            .ok_or_else(|| Error::UnknownTicket(reference.to_string()))
    }

    /// The reference of each ticket of `text` and its line, in the order of the file.
    fn lines(&self, text: &str) -> Vec<(TicketRef, usize)> {
        let (_, lines) = parse::parse(text);
        let tickets = identity::reconcile(
            &self.previous,
            lines.iter().map(|line| line.ticket.clone()).collect(),
        );
        tickets
            .into_iter()
            .zip(&lines)
            .map(|(ticket, line)| (ticket.reference().clone(), line.at))
            .collect()
    }

    /// The references of the tickets of the file, in its order, without reading their dates: the
    /// order the pilot takes them in.
    pub fn order(&self) -> Result<Vec<TicketRef>, Error> {
        let text = self.text()?;
        Ok(self
            .lines(&text)
            .into_iter()
            .map(|(reference, _)| reference)
            .collect())
    }

    fn io(&self, source: std::io::Error) -> Error {
        Error::Io {
            path: self.path.display().to_string(),
            source,
        }
    }
}
