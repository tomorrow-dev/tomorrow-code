//! `artifact_versions`: the pages the model published (`Artifact`), each publication a new
//! version of its artifact; a deletion is a last row that says so. The web serves the latest.
//! `artifact_tickets`: the ticket each artifact was produced for (ADR 0027), beside the session
//! its versions keep.

use rusqlite::{OptionalExtension, params};

use crate::{Error, Journal, now_ms};

/// Created with the rest of the schema.
pub(crate) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS artifact_versions (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    id TEXT NOT NULL,
    version INTEGER NOT NULL,
    session_id TEXT NOT NULL,
    title TEXT NOT NULL,
    kind TEXT NOT NULL,
    body TEXT NOT NULL,
    deleted INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS artifact_versions_by_id ON artifact_versions(id, version);
CREATE TRIGGER IF NOT EXISTS artifact_versions_no_update BEFORE UPDATE ON artifact_versions
    BEGIN SELECT RAISE(ABORT, 'the journal is append-only'); END;
CREATE TRIGGER IF NOT EXISTS artifact_versions_no_delete BEFORE DELETE ON artifact_versions
    BEGIN SELECT RAISE(ABORT, 'the journal is append-only'); END;
CREATE TABLE IF NOT EXISTS artifact_tickets (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    id TEXT NOT NULL,
    ticket TEXT NOT NULL,
    created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS artifact_tickets_by_ticket ON artifact_tickets(ticket, seq);
CREATE INDEX IF NOT EXISTS artifact_tickets_by_id ON artifact_tickets(id, seq);
CREATE TRIGGER IF NOT EXISTS artifact_tickets_no_update BEFORE UPDATE ON artifact_tickets
    BEGIN SELECT RAISE(ABORT, 'the journal is append-only'); END;
CREATE TRIGGER IF NOT EXISTS artifact_tickets_no_delete BEFORE DELETE ON artifact_tickets
    BEGIN SELECT RAISE(ABORT, 'the journal is append-only'); END;
";

/// One version of an artifact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactVersion {
    pub id: String,
    pub version: u64,
    pub session_id: String,
    pub title: String,
    /// `html` or `md`.
    pub kind: String,
    pub body: String,
    pub at_ms: i64,
}

const COLUMNS: &str = "id, version, session_id, title, kind, body, created_at";

fn read(row: &rusqlite::Row<'_>) -> rusqlite::Result<ArtifactVersion> {
    Ok(ArtifactVersion {
        id: row.get(0)?,
        version: row.get::<_, i64>(1)? as u64,
        session_id: row.get(2)?,
        title: row.get(3)?,
        kind: row.get(4)?,
        body: row.get(5)?,
        at_ms: row.get(6)?,
    })
}

impl Journal {
    /// Publishes `body` as the next version of artifact `id`; the version number.
    pub fn publish_artifact(
        &self,
        id: &str,
        session_id: &str,
        title: &str,
        kind: &str,
        body: &str,
    ) -> Result<u64, Error> {
        let version: i64 = self.conn.query_row(
            "SELECT COALESCE(MAX(version), 0) + 1 FROM artifact_versions WHERE id = ?1",
            [id],
            |row| row.get(0),
        )?;
        self.conn.execute(
            "INSERT INTO artifact_versions (id, version, session_id, title, kind, body, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![id, version, session_id, title, kind, body, now_ms()],
        )?;
        Ok(version as u64)
    }

    /// Withdraws the artifact; `false` when it was not there.
    pub fn delete_artifact(&self, id: &str) -> Result<bool, Error> {
        let Some(last) = self.artifact(id, None)? else {
            return Ok(false);
        };
        self.conn.execute(
            "INSERT INTO artifact_versions
             (id, version, session_id, title, kind, body, deleted, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, '', 1, ?6)",
            params![
                id,
                last.version as i64 + 1,
                last.session_id,
                last.title,
                last.kind,
                now_ms()
            ],
        )?;
        Ok(true)
    }

    /// Version `version` of the artifact, the latest when `None`; `None` when it never was or
    /// was deleted.
    pub fn artifact(
        &self,
        id: &str,
        version: Option<u64>,
    ) -> Result<Option<ArtifactVersion>, Error> {
        let alive: Option<bool> = self
            .conn
            .query_row(
                "SELECT deleted = 0 FROM artifact_versions WHERE id = ?1
                 ORDER BY version DESC LIMIT 1",
                [id],
                |row| row.get(0),
            )
            .optional()?;
        if alive != Some(true) {
            return Ok(None);
        }
        Ok(self
            .conn
            .query_row(
                &format!(
                    "SELECT {COLUMNS} FROM artifact_versions
                     WHERE id = ?1 AND deleted = 0 AND (?2 IS NULL OR version = ?2)
                     ORDER BY version DESC LIMIT 1"
                ),
                params![id, version.map(|version| version as i64)],
                read,
            )
            .optional()?)
    }

    /// The latest version of each artifact still published, the newest first.
    pub fn artifacts(&self) -> Result<Vec<ArtifactVersion>, Error> {
        let mut statement = self.conn.prepare_cached(&format!(
            "SELECT {COLUMNS} FROM artifact_versions AS a
             WHERE deleted = 0 AND version =
                 (SELECT MAX(version) FROM artifact_versions WHERE id = a.id)
             ORDER BY seq DESC"
        ))?;
        let rows = statement.query_map([], read)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Links the artifact `id` to `ticket` (`<root>#<id>`), unless it is already.
    pub fn link_artifact(&self, id: &str, ticket: &str) -> Result<(), Error> {
        if self.artifact_ticket(id)?.as_deref() == Some(ticket) {
            return Ok(());
        }
        self.conn.execute(
            "INSERT INTO artifact_tickets (id, ticket, created_at) VALUES (?1, ?2, ?3)",
            params![id, ticket, now_ms()],
        )?;
        Ok(())
    }

    /// The ticket the artifact `id` was last linked to.
    pub fn artifact_ticket(&self, id: &str) -> Result<Option<String>, Error> {
        Ok(self
            .conn
            .query_row(
                "SELECT ticket FROM artifact_tickets WHERE id = ?1 ORDER BY seq DESC LIMIT 1",
                [id],
                |row| row.get(0),
            )
            .optional()?)
    }

    /// The latest version of each artifact of `ticket` still published, in the order they were
    /// linked to it.
    pub fn ticket_artifacts(&self, ticket: &str) -> Result<Vec<ArtifactVersion>, Error> {
        let mut statement = self.conn.prepare_cached(
            "SELECT id FROM artifact_tickets AS t WHERE ticket = ?1 AND seq =
                 (SELECT MAX(seq) FROM artifact_tickets WHERE id = t.id)
             ORDER BY seq",
        )?;
        let ids: Vec<String> = statement
            .query_map([ticket], |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        let mut found = Vec::new();
        for id in ids {
            found.extend(self.artifact(&id, None)?);
        }
        Ok(found)
    }

    /// Every version of a published artifact, the oldest first.
    pub fn artifact_versions(&self, id: &str) -> Result<Vec<ArtifactVersion>, Error> {
        if self.artifact(id, None)?.is_none() {
            return Ok(Vec::new());
        }
        let mut statement = self.conn.prepare_cached(&format!(
            "SELECT {COLUMNS} FROM artifact_versions WHERE id = ?1 AND deleted = 0 ORDER BY version"
        ))?;
        let rows = statement.query_map([id], read)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_stack_and_a_deletion_ends_them() {
        let dir = tempfile::tempdir().unwrap();
        let journal = Journal::open(dir.path().join("journal.db")).unwrap();
        assert_eq!(
            journal
                .publish_artifact("a", "s", "T", "html", "one")
                .unwrap(),
            1
        );
        assert_eq!(
            journal
                .publish_artifact("a", "s", "T", "html", "two")
                .unwrap(),
            2
        );
        assert_eq!(journal.artifact("a", None).unwrap().unwrap().body, "two");
        assert_eq!(journal.artifact("a", Some(1)).unwrap().unwrap().body, "one");
        assert_eq!(journal.artifacts().unwrap().len(), 1);
        assert!(journal.delete_artifact("a").unwrap());
        assert!(journal.artifact("a", None).unwrap().is_none());
        assert!(journal.artifacts().unwrap().is_empty());
    }

    #[test]
    fn an_artifact_carries_its_ticket() {
        let dir = tempfile::tempdir().unwrap();
        let journal = Journal::open(dir.path().join("journal.db")).unwrap();
        for id in ["a", "b", "c"] {
            journal.publish_artifact(id, "s", id, "html", id).unwrap();
        }
        journal.link_artifact("a", "/p#t1").unwrap();
        journal.link_artifact("a", "/p#t1").unwrap();
        journal.link_artifact("b", "/p#t1").unwrap();
        journal.link_artifact("c", "/p#t2").unwrap();
        journal.delete_artifact("b").unwrap();
        assert_eq!(
            journal.artifact_ticket("a").unwrap().as_deref(),
            Some("/p#t1")
        );
        let ids: Vec<String> = journal
            .ticket_artifacts("/p#t1")
            .unwrap()
            .into_iter()
            .map(|page| page.id)
            .collect();
        assert_eq!(
            ids,
            ["a"],
            "the deleted one is gone, the other ticket's apart"
        );
    }
}
