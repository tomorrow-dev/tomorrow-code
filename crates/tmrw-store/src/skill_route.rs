//! `skill_routes` (version 27): the candidates the router of skills scored for a prompt, with
//! their score and whether they were proposed (ADR 0025). `/skill-doctor` crosses them with the
//! invocations to measure the router and advise its threshold.

use rusqlite::params;

use crate::{Error, Journal};

/// Created with the rest of the schema.
pub(crate) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS skill_routes (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id TEXT NOT NULL,
    skill TEXT NOT NULL,
    score REAL NOT NULL,
    proposed INTEGER NOT NULL,
    created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS skill_routes_by_session ON skill_routes(session_id, seq);
CREATE TRIGGER IF NOT EXISTS skill_routes_no_update BEFORE UPDATE ON skill_routes
    BEGIN SELECT RAISE(ABORT, 'the journal is append-only'); END;
CREATE TRIGGER IF NOT EXISTS skill_routes_no_delete BEFORE DELETE ON skill_routes
    BEGIN SELECT RAISE(ABORT, 'the journal is append-only'); END;
";

/// One candidate of the router for one prompt.
#[derive(Debug, Clone, PartialEq)]
pub struct SkillRouteRow {
    pub session_id: String,
    pub skill: String,
    pub score: f64,
    /// Whether it was told to the model.
    pub proposed: bool,
    /// When, in milliseconds since the epoch.
    pub at_ms: i64,
}

pub(crate) fn insert(
    tx: &rusqlite::Transaction<'_>,
    session: &str,
    rows: &[SkillRouteRow],
) -> Result<(), Error> {
    let mut statement = tx.prepare_cached(
        "INSERT INTO skill_routes (session_id, skill, score, proposed, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
    )?;
    for row in rows {
        statement.execute(params![
            session,
            row.skill,
            row.score,
            row.proposed,
            row.at_ms
        ])?;
    }
    Ok(())
}

impl Journal {
    /// The candidates of the router since `since_ms`, in the order they were scored.
    pub fn skill_routes(&self, since_ms: i64) -> Result<Vec<SkillRouteRow>, Error> {
        let mut statement = self.conn.prepare_cached(
            "SELECT session_id, skill, score, proposed, created_at FROM skill_routes
             WHERE created_at >= ?1 ORDER BY seq",
        )?;
        let rows = statement.query_map([since_ms], |row| {
            Ok(SkillRouteRow {
                session_id: row.get(0)?,
                skill: row.get(1)?,
                score: row.get(2)?,
                proposed: row.get(3)?,
                at_ms: row.get(4)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
}
