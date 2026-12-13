//! Framing end to end (parcours 17 de la stabilisation): the planner of an item gives its plan as
//! a planner session would, the real executor asks its questions in the inbox, the person answers
//! some and the delay takes the recommendation of the others, the gates open and the sheet of the
//! item shows every answer. A question is asked once, and an item waits for another only when its
//! code needs it.

use super::*;

/// What a planner gives: two PRs, the first waiting for the answer to « store », and two
/// questions; `after_items` the items whose code the goal needs.
fn plan(after_items: &[&str]) -> serde_json::Value {
    json!({
        "prs": [
            { "key": "core", "title": "Le stockage des notes", "scope": "s",
              "after_questions": ["store"], "criteria": [{ "text": "c", "proof_command": "true" }] },
            { "key": "cli", "title": "La commande notes", "scope": "s",
              "depends_on": ["core"], "criteria": [{ "text": "c", "proof_command": "true" }] },
        ],
        "questions": [
            { "key": "store", "question": "Où ranger les notes ?",
              "recommendation": "Fichier JSON", "options": ["SQLite"], "irreversible": true },
            { "key": "sync", "question": "Synchroniser entre machines ?",
              "recommendation": "Non", "options": ["Oui"], "irreversible": true },
        ],
        "after_items": after_items,
    })
}

impl Bench {
    /// The planner of the item `id` ends with `plan`, under the title `title` of its node.
    fn frame(&mut self, id: &str, title: &str, plan: &serde_json::Value) -> NodeId {
        let node = self
            .executor
            .graph
            .add(NewNode {
                kind: NodeKind::Plan,
                title: title.to_owned(),
                ticket: Some(self.ticket(id)),
                depends_on: vec![],
                branch: None,
                worktree: None,
            })
            .unwrap();
        self.launch(node);
        std::fs::write(self.executor.plan_file(node), plan.to_string()).unwrap();
        self.end(node, false, None);
        node
    }

    /// The framing questions about the item `id` that wait in the inbox.
    fn questions(&self, id: &str) -> Vec<InboxEntry> {
        let ticket = self.ticket(id);
        Journal::open(&self.journal)
            .unwrap()
            .inbox_pending(0, 500)
            .unwrap()
            .entries
            .into_iter()
            .filter(|entry| {
                entry.kind == InboxKind::Framing
                    && entry.question["mission"].as_str() == Some(ticket.as_str())
            })
            .collect()
    }

    fn item_by_id(&self, id: &str) -> tmrw_work::Item {
        self.store()
            .items()
            .unwrap()
            .into_iter()
            .find(|item| item.id == id)
            .unwrap()
    }

    /// The answers the sheet of the item `id` holds, in its order.
    fn answers(&self, id: &str) -> Vec<(String, Option<String>)> {
        self.item_by_id(id)
            .sheet
            .decisions
            .into_iter()
            .map(|decision| (decision.question, decision.answer))
            .collect()
    }

    /// The beat of the daemon on the framing: the questions whose delay is over take their
    /// recommendation, and the gates of the answered ones open.
    fn framing_beat(&mut self) {
        let journal = self.journal.clone();
        let now = now_secs() * 1000;
        Planning::new(&mut self.executor.graph, &journal)
            .apply_due(now)
            .unwrap();
        Planning::new(&mut self.executor.graph, &journal)
            .open_answered()
            .unwrap();
    }

    /// The PR nodes of the item `id` ready to start.
    fn ready_steps(&self, id: &str) -> Vec<String> {
        let ticket = self.ticket(id);
        self.executor
            .graph
            .ready()
            .iter()
            .filter(|node| {
                node.kind == NodeKind::Pr && node.ticket.as_deref() == Some(ticket.as_str())
            })
            .map(|node| node.title.clone())
            .collect()
    }
}

fn answered(entry: InboxEntry, choice: &str) -> InboxEntry {
    InboxEntry {
        state: InboxState::Settled,
        answer: Some(json!({ "choice": choice })),
        settled_by: Some(tmrw_core::SettledBy::Person),
        ..entry
    }
}

fn due(entry: InboxEntry) -> InboxEntry {
    InboxEntry {
        due_at: Some(0),
        ..entry
    }
}

