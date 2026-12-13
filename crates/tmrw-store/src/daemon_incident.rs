//! `daemon_incidents`: what went wrong with the daemon and the autopilot (a crash, a session that
//! died, a loop, a step that failed again and again, a person who unblocked something by hand).
//! What the counter « days without incident » of the stabilization reads.

use rusqlite::{OptionalExtension, params};

use crate::{Error, Journal};

/// Created with the rest of the schema.
pub(crate) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS daemon_incidents (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    kind TEXT NOT NULL,
    project TEXT NOT NULL,
    subject TEXT NOT NULL,
    message TEXT NOT NULL,
    created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS daemon_incidents_by_subject
    ON daemon_incidents(kind, project, subject, created_at);
CREATE TRIGGER IF NOT EXISTS daemon_incidents_no_update BEFORE UPDATE ON daemon_incidents
    BEGIN SELECT RAISE(ABORT, 'the journal is append-only'); END;
CREATE TRIGGER IF NOT EXISTS daemon_incidents_no_delete BEFORE DELETE ON daemon_incidents
    BEGIN SELECT RAISE(ABORT, 'the journal is append-only'); END;
";

/// One incident of the daemon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DaemonIncident {
    /// What happened, in one word (`crash`, `loop`…).
    pub kind: String,
    /// The folder of the project, empty for the daemon itself.
    pub project: String,
    /// The item or the step it concerns, empty for the daemon itself.
    pub subject: String,
    /// What happened, in a sentence for the person.
    pub message: String,
    /// When, in ms since the epoch.
    pub at: i64,
}

impl Journal {
    /// Records an incident of the daemon.
    pub fn record_daemon_incident(&self, incident: &DaemonIncident) -> Result<(), Error> {
        self.conn
            .prepare_cached(
                "INSERT INTO daemon_incidents (kind, project, subject, message, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
            )?
            .execute(params![
                incident.kind,
                incident.project,
                incident.subject,
                incident.message,
                incident.at
            ])?;
        Ok(())
    }

    /// Whether an incident of `kind` on `subject` of `project` was recorded at `since` (ms) or
    /// later.
    pub fn daemon_incident_since(
        &self,
        kind: &str,
        project: &str,
        subject: &str,
        since: i64,
    ) -> Result<bool, Error> {
        Ok(self
            .conn
            .prepare_cached(
                "SELECT 1 FROM daemon_incidents
                 WHERE kind = ?1 AND project = ?2 AND subject = ?3 AND created_at >= ?4 LIMIT 1",
            )?
            .query_row(params![kind, project, subject, since], |_| Ok(()))
            .optional()?
            .is_some())
    }

    /// At most `limit` incidents of the daemon, the last first.
    pub fn daemon_incidents(&self, limit: usize) -> Result<Vec<DaemonIncident>, Error> {
        let mut statement = self.conn.prepare_cached(
            "SELECT kind, project, subject, message, created_at FROM daemon_incidents
             ORDER BY seq DESC LIMIT ?1",
        )?;
        let rows = statement.query_map([i64::try_from(limit).unwrap_or(i64::MAX)], |row| {
            Ok(DaemonIncident {
                kind: row.get(0)?,
                project: row.get(1)?,
                subject: row.get(2)?,
                message: row.get(3)?,
                at: row.get(4)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// How many incidents the daemon recorded.
    pub fn daemon_incident_count(&self) -> Result<u64, Error> {
        let count: i64 = self
            .conn
            .prepare_cached("SELECT count(*) FROM daemon_incidents")?
            .query_row([], |row| row.get(0))?;
        Ok(u64::try_from(count).unwrap_or(0))
    }
}

#[cfg(test)]
mod tests {
    use super::DaemonIncident;
    use crate::Journal;

    fn incident(kind: &str, subject: &str, at: i64) -> DaemonIncident {
        DaemonIncident {
            kind: kind.to_owned(),
            project: "/w/p".to_owned(),
            subject: subject.to_owned(),
            message: "m".to_owned(),
            at,
        }
    }

    #[test]
    fn incidents_are_read_back_the_last_first_and_found_by_subject() {
        let dir = tempfile::tempdir().unwrap();
        let journal = Journal::open(dir.path().join("journal.db")).unwrap();
        journal
            .record_daemon_incident(&incident("loop", "a", 10))
            .unwrap();
        journal
            .record_daemon_incident(&incident("crash", "", 20))
            .unwrap();

        let read = journal.daemon_incidents(10).unwrap();
        assert_eq!(read, [incident("crash", "", 20), incident("loop", "a", 10)]);
        assert_eq!(journal.daemon_incident_count().unwrap(), 2);
        assert!(
            journal
                .daemon_incident_since("loop", "/w/p", "a", 10)
                .unwrap()
        );
        assert!(
            !journal
                .daemon_incident_since("loop", "/w/p", "a", 11)
                .unwrap()
        );
        assert!(
            !journal
                .daemon_incident_since("loop", "/w/p", "b", 0)
                .unwrap()
        );
    }
}
