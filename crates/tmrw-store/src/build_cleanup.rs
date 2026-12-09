//! `build_cleanups`: each build cache (`target`) the engine removed from a worktree nobody used,
//! with its size and how long it had been idle, so that a disk that frees itself leaves a trace.

use rusqlite::params;

use crate::{Error, Journal, now_ms};

/// Created with the rest of the schema.
pub(crate) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS build_cleanups (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    path TEXT NOT NULL,
    bytes INTEGER NOT NULL,
    idle_secs INTEGER NOT NULL,
    reason TEXT NOT NULL,
    created_at INTEGER NOT NULL
);
CREATE TRIGGER IF NOT EXISTS build_cleanups_no_update BEFORE UPDATE ON build_cleanups
    BEGIN SELECT RAISE(ABORT, 'the journal is append-only'); END;
CREATE TRIGGER IF NOT EXISTS build_cleanups_no_delete BEFORE DELETE ON build_cleanups
    BEGIN SELECT RAISE(ABORT, 'the journal is append-only'); END;
";

/// A build cache that was removed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildCleanup {
    pub path: String,
    pub bytes: u64,
    pub idle_secs: u64,
    /// Why the engine looked: `disk short`, `idle for a day`.
    pub reason: String,
    pub created_at: i64,
}

impl Journal {
    /// Records that the build cache at `path` was removed.
    ///
    /// # Errors
    /// The journal cannot be written.
    pub fn record_build_cleanup(
        &self,
        path: &str,
        bytes: u64,
        idle_secs: u64,
        reason: &str,
    ) -> Result<(), Error> {
        self.conn
            .prepare_cached(
                "INSERT INTO build_cleanups (path, bytes, idle_secs, reason, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
            )?
            .execute(params![
                path,
                i64::try_from(bytes).unwrap_or(i64::MAX),
                i64::try_from(idle_secs).unwrap_or(i64::MAX),
                reason,
                now_ms()
            ])?;
        Ok(())
    }

    /// The last `limit` build caches removed, newest first.
    ///
    /// # Errors
    /// The journal cannot be read.
    pub fn build_cleanups(&self, limit: usize) -> Result<Vec<BuildCleanup>, Error> {
        let mut statement = self.conn.prepare_cached(
            "SELECT path, bytes, idle_secs, reason, created_at FROM build_cleanups
             ORDER BY seq DESC LIMIT ?1",
        )?;
        let rows = statement.query_map([limit as i64], |row| {
            Ok(BuildCleanup {
                path: row.get(0)?,
                bytes: row.get::<_, i64>(1)?.max(0) as u64,
                idle_secs: row.get::<_, i64>(2)?.max(0) as u64,
                reason: row.get(3)?,
                created_at: row.get(4)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
}

#[cfg(test)]
mod tests {
    use crate::Journal;

    #[test]
    fn a_removed_build_cache_leaves_a_row() {
        let dir = tempfile::tempdir().unwrap();
        let journal = Journal::open(dir.path().join("journal.db")).unwrap();
        journal
            .record_build_cleanup("/w/pool-1/target", 4096, 7200, "disk short")
            .unwrap();
        let rows = journal.build_cleanups(10).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!((rows[0].bytes, rows[0].idle_secs), (4096, 7200));
        assert_eq!(rows[0].reason, "disk short");
    }
}