#[test]
fn each_question_is_asked_once_and_the_sheet_shows_what_the_person_and_the_delay_decided() {
    let mut bench = Bench::new();
    let other = bench.item("Exporter les notes", &[]);
    let id = bench.item("Notes en ligne de commande", &[]);
    bench.frame(&id, "Notes en ligne de commande", &plan(&[]));

    let asked = bench.questions(&id);
    assert_eq!(asked.len(), 2, "one entry per question, asked once");
    let item = bench.item_by_id(&id);
    assert!(
        item.after.is_empty(),
        "no dependency the code does not need"
    );
    assert!(!item.after.contains(&other));
    let sheet = item.sheet;
    assert_eq!(sheet.goal.as_deref(), Some("Notes en ligne de commande"));
    let subtasks: Vec<(String, Vec<String>)> = sheet
        .subtasks
        .iter()
        .map(|subtask| (subtask.title.clone(), subtask.after.clone()))
        .collect();
    assert_eq!(
        subtasks,
        [
            ("Le stockage des notes".to_owned(), vec![]),
            (
                "La commande notes".to_owned(),
                vec!["Le stockage des notes".to_owned()]
            ),
        ],
        "a sub-task waits only for the one whose code it builds on"
    );
    assert!(sheet.has_open_decision());
    assert!(
        bench.ready_steps(&id).is_empty(),
        "the first step waits for the answer to « store »"
    );

    // The person answers « store »; the delay of « sync » runs out while they read.
    let journal = Journal::open(&bench.journal).unwrap();
    for entry in asked {
        let entry = match entry.question["text"].as_str() {
            Some("Où ranger les notes ?") => answered(entry, "SQLite"),
            _ => due(entry),
        };
        journal.record_inbox(&entry).unwrap();
    }
    bench.framing_beat();

    assert!(bench.questions(&id).is_empty());
    assert_eq!(
        bench.answers(&id),
        [
            (
                "Où ranger les notes ?".to_owned(),
                Some("SQLite".to_owned())
            ),
            (
                "Synchroniser entre machines ?".to_owned(),
                Some("Non".to_owned())
            ),
        ],
        "the sheet shows each answer, the person's and the recommendation the delay took"
    );
    let brief = bench.item_by_id(&id).sheet.brief();
    assert!(brief.contains("Où ranger les notes ? → SQLite"), "{brief}");
    assert!(!brief.contains("Open decisions"), "{brief}");
    assert_eq!(bench.ready_steps(&id).len(), 1, "the first step starts");

    // Planned again (a new round of the item): what was decided is not asked again.
    bench.frame(&id, "Notes en ligne de commande", &plan(&[]));
    assert!(
        bench.questions(&id).is_empty(),
        "a decided question is never asked twice"
    );
}

#[test]
fn an_item_framed_ahead_and_decided_is_not_asked_again_when_its_work_is_planned() {
    let mut bench = Bench::new();
    let id = bench.item("Notes en ligne de commande", &[]);
    bench.store().set_status(&id, Status::Framing).unwrap();
    let title = "Notes en ligne de commande";
    bench.frame(
        &id,
        &format!("{}{title}", crate::daemon::pilot::FRAME_ONLY),
        &plan(&[]),
    );
    assert!(
        bench.questions(&id).is_empty(),
        "framed ahead, the questions stay on the sheet"
    );
    assert_eq!(bench.answers(&id).len(), 2);
    let item = bench.item_by_id(&id);
    assert_eq!(item.sheet.verify.as_deref(), Some("true"));
    assert_eq!(item.criteria.len(), 2, "the criteria of the plan");

    // The person answers on the sheet; the gate passes and the item is ready.
    bench
        .store()
        .update_item(&id, |item| {
            for decision in &mut item.sheet.decisions {
                decision.answer = decision.recommended.clone();
            }
        })
        .unwrap();
    bench
        .store()
        .pass_gates(u64::try_from(now_secs()).unwrap(), 0)
        .unwrap();
    assert_eq!(bench.status(&id), Status::Ready, "the sheet is ready");

    bench.store().set_status(&id, Status::Doing).unwrap();
    bench.frame(&id, title, &plan(&[]));
    assert!(
        bench.questions(&id).is_empty(),
        "the questions of the sheet are not asked again in the inbox"
    );
    assert_eq!(
        bench.ready_steps(&id).len(),
        1,
        "no step waits for a question already decided"
    );
}

