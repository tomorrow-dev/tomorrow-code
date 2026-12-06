use std::io::Write as _;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, params};
use serde_json::json;

use super::*;

/// A Claude Code session of three exchanges in `/work/app/api`, under `root/projects`.
pub(super) fn claude_fixture(root: &Path) -> PathBuf {
    let folder = root.join("projects").join("-work-app-api");
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("cc-1.jsonl");
    let lines = [
        json!({"type": "permission-mode", "permissionMode": "auto"}),
        json!({"type": "user", "cwd": "/work/app/api", "message": {"role": "user", "content": "fix the login"}}),
        json!({"type": "assistant", "cwd": "/work/app/api", "message": {"id": "m1", "role": "assistant", "content": [{"type": "text", "text": "Looking."}]}}),
        json!({"type": "assistant", "cwd": "/work/app/api", "message": {"id": "m1", "role": "assistant", "content": [{"type": "tool_use", "id": "t1", "name": "Edit", "input": {"file_path": "/work/app/api/login.rs"}}]}}),
        json!({"type": "user", "cwd": "/work/app/api", "message": {"role": "user", "content": [{"type": "tool_result", "tool_use_id": "t1", "content": "ok"}]}}),
        json!({"type": "assistant", "cwd": "/work/app/api", "message": {"id": "m2", "role": "assistant", "content": [{"type": "thinking", "thinking": "x"}, {"type": "text", "text": "Decided: keep the cookie. Done."}]}}),
        json!({"type": "user", "isMeta": true, "message": {"role": "user", "content": "<local-command-caveat>"}}),
        json!({"type": "user", "isSidechain": true, "message": {"role": "user", "content": "side"}}),
        json!({"type": "ai-title", "aiTitle": "Login fix"}),
    ];
    let text: String = lines.iter().map(|line| format!("{line}\n")).collect();
    std::fs::write(&path, text).unwrap();
    path
}

/// A base of opencode with one session in `/work/app`, and an archived one.
pub(super) fn opencode_fixture(root: &Path) -> PathBuf {
    let dir = root.join("data").join("opencode");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("opencode-v1.db");
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch(
        "CREATE TABLE session (id TEXT PRIMARY KEY, project_id TEXT NOT NULL, parent_id TEXT, \
         directory TEXT NOT NULL, title TEXT NOT NULL, time_created INTEGER NOT NULL, \
         time_updated INTEGER NOT NULL, time_archived INTEGER);
         CREATE TABLE message (id TEXT PRIMARY KEY, session_id TEXT NOT NULL, \
         time_created INTEGER NOT NULL, time_updated INTEGER NOT NULL, data TEXT NOT NULL);
         CREATE INDEX message_session_time_created_id_idx ON message (session_id, time_created, id);
         CREATE TABLE part (id TEXT PRIMARY KEY, message_id TEXT NOT NULL, session_id TEXT NOT NULL, \
         time_created INTEGER NOT NULL, time_updated INTEGER NOT NULL, data TEXT NOT NULL);
         CREATE INDEX part_message_id_id_idx ON part (message_id, id);",
    )
    .unwrap();
    conn.execute(
        "INSERT INTO session VALUES ('ses_1', 'p', NULL, '/work/app', 'Add dark mode', 1, 5000, NULL), \
         ('ses_old', 'p', NULL, '/work/app', 'Archived', 1, 6000, 7000)",
        [],
    )
    .unwrap();
    let messages = [
        (
            "msg_1",
            1,
            "user",
            json!({"type": "text", "text": "add a dark mode"}),
        ),
        (
            "msg_2",
            2,
            "assistant",
            json!({"type": "tool", "tool": "edit", "state": {"input": {"filePath": "/work/app/theme.css"}}}),
        ),
        (
            "msg_3",
            3,
            "assistant",
            json!({"type": "text", "text": "Dark mode added."}),
        ),
        (
            "msg_4",
            4,
            "user",
            json!({"type": "text", "text": "now the toggle"}),
        ),
    ];
    for (id, at, role, part) in messages {
        conn.execute(
            "INSERT INTO message VALUES (?1, 'ses_1', ?2, ?2, ?3)",
            params![id, at, json!({"role": role}).to_string()],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO part VALUES (?1, ?2, 'ses_1', ?3, ?3, ?4)",
            params![format!("prt_{id}"), id, at, part.to_string()],
        )
        .unwrap();
    }
    path
}

pub(super) fn index(root: &Path) -> ExternalIndex {
    let mut index = ExternalIndex::new(vec![
        Box::new(ClaudeCode::new(&root.join("projects"))),
        Box::new(Opencode::new(&root.join("data/opencode/opencode-v1.db"))),
    ]);
    index.set_projects(vec!["/work/app".into(), "/work".into()]);
    index.refresh();
    index
}

#[test]
fn both_tools_are_indexed_and_tied_to_their_project() {
    let dir = tempfile::tempdir().unwrap();
    claude_fixture(dir.path());
    opencode_fixture(dir.path());

    let sessions = index(dir.path()).sessions();

    assert_eq!(sessions.len(), 2, "the archived session is left out");
    let claude = sessions
        .iter()
        .find(|s| s.tool == Tool::ClaudeCode)
        .unwrap();
    assert_eq!(claude.key(), "claude-code:cc-1");
    assert_eq!(claude.title, "Login fix");
    assert_eq!(claude.cwd, "/work/app/api");
    assert_eq!(claude.project.as_deref(), Some("/work/app"));
    assert_eq!(claude.messages, 3, "a prompt and two answers");
    assert_eq!(claude.last_prompt, "fix the login");
    let opencode = sessions.iter().find(|s| s.tool == Tool::Opencode).unwrap();
    assert_eq!(opencode.title, "Add dark mode");
    assert_eq!(opencode.project.as_deref(), Some("/work/app"));
    assert_eq!(opencode.messages, 4);
    assert_eq!(opencode.last_prompt, "now the toggle");
    assert_eq!(opencode.updated_ms, 5000);
}

