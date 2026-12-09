//! `project_tombstones`: the projects the person deleted. The journal is append-only, so nothing
//! of a deleted project is erased: a tombstone hides, from every read, the sessions and the
//! decisions of its folder that were created before it. A project recreated at the same path
//! starts clean, its new rows being later than the tombstone.

use rusqlite::params;

use crate::{Error, Journal, now_ms};

/// Created with the rest of the schema.
pub(crate) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS project_tombstones (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    path TEXT NOT NULL,
    created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS project_tombstones_by_path ON project_tombstones(path);
CREATE TRIGGER IF NOT EXISTS project_tombstones_no_update BEFORE UPDATE ON project_tombstones
    BEGIN SELECT RAISE(ABORT, 'the journal is append-only'); END;
CREATE TRIGGER IF NOT EXISTS project_tombstones_no_delete BEFORE DELETE ON project_tombstones
    BEGIN SELECT RAISE(ABORT, 'the journal is append-only'); END;
";

/// The session row `s` is not under a tombstone that came after it was created.
pub(crate) const SESSION_VISIBLE: &str = "NOT EXISTS (SELECT 1 FROM project_tombstones t
    WHERE (s.cwd = t.path OR substr(s.cwd, 1, length(t.path) + 1) = t.path || '/')
      AND s.created_at <= t.created_at)";

impl Journal {
    /// Hides the sessions and decisions of the folder `path` (and of what is under it) that exist
    /// now. Nothing is rewritten.
    ///
    /// # Errors
    /// The journal cannot be written.
    pub fn bury_project(&self, path: &str) -> Result<(), Error> {
        let path = path.trim_end_matches('/');
        self.conn
            .prepare_cached("INSERT INTO project_tombstones (path, created_at) VALUES (?1, ?2)")?
            .execute(params![path, now_ms()])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use tmrw_core::{InboxEntry, InboxKind, InboxState, SessionId};

    use crate::Journal;

    fn notice(project: &str, at: i64) -> InboxEntry {
        InboxEntry {
            id: format!("n-{project}-{at}"),
            session: SessionId(String::new()),
            project: project.to_owned(),
            kind: InboxKind::Notice,
            question: serde_json::json!({ "notice": "x" }),
            recommendation: None,
            reversible: true,
            due_at: None,
            state: InboxState::Pending,
            answer: None,
            settled_by: None,
            created_at: at,
            updated_at: at,
        }
    }

    #[test]
    fn a_project_recreated_at_the_same_path_gets_none_of_the_old_rows_back() {
        let dir = tempfile::tempdir().unwrap();
        let journal = Journal::open(dir.path().join("journal.db")).unwrap();
        journal.record_inbox(&notice("/w/acceptance-a", 1)).unwrap();
        journal.record_inbox(&notice("/w/other", 1)).unwrap();
        assert_eq!(journal.inbox_pending(0, 10).unwrap().entries.len(), 2);

        journal.bury_project("/w/acceptance-a").unwrap();
        let after = journal.inbox_pending(0, 10).unwrap().entries;
        assert_eq!(after.len(), 1);
        assert_eq!(after[0].project, "/w/other");

        let later = crate::now_ms() + 10;
        journal
            .record_inbox(&notice("/w/acceptance-a", later))
            .unwrap();
        let again = journal.inbox_pending(0, 10).unwrap().entries;
        assert_eq!(again.len(), 2);
        assert!(again.iter().any(|entry| entry.created_at == later));
    }
}
