//! The journal of the incidents of the daemon: a crash seen at the next start, a loop told once,
//! an answer of the person that unblocks a step, and `tmrw doctor` that reads them.

use std::collections::HashMap;
use std::process::{Command, Stdio};

use serde_json::json;
use tmrw::daemon::{DaemonPaths, IncidentKind, Incidents, Origin, Supervisor};
use tmrw_core::{InboxEntry, InboxKind, InboxState, SessionId, SettledBy};
use tmrw_store::Journal;

/// The notices of `kind` the incidents left in « À toi ».
fn alerts(journal: &Journal, kind: &str) -> usize {
    journal
        .inbox_pending(0, 500)
        .unwrap()
        .entries
        .iter()
        .filter(|entry| entry.kind == InboxKind::Notice && entry.question["incident"] == kind)
        .count()
}

fn question(id: &str, kind: InboxKind, question: serde_json::Value) -> InboxEntry {
    InboxEntry {
        id: id.to_owned(),
        session: SessionId("s".to_owned()),
        project: "/w/p".to_owned(),
        kind,
        question,
        recommendation: None,
        reversible: true,
        due_at: None,
        state: InboxState::Pending,
        answer: None,
        settled_by: None,
        created_at: 1,
        updated_at: 1,
    }
}

fn answered(entry: &InboxEntry) -> InboxEntry {
    InboxEntry {
        state: InboxState::Settled,
        answer: Some(json!({"choice": "Relancer l'étape"})),
        settled_by: Some(SettledBy::Person),
        updated_at: 2,
        ..entry.clone()
    }
}

#[tokio::test]
async fn a_daemon_gone_without_a_clean_end_is_one_crash_told_at_the_next_start() {
    let dir = tempfile::tempdir().unwrap();
    let journal = dir.path().join("data/journal.db");
    let paths = DaemonPaths::new(
        dir.path().join("run/daemon.sock"),
        dir.path().join("state/daemon.lock"),
        dir.path().join("state/daemon.log"),
    )
    .with_journal(journal.clone());

    // Never served nor stopped: what a kill leaves.
    drop(Supervisor::start(paths.clone(), Origin::Foreground).unwrap());
    let restarted = Supervisor::start(paths.clone(), Origin::Foreground).unwrap();

    let store = Journal::open(&journal).unwrap();
    let recorded = store.daemon_incidents(10).unwrap();
    assert_eq!(recorded.len(), 1, "{recorded:?}");
    assert_eq!(recorded[0].kind, "crash");
    assert!(recorded[0].message.contains("sans fin propre"));
    assert_eq!(alerts(&store, "crash"), 1);
    let log = std::fs::read_to_string(paths.log()).unwrap();
    assert!(log.contains("[daemon] incident: "), "{log}");
    drop(restarted);
}

#[test]
fn the_same_loop_is_recorded_and_told_once() {
    let dir = tempfile::tempdir().unwrap();
    let journal = dir.path().join("journal.db");
    let incidents = Incidents::at(&journal);
    let subject = "mc66 « Journal d'incidents », nœud 4";
    let message = "la fusion échoue 3 fois sur : conflit dans src/lib.rs";

    assert!(incidents.record(IncidentKind::Loop, "/w/p", subject, message));
    for _ in 0..5 {
        assert!(!incidents.record(IncidentKind::Loop, "/w/p", subject, message));
    }
    assert!(incidents.record(
        IncidentKind::RepeatedFailure,
        "/w/p",
        subject,
        "l'étape échoue 3 fois"
    ));

    let store = Journal::open(&journal).unwrap();
    let recorded = store.daemon_incidents(10).unwrap();
    assert_eq!(recorded.len(), 2);
    assert_eq!(recorded[1].kind, "loop");
    assert_eq!(recorded[1].project, "/w/p");
    assert_eq!(recorded[1].subject, subject);
    assert_eq!(recorded[1].message, message);
    assert!(recorded[1].at > 0);
    assert_eq!(alerts(&store, "loop"), 1);
    assert_eq!(alerts(&store, "repeated_failure"), 1);
}

#[test]
fn an_answer_that_unblocks_a_step_is_a_manual_intervention_a_notice_seen_is_not() {
    let dir = tempfile::tempdir().unwrap();
    let journal = dir.path().join("journal.db");
    let incidents = Incidents::at(&journal);
    let store = Journal::open(&journal).unwrap();
    let old = question(
        "old",
        InboxKind::Question,
        json!({"text": "avant", "node": 1}),
    );
    store.record_inbox(&old).unwrap();
    store.record_inbox(&answered(&old)).unwrap();
    // The first sweep notes where the decisions stand: what was answered before is no incident.
    incidents.sweep();

    let lost = question(
        "lost",
        InboxKind::Question,
        json!({"text": "Le travail de l'étape a disparu : relancer ?", "node": 7, "subject": "Fusion"}),
    );
    let notice = question("notice", InboxKind::Notice, json!({"notice": "fini"}));
    for entry in [&lost, &notice] {
        store.record_inbox(entry).unwrap();
        store.record_inbox(&answered(entry)).unwrap();
    }
    incidents.sweep();
    incidents.sweep();

    let recorded = store.daemon_incidents(10).unwrap();
    assert_eq!(recorded.len(), 1, "{recorded:?}");
    assert_eq!(recorded[0].kind, "manual");
    assert_eq!(recorded[0].subject, "« Fusion »");
    assert!(recorded[0].message.contains("relancer ?"));
    assert_eq!(alerts(&store, "manual"), 1);
}

#[test]
fn doctor_tells_the_incidents_and_how_long_without_one() {
    let home = tempfile::tempdir().unwrap();
    let env = [
        ("HOME", home.path().to_path_buf()),
        ("XDG_DATA_HOME", home.path().join("data")),
        ("XDG_STATE_HOME", home.path().join("state")),
        ("XDG_CONFIG_HOME", home.path().join("config")),
    ];
    let vars: HashMap<String, String> = env
        .iter()
        .map(|(name, value)| ((*name).to_owned(), value.display().to_string()))
        .collect();
    let journal = tmrw_config::Dirs::from_vars(&vars).unwrap().journal();
    Incidents::at(&journal).record(
        IncidentKind::DeadSession,
        "/w/p",
        "nœud 3 « Fusion »",
        "la session de l'étape est morte en erreur",
    );

    let output = Command::new(env!("CARGO_BIN_EXE_tmrw"))
        .arg("doctor")
        .envs(env)
        .env_remove("CLAUDE_CONFIG_DIR")
        .current_dir(home.path())
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    let section = stdout
        .split("Incidents")
        .nth(1)
        .unwrap_or_else(|| panic!("no section Incidents in:\n{stdout}"));
    assert!(section.contains("1 incident(s)"), "{section}");
    assert!(
        section.contains("la session de l'étape est morte en erreur"),
        "{section}"
    );
    assert!(
        section.contains("sans incident depuis") || section.contains("without incident for"),
        "{section}"
    );
}
