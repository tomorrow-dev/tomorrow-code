//! opencode's and syacode's sessions, in their SQLite base (`opencode-v1.db`): opened read-only,
//! and `immutable` when opencode holds it busy, so that tmrw never writes nor locks it. A pass
//! reads only the sessions updated since the last one, through the indexes of the base.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use serde_json::Value;

use super::{ExternalSession, KEPT, Source, Tool, Turn, short};

/// How long a read waits for opencode to finish a write before going `immutable`.
const BUSY: Duration = Duration::from_millis(200);

/// The tools whose input names a file they change.
const EDITS: [&str; 3] = ["edit", "write", "patch"];

pub struct Opencode {
    db: PathBuf,
    /// The most recent update read.
    since: i64,
    sessions: HashMap<String, ExternalSession>,
}

impl Opencode {
    /// The reader of the base at `db`.
    pub fn new(db: &Path) -> Self {
        Self {
            db: db.to_owned(),
            since: 0,
            sessions: HashMap::new(),
        }
    }

    /// A read-only connection; `immutable` when a first read finds the base busy.
    fn open(&self) -> Result<Connection, String> {
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY
            | OpenFlags::SQLITE_OPEN_URI
            | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let uri = |extra: &str| format!("file:{}?mode=ro{extra}", self.db.display());
        let opened = Connection::open_with_flags(uri(""), flags).and_then(|conn| {
            conn.busy_timeout(BUSY)?;
            conn.query_row("SELECT count(*) FROM sqlite_master", [], |_| Ok(()))?;
            Ok(conn)
        });
        match opened {
            Ok(conn) => Ok(conn),
            Err(_) => Connection::open_with_flags(uri("&immutable=1"), flags)
                .map_err(|error| format!("cannot read {}: {error}", self.db.display())),
        }
    }

    fn read(&mut self) -> Result<(), rusqlite::Error> {
        let Ok(conn) = self.open() else {
            return Ok(());
        };
        let mut changed = conn.prepare(
            "SELECT id, title, directory, time_updated FROM session \
             WHERE parent_id IS NULL AND time_archived IS NULL AND time_updated > ?1 \
             ORDER BY time_updated DESC LIMIT ?2",
        )?;
        let rows = changed
            .query_map(params![self.since, KEPT as i64], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, i64>(3)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        for (id, title, cwd, updated_ms) in rows {
            let messages: u32 = conn.query_row(
                "SELECT count(*) FROM message WHERE session_id = ?1",
                [&id],
                |row| row.get(0),
            )?;
            let last_prompt = Self::last_prompt(&conn, &id)?.unwrap_or_default();
            self.since = self.since.max(updated_ms);
            self.sessions.insert(
                id.clone(),
                ExternalSession {
                    tool: Tool::Opencode,
                    title: short(&title),
                    id,
                    cwd,
                    project: None,
                    updated_ms,
                    messages,
                    last_prompt: short(&last_prompt),
                },
            );
        }
        if self.sessions.len() > KEPT {
            let mut times: Vec<i64> = self.sessions.values().map(|s| s.updated_ms).collect();
            times.sort_unstable_by_key(|time| std::cmp::Reverse(*time));
            let oldest = times[KEPT - 1];
            self.sessions
                .retain(|_, session| session.updated_ms >= oldest);
        }
        Ok(())
    }

    /// The text of the last message of the person in the session `id`.
    fn last_prompt(conn: &Connection, id: &str) -> Result<Option<String>, rusqlite::Error> {
        let message: Option<String> = conn
            .query_row(
                "SELECT id FROM message WHERE session_id = ?1 \
                 AND json_extract(data, '$.role') = 'user' \
                 ORDER BY time_created DESC LIMIT 1",
                [id],
                |row| row.get(0),
            )
            .optional()?;
        let Some(message) = message else {
            return Ok(None);
        };
        let (text, _) = Self::parts(conn, &message)?;
        Ok(Some(text))
    }

    /// The text of the parts of a message, and the files its tools changed.
    fn parts(conn: &Connection, message: &str) -> Result<(String, Vec<String>), rusqlite::Error> {
        let mut statement =
            conn.prepare_cached("SELECT data FROM part WHERE message_id = ?1 ORDER BY id")?;
        let mut text = Vec::new();
        let mut files = Vec::new();
        for data in statement.query_map([message], |row| row.get::<_, String>(0))? {
            let Ok(part) = serde_json::from_str::<Value>(&data?) else {
                continue;
            };
            match part["type"].as_str() {
                Some("text") if part["synthetic"] != true => {
                    text.extend(part["text"].as_str().map(str::to_owned));
                }
                Some("tool") if EDITS.contains(&part["tool"].as_str().unwrap_or_default()) => {
                    files.extend(
                        part["state"]["input"]["filePath"]
                            .as_str()
                            .map(str::to_owned),
                    );
                }
                _ => {}
            }
        }
        Ok((text.join("\n"), files))
    }

    fn turns(&self, id: &str) -> Result<Vec<Turn>, rusqlite::Error> {
        let conn = match self.open() {
            Ok(conn) => conn,
            Err(error) => return Err(rusqlite::Error::InvalidPath(error.into())),
        };
        let mut statement = conn.prepare(
            "SELECT id, json_extract(data, '$.role') FROM message WHERE session_id = ?1 \
             ORDER BY time_created, id",
        )?;
        let messages = statement
            .query_map([id], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let mut turns = Vec::new();
        for (message, role) in messages {
            let (text, files) = Self::parts(&conn, &message)?;
            Turn::push(
                &mut turns,
                role.as_deref() == Some("assistant"),
                &text,
                files,
            );
        }
        Ok(turns)
    }
}

impl Source for Opencode {
    fn tool(&self) -> Tool {
        Tool::Opencode
    }

    fn watched(&self) -> (PathBuf, bool) {
        (
            self.db.parent().map(Path::to_owned).unwrap_or_default(),
            false,
        )
    }

    fn refresh(&mut self) {
        if let Err(error) = self.read() {
            tracing::debug!("opencode sessions not read: {error}");
        }
    }

    fn sessions(&self) -> Vec<&ExternalSession> {
        self.sessions.values().collect()
    }

    fn thread(&self, id: &str) -> Result<Vec<Turn>, String> {
        if !self.sessions.contains_key(id) {
            return Err(format!("no session {id} of opencode"));
        }
        self.turns(id).map_err(|error| error.to_string())
    }
}
