//! `stagnations`: the thresholds of stagnation a session reached, each followed by a reminder to
//! replan (decision « stagnation » of the P3-6 framing). `signal` names it, `stuck` holds it whole.
//! `cold_reviews` (version 25): each decision of the cold review before delivery, run or skipped,
//! what triggered it, its verdict, and whether it judged the fix of a change it had blocked.
//! `incidents` (version 26): what was mended without the person (repairs, restarts, fallbacks).

use rusqlite::{Connection, params};
use tmrw_core::{ColdReview, Incident, Stuck};

use crate::{Error, Journal, now_ms};

/// Created with the rest of the schema, version 18.
pub(crate) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS stagnations (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id TEXT NOT NULL,
    signal TEXT NOT NULL,
    steps INTEGER NOT NULL,
    stuck TEXT NOT NULL,
    created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS stagnations_by_session ON stagnations(session_id, seq);
CREATE TRIGGER IF NOT EXISTS stagnations_no_update BEFORE UPDATE ON stagnations
    BEGIN SELECT RAISE(ABORT, 'the journal is append-only'); END;
CREATE TRIGGER IF NOT EXISTS stagnations_no_delete BEFORE DELETE ON stagnations
    BEGIN SELECT RAISE(ABORT, 'the journal is append-only'); END;
CREATE TABLE IF NOT EXISTS incidents (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id TEXT NOT NULL,
    incident TEXT NOT NULL,
    created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS incidents_by_session ON incidents(session_id, seq);
CREATE TRIGGER IF NOT EXISTS incidents_no_update BEFORE UPDATE ON incidents
    BEGIN SELECT RAISE(ABORT, 'the journal is append-only'); END;
CREATE TRIGGER IF NOT EXISTS incidents_no_delete BEFORE DELETE ON incidents
    BEGIN SELECT RAISE(ABORT, 'the journal is append-only'); END;
CREATE TABLE IF NOT EXISTS cold_reviews (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id TEXT NOT NULL,
    trigger TEXT,
    verdict TEXT NOT NULL,
    after_block INTEGER NOT NULL,
    ms INTEGER NOT NULL,
    created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS cold_reviews_by_session ON cold_reviews(session_id, seq);
CREATE TRIGGER IF NOT EXISTS cold_reviews_no_update BEFORE UPDATE ON cold_reviews
    BEGIN SELECT RAISE(ABORT, 'the journal is append-only'); END;
CREATE TRIGGER IF NOT EXISTS cold_reviews_no_delete BEFORE DELETE ON cold_reviews
    BEGIN SELECT RAISE(ABORT, 'the journal is append-only'); END;
";

impl Journal {
    /// Records that `session_id` was stuck.
    pub fn record_stagnation(&self, session_id: &str, stuck: &Stuck) -> Result<(), Error> {
        insert_stagnation(&self.conn, session_id, stuck)
    }

    /// The thresholds of stagnation a session reached, oldest first. A row this version does not
    /// read (a signal of a later one) is left out.
    pub fn stagnations(&self, session_id: &str) -> Result<Vec<Stuck>, Error> {
        let mut statement = self
            .conn
            .prepare_cached("SELECT stuck FROM stagnations WHERE session_id = ?1 ORDER BY seq")?;
        let rows = statement.query_map([session_id], |row| row.get::<_, String>(0))?;
        let mut found = Vec::new();
        for row in rows {
            if let Ok(stuck) = serde_json::from_str(&row?) {
                found.push(stuck);
            }
        }
        Ok(found)
    }
}

impl Journal {
    /// Records an incident of `session_id`.
    pub fn record_incident(&self, session_id: &str, incident: &Incident) -> Result<(), Error> {
        insert_incident(&self.conn, session_id, incident)
    }

    /// The incidents of a session with the time of each (ms), oldest first. A row this version
    /// does not read is left out.
    pub fn incidents(&self, session_id: &str) -> Result<Vec<(i64, Incident)>, Error> {
        let mut statement = self.conn.prepare_cached(
            "SELECT created_at, incident FROM incidents WHERE session_id = ?1 ORDER BY seq",
        )?;
        let rows = statement.query_map([session_id], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })?;
        let mut found = Vec::new();
        for row in rows {
            let (at, text) = row?;
            if let Ok(incident) = serde_json::from_str(&text) {
                found.push((at, incident));
            }
        }
        Ok(found)
    }

    /// The decisions of the cold review of a session, oldest first.
    pub fn cold_reviews(&self, session_id: &str) -> Result<Vec<ColdReview>, Error> {
        let mut statement = self.conn.prepare_cached(
            "SELECT trigger, verdict, after_block, ms FROM cold_reviews
             WHERE session_id = ?1 ORDER BY seq",
        )?;
        let rows = statement.query_map([session_id], |row| {
            Ok(ColdReview {
                trigger: row
                    .get::<_, Option<String>>(0)?
                    .and_then(|trigger| serde_json::from_value(trigger.into()).ok()),
                verdict: row.get(1)?,
                after_block: row.get(2)?,
                ms: u64::try_from(row.get::<_, i64>(3)?).unwrap_or(0),
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
}

/// Inserts a decision of the cold review: what the writer thread does.
pub(crate) fn insert_cold_review(
    conn: &Connection,
    session_id: &str,
    review: &ColdReview,
) -> Result<(), Error> {
    let trigger = review
        .trigger
        .and_then(|trigger| serde_json::to_value(trigger).ok())
        .and_then(|trigger| trigger.as_str().map(str::to_owned));
    conn.prepare_cached(
        "INSERT INTO cold_reviews (session_id, trigger, verdict, after_block, ms, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
    )?
    .execute(params![
        session_id,
        trigger,
        review.verdict,
        review.after_block,
        i64::try_from(review.ms).unwrap_or(i64::MAX),
        now_ms()
    ])?;
    Ok(())
}

/// Inserts a stagnation: what [`Journal::record_stagnation`] and the writer thread both do.
pub(crate) fn insert_stagnation(
    conn: &Connection,
    session_id: &str,
    stuck: &Stuck,
) -> Result<(), Error> {
    let value = serde_json::to_value(stuck).expect("a stagnation is plain data");
    conn.prepare_cached(
        "INSERT INTO stagnations (session_id, signal, steps, stuck, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
    )?
    .execute(params![
        session_id,
        value["signal"].as_str().unwrap_or_default(),
        stuck.steps,
        crate::capped(value.to_string()),
        now_ms()
    ])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use tmrw_core::StagnationSignal;

    use super::*;

    #[test]
    fn a_stagnation_is_kept_and_read_back() {
        let dir = tempfile::tempdir().unwrap();
        let journal = Journal::open(dir.path().join("journal.db")).unwrap();
        let stuck = Stuck {
            signal: StagnationSignal::RepeatedCalls {
                tool: "Bash".into(),
            },
            steps: 3,
        };
        journal.record_stagnation("s", &stuck).unwrap();
        assert_eq!(journal.stagnations("s").unwrap(), vec![stuck]);
        assert!(journal.stagnations("other").unwrap().is_empty());
        let review = ColdReview {
            trigger: Some(tmrw_core::ReviewTrigger::Untested),
            verdict: "block".into(),
            after_block: false,
            ms: 12,
        };
        insert_cold_review(&journal.conn, "s", &review).unwrap();
        assert_eq!(journal.cold_reviews("s").unwrap(), vec![review]);
    }
}

/// Inserts an incident: what [`Journal::record_incident`] and the writer thread both do.
pub(crate) fn insert_incident(
    conn: &Connection,
    session_id: &str,
    incident: &Incident,
) -> Result<(), Error> {
    let text = serde_json::to_string(incident).unwrap_or_default();
    conn.execute(
        "INSERT INTO incidents (session_id, incident, created_at) VALUES (?1, ?2, ?3)",
        params![session_id, text, now_ms()],
    )?;
    Ok(())
}
