//! Where the pages of `Artifact` are kept: the versions in the journal, which tmrw-web reads to
//! serve `/a/<id>`, linked to the ticket they were made for; their captures beside the journal.

use std::path::{Path, PathBuf};

use tmrw_store::{ArtifactVersion, Journal};
use tmrw_tools::{ArtifactShelf, Page};

pub struct JournalShelf {
    journal: PathBuf,
    session: String,
    /// The ticket the session works for (`<root>#<id>`), which its pages are linked to.
    ticket: Option<String>,
}

/// The captures that can be taken of a page.
const SHOTS: [&str; 3] = ["desktop", "mobile", "dark"];

/// The folder of the captures of the page `id`, beside the journal `journal`.
pub fn shots_dir(journal: &Path, id: &str) -> PathBuf {
    journal
        .parent()
        .unwrap_or(Path::new("."))
        .join("artifact-shots")
        .join(id)
}

/// The link `/a/<id>` of a page `text` names, its host or its scheme left out.
pub fn link_in(text: &str) -> Option<String> {
    let at = text.find("/a/")?;
    let id: String = text[at + 3..]
        .chars()
        .take_while(char::is_ascii_alphanumeric)
        .collect();
    (!id.is_empty()).then(|| format!("/a/{id}"))
}

impl JournalShelf {
    pub fn new(journal: PathBuf, session: String) -> Self {
        Self {
            journal,
            session,
            ticket: None,
        }
    }

    /// The pages it publishes are linked to `ticket`.
    pub fn with_ticket(mut self, ticket: Option<String>) -> Self {
        self.ticket = ticket;
        self
    }

    fn open(&self) -> Result<Journal, String> {
        Journal::open(&self.journal).map_err(|error| error.to_string())
    }

    fn page(version: ArtifactVersion) -> Page {
        Page {
            id: version.id,
            version: version.version,
            title: version.title,
            kind: version.kind,
            body: version.body,
            at_ms: version.at_ms,
        }
    }

    /// Eight random bytes in hex: an id nobody guesses.
    fn fresh_id() -> Result<String, String> {
        let mut bytes = [0u8; 8];
        getrandom::fill(&mut bytes).map_err(|error| error.to_string())?;
        Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
    }
}

impl ArtifactShelf for JournalShelf {
    fn publish(
        &self,
        id: Option<&str>,
        title: &str,
        kind: &str,
        body: &str,
    ) -> Result<(String, u64), String> {
        let id = match id {
            Some(id) => id.to_owned(),
            None => Self::fresh_id()?,
        };
        let journal = self.open()?;
        let version = journal
            .publish_artifact(&id, &self.session, title, kind, body)
            .map_err(|error| error.to_string())?;
        if let Some(ticket) = &self.ticket {
            journal
                .link_artifact(&id, ticket)
                .map_err(|error| error.to_string())?;
        }
        Ok((id, version))
    }

    fn page(&self, id: &str, version: Option<u64>) -> Result<Option<Page>, String> {
        let found = self.open()?.artifact(id, version);
        found
            .map(|found| found.map(Self::page))
            .map_err(|error| error.to_string())
    }

    fn pages(&self) -> Result<Vec<Page>, String> {
        let found = self.open()?.artifacts();
        found
            .map(|found| found.into_iter().map(Self::page).collect())
            .map_err(|error| error.to_string())
    }

    fn versions(&self, id: &str) -> Result<Vec<Page>, String> {
        let found = self.open()?.artifact_versions(id);
        found
            .map(|found| found.into_iter().map(Self::page).collect())
            .map_err(|error| error.to_string())
    }

    fn delete(&self, id: &str) -> Result<bool, String> {
        self.open()?
            .delete_artifact(id)
            .map_err(|error| error.to_string())
    }

    fn shot(&self, id: &str, name: &str) -> Option<Vec<u8>> {
        let plain = id.chars().all(|c| c.is_ascii_alphanumeric());
        (plain && SHOTS.contains(&name))
            .then(|| std::fs::read(shots_dir(&self.journal, id).join(format!("{name}.png"))).ok())
            .flatten()
    }
}