#[test]
fn a_pass_reads_only_the_lines_added() {
    let dir = tempfile::tempdir().unwrap();
    let path = claude_fixture(dir.path());
    let mut index = index(dir.path());

    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(&path)
        .unwrap();
    let line = json!({"type": "user", "message": {"role": "user", "content": "and the logout"}});
    // A line half written waits for its end.
    write!(file, "{line}\n{{\"type\":\"us").unwrap();
    index.refresh();

    let claude = index.find("claude-code:cc-1").unwrap();
    assert_eq!(claude.messages, 4);
    assert_eq!(claude.last_prompt, "and the logout");
}

#[test]
fn reading_leaves_the_files_of_the_tools_as_they_were() {
    let dir = tempfile::tempdir().unwrap();
    let jsonl = claude_fixture(dir.path());
    let db = opencode_fixture(dir.path());
    let before = (std::fs::read(&jsonl).unwrap(), std::fs::read(&db).unwrap());
    let modified = std::fs::metadata(&db).unwrap().modified().unwrap();

    let index = index(dir.path());
    index.thread("claude-code:cc-1").unwrap();
    index.thread("opencode:ses_1").unwrap();
    index.transcript("claude-code:cc-1").unwrap();

    assert_eq!(std::fs::read(&jsonl).unwrap(), before.0);
    assert_eq!(std::fs::read(&db).unwrap(), before.1);
    assert_eq!(
        std::fs::metadata(&db).unwrap().modified().unwrap(),
        modified
    );
    let leftovers: Vec<_> = std::fs::read_dir(db.parent().unwrap())
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name())
        .collect();
    assert_eq!(
        leftovers.len(),
        1,
        "no journal nor lock beside the base: {leftovers:?}"
    );
}

#[test]
fn a_thread_is_read_with_the_files_changed() {
    let dir = tempfile::tempdir().unwrap();
    claude_fixture(dir.path());
    opencode_fixture(dir.path());
    let index = index(dir.path());

    let claude = index.thread("claude-code:cc-1").unwrap();
    assert_eq!(claude.len(), 2);
    assert_eq!(claude[1].files, ["/work/app/api/login.rs"]);
    assert!(claude[1].text.ends_with("Decided: keep the cookie. Done."));

    let opencode = index.thread("opencode:ses_1").unwrap();
    assert_eq!(opencode.len(), 3);
    assert_eq!(opencode[1].files, ["/work/app/theme.css"]);
    assert_eq!(opencode[2].text, "now the toggle");
}

#[test]
fn a_claude_code_transcript_is_taken_whole_in_the_format_of_the_journal() {
    let dir = tempfile::tempdir().unwrap();
    claude_fixture(dir.path());
    opencode_fixture(dir.path());
    let index = index(dir.path());

    let messages = index.transcript("claude-code:cc-1").unwrap();

    let roles: Vec<&str> = messages.iter().map(|(role, _)| role.as_str()).collect();
    assert_eq!(roles, ["user", "assistant", "user", "assistant"]);
    assert!(!messages[3].1.contains("thinking"));
    assert!(index.transcript("opencode:ses_1").is_err());
}

#[test]
fn the_setting_chooses_the_tools() {
    assert_eq!(Tool::enabled("both"), Tool::ALL);
    assert_eq!(Tool::enabled("opencode"), [Tool::Opencode]);
    assert!(Tool::enabled("none").is_empty());
    let dir = tempfile::tempdir().unwrap();
    assert!(ExternalIndex::of_machine("both", dir.path(), dir.path()).is_empty());
}

#[test]
fn taking_up_a_session_writes_a_new_session_of_the_project_from_its_recap_or_whole() {
    let dir = tempfile::tempdir().unwrap();
    let jsonl = claude_fixture(dir.path());
    opencode_fixture(dir.path());
    let before = std::fs::read(&jsonl).unwrap();
    let index = index(dir.path());
    let journal = tmrw_store::Journal::open(dir.path().join("journal.db")).unwrap();

    let (id, cwd) = adopt(&index, &journal, "opencode:ses_1", false).unwrap();
    assert_eq!(cwd, "/work/app");
    let file = journal.export_session(&id).unwrap().unwrap();
    assert_eq!(file.messages.len(), 2);
    let recap = &file.messages[0].1;
    for part in [
        "Add dark mode",
        "## Goal",
        "add a dark mode",
        "/work/app/theme.css",
        "## Last state",
        "Dark mode added.",
    ] {
        assert!(recap.contains(part), "{part} in {recap}");
    }

    let (whole, _) = adopt(&index, &journal, "claude-code:cc-1", true).unwrap();
    assert_eq!(
        journal
            .export_session(&whole)
            .unwrap()
            .unwrap()
            .messages
            .len(),
        4
    );
    let (recapped, _) = adopt(&index, &journal, "claude-code:cc-1", false).unwrap();
    let recap = &journal.export_session(&recapped).unwrap().unwrap().messages[0].1;
    assert!(recap.contains("Decided: keep the cookie"), "{recap}");
    assert_eq!(
        std::fs::read(&jsonl).unwrap(),
        before,
        "Claude Code's file is left as it was"
    );
    assert!(adopt(&index, &journal, "opencode:ses_1", true).is_err());
}