#[test]
fn an_item_waits_for_another_only_when_its_planner_says_its_code_needs_it() {
    let mut bench = Bench::new();
    let base = bench.item("Le format des notes", &[]);
    let id = bench.item("Notes en ligne de commande", &[]);
    let node = bench.frame(&id, "Notes en ligne de commande", &plan(&[&base]));

    assert_eq!(bench.item_by_id(&id).after, std::slice::from_ref(&base));
    let run = bench.executor.graph.runs(node).unwrap();
    assert!(
        run.last()
            .is_some_and(|run| run.issue.starts_with(crate::daemon::relaunch::WAITS_FOR)),
        "waiting for its dependency is no failure"
    );
    assert!(
        bench.questions(&id).is_empty(),
        "nothing is asked before the dependency is delivered"
    );
}

#[test]
fn only_the_irreversible_question_is_asked_the_others_are_assumed_on_the_sheet() {
    let mut bench = Bench::new();
    let id = bench.item("Notes en ligne de commande", &[]);
    let question = |key: &str, text: &str, irreversible: bool| {
        json!({ "key": key, "question": text, "recommendation": "Oui", "options": ["Non"],
                "irreversible": irreversible })
    };
    let plan = json!({
        "prs": [
            { "key": "core", "title": "Le stockage des notes", "scope": "s",
              "after_questions": ["drop", "color"], "criteria": [{ "text": "c" }] },
            { "key": "cli", "title": "La commande notes", "scope": "s",
              "after_questions": ["sort", "page"], "criteria": [{ "text": "c" }] },
        ],
        "questions": [
            question("drop", "Supprimer les anciennes notes ?", true),
            question("color", "Couleurs dans la sortie ?", false),
            question("sort", "Trier par date ?", false),
            question("page", "Paginer au-delà de 50 ?", false),
            question("tags", "Accepter des étiquettes ?", false),
        ],
    });
    bench.frame(&id, "Notes en ligne de commande", &plan);

    let asked: Vec<String> = bench
        .questions(&id)
        .iter()
        .map(|entry| {
            entry.question["text"]
                .as_str()
                .unwrap_or_default()
                .to_owned()
        })
        .collect();
    assert_eq!(
        asked,
        ["Supprimer les anciennes notes ?"],
        "only the irreversible one"
    );
    let sheet = bench.item_by_id(&id).sheet;
    assert_eq!(
        sheet.assumptions,
        [
            "Couleurs dans la sortie ? → Oui",
            "Trier par date ? → Oui",
            "Paginer au-delà de 50 ? → Oui",
            "Accepter des étiquettes ? → Oui",
        ],
        "the others are written on the sheet, taken as decided"
    );
    assert!(
        sheet
            .brief()
            .contains("Assumed (decided): Couleurs dans la sortie ? → Oui")
    );
    let ready = bench.ready_steps(&id);
    assert_eq!(ready.len(), 1, "{ready:?}");
    assert!(
        ready[0].contains("La commande notes"),
        "the step that waited for assumed questions only starts at once"
    );

    // The person answers; planned again, neither the question nor an assumption comes back.
    let journal = Journal::open(&bench.journal).unwrap();
    for entry in bench.questions(&id) {
        journal.record_inbox(&answered(entry, "Non")).unwrap();
    }
    bench.framing_beat();
    assert_eq!(bench.ready_steps(&id).len(), 2, "the first step starts too");
    let again = bench.frame(&id, "Notes en ligne de commande", &plan);
    assert!(
        bench.questions(&id).is_empty(),
        "a decided question is not asked again"
    );
    // The planner reads what is settled, so a question worded otherwise is not asked again.
    let prompt = bench.prompt(again);
    assert!(
        prompt.contains("## Already decided for this item"),
        "{prompt}"
    );
    assert!(
        prompt.contains("- Supprimer les anciennes notes ? → Non"),
        "{prompt}"
    );
    assert!(prompt.contains("- Trier par date ? → Oui"), "{prompt}");
    assert_eq!(bench.item_by_id(&id).sheet.assumptions.len(), 4);
}
