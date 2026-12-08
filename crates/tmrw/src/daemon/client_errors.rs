//! The errors of the web client: one JSON line each in `client-errors.jsonl` of the data folder,
//! bounded, served with the repeats counted.

use std::io::Write;
use std::path::{Path, PathBuf};

use tmrw_web_types::{ClientError, ClientErrorReport};

/// Lines kept; past `2 * KEPT` the file is cut back to the last `KEPT`.
const KEPT: usize = 200;
/// A message or a page longer than this is cut.
const FIELD: usize = 500;
/// A stack longer than this is cut.
const STACK: usize = 2000;

/// The log of the client errors, in the data folder of tmrw and nowhere else.
pub(super) struct ClientErrors {
    file: PathBuf,
}

impl ClientErrors {
    pub(super) fn new(data: &Path) -> Self {
        Self {
            file: data.join("client-errors.jsonl"),
        }
    }

    /// Appends `report` stamped with `version` and `now` (Unix seconds).
    pub(super) fn record(&self, report: ClientErrorReport, version: &str, now: i64) -> bool {
        let error = ClientError {
            message: cut(report.message, FIELD),
            stack: cut(report.stack, STACK),
            page: cut(report.page, FIELD),
            version: version.to_owned(),
            count: 1,
            last_at: now,
        };
        let Ok(line) = serde_json::to_string(&error) else {
            return false;
        };
        let lines = self.lines();
        if lines.len() >= 2 * KEPT {
            let tail = lines[lines.len() - KEPT..].join("\n");
            if std::fs::write(&self.file, format!("{tail}\n")).is_err() {
                return false;
            }
        }
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.file)
            .and_then(|mut file| writeln!(file, "{line}"))
            .is_ok()
    }

    /// The errors, a repeat (same message and page) counted once with the time of its last,
    /// the latest first.
    pub(super) fn list(&self) -> Vec<ClientError> {
        let mut merged: Vec<ClientError> = Vec::new();
        for error in self
            .lines()
            .iter()
            .filter_map(|line| serde_json::from_str::<ClientError>(line).ok())
        {
            match merged
                .iter_mut()
                .find(|seen| seen.message == error.message && seen.page == error.page)
            {
                Some(seen) => {
                    seen.count += 1;
                    seen.last_at = error.last_at;
                    seen.stack = error.stack;
                    seen.version = error.version;
                }
                None => merged.push(error),
            }
        }
        merged.sort_by_key(|error| std::cmp::Reverse(error.last_at));
        merged
    }

    fn lines(&self) -> Vec<String> {
        std::fs::read_to_string(&self.file)
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }
}

fn cut(text: String, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((end, _)) => text[..end].to_owned(),
        None => text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(message: &str, page: &str) -> ClientErrorReport {
        ClientErrorReport {
            message: message.into(),
            stack: "at f".into(),
            page: page.into(),
        }
    }

    #[test]
    fn errors_are_journaled_in_the_data_folder_and_repeats_counted() {
        let dir = tempfile::tempdir().unwrap();
        let log = ClientErrors::new(dir.path());
        assert!(log.list().is_empty());
        assert!(log.record(report("boom", "/systeme"), "1.0", 10));
        assert!(log.record(report("other", "/code"), "1.0", 20));
        assert!(log.record(report("boom", "/systeme"), "1.0", 30));
        assert!(dir.path().join("client-errors.jsonl").is_file());

        let listed = log.list();
        assert_eq!(listed.len(), 2);
        assert_eq!((listed[0].message.as_str(), listed[0].count), ("boom", 2));
        assert_eq!(listed[0].last_at, 30);
        assert_eq!((listed[1].message.as_str(), listed[1].count), ("other", 1));
    }

    #[test]
    fn the_journal_is_bounded() {
        let dir = tempfile::tempdir().unwrap();
        let log = ClientErrors::new(dir.path());
        for n in 0..(3 * KEPT) {
            log.record(report(&format!("e{n}"), "/"), "1.0", n as i64);
        }
        assert!(log.lines().len() <= 2 * KEPT);
        assert_eq!(log.list()[0].message, format!("e{}", 3 * KEPT - 1));
    }

    #[test]
    fn long_fields_are_cut() {
        let dir = tempfile::tempdir().unwrap();
        let log = ClientErrors::new(dir.path());
        log.record(report(&"é".repeat(FIELD + 50), "/"), "1.0", 1);
        assert_eq!(log.list()[0].message.chars().count(), FIELD);
    }
}
