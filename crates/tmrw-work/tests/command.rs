//! The program adapter against `/bin/sh -c` and an inline script: it is never written to a file
//! and executed (ETXTBSY when another thread forks).

use tmrw_work::{CommandSource, NewTicket, TicketEdit, TicketRef, TicketSource, TicketState};

/// A tracker in shell: it notes each request in `requests.log`, in its folder, and answers it.
const TRACKER: &str = r#"
read -r line
printf '%s\n' "$line" >> requests.log
case "$line" in
  *'"op":"list"'*) echo '{"tickets":[
    {"ref":"T-1","title":"Login","state":"working","goal":"Beta","labels":["ui"]},
    {"ref":"T-2","title":"Logout","state":"delivered","parent":"T-1","delivered_at":"2026-12-01T10:00:00Z"}]}' ;;
  *'"op":"goals"'*) echo '{"goals":[{"name":"Beta","due":1767225600000}]}' ;;
  *'"op":"create"'*) echo '{"ref":"T-3"}' ;;
  *'"ref":"T-9"'*) echo '{"error":"no such ticket"}' ;;
  *'"op":"reorder"'*) exit 3 ;;
  *) echo '{}' ;;
esac
"#;

fn tracker(dir: &std::path::Path) -> CommandSource {
    CommandSource::with_args("/bin/sh", vec!["-c".into(), TRACKER.into()], dir)
}

#[tokio::test]
async fn a_program_lists_creates_and_updates_tickets_one_request_per_run() {
    let dir = tempfile::tempdir().unwrap();
    let mut source = tracker(dir.path());

    let snapshot = source.snapshot().await.unwrap();
    assert_eq!(snapshot.objectives()[0].name(), "Beta");
    assert_eq!(snapshot.objectives()[0].due(), Some(1_767_225_600_000));
    let tickets = snapshot.tickets();
    assert_eq!(tickets[0].reference().as_str(), "T-1");
    assert_eq!(tickets[0].state(), TicketState::Working);
    assert_eq!(tickets[0].objective(), Some("Beta"));
    assert_eq!(tickets[0].labels(), ["ui"]);
    assert_eq!(tickets[1].parent().map(TicketRef::as_str), Some("T-1"));
    assert!(tickets[1].delivered_at().is_some());

    let made = source
        .create(NewTicket {
            title: "Signup".into(),
            objective: Some("Beta".into()),
            parent: None,
        })
        .await
        .unwrap();
    assert_eq!(made.as_str(), "T-3");

    let t1 = TicketRef::key("T-1").unwrap();
    source.set_state(&t1, TicketState::Delivered).await.unwrap();
    let edit = TicketEdit {
        title: Some(" Log in ".into()),
        state: None,
        objective: Some(None),
    };
    source.update(&t1, edit).await.unwrap();

    let log = std::fs::read_to_string(dir.path().join("requests.log")).unwrap();
    let requests: Vec<serde_json::Value> = log
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(requests[2]["op"], "create");
    assert_eq!(requests[2]["goal"], "Beta");
    assert_eq!(requests[3]["state"], "delivered");
    assert_eq!(requests[4]["title"], "Log in");
    assert!(requests[4]["goal"].is_null() && requests[4].get("goal").is_some());
}

#[tokio::test]
async fn an_error_answer_or_a_failed_run_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let mut source = tracker(dir.path());
    let t9 = TicketRef::key("T-9").unwrap();
    let error = source.set_state(&t9, TicketState::Todo).await.unwrap_err();
    assert!(error.to_string().contains("no such ticket"), "{error}");
    let error = source.reorder(&[t9]).await.unwrap_err();
    assert!(error.to_string().contains("exit"), "{error}");
}
