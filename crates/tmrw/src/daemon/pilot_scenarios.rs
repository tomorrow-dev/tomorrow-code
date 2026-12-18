//! The pilot end to end, on a throwaway git project: the real executor follows its steps, merges
//! them and settles the items of the backlog; scripted sessions stand for the model. Each scenario
//! replays a failure seen on a real pilot and checks the one rule of a delivery: in the end every
//! item is `done` with its code on the main branch, or waits for the person (« À toi ») with
//! something to do, never stuck and never done without its code.
#![allow(
    clippy::doc_lazy_continuation,
    reason = "each scenario opens on its number, `/// 12. …`, not on a list item"
)]

use super::bench::{Agent, DeliveryBench as Bench, git, work_of};
use super::*;

/// 1. The person stops the session of a step in the middle of its work.
#[test]
fn a_step_stopped_by_the_person_starts_again_and_delivers() {
    let mut bench = Bench::new();
    let id = bench.item("Stopped step", &[]);
    let step = bench.file(&id);
    let tree = PathBuf::from(bench.node(step).worktree.unwrap());
    std::fs::write(tree.join("half.txt"), "half\n").unwrap();
    bench.end(step, true, None);
    bench.beat();
    assert_eq!(bench.status(&id), Status::Todo, "given back, not blocked");
    bench.settle();
    bench.check();
    assert_eq!(bench.status(&id), Status::Done);
}

/// 2. A step waits for a merge decision nobody can answer: its question was lost.
#[test]
fn a_step_whose_merge_question_was_lost_is_asked_again_or_delivered() {
    let mut bench = Bench::new();
    let id = bench.item("Lost decision", &[]);
    let step = bench.file(&id);
    bench.work(step);
    bench.executor.graph.wait_for_decision(step).unwrap();
    bench.settle();
    bench.check();
}

/// 3. The daemon restarts in the middle of a step: the service took its session down.
#[test]
fn a_step_cut_by_a_restart_of_the_daemon_goes_on_and_delivers() {
    let mut bench = Bench::new();
    let id = bench.item("Restart", &[]);
    let step = bench.file(&id);
    bench.restart();
    bench.end(step, false, Some(super::super::jobs::INTERRUPTED));
    assert_eq!(bench.node(step).state, NodeState::Ready, "no failure");
    bench.settle();
    bench.check();
    assert_eq!(bench.status(&id), Status::Done);
}

/// 4. The work of a step is already on the main branch: it brings no change to merge.
#[test]
fn a_step_whose_work_is_already_on_main_is_done() {
    let mut bench = Bench::new();
    let id = bench.item("Already on main", &[]);
    std::fs::write(bench.root.join(format!("{id}.txt")), work_of(&id)).unwrap();
    git(&bench.root, &["add", "."]).unwrap();
    git(&bench.root, &["commit", "-qm", "by hand"]).unwrap();
    bench.settle();
    bench.check();
    assert_eq!(bench.status(&id), Status::Done, "its code is on main");
}

/// 5. The cold reviewer blocks twice on a diff that did not change.
#[test]
fn a_reviewer_blocking_twice_on_the_same_diff_hands_the_item_to_the_person() {
    let mut bench = Bench::new();
    bench.executor.fast = false;
    bench.reviewer = Some("The names are unclear.\nVERDICT: block".into());
    let id = bench.item("Reviewer blocks", &[]);
    bench.settle();
    bench.check();
    assert_eq!(bench.status(&id), Status::Blocked);
}

/// 6. The executor leaves its work uncommitted in the worktree.
#[test]
fn the_uncommitted_work_of_an_executor_is_delivered() {
    let mut bench = Bench::new();
    let id = bench.item("Uncommitted", &[]);
    bench.agents.insert(id.clone(), Agent::LeavesDirty);
    bench.settle();
    bench.check();
    assert_eq!(bench.status(&id), Status::Done);
}

/// 7. An item waits (`after`) for an item that no longer moves.
#[test]
fn an_item_behind_an_item_that_no_longer_moves_waits_on_the_person() {
    let mut bench = Bench::new();
    let stuck = bench.item("Never moves", &[]);
    bench.agents.insert(stuck.clone(), Agent::Crashes);
    let behind = bench.item("Behind it", &[&stuck]);
    bench.settle();
    bench.check();
    assert_eq!(bench.status(&stuck), Status::Blocked);
    assert_eq!(bench.status(&behind), Status::Todo);
}

/// 8. The person moves an item to done by hand while its step works.
#[test]
fn an_item_done_by_hand_while_its_step_works_ends_with_its_code_on_main() {
    let mut bench = Bench::new();
    let id = bench.item("Done by hand", &[]);
    let step = bench.file(&id);
    bench.store().set_status(&id, Status::Done).unwrap();
    super::super::backlog::closed_by_person(bench.journal.parent().unwrap(), &bench.root, &id);
    bench.beat();
    assert_eq!(
        bench.status(&id),
        Status::Done,
        "stays done at the first beat"
    );
    bench.beat();
    assert_eq!(
        bench.status(&id),
        Status::Done,
        "stays done while the step runs"
    );
    bench.run_started(step);
    bench.settle();
    bench.check();
}

/// 9. fb7c: an item of the interface whose step left no captures gets them from the engine,
///    taken on the dev server of its worktree (desktop, mobile, dark), and is delivered with them.
#[test]
fn the_engine_takes_the_captures_of_an_interface_step() {
    let mut bench = Bench::new();
    let id = bench.ui_item("Settings page");
    let step = bench.file(&id);
    let tree = PathBuf::from(bench.node(step).worktree.unwrap());
    bench.run_started(step);
    let folder = tree.join(super::super::item_script::step_proof_dir(
        Some(&bench.ticket(&id)),
        step.0,
    ));
    for shot in super::outputs::STEP_SHOTS {
        assert!(folder.join(shot).is_file(), "{shot} taken by the engine");
    }
    bench.settle();
    bench.check();
    assert_eq!(bench.status(&id), Status::Done);
}

/// 9b. On a machine without a browser the captures cannot be taken: the step stops red at once,
/// the browser named, and its item goes to the person.
#[test]
fn without_a_browser_an_interface_step_stops_naming_it() {
    let mut bench = Bench::new();
    bench.without_browser();
    let id = bench.ui_item("Settings page");
    bench.settle();
    bench.check();
    assert_eq!(bench.status(&id), Status::Blocked);
    let why = bench.blocked_why(&id);
    assert!(why.contains("no browser"), "{why}");
}

/// 9c. fb7c: the dev server of the step never serves, so the engine cannot take the captures:
/// the step stops red with the cause, never sent back to the agent to think of it.
#[test]
fn an_interface_step_whose_dev_server_never_answers_fails_without_a_missing_capability() {
    let mut bench = Bench::new();
    bench.captures_fail();
    let id = bench.ui_item("Settings page");
    let step = bench.file(&id);
    bench.run_started(step);
    assert_eq!(bench.node(step).state, NodeState::Failed, "red at once");
    assert_ne!(bench.status(&id), Status::Blocked);
    let issue = bench
        .executor
        .graph
        .runs(step)
        .unwrap()
        .last()
        .map(|run| run.issue.clone())
        .unwrap_or_default();
    assert!(issue.contains("never answered"), "{issue}");
    assert!(!issue.starts_with("missing capability"), "{issue}");
    assert!(!bench.on_main(&id));
}

/// 10. The visual reviewer finds the rendering raw: the item goes back to work with the remarks,
///     and after the reworks it is the person's.
#[test]
fn a_raw_rendering_sends_the_interface_item_back_to_work() {
    let mut bench = Bench::new();
    bench.reviewer = Some("The spacing is uneven.\nVERDICT: brut".into());
    let id = bench.ui_item("Settings page");
    bench.agents.insert(id.clone(), Agent::Captures);
    let step = bench.file(&id);
    bench.run_started(step);
    bench.beat();
    let review: Vec<NodeId> = bench
        .executor
        .graph
        .ready()
        .iter()
        .map(|node| node.id)
        .collect();
    assert_eq!(review.len(), 1, "a visual review even on the fast path");
    let prompt = bench.prompt(review[0]);
    assert!(
        prompt.contains("hierarchy") && !prompt.contains("## Criteria you judge"),
        "fast: visual alone"
    );
    bench.executor.fast = false;
    let prompt = bench.prompt(review[0]);
    assert!(
        prompt.contains("hierarchy") && prompt.contains("## Criteria you judge"),
        "safe: both"
    );
    bench.executor.fast = true;
    bench.run(review[0]);
    bench.beat();
    assert_eq!(bench.node(step).state, NodeState::Ready, "back to work");
    let report =
        std::fs::read_to_string(review::side_file(&bench.journal, "report", step.0)).unwrap();
    assert!(report.contains("spacing is uneven"), "{report}");
    bench.settle();
    bench.check();
    assert_eq!(bench.status(&id), Status::Blocked);
}

/// 11. A cleanup by hand removes the worktree of a step (its branch stays, or is archived under
///     `refs/archive/`): the merge never blames the project folder nor loops, the kept or archived branch
///     delivers, and the lost work is the person's to relaunch.
#[test]
fn a_step_whose_worktree_was_removed_delivers_or_asks_the_person() {
    let mut bench = Bench::new();
    let kept = bench.item("Branch kept", &[]);
    let step = bench.file(&kept);
    bench.work(step);
    let tree = bench.node(step).worktree.unwrap();
    git(&bench.root, &["worktree", "remove", "--force", &tree]).unwrap();
    bench.end(step, false, None);
    bench.settle();
    assert_eq!(bench.status(&kept), Status::Done);
    assert!(bench.on_main(&kept));

    // Its branch deleted too, but saved under `refs/archive/`: the work comes back from there.
    let archived = bench.item("Work archived", &[]);
    let step = bench.file(&archived);
    bench.work(step);
    let node = bench.node(step);
    let branch = node.branch.clone().unwrap();
    git(
        &bench.root,
        &[
            "worktree",
            "remove",
            "--force",
            node.worktree.as_deref().unwrap(),
        ],
    )
    .unwrap();
    git(
        &bench.root,
        &[
            "update-ref",
            &format!("refs/archive/branches/{branch}"),
            &branch,
        ],
    )
    .unwrap();
    git(&bench.root, &["branch", "-D", &branch]).unwrap();
    bench.end(step, false, None);
    bench.settle();
    assert_eq!(bench.status(&archived), Status::Done);
    assert!(bench.on_main(&archived));

    let lost = bench.item("Work lost", &[]);
    MissionLedger::open(&bench.journal)
        .unwrap()
        .set_criterion(
            &bench.ticket(&lost),
            &Criterion {
                id: "c1".into(),
                text: "it is there".into(),
                proof_command: Some(format!("test -f {lost}.txt")),
                passes: false,
            },
        )
        .unwrap();
    let step = bench.file(&lost);
    bench.work(step);
    let node = bench.node(step);
    let branch = node.branch.clone().unwrap();
    git(
        &bench.root,
        &[
            "worktree",
            "remove",
            "--force",
            node.worktree.as_deref().unwrap(),
        ],
    )
    .unwrap();
    git(&bench.root, &["branch", "-D", &branch]).unwrap();
    bench.end(step, false, None);
    bench.beat();
    let journal = Journal::open(&bench.journal).unwrap();
    let entry = journal
        .inbox_pending(0, 500)
        .unwrap()
        .entries
        .into_iter()
        .find(|entry| entry.question["lost"].is_string())
        .expect("the lost work is asked to the person");
    let text = entry.question["text"].as_str().unwrap();
    assert_eq!(
        text,
        format!(
            "La copie de travail de l'étape « step of {lost} » a été supprimée : la relancer ou \
             l'abandonner ?"
        ),
        "the step by its title, no git reference"
    );
    assert!(entry.question["context"].is_null(), "no archive to name");
    assert_eq!(entry.question["options"], json!([RELAUNCH, ABANDON]));
    journal
        .record_inbox(&InboxEntry {
            state: InboxState::Settled,
            answer: Some(json!({ "choice": RELAUNCH })),
            ..entry
        })
        .unwrap();
    bench.executor.settle_grants();
    bench.settle();
    bench.check();
    assert_eq!(bench.status(&lost), Status::Done);
}

/// 12. The person left changes in the project folder: the merge never runs over them, « À toi »
///     names the files and offers to commit them or put them aside; put aside, they stay in a named
///     stash and the step delivers.
#[test]
fn a_modified_project_folder_names_its_files_and_delivers_once_put_aside() {
    let mut bench = Bench::new();
    let id = bench.item("Dirty base", &[]);
    std::fs::write(bench.root.join("README"), "edited by hand\n").unwrap();
    let step = bench.file(&id);
    bench.work(step);
    bench.end(step, false, None);
    bench.beat();
    let journal = Journal::open(&bench.journal).unwrap();
    let entry = journal
        .inbox_pending(0, 500)
        .unwrap()
        .entries
        .into_iter()
        .find(|entry| {
            entry.question["hold"]
                .as_str()
                .is_some_and(|hold| hold.contains("README"))
        })
        .expect("the modified files are asked to the person");
    assert!(!bench.on_main(&id), "no merge over the person's changes");
    journal
        .record_inbox(&InboxEntry {
            state: InboxState::Settled,
            answer: Some(json!({ "choice": STASH_BASE })),
            ..entry
        })
        .unwrap();
    bench.settle();
    bench.check();
    assert_eq!(bench.status(&id), Status::Done);
    let stash = git(&bench.root, &["stash", "list"]).unwrap();
    assert!(stash.contains("put aside before delivering"), "{stash}");
}

/// 13. A step asks the person something with no delay (seen on brained: « pilot stopped: a
/// question waits for you »). The question holds only its item, without a place: the pilot goes
/// on with the others and never files the asked item again.
#[tokio::test]
async fn a_question_on_one_item_holds_only_that_item() {
    let mut bench = Bench::new();
    let first = bench.item("Delivered first", &[]);
    bench.store().set_status(&first, Status::Done).unwrap();
    let asked = bench.item("Asked", &[]);
    let free = bench.item("Free", &[]);
    let step = bench.file(&asked);
    let journal = Journal::open(&bench.journal).unwrap();
    journal
        .record_inbox(&InboxEntry {
            id: "q".into(),
            session: SessionId(bench.node(step).session_id.unwrap()),
            project: bench.root.display().to_string(),
            kind: InboxKind::Question,
            question: json!({ "text": "SQLite or files?", "options": ["SQLite", "files"] }),
            recommendation: None,
            reversible: false,
            due_at: None,
            state: InboxState::Pending,
            answer: None,
            settled_by: None,
            created_at: 1,
            updated_at: 1,
        })
        .unwrap();
    let pending = journal.inbox_pending(0, 500).unwrap().entries;
    let lane = super::super::pilot::Lane {
        runs: &|_, _| true,
        places: &|_| 1,
        order: &|_| Vec::new(),
        go: &|_| false,
        group_go: &|_| None,
        held: &|_| None,
        pending: &pending,
        quota: None,
        paced: None,
        slow: None,
    };
    for _ in 0..2 {
        let stops = bench
            .executor
            .pilots
            .advance(&mut bench.executor.graph, &lane)
            .await
            .unwrap();
        assert!(
            stops.iter().all(|(_, stop)| stop.is_none()),
            "the pilot goes on: {stops:?}"
        );
    }
    let tickets = |id: &str| {
        let ticket = bench.ticket(id);
        bench
            .executor
            .graph
            .nodes()
            .filter(|node| node.ticket.as_deref() == Some(ticket.as_str()))
            .count()
    };
    assert_eq!(tickets(&free), 1, "the free item takes the place");
    assert_eq!(
        tickets(&asked),
        1,
        "the asked item waits, never filed again"
    );

    // A question about no item still stops the pilot of the project.
    let mut general = pending[0].clone();
    general.session = SessionId("someone".into());
    let stops = bench
        .executor
        .pilots
        .advance(
            &mut bench.executor.graph,
            &super::super::pilot::Lane {
                pending: &[general],
                ..lane
            },
        )
        .await
        .unwrap();
    assert!(
        stops.iter().any(|(_, stop)| stop.is_some()),
        "a question of the project: {stops:?}"
    );
}

/// 14. Two steps of an item wait for the person's merge while another step of it is under review
///     (khto, steps 3 and 8): each has its own question in « À toi », none replaces the other, and
///     each merge answered delivers the item.
#[test]
fn each_step_waiting_for_its_merge_has_its_own_question() {
    let mut bench = Bench::new();
    bench.validate_by_hand();
    let id = bench.item("Three steps", &[]);
    let first = bench.file(&id);
    let second = bench.file(&id);
    let third = bench.file(&id);
    bench.run_started(first);
    bench.run_started(second);
    bench.work(third);
    let review = bench
        .executor
        .graph
        .add(NewNode {
            kind: NodeKind::Review,
            title: review::review_title(third.0, "scope"),
            ticket: Some(bench.ticket(&id)),
            depends_on: vec![],
            branch: None,
            worktree: None,
        })
        .unwrap();
    bench.launch(review);
    bench.beat();
    let asked = bench.merge_questions();
    assert_eq!(
        asked.iter().map(|(node, _)| *node).collect::<Vec<_>>(),
        [first.0, second.0],
        "one question per step"
    );
    bench.beat();
    bench.beat();
    assert_eq!(bench.merge_questions(), asked, "the same questions, kept");
    let journal = Journal::open(&bench.journal).unwrap();
    for (_, question) in &asked {
        let entry = journal.inbox_entry(question).unwrap().unwrap();
        journal
            .record_inbox(&InboxEntry {
                state: InboxState::Settled,
                answer: Some(json!({ "choice": "merge" })),
                ..entry
            })
            .unwrap();
    }
    bench.beat();
    assert_eq!(bench.node(first).state, NodeState::Done);
    assert_eq!(bench.node(second).state, NodeState::Done);
}

/// 15. The person is asked to merge a step while another step of the item is not merged (khto:
///     « Livrer » with steps 3 and 8 waiting): that merge is a step's, never the delivery of the
///     item; only the merge of its last unmerged step delivers it, and the item is done only then.
#[test]
fn only_the_merge_of_the_last_unmerged_step_delivers_the_item() {
    let mut bench = Bench::new();
    bench.validate_by_hand();
    let id = bench.item("Two steps", &[]);
    let first = bench.file(&id);
    let second = bench.file(&id);
    bench.run_started(first);
    bench.beat();
    let asked = bench.merge_question(first).question;
    assert_eq!(asked["delivers"], false, "the second step is not merged");
    assert_eq!(
        (asked["step"].clone(), asked["steps"].clone()),
        (json!(1), json!(2))
    );
    bench.answer_merge(first, json!({ "choice": "merge" }));
    bench.beat();
    assert_eq!(bench.node(first).state, NodeState::Done);
    assert_ne!(bench.status(&id), Status::Done, "a step is not on main yet");
    bench.run_started(second);
    bench.beat();
    assert_eq!(
        bench.merge_question(second).question["delivers"],
        true,
        "every other step is merged"
    );
    bench.answer_merge(second, json!({ "choice": "merge" }));
    bench.beat();
    assert_eq!(bench.status(&id), Status::Done);
    assert!(bench.on_main(&id));
}

/// 16. The worktree of a step and its branch are gone, the person abandons the step from « À
///     toi »: the step stops, nothing is relaunched, and its item is not done without its code.
#[test]
fn a_lost_step_the_person_abandons_stops_and_its_item_is_not_done() {
    let mut bench = Bench::new();
    let id = bench.item("Work lost", &[]);
    MissionLedger::open(&bench.journal)
        .unwrap()
        .set_criterion(
            &bench.ticket(&id),
            &Criterion {
                id: "c1".into(),
                text: "it is there".into(),
                proof_command: Some(format!("test -f {id}.txt")),
                passes: false,
            },
        )
        .unwrap();
    let step = bench.file(&id);
    bench.work(step);
    let node = bench.node(step);
    git(
        &bench.root,
        &[
            "worktree",
            "remove",
            "--force",
            node.worktree.as_deref().unwrap(),
        ],
    )
    .unwrap();
    git(
        &bench.root,
        &["branch", "-D", node.branch.as_deref().unwrap()],
    )
    .unwrap();
    bench.end(step, false, None);
    bench.beat();
    let journal = Journal::open(&bench.journal).unwrap();
    let entry = journal
        .inbox_pending(0, 500)
        .unwrap()
        .entries
        .into_iter()
        .find(|entry| entry.question["lost"].is_string())
        .expect("the lost work is asked to the person");
    journal
        .record_inbox(&InboxEntry {
            state: InboxState::Settled,
            answer: Some(json!({ "choice": ABANDON })),
            ..entry
        })
        .unwrap();
    bench.executor.settle_grants();
    assert_eq!(bench.node(step).state, NodeState::Failed, "abandoned");
    bench.beat();
    assert_ne!(bench.status(&id), Status::Done);
    assert!(!bench.on_main(&id));
}

/// 17. A step of an item fails for good while another step of it merges (vpqs): the item is never
///     done without the failed step's code. The step goes to the person in « À toi »: relaunched, it
///     delivers the item; abandoned, the item is blocked, still not done.
#[test]
fn a_failed_step_beside_a_merged_one_goes_to_the_person_and_never_reads_done() {
    for choice in [RELAUNCH, ABANDON] {
        let mut bench = Bench::new();
        let id = bench.item("One step fails", &[]);
        let failed = bench.file(&id);
        let merged = bench.file(&id);
        let run = TaskRun {
            node: failed,
            session_id: bench.node(failed).session_id.unwrap(),
            issue: "attempts exhausted".into(),
            cost_micro_usd: None,
            proofs: vec![],
        };
        bench.executor.graph.finish(failed, false, run).unwrap();
        bench.run_started(merged);
        bench.beat();
        bench.beat();
        assert_eq!(
            bench.node(merged).state,
            NodeState::Done,
            "the other step merged"
        );
        assert_ne!(
            bench.status(&id),
            Status::Done,
            "the failed step is not on main"
        );
        assert!(bench.yours(&id), "« À toi »");
        let journal = Journal::open(&bench.journal).unwrap();
        let entry = journal
            .inbox_pending(0, 500)
            .unwrap()
            .entries
            .into_iter()
            .find(|entry| entry.question["failed"].is_string())
            .expect("the failed step is asked to the person");
        assert_eq!(entry.question["node"], failed.0);
        assert_eq!(entry.question["options"], json!([RELAUNCH, ABANDON]));
        journal
            .record_inbox(&InboxEntry {
                state: InboxState::Settled,
                answer: Some(json!({ "choice": choice })),
                ..entry
            })
            .unwrap();
        bench.executor.settle_grants();
        bench.settle();
        bench.check();
        if choice == RELAUNCH {
            assert_eq!(bench.status(&id), Status::Done);
            assert_eq!(bench.node(failed).state, NodeState::Done, "its code merged");
        } else {
            assert_eq!(bench.status(&id), Status::Blocked);
            assert_eq!(bench.asked(&id), 0, "asked once");
        }
    }
}

/// 18. The project folder is on no branch (khto on brained: « Fusionner » answered 8 times on « the
///     project folder is not on a branch »): the question names the real cause and how to settle it,
///     once. Answered without putting the folder back, the same failure blocks the item on that cause
///     instead of asking again; put back on its branch, the step delivers.
#[test]
fn a_project_folder_on_no_branch_names_its_cause_once_and_never_loops() {
    for fixed in [false, true] {
        let mut bench = Bench::new();
        let id = bench.item("Detached folder", &[]);
        let step = bench.file(&id);
        bench.work(step);
        git(&bench.root, &["checkout", "-q", "--detach"]).unwrap();
        bench.end(step, false, None);
        bench.beat();
        let hold = bench.merge_question(step).question["hold"]
            .as_str()
            .unwrap()
            .to_owned();
        assert!(
            hold.contains("HEAD is detached at") && hold.contains("git switch"),
            "{hold}"
        );
        assert!(!bench.on_main(&id));
        if fixed {
            git(&bench.root, &["switch", "-q", "main"]).unwrap();
        }
        bench.answer_merge(step, json!({ "choice": "merge" }));
        bench.beat();
        bench.beat();
        assert!(bench.merge_questions().is_empty(), "never asked again");
        bench.check();
        if fixed {
            assert_eq!(bench.status(&id), Status::Done);
        } else {
            assert_eq!(bench.status(&id), Status::Blocked);
        }
    }
}

/// 19. A new project, nothing delivered yet (5xmo): a question on its first item holds only that
/// item; the next one starts in its place, and the project still goes one item at a time.
#[tokio::test]
async fn a_question_on_the_first_item_of_a_new_project_lets_the_next_one_start() {
    let mut bench = Bench::new();
    let asked = bench.item("Asked first", &[]);
    let next = bench.item("Next", &[]);
    let later = bench.item("Later", &[]);
    let step = bench.file(&asked);
    let journal = Journal::open(&bench.journal).unwrap();
    journal
        .record_inbox(&InboxEntry {
            id: "q".into(),
            session: SessionId(bench.node(step).session_id.unwrap()),
            project: bench.root.display().to_string(),
            kind: InboxKind::Question,
            question: json!({ "text": "SQLite or files?", "options": ["SQLite", "files"] }),
            recommendation: None,
            reversible: false,
            due_at: None,
            state: InboxState::Pending,
            answer: None,
            settled_by: None,
            created_at: 1,
            updated_at: 1,
        })
        .unwrap();
    let pending = journal.inbox_pending(0, 500).unwrap().entries;
    let lane = super::super::pilot::Lane {
        runs: &|_, _| true,
        places: &|_| 3,
        order: &|_| Vec::new(),
        go: &|_| false,
        group_go: &|_| None,
        held: &|_| None,
        pending: &pending,
        quota: None,
        paced: None,
        slow: None,
    };
    for _ in 0..2 {
        bench
            .executor
            .pilots
            .advance(&mut bench.executor.graph, &lane)
            .await
            .unwrap();
    }
    let tickets = |id: &str| {
        let ticket = bench.ticket(id);
        bench
            .executor
            .graph
            .nodes()
            .filter(|node| node.ticket.as_deref() == Some(ticket.as_str()))
            .count()
    };
    assert_eq!(tickets(&next), 1, "the next item takes the place");
    assert_eq!(tickets(&later), 0, "still one item at a time");
    assert_eq!(tickets(&asked), 1, "the asked item waits");
}

/// 20. A step's worktree and branch are gone with no archive, and its proofs pass on main (one
///     whose tool is missing, one that proves nothing of the step): the step is never closed as
///     satisfied, the person gets it in « À toi » and the item is not done without its code.
#[test]
fn a_lost_step_without_archive_is_never_closed_by_proofs_that_pass_on_main() {
    for proof in ["true", "no-such-tool-here --check"] {
        let mut bench = Bench::new();
        let id = bench.item("Lost, proofs pass", &[]);
        MissionLedger::open(&bench.journal)
            .unwrap()
            .set_criterion(
                &bench.ticket(&id),
                &Criterion {
                    id: "c1".into(),
                    text: "it works".into(),
                    proof_command: Some(proof.into()),
                    passes: false,
                },
            )
            .unwrap();
        let step = bench.file(&id);
        bench.work(step);
        let node = bench.node(step);
        git(
            &bench.root,
            &[
                "worktree",
                "remove",
                "--force",
                node.worktree.as_deref().unwrap(),
            ],
        )
        .unwrap();
        git(
            &bench.root,
            &["branch", "-D", node.branch.as_deref().unwrap()],
        )
        .unwrap();
        bench.end(step, false, None);
        bench.beat();
        assert_ne!(
            bench.node(step).state,
            NodeState::Done,
            "{proof}: not satisfied"
        );
        assert_ne!(bench.status(&id), Status::Done, "{proof}");
        assert!(
            bench.yours(&id) || bench.asked(&id) > 0,
            "{proof}: « À toi »"
        );
    }
}

/// 21. The person answers « Plus tard » to the permission a step lacked: the step stays on that
///     question, never asked to deliver its empty work; and an empty step is never merged as
///     satisfied by main on its emptiness alone.
#[test]
fn later_on_a_permission_keeps_the_step_on_it_and_an_empty_step_never_merges() {
    let mut bench = Bench::new();
    let id = bench.item("Needs a permission", &[]);
    MissionLedger::open(&bench.journal)
        .unwrap()
        .set_criterion(
            &bench.ticket(&id),
            &Criterion {
                id: "c1".into(),
                text: "it is there".into(),
                proof_command: Some(format!("test -f {id}.txt")),
                passes: false,
            },
        )
        .unwrap();
    let step = bench.file(&id);
    let root = bench.root.clone();
    bench
        .executor
        .ask_permission(&bench.node(step), &root)
        .unwrap();
    let journal = Journal::open(&bench.journal).unwrap();
    let asked = |journal: &Journal| {
        journal
            .inbox_pending(0, 500)
            .unwrap()
            .entries
            .into_iter()
            .find(|entry| entry.question["options"] == json!([GRANT, LATER]))
    };
    let entry = asked(&journal).expect("the permission is asked");
    journal
        .record_inbox(&InboxEntry {
            state: InboxState::Settled,
            answer: Some(json!({ "choice": LATER })),
            ..entry
        })
        .unwrap();
    bench.executor.settle_grants();
    bench.beat();
    bench.beat();
    assert!(
        bench.merge_questions().is_empty(),
        "no « Livrer ? » for nothing"
    );
    assert!(
        asked(&journal).is_some(),
        "the permission still waits in « À toi »"
    );
    assert_eq!(bench.node(step).state, NodeState::WaitingDecision);

    // Its merge, asked anyway, never closes the empty step as satisfied by main.
    let session = bench.node(step).session_id.unwrap();
    bench.executor.merge(&bench.node(step), &session).unwrap();
    assert_ne!(
        bench.node(step).state,
        NodeState::Done,
        "nothing was written"
    );
    bench.beat();
    assert_ne!(bench.status(&id), Status::Done);
}

/// 22. The project tracks its backlog (`.tmrw/` in git) and the person left a change in the
///     folder: committed or put aside, only the files the question named go; the backlog the daemon
///     writes stays, and the item reads done.
#[test]
fn settling_the_project_folder_takes_only_the_named_files_never_the_backlog() {
    for choice in [STASH_BASE, COMMIT_BASE] {
        let mut bench = Bench::new();
        let id = bench.item("Tracked backlog", &[]);
        git(&bench.root, &["add", "-f", ".tmrw/backlog"]).unwrap();
        git(&bench.root, &["commit", "-qm", "backlog"]).unwrap();
        std::fs::write(bench.root.join("README"), "edited by hand\n").unwrap();
        let step = bench.file(&id);
        bench.work(step);
        bench.end(step, false, None);
        bench.beat();
        let journal = Journal::open(&bench.journal).unwrap();
        let entry = journal
            .inbox_pending(0, 500)
            .unwrap()
            .entries
            .into_iter()
            .find(|entry| {
                entry.question["hold"]
                    .as_str()
                    .is_some_and(|hold| hold.contains("README"))
            })
            .expect("the modified files are asked to the person");
        journal
            .record_inbox(&InboxEntry {
                state: InboxState::Settled,
                answer: Some(json!({ "choice": choice })),
                ..entry
            })
            .unwrap();
        bench.settle();
        bench.check();
        assert_eq!(bench.status(&id), Status::Done, "{choice}");
        let taken = if choice == STASH_BASE {
            git(&bench.root, &["stash", "show", "--name-only", "stash@{0}"]).unwrap()
        } else {
            let log = git(&bench.root, &["log", "--format=%H %s"]).unwrap();
            let commit = log
                .lines()
                .find(|line| line.ends_with("chore: changes left in the project folder"))
                .and_then(|line| line.split(' ').next())
                .unwrap()
                .to_owned();
            git(&bench.root, &["show", "--name-only", "--format=", &commit]).unwrap()
        };
        assert_eq!(taken.trim(), "README", "{choice}: the named file only");
    }
}

/// 23. A step with no ticket (a batch) merges while the daemon runs from another folder: it
///     delivers into the repository of its worktree, never into the daemon's own folder.
#[test]
fn a_step_without_ticket_delivers_into_the_repository_of_its_worktree() {
    let mut bench = Bench::new();
    bench.executor.root = bench.dir.path().join("elsewhere");
    std::fs::create_dir_all(&bench.executor.root).unwrap();
    let tree = bench.dir.path().join("trees").join("batch");
    git(
        &bench.root,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "batch",
            tree.to_str().unwrap(),
        ],
    )
    .unwrap();
    std::fs::write(tree.join("batch.txt"), "batch\n").unwrap();
    git(&tree, &["add", "."]).unwrap();
    git(&tree, &["commit", "-qm", "batch: work"]).unwrap();
    let step = bench
        .executor
        .graph
        .add(NewNode {
            kind: NodeKind::Pr,
            title: "batch step".into(),
            ticket: None,
            depends_on: vec![],
            branch: Some("batch".into()),
            worktree: Some(tree.to_string_lossy().into_owned()),
        })
        .unwrap();
    bench.launch(step);
    let session = bench.node(step).session_id.unwrap();
    bench.executor.merge(&bench.node(step), &session).unwrap();
    assert_eq!(bench.node(step).state, NodeState::Done);
    assert_eq!(
        git(&bench.root, &["show", "main:batch.txt"]).as_deref(),
        Some("batch\n")
    );
}

/// 24. The same conflict comes back after the agent and the supervisor had their turn: the person
///     decides from « À toi », the step never fails in silence. And a failed attempt a newer plan
///     redid keeps its work under `refs/archive/` when the redo merges.
#[test]
fn a_repeated_conflict_goes_to_the_person_and_a_replaced_attempt_is_archived() {
    let mut bench = Bench::new();
    let id = bench.item("Conflicts", &[]);
    let step = bench.file(&id);
    bench.work(step);
    std::fs::write(bench.root.join(format!("{id}.txt")), "main's own\n").unwrap();
    git(&bench.root, &["add", "."]).unwrap();
    git(&bench.root, &["commit", "-qm", "main edits the same file"]).unwrap();
    let session = bench.node(step).session_id.unwrap();
    for _ in 0..3 {
        bench.executor.merge(&bench.node(step), &session).unwrap();
    }
    assert_eq!(bench.node(step).state, NodeState::WaitingDecision);
    let asked = bench.merge_question(step).question["hold"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    assert!(asked.contains("does not merge"), "{asked}");

    let mut bench = Bench::new();
    let id = bench.item("Redone", &[]);
    let failed = bench.file(&id);
    bench.work(failed);
    let branch = bench.node(failed).branch.unwrap();
    let run = TaskRun {
        node: failed,
        session_id: bench.node(failed).session_id.unwrap(),
        issue: "attempts exhausted".into(),
        cost_micro_usd: None,
        proofs: vec![],
    };
    bench.executor.graph.finish(failed, false, run).unwrap();
    let redo = bench.file(&id);
    bench.run_started(redo);
    bench.beat();
    assert_eq!(bench.status(&id), Status::Done);
    assert!(
        git(&bench.root, &["rev-parse", "--verify", "--quiet", &branch]).is_none(),
        "the branch of the failed attempt goes"
    );
    assert!(
        git(
            &bench.root,
            &[
                "rev-parse",
                "--verify",
                &format!("refs/archive/branches/{branch}")
            ]
        )
        .is_some(),
        "its work stays archived"
    );
}

/// 25. Two steps of one ticket each ask the person the same permission, then the same decision:
///     each keeps its own question, none cancels the other, and no step is started again in a loop.
#[test]
fn two_steps_of_a_ticket_asking_the_same_thing_keep_each_their_question() {
    let mut bench = Bench::new();
    let id = bench.item("Two steps ask", &[]);
    let steps = [bench.file(&id), bench.file(&id)];
    let root = bench.root.clone();
    for step in steps {
        bench
            .executor
            .ask_permission(&bench.node(step), &root)
            .unwrap();
    }
    let pending = |bench: &Bench| {
        Journal::open(&bench.journal)
            .unwrap()
            .inbox_pending(0, 500)
            .unwrap()
            .entries
            .len()
    };
    bench.beat();
    bench.beat();
    assert_eq!(pending(&bench), 2, "one permission per step");
    for step in steps {
        assert_eq!(bench.node(step).state, NodeState::WaitingDecision);
    }

    let mut bench = Bench::new();
    let id = bench.item("Two steps decide", &[]);
    let steps = [bench.file(&id), bench.file(&id)];
    let decision = tmrw_work::Decision {
        question: "Delete the old table?".into(),
        options: vec!["yes".into(), "no".into()],
        recommended: None,
        reversible: false,
        why: None,
        answer: None,
        due_at: None,
        asked_by: None,
    };
    for step in steps {
        bench
            .executor
            .ask_decision(&bench.node(step), 0, &decision)
            .unwrap();
    }
    bench.beat();
    bench.beat();
    assert_eq!(pending(&bench), 2, "one decision per step");
    for step in steps {
        assert_eq!(bench.node(step).state, NodeState::WaitingDecision);
    }
}

/// 26. The person relaunches a lost step and the relaunch itself fails: the question comes back
///     with why, the step is never abandoned behind their back. A branch only `origin` still holds
///     brings the worktree back.
#[test]
fn a_lost_step_whose_relaunch_fails_is_asked_again_with_why() {
    let mut bench = Bench::new();
    let id = bench.item("Relaunch fails", &[]);
    let step = bench.file(&id);
    bench.work(step);
    let node = bench.node(step);
    let tree = node.worktree.clone().unwrap();
    let branch = node.branch.clone().unwrap();
    git(&bench.root, &["worktree", "remove", "--force", &tree]).unwrap();
    git(&bench.root, &["branch", "-D", &branch]).unwrap();
    bench.end(step, false, None);
    bench.beat();
    let lost = |bench: &Bench| {
        Journal::open(&bench.journal)
            .unwrap()
            .inbox_pending(0, 500)
            .unwrap()
            .entries
            .into_iter()
            .find(|entry| entry.question["lost"].is_string())
    };
    let entry = lost(&bench).expect("the lost work is asked to the person");
    // Something in the way: the worktree cannot be made again.
    std::fs::write(&tree, "in the way").unwrap();
    Journal::open(&bench.journal)
        .unwrap()
        .record_inbox(&InboxEntry {
            state: InboxState::Settled,
            answer: Some(json!({ "choice": RELAUNCH })),
            ..entry
        })
        .unwrap();
    bench.executor.settle_grants();
    assert_ne!(bench.node(step).state, NodeState::Failed, "not abandoned");
    let again = lost(&bench).expect("asked again");
    assert!(
        again.question["context"]
            .as_str()
            .is_some_and(|context| context.contains("La relance a échoué")),
        "{}",
        again.question
    );

    // The branch only `origin` holds comes back.
    let origin = bench.dir.path().join("origin.git");
    git(
        bench.dir.path(),
        &["init", "-q", "--bare", origin.to_str().unwrap()],
    )
    .unwrap();
    git(
        &bench.root,
        &["remote", "add", "origin", origin.to_str().unwrap()],
    )
    .unwrap();
    git(&bench.root, &["branch", "remote-only"]).unwrap();
    let tree = bench.dir.path().join("trees").join("remote-only");
    git(
        &bench.root,
        &[
            "worktree",
            "add",
            "-q",
            tree.to_str().unwrap(),
            "remote-only",
        ],
    )
    .unwrap();
    std::fs::write(tree.join("remote.txt"), "remote\n").unwrap();
    git(&tree, &["add", "."]).unwrap();
    git(&tree, &["commit", "-qm", "remote work"]).unwrap();
    git(&bench.root, &["push", "-q", "origin", "remote-only"]).unwrap();
    git(&bench.root, &["fetch", "-q", "origin"]).unwrap();
    git(
        &bench.root,
        &["worktree", "remove", "--force", tree.to_str().unwrap()],
    )
    .unwrap();
    git(&bench.root, &["branch", "-D", "remote-only"]).unwrap();
    assert!(review::restore_worktree(&bench.root, &tree, "remote-only"));
    assert!(tree.join("remote.txt").is_file());
}

/// 27. The person answers a decision of a step with a note only, no choice: the sheet of its item
///     records the note, never the raw JSON of the answer.
#[test]
fn a_decision_answered_with_a_note_only_records_the_note() {
    let mut bench = Bench::new();
    let id = bench.item("Decided by a note", &[]);
    let decision = tmrw_work::Decision {
        question: "Which storage?".into(),
        options: vec!["SQLite".into(), "files".into()],
        recommended: None,
        reversible: false,
        why: None,
        answer: None,
        due_at: None,
        asked_by: None,
    };
    let store = bench.store();
    let mut sheet = store
        .items()
        .unwrap()
        .into_iter()
        .find(|item| item.id == id)
        .unwrap()
        .sheet;
    sheet.decisions = vec![decision.clone()];
    store.set_sheet(&id, sheet).unwrap();
    let step = bench.file(&id);
    bench
        .executor
        .ask_decision(&bench.node(step), 0, &decision)
        .unwrap();
    let journal = Journal::open(&bench.journal).unwrap();
    let entry = journal
        .inbox_pending(0, 500)
        .unwrap()
        .entries
        .into_iter()
        .find(|entry| entry.question["node"] == step.0)
        .expect("the decision is asked");
    journal
        .record_inbox(&InboxEntry {
            state: InboxState::Settled,
            answer: Some(json!({ "text": "SQLite, one file per project" })),
            ..entry
        })
        .unwrap();
    bench.beat();
    let answer = bench
        .store()
        .items()
        .unwrap()
        .into_iter()
        .find(|item| item.id == id)
        .unwrap()
        .sheet
        .decisions[0]
        .answer
        .clone();
    assert_eq!(answer.as_deref(), Some("SQLite, one file per project"));
}

/// 28. `tmrw daemon stop` without `--keep-workers` ends the session of a step: the card it leaves
///     reads interrupted by the service, never stopped by the person (5xmo), so at the next start the
///     step goes on in its own node and worktree, as after an update, never from a new plan.
#[test]
fn a_step_cut_by_daemon_stop_goes_on_without_a_new_plan() {
    let mut bench = Bench::new();
    let id = bench.item("Cut by daemon stop", &[]);
    let step = bench.file(&id);
    std::fs::write(
        PathBuf::from(bench.node(step).worktree.unwrap()).join("half.txt"),
        "half\n",
    )
    .unwrap();
    bench.restart();
    bench.end(step, false, Some(super::super::jobs::INTERRUPTED));
    assert_eq!(bench.node(step).state, NodeState::Ready, "no failure");
    let nodes = bench.executor.graph.nodes().count();
    bench.beat();
    assert_eq!(bench.status(&id), Status::Doing, "not given back");
    bench.run(step);
    bench.beat();
    assert_eq!(bench.executor.graph.nodes().count(), nodes, "no new plan");
    bench.settle();
    bench.check();
    assert_eq!(bench.status(&id), Status::Done);
}

/// 29. A new project has no backlog yet, only `.tmrw/AGENTS.md` (test-project on Sam's VPS): the
/// pilot says it has no ticket yet and how to add one, never that its backlog cannot be read.
#[tokio::test]
async fn a_project_without_backlog_says_it_has_no_ticket_yet() {
    let mut bench = Bench::new();
    std::fs::create_dir_all(bench.root.join(".tmrw")).unwrap();
    std::fs::write(bench.root.join(".tmrw/AGENTS.md"), "# Agents\n").unwrap();
    let lane = super::super::pilot::Lane {
        runs: &|_, _| true,
        places: &|_| 2,
        order: &|_| Vec::new(),
        go: &|_| false,
        group_go: &|_| None,
        held: &|_| None,
        pending: &[],
        quota: None,
        paced: None,
        slow: None,
    };
    bench
        .executor
        .pilots
        .advance(&mut bench.executor.graph, &lane)
        .await
        .unwrap();
    let pace = bench.executor.pilots.take_paces().remove(0).1;
    assert_eq!(pace.code, Some(tmrw_web_types::PaceCode::NoTicket));
    let reason = pace.reason.unwrap_or_default();
    assert!(
        reason.contains("no ticket yet") && reason.contains("tmrw backlog add"),
        "{reason}"
    );
}

/// 30. The proof of a criterion cannot run here, its tool is missing (26 such proofs counted green
/// on Sam's VPS, 3wdk, foir): it is red with the environment as cause, so the item never reads
/// done on it nor is an empty step satisfied by main; the person gets it, the tool named.
#[test]
fn a_proof_whose_tool_is_missing_is_red_with_the_environment_as_cause() {
    let missing = |bench: &Bench, id: &str| {
        MissionLedger::open(&bench.journal)
            .unwrap()
            .set_criterion(
                &bench.ticket(id),
                &Criterion {
                    id: "c1".into(),
                    text: "it works".into(),
                    proof_command: Some("no-such-tool-here --check".into()),
                    passes: false,
                },
            )
            .unwrap();
    };
    let mut bench = Bench::new();
    let id = bench.item("Missing tool", &[]);
    missing(&bench, &id);
    bench.settle();
    bench.check();
    assert_ne!(bench.status(&id), Status::Done);
    let item = bench
        .store()
        .items()
        .unwrap()
        .into_iter()
        .find(|item| item.id == id)
        .unwrap();
    let why = item
        .fields
        .get(super::super::transitions::BLOCKED)
        .cloned()
        .unwrap_or_default();
    assert!(
        why.contains("no-such-tool-here not found") && why.contains("environment"),
        "{why}"
    );

    // A step that wrote nothing, its content already on main, is not satisfied by that proof.
    let mut bench = Bench::new();
    let id = bench.item("Empty step, missing tool", &[]);
    missing(&bench, &id);
    let step = bench.file(&id);
    let node = bench.node(step);
    let tree = PathBuf::from(node.worktree.clone().unwrap());
    assert!(!bench.executor.satisfied(&node, &tree).unwrap());
}

/// The proof of `c1` of the item `id` is `command`.
fn proved_by(bench: &Bench, id: &str, command: &str) {
    MissionLedger::open(&bench.journal)
        .unwrap()
        .set_criterion(
            &bench.ticket(id),
            &Criterion {
                id: "c1".into(),
                text: "the parser holds".into(),
                proof_command: Some(command.into()),
                passes: false,
            },
        )
        .unwrap();
}

/// 31. No agent verifies a step (uvgz: 180 Verify sessions, 35.8 $, the same checks ~10 times an
/// attempt): the engine runs the proof once the step ends, and a red one comes back to the next
/// attempt with the end of its output, not only the title of its criterion.
#[test]
fn a_red_proof_comes_back_with_its_output() {
    let mut bench = Bench::new();
    let id = bench.item("Red proof", &[]);
    proved_by(
        &bench,
        &id,
        "test -f fixed.txt || { echo 'the parser panics at line 7' >&2; exit 1; }",
    );
    let step = bench.file(&id);
    bench.work(step);
    bench.end(step, false, None);
    assert_eq!(bench.node(step).state, NodeState::Ready, "taken up again");
    let report =
        std::fs::read_to_string(review::side_file(&bench.journal, "report", step.0)).unwrap();
    assert!(report.contains("c1: the parser holds"), "{report}");
    assert!(report.contains("the parser panics at line 7"), "{report}");
}

/// 32. A step taken up again after a red proof starts from Fix in its own worktree, with what
/// failed and its output (etws: the attempts taken up again were 30 % of the cost, 106 $, when
/// each one implemented the step again from its card).
#[test]
fn a_step_taken_up_after_a_red_proof_starts_from_fix_in_its_worktree() {
    let mut bench = Bench::new();
    let id = bench.item("Fix again", &[]);
    proved_by(
        &bench,
        &id,
        "test -f fixed.txt || { echo 'the parser panics at line 7' >&2; exit 1; }",
    );
    let step = bench.file(&id);
    let tree = PathBuf::from(bench.node(step).worktree.unwrap());
    bench.work(step);
    bench.end(step, false, None);
    let args = bench.args(step);
    let fix = args["fix"].as_str().unwrap_or_default();
    assert!(fix.contains("the parser panics at line 7"), "{args}");
    assert_eq!(
        bench.node(step).worktree.as_deref(),
        Some(tree.to_str().unwrap()),
        "the same worktree"
    );
    // The Fix of the next attempt meets the criterion: the step delivers.
    std::fs::write(tree.join("fixed.txt"), "fixed\n").unwrap();
    git(&tree, &["add", "."]).unwrap();
    git(&tree, &["commit", "-qm", "fix"]).unwrap();
    bench.launch(step);
    assert!(
        bench.args(step)["fix"].is_null(),
        "read once: a later start implements again"
    );
    bench.end(step, false, None);
    bench.settle();
    bench.check();
    assert_eq!(bench.status(&id), Status::Done);
}

/// 33. The check of the project fails on main after a merge (zbps on Sam's VPS: « main broke
/// after the merge (tomorrow-skills check); the merge was reverted », then a « Relancer » nobody
/// should have to press, fixl): the merge is reverted and the step goes back to work by itself,
/// its work back in its worktree, with the output of the check; it no longer reads merged.
#[test]
fn a_merge_that_breaks_main_is_reverted_and_its_step_goes_back_to_work() {
    let mut bench = Bench::new();
    let id = bench.item("Breaks main", &[]);
    std::fs::create_dir_all(bench.root.join(".tmrw")).unwrap();
    std::fs::write(
        bench.root.join(".tmrw/tmrw.jsonc"),
        format!(
            r#"{{ "delivery": {{ "check": "test -f fixed.txt || ! echo 'main is broken by {id}' >&2" }} }}"#
        ),
    )
    .unwrap();
    let step = bench.file(&id);
    bench.run_started(step);
    bench.beat();
    assert_eq!(bench.node(step).state, NodeState::Ready, "back to work");
    assert_eq!(bench.status(&id), Status::Doing, "not blocked");
    assert!(!bench.on_main(&id), "reverted");
    let tree = PathBuf::from(bench.node(step).worktree.unwrap());
    assert_eq!(
        std::fs::read_to_string(tree.join(format!("{id}.txt"))).unwrap(),
        work_of(&id),
        "its work is back in its worktree"
    );
    let report =
        std::fs::read_to_string(review::side_file(&bench.journal, "report", step.0)).unwrap();
    assert!(
        report.contains("the merge was reverted") && report.contains("main is broken by"),
        "{report}"
    );
    let notices: Vec<String> = Journal::open(&bench.journal)
        .unwrap()
        .inbox_pending(0, 500)
        .unwrap()
        .entries
        .into_iter()
        .filter(|entry| entry.kind == InboxKind::Notice)
        .filter_map(|entry| entry.question["notice"].as_str().map(str::to_owned))
        .collect();
    assert!(
        notices
            .iter()
            .any(|notice| notice.starts_with("daemon.reverted\u{1f}")),
        "{notices:?}"
    );

    // The agent fixes it: the step merges, the item is done with its code on main.
    std::fs::write(tree.join("fixed.txt"), "fixed\n").unwrap();
    git(&tree, &["add", "-A"]).unwrap();
    git(&tree, &["commit", "-qm", "fix"]).unwrap();
    bench.run(step);
    bench.settle();
    bench.check();
    assert_eq!(bench.status(&id), Status::Done);
}

/// 34. One session meets every criterion of its step (3pwd: 214 prompts said « Take the first
/// criterion that does not pass, meet it, commit, then stop » while the workflow starts Implement
/// once, 5 criteria median; 39 sessions stopped after one).
#[test]
fn a_step_meets_every_criterion_in_one_session() {
    let mut bench = Bench::new();
    let id = bench.item("Every criterion", &[]);
    let step = bench.file(&id);
    let args = bench.args(step);
    let task = args["task"].as_str().unwrap();
    assert!(task.contains("Meet every criterion of this step"), "{task}");
    assert!(!task.contains("first criterion"), "{task}");
}

/// 35. The prompt of a step says the card and the criteria once (qczt: card twice and criteria
/// three times in a prompt of 12.4 k characters median), preloads the files of its card and the
/// diff of the step, keeps no task list duty, and
/// tells the engine merges: no pull request, whatever the instructions of the machine say.
#[test]
fn the_prompt_of_a_step_says_each_thing_once_and_preloads_what_it_reads() {
    let mut bench = Bench::new();
    let id = bench.item("Lean prompt", &[]);
    proved_by(&bench, &id, "grep -q parse src.rs");
    std::fs::write(
        bench.root.join("src.rs"),
        "pub fn parse(text: &str) -> u32 {\n    0\n}\n",
    )
    .unwrap();
    git(&bench.root, &["add", "."]).unwrap();
    git(&bench.root, &["commit", "-qm", "src"]).unwrap();
    let step = bench.file(&id);
    let card = "# Task\nMake parse read numbers\n\n## Files\n- src.rs\n\n## Proofs\n- the parser holds (`grep -q parse src.rs`)\n";
    let mut node = bench.node(step);
    node.title = card.to_owned();
    let tree = PathBuf::from(node.worktree.clone().unwrap());
    let spec = bench.executor.spec(&node, "s", tree.clone());
    let at = spec.args.iter().position(|arg| arg == "--args").unwrap();
    let args: serde_json::Value = serde_json::from_str(&spec.args[at + 1]).unwrap();
    let task = args["task"].as_str().unwrap();
    assert_eq!(
        task.matches("Make parse read numbers").count(),
        1,
        "the card once\n{task}"
    );
    assert_eq!(
        task.matches("the parser holds").count(),
        1,
        "the criteria once\n{task}"
    );
    assert!(
        task.contains("L1: pub fn parse(text: &str) -> u32 {"),
        "{task}"
    );
    assert!(
        !task.contains("first criterion") && !task.contains("TaskCreate"),
        "{task}"
    );
    assert!(
        task.contains("open no pull request") && task.contains("`merge-ok`"),
        "{task}"
    );
    assert!(task.contains("with the Write tool"), "{task}");
    let brief = args["brief"].as_str().unwrap();
    assert!(brief.contains("Make parse read numbers") && brief.contains("the parser holds"));
    assert!(
        brief.len() < task.len() / 2,
        "the review reads the brief, not the whole task"
    );
    let base = args["base"].as_str().unwrap();
    assert_eq!(
        Some(base),
        git(&tree, &["rev-parse", "HEAD"]).as_deref().map(str::trim)
    );
}

/// 34. The session of a step dies at once, silent (jqlw: 30 plans and 30 PRs failed in 5 s each,
/// the folder had no git repository): the step starts again as it is, and the second time its
/// item waits for the person with the cause; no new plan is ever made for it.
#[test]
fn a_step_that_dies_at_once_twice_waits_for_the_person_with_its_cause() {
    let mut bench = Bench::new();
    let id = bench.item("Dies at once", &[]);
    bench.agents.insert(id.clone(), Agent::Crashes);
    let step = bench.file(&id);
    let cause = "exit 128: fatal: not a git repository";
    bench.end(step, false, Some(cause));
    assert_eq!(
        bench.node(step).state,
        NodeState::Ready,
        "starts again as it is"
    );
    bench.launch(step);
    bench.end(step, false, Some(cause));
    bench.beat();
    let plans = |bench: &Bench| {
        bench
            .executor
            .graph
            .nodes()
            .filter(|node| node.kind == NodeKind::Plan)
            .count()
    };
    let before = plans(&bench);
    bench.settle();
    bench.check();
    assert_eq!(plans(&bench), before, "no new plan");
    assert_eq!(bench.status(&id), Status::Blocked);
    let item = bench
        .store()
        .items()
        .unwrap()
        .into_iter()
        .find(|item| item.id == id)
        .unwrap();
    let why = item
        .fields
        .get(super::super::transitions::BLOCKED)
        .cloned()
        .unwrap_or_default();
    assert!(
        why.contains("not a git repository") && why.contains("environment"),
        "{why}"
    );
}

/// 35. Two steps of an item write their proofs, and two steps list the same file under `## Files`
/// (nmhp: 6 merges of 10 in conflict, notes-cli 3 in a row on one file): each step has its own
/// proof folder, and a step whose files a running step changes waits for it.
#[test]
fn steps_never_share_a_proof_folder_nor_run_on_the_same_files() {
    let ticket = "tracked:/p#item:ab12";
    let (first, second) = (
        super::super::item_script::step_proof_dir(Some(ticket), 7),
        super::super::item_script::step_proof_dir(Some(ticket), 9),
    );
    assert_ne!(first, second);
    assert!(first.starts_with(&super::super::item_script::proof_dir(Some(ticket))));
    let dir = tempfile::tempdir().unwrap();
    for step in ["7", "9"] {
        std::fs::create_dir_all(dir.path().join(step)).unwrap();
    }
    assert_eq!(
        super::super::item_script::latest_proof(dir.path()),
        dir.path().join("9"),
        "the item shows its latest proof"
    );

    let card = |files: &str| format!("# Task\nDo it\n\n## Files\n{files}\n\n## Criteria\n- x\n");
    let running = super::super::item_script::files(&card("- `src/notes.rs`\n- src/cli.rs"));
    let root = PathBuf::from("/p");
    let changing = vec![(root.clone(), running)];
    let next = super::super::item_script::files(&card("- src/notes.rs\n- src/export.rs"));
    assert_eq!(
        super::shared_files(&changing, &root, &next),
        vec!["src/notes.rs".to_owned()]
    );
    let apart = super::super::item_script::files(&card("- src/export.rs"));
    assert!(super::shared_files(&changing, &root, &apart).is_empty());
    assert!(super::shared_files(&changing, Path::new("/q"), &next).is_empty());
}

/// The question « À toi » holds for the step `step`.
fn question_of(bench: &Bench, step: NodeId) -> InboxEntry {
    Journal::open(&bench.journal)
        .unwrap()
        .inbox_pending(0, 500)
        .unwrap()
        .entries
        .into_iter()
        .find(|entry| entry.kind == InboxKind::Question && entry.question["node"] == step.0)
        .unwrap_or_else(|| panic!("no question for step {}", step.0))
}

/// The person picks `choice` in the question of `step`.
fn choose(bench: &Bench, step: NodeId, choice: &str) {
    let entry = question_of(bench, step);
    Journal::open(&bench.journal)
        .unwrap()
        .record_inbox(&InboxEntry {
            state: InboxState::Settled,
            answer: Some(json!({ "choice": choice })),
            ..entry
        })
        .unwrap();
}

/// 36. ftyf: every step of the pilot reads the skill of the harness, whatever the settings say of
///     the bundled skills: when to publish a page, ask with the question tool, capture a screen.
#[test]
fn every_step_reads_when_to_use_each_capability_of_tmrw() {
    let mut bench = Bench::new();
    let id = bench.item("Any item", &[]);
    let step = bench.file(&id);
    let task = bench.args(step)["task"].as_str().unwrap().to_owned();
    for capability in [
        "## The capabilities of tmrw",
        "`Artifact`",
        "`AskUserQuestion`",
        "tmrw capture",
    ] {
        assert!(task.contains(capability), "{capability}: {task}");
    }
    assert!(
        !task.contains("What this step leaves"),
        "not a choice of design"
    );
}

/// 37. 4bu6 + ea2v (ol55, step 4/8: three directions of DA proposed in text, the mockup left in
///     the worktree): a step that offers a choice between designs and publishes no page is sent
///     back with what it lacks; with two pages and a question linked to them, the choice reaches
///     « À toi » with the captures and the link of each page, and the answer goes back to the step.
#[test]
fn a_choice_of_design_reaches_the_person_with_a_capture_and_a_link_per_option() {
    let mut bench = Bench::new();
    let id = bench.item("Direction of the home", &[]);
    bench.cards.insert(
        id.clone(),
        "Proposer deux directions de DA pour l'accueil".into(),
    );
    let step = bench.file(&id);
    let task = bench.args(step)["task"].as_str().unwrap().to_owned();
    assert!(task.contains("What this step leaves"), "{task}");
    bench.run_started(step);
    let report =
        std::fs::read_to_string(review::side_file(&bench.journal, "report", step.0)).unwrap();
    assert!(report.contains("published 0 page(s)"), "{report}");
    assert_eq!(bench.node(step).state, NodeState::Ready, "sent back");

    bench.agents.insert(id.clone(), Agent::Designs);
    bench.run(step);
    assert_eq!(bench.node(step).state, NodeState::WaitingDecision);
    let asked = question_of(&bench, step);
    let previews = asked.question["previews"].as_array().unwrap().clone();
    assert_eq!(previews.len(), 2, "{asked:?}");
    let journal = Journal::open(&bench.journal).unwrap();
    let ticket = format!("{}#{id}", bench.root.display());
    for preview in &previews {
        let page = preview["artifact"].as_str().unwrap();
        assert_eq!(journal.artifact_ticket(page).unwrap(), Some(ticket.clone()));
        let shots = crate::artifacts::shots_dir(&bench.journal, page);
        assert!(shots.join("desktop.png").is_file() && shots.join("mobile.png").is_file());
    }
    let shown = super::super::web::option_previews(&asked.question).unwrap();
    assert_eq!(shown.len(), 2);
    assert!(shown[0].link.starts_with("/a/") && shown[0].desktop.ends_with("/desktop.png"));

    let option = previews[1]["option"].as_str().unwrap().to_owned();
    choose(&bench, step, &option);
    bench.settle();
    bench.check();
    assert_eq!(bench.status(&id), Status::Done);
    let decided = Executor::decisions_of(&bench.node(step));
    assert_eq!(decided[0].answer.as_deref(), Some(option.as_str()));
}

/// 38. 6o74 + pd4d: a step of a choice of design that leaves its mockups as HTML files and asks
///     the choice in text: the engine publishes and captures the mockups, and turns the question
///     into a question of « À toi » whose options are linked to their pages.
#[test]
fn mockups_left_as_files_and_a_choice_asked_in_text_are_made_up_for() {
    let mut bench = Bench::new();
    let id = bench.item("Look of the home", &[]);
    bench.cards.insert(
        id.clone(),
        "Proposer deux directions de DA pour l'accueil".into(),
    );
    bench.agents.insert(id.clone(), Agent::DesignsInText);
    let step = bench.file(&id);
    bench.run_started(step);
    assert_eq!(bench.node(step).state, NodeState::WaitingDecision);
    let asked = question_of(&bench, step);
    assert_eq!(asked.question["options"], json!(["Brutal", "Soft"]));
    let pages: Vec<String> = asked.question["previews"]
        .as_array()
        .unwrap()
        .iter()
        .map(|preview| preview["title"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(pages, ["Brutal", "Soft"]);
    let ticket = format!("{}#{id}", bench.root.display());
    let journal = Journal::open(&bench.journal).unwrap();
    for page in journal.ticket_artifacts(&ticket).unwrap() {
        assert!(
            crate::artifacts::shots_dir(&bench.journal, &page.id)
                .join("desktop.png")
                .is_file()
        );
    }
    choose(&bench, step, "Soft");
    bench.settle();
    bench.check();
    assert_eq!(bench.status(&id), Status::Done);
    assert_eq!(
        journal.ticket_artifacts(&ticket).unwrap().len(),
        2,
        "published once"
    );
}

/// 39. pd4d: a step that writes nothing and ends on a question in text was stuck where nobody
///     saw it: the question goes to « À toi », and the step works with the answer.
#[test]
fn a_step_that_ends_on_a_question_in_text_asks_the_person() {
    let mut bench = Bench::new();
    let id = bench.item("Export", &[]);
    bench.agents.insert(id.clone(), Agent::AsksInText);
    let step = bench.file(&id);
    bench.run_started(step);
    assert_eq!(bench.node(step).state, NodeState::WaitingDecision);
    let asked = question_of(&bench, step);
    assert!(
        asked.question["text"]
            .as_str()
            .unwrap()
            .ends_with("Should the export keep the old columns?"),
        "{asked:?}"
    );
    let entry = question_of(&bench, step);
    Journal::open(&bench.journal)
        .unwrap()
        .record_inbox(&InboxEntry {
            state: InboxState::Settled,
            answer: Some(json!({ "text": "No, drop them" })),
            ..entry
        })
        .unwrap();
    bench.settle();
    bench.check();
    assert_eq!(bench.status(&id), Status::Done);
}

/// 40. m2tu (textstat on Sam's VPS: « 5 agents of 1 possible » under the quota pace, one step
///     running in the whole graph): the pace counts as running only the steps whose session
///     runs, the items waiting for a place or a merge apart, and files nothing over the place.
#[tokio::test]
async fn the_pace_counts_the_steps_that_run_not_the_items_in_flight() {
    let mut bench = Bench::new();
    let first = bench.item("Delivered first", &[]);
    bench.store().set_status(&first, Status::Done).unwrap();
    let runs = bench.item("Runs", &[]);
    let merged = bench.item("Waits for its merge", &[]);
    let next = bench.item("Next", &[]);
    bench.file(&runs);
    let waits = bench.file(&merged);
    bench.work(waits);
    bench.executor.graph.wait_for_decision(waits).unwrap();
    let lane = super::super::pilot::Lane {
        runs: &|_, _| true,
        places: &|_| 1,
        order: &|_| Vec::new(),
        go: &|_| false,
        group_go: &|_| None,
        held: &|_| None,
        pending: &[],
        quota: None,
        paced: Some(1),
        slow: None,
    };
    bench
        .executor
        .pilots
        .advance(&mut bench.executor.graph, &lane)
        .await
        .unwrap();
    let pace = bench.executor.pilots.take_paces().remove(0).1;
    assert_eq!((pace.running, pace.places, pace.in_flight), (1, 1, 2));
    assert_eq!(pace.code, Some(tmrw_web_types::PaceCode::QuotaPaced));
    let ticket = bench.ticket(&next);
    assert!(
        !bench
            .executor
            .graph
            .nodes()
            .any(|node| node.ticket.as_deref() == Some(ticket.as_str())),
        "the place is taken: nothing more is filed"
    );
}

/// 41. p3kf (ol55 on the VPS, three steps dead at once of « the agent gave no result »): an agent
///     stops its server with `pkill -f 'vite --port 5199'`, and every phase whose prompt quoted the
///     command died with it. The prompt of a phase is on its stdin, never on its command line.
#[test]
fn a_pkill_of_an_agent_never_reaches_a_phase_whose_prompt_quotes_it() {
    let quoted = "Lessons: stop the server with pkill -f 'vite --port 5199' once captured.";
    let (argv, prompt) = crate::workflow_cli::agent_argv(&json!({
        "prompt": quoted,
        "model": "opus",
        "schema": {"type": "object"},
    }))
    .unwrap();
    assert_eq!(prompt, quoted, "the whole prompt, on stdin");
    assert!(
        argv.iter().all(|arg| !arg.contains("vite")),
        "nothing of the prompt on the command line: {argv:?}"
    );
}

/// 42. anli (ol55 on the VPS, steps 2241 to 2247): Chromium was downloaded into tmrw's data, yet
///     `tmrw capture` answered « no browser » in every step and each wrote `no-capture`. The light
///     sandbox of the pilot hides the home: the browser of tmrw is read back inside it.
#[test]
fn a_step_of_the_pilot_reads_the_browser_tmrw_downloaded() {
    let project = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let vars = std::collections::HashMap::from([
        ("HOME".to_owned(), home.path().display().to_string()),
        (crate::session::AUTOPILOT_VAR.to_owned(), "1".to_owned()),
    ]);
    let env = crate::session::Env {
        cwd: project.path().to_path_buf(),
        journal: project.path().join("journal"),
        stdin: None,
        vars,
        account: None,
        local: false,
        trust: Default::default(),
        host: None,
        sdk_mcp: None,
        managed: None,
    };
    let permissions = crate::session::Permissions::new(
        None,
        &[],
        &[],
        &[],
        &env,
        &Default::default(),
        crate::session::Audience::Headless,
    );
    let (denied, read_back) = permissions.sandbox_reads(Some(home.path()));
    assert!(
        denied.iter().any(|path| path == home.path()),
        "the home is hidden: {denied:?}"
    );
    let browser = tmrw_config::Dirs::from_env()
        .unwrap()
        .data()
        .join("browser");
    assert!(read_back.contains(&browser), "{read_back:?}");
}

/// 43. z2uq (ol55 on the VPS, steps 2243 and 2247): `mkdir .tmrw/proofs/ol55/2247` met a
///     read-only file system, `.tmrw` being protected in the sandbox. The engine makes the proof
///     folder of the step before its session, and the sandbox leaves the proofs writable.
#[test]
fn a_step_finds_its_proof_folder_made_and_writable() {
    let mut bench = Bench::new();
    let id = bench.ui_item("Settings page");
    let step = bench.file(&id);
    let node = bench.node(step);
    let tree = PathBuf::from(node.worktree.clone().unwrap());
    let _ = bench.executor.spec(&node, "s", tree.clone());
    let folder = tree.join(super::super::item_script::step_proof_dir(
        Some(&bench.ticket(&id)),
        step.0,
    ));
    assert!(folder.is_dir(), "{}", folder.display());
}

/// 44. A step that wrote its code and ends on « Changé :\n- a.rs\n- b.rs\nTu veux que j'ajoute
///     des tests ou on s'arrête là ? » became an irreversible question whose options were the
///     files of its report, and its item was never delivered: the step is delivered.
#[test]
fn a_step_that_wrote_its_code_and_asks_whether_to_go_on_is_delivered() {
    let mut bench = Bench::new();
    let id = bench.item("Parser", &[]);
    bench.agents.insert(id.clone(), Agent::ReportsAndAsks);
    let step = bench.file(&id);
    bench.run_started(step);
    assert_ne!(bench.node(step).state, NodeState::WaitingDecision);
    assert!(Executor::decisions_of(&bench.node(step)).is_empty());
    bench.settle();
    bench.check();
    assert_eq!(bench.status(&id), Status::Done);
}

/// 45. zggq: the probe stayed « paused until the quota resets » for hours while three projects of
///     the same account got answers. The pause was told before a restart of the daemon, whose
///     pilots keep their stops in memory: none took it back. Once the quota serves again, every
///     pause still told goes.
#[tokio::test]
async fn a_quota_pause_told_before_a_restart_goes_once_the_quota_serves_again() {
    let mut bench = Bench::new();
    bench.item("Probe line", &[]);
    let lane = super::super::pilot::Lane {
        runs: &|_, _| true,
        places: &|_| 1,
        order: &|_| Vec::new(),
        go: &|_| false,
        group_go: &|_| None,
        held: &|_| None,
        pending: &[],
        quota: Some("5h 100 % · 2026-12-13 18:00 UTC"),
        paced: None,
        slow: None,
    };
    let stops = bench
        .executor
        .pilots
        .advance(&mut bench.executor.graph, &lane)
        .await
        .unwrap();
    assert!(
        matches!(stops[..], [(_, Some(super::super::pilot::Stop::Quota(_)))]),
        "{stops:?}"
    );
    assert!(
        bench.executor.pilots.stale(|_| true).is_empty(),
        "the pause holds while the quota refuses"
    );

    bench.restart();
    bench
        .executor
        .pilots
        .advance(
            &mut bench.executor.graph,
            &super::super::pilot::Lane {
                quota: None,
                ..lane
            },
        )
        .await
        .unwrap();
    assert_eq!(
        bench.executor.pilots.stale(|_| true),
        [bench.root.clone()],
        "the pause told before the restart is taken back"
    );
}

/// 46. ntwm: the probe asked for its item (Go) during a quota pause; the Go passed the pause, the
///     item read `doing` for three hours while its plan could not start. A Go does not pass the
///     quota: the item stays to do, the Go waits, and the item starts by itself at the reset.
#[tokio::test]
async fn an_item_asked_during_a_quota_pause_stays_to_do_and_starts_at_the_reset() {
    let mut bench = Bench::new();
    let id = bench.item("Probe line", &[]);
    let lane = super::super::pilot::Lane {
        runs: &|_, _| true,
        places: &|_| 1,
        order: &|_| Vec::new(),
        go: &|_| true,
        group_go: &|_| None,
        held: &|_| None,
        pending: &[],
        quota: Some("5h 100 % · 2026-12-13 18:00 UTC"),
        paced: None,
        slow: None,
    };
    let ticket = bench.ticket(&id);
    let filed = |bench: &Bench| {
        bench
            .executor
            .graph
            .nodes()
            .filter(|node| node.ticket.as_deref() == Some(ticket.as_str()))
            .count()
    };
    bench
        .executor
        .pilots
        .advance(&mut bench.executor.graph, &lane)
        .await
        .unwrap();
    assert_eq!(filed(&bench), 0, "nothing is filed into the pause");
    assert!(bench.executor.pilots.take_filed().is_empty());
    assert_eq!(bench.status(&id), Status::Todo);
    assert!(
        bench.executor.pilots.waits_for_quota(&bench.root),
        "the Go waits for the reset"
    );

    bench
        .executor
        .pilots
        .advance(
            &mut bench.executor.graph,
            &super::super::pilot::Lane {
                quota: None,
                ..lane
            },
        )
        .await
        .unwrap();
    assert_eq!(filed(&bench), 1, "the item starts at the reset");
    assert!(!bench.executor.pilots.waits_for_quota(&bench.root));
}

/// 47. jjpv (textstat on Sam's VPS): the project folder holds files git does not follow, the
///     backlog under `.tmrw/`, the person's notes, a stray `.bashrc`. None of them holds a local
///     merge: the step delivers alone and leaves them where they are.
#[test]
fn files_git_does_not_follow_never_hold_a_local_merge() {
    let mut bench = Bench::new();
    std::fs::write(bench.root.join(".gitignore"), "").unwrap();
    git(&bench.root, &["commit", "-qam", "follow .tmrw"]).unwrap();
    let id = bench.item("Untracked around", &[]);
    std::fs::write(bench.root.join(".tmrw/tmrw.local.jsonc"), "{}\n").unwrap();
    std::fs::write(bench.root.join("notes.txt"), "mine\n").unwrap();
    std::fs::write(bench.root.join(".bashrc"), "").unwrap();
    bench.settle();
    bench.check();
    assert_eq!(bench.status(&id), Status::Done);
    assert_eq!(bench.asked(&id), 0, "nothing asked to the person");
    for kept in [".tmrw/tmrw.local.jsonc", "notes.txt", ".bashrc"] {
        assert!(bench.root.join(kept).exists(), "{kept} stays");
    }
}

/// 48. jjpv, the cause found on Sam's VPS: a project with no `level` nor `merge` in the user file
///     has not earned its merges yet (D4a), so each delivery waits for the person whatever the
///     pilot does; once the person chooses « Autopilote », the next one merges alone.
#[test]
fn a_project_merges_alone_only_once_its_level_says_so() {
    let mut bench = Bench::new();
    let user = tempfile::tempdir().unwrap();
    bench.executor.trust = Some(super::super::trust::Trust::new(
        bench.journal.clone(),
        user.path().to_path_buf(),
    ));
    let held = bench.item("Held", &[]);
    bench.settle();
    assert!(!bench.on_main(&held));
    let asked = Journal::open(&bench.journal)
        .unwrap()
        .inbox_pending(0, 500)
        .unwrap()
        .entries
        .into_iter()
        .any(|entry| entry.question["hold"].as_str() == Some(review::HOLD_TRUST));
    assert!(asked, "the merge waits for the person's validation");
    bench.check();

    tmrw_config::SettingsStore::open(tmrw_config::Schema::builtin(), &bench.root, user.path())
        .set_project_level(&bench.root, Some(tmrw_config::Level::Autopilot.as_str()))
        .unwrap();
    let alone = bench.item("Alone", &[]);
    bench.settle();
    assert_eq!(bench.status(&alone), Status::Done);
    assert!(bench.on_main(&alone));
}

/// 49. exy7: a session met a 401 (the login of the machine expired) and its item was blocked, as
///     every item after it would be: the pilot pauses and says why, the step waits as it is.
#[test]
fn a_failure_of_the_machine_pauses_the_pilot_and_blocks_no_item() {
    let mut bench = Bench::new();
    let id = bench.item("Login", &[]);
    let step = bench.file(&id);
    bench.end(
        step,
        false,
        Some("exit code 1: API Error: 401 {\"type\":\"authentication_error\"}"),
    );
    assert_eq!(bench.node(step).state, NodeState::Ready, "waits as it is");
    let modes = super::super::autopilot::ModesFile::new(bench.journal.parent().unwrap()).load();
    assert!(!modes.on(&bench.root.display().to_string()), "pilot paused");
    assert_ne!(bench.status(&id), Status::Blocked);
    let notices: Vec<String> = Journal::open(&bench.journal)
        .unwrap()
        .inbox_pending(0, 500)
        .unwrap()
        .entries
        .into_iter()
        .filter(|entry| entry.kind == InboxKind::Notice)
        .filter_map(|entry| entry.question["notice"].as_str().map(str::to_owned))
        .collect();
    assert!(
        notices.iter().any(|notice| notice.contains("401")),
        "{notices:?}"
    );
    let pending = |bench: &Bench| {
        Journal::open(&bench.journal)
            .unwrap()
            .inbox_pending(0, 500)
            .unwrap()
            .entries
    };
    bench.executor.settle_machine_pauses(&modes, &pending(&bench));
    assert_eq!(pending(&bench).len(), 1, "pilot off: the notice stays");
    let project = bench.root.display().to_string();
    super::super::autopilot::ModesFile::new(bench.journal.parent().unwrap())
        .set_pilot(&project, tmrw_web_types::Pilot::Always)
        .unwrap();
    let modes = super::super::autopilot::ModesFile::new(bench.journal.parent().unwrap()).load();
    bench.executor.settle_machine_pauses(&modes, &pending(&bench));
    assert!(
        pending(&bench)
            .iter()
            .all(|entry| !entry.question.to_string().contains("401")),
        "the pilot is on again: the notice is put away"
    );
}

/// 50. exy7: the mark of a session that failed at once outlived the success that followed, so a
///     second failure at once, hours later, blocked the item: a success clears it.
#[test]
fn a_success_clears_the_mark_of_a_session_that_failed_at_once() {
    let mut bench = Bench::new();
    let id = bench.item("Flaky", &[]);
    let step = bench.file(&id);
    bench.end(step, false, Some("exit 128: fatal: not a git repository"));
    let marker = review::side_file(&bench.journal, "instant", step.0);
    assert!(marker.exists());
    bench.launch(step);
    bench.run_started(step);
    assert!(!marker.exists(), "a success clears the mark");
    bench.settle();
    bench.check();
    assert_eq!(bench.status(&id), Status::Done);
}

/// 51. lp7a (probe 4o36 on the VPS, blocked « same failure twice »): the proof « the diff touches
///     only probe.txt » read `git diff --name-only HEAD`, empty once the step committed its work.
///     The git of a proof sees the branch of the step against its base, `.tmrw` aside.
#[test]
fn a_proof_on_the_diff_judges_the_branch_against_its_base_without_tmrw() {
    let mut bench = Bench::new();
    let id = bench.item("Diff proof", &[]);
    proved_by(
        &bench,
        &id,
        &format!(
            "test \"$(git diff --name-only HEAD)\" = \"{id}.txt\" \
             && test -z \"$(git status --porcelain --untracked-files=all -- .tmrw)\""
        ),
    );
    let step = bench.file(&id);
    let tree = PathBuf::from(bench.node(step).worktree.unwrap());
    std::fs::create_dir_all(tree.join(".tmrw/notes")).unwrap();
    std::fs::write(
        tree.join(".tmrw/notes/step.md"),
        "committed with the work\n",
    )
    .unwrap();
    bench.work(step);
    std::fs::write(tree.join(".tmrw/notes/left.md"), "left untracked\n").unwrap();
    bench.end(step, false, None);
    assert_ne!(
        bench.node(step).state,
        NodeState::Ready,
        "not taken up again"
    );
    bench.settle();
    bench.check();
    assert_eq!(bench.status(&id), Status::Done);
}

/// 52. 3r2p (notes-cli zbps on the VPS): blocked at 14:15 on « main broke after the merge
///     (tomorrow-skills check); the merge was reverted », under the rule before 37cb50215 (a
///     reverted merge sends its step back to work), it was never looked at again. At the start of
///     the daemon an item blocked under that rule goes back to work and delivers.
#[test]
fn an_item_blocked_under_a_former_rule_is_reexamined_at_the_start_of_the_daemon() {
    let mut bench = Bench::new();
    let id = bench.item("Blocked long ago", &[]);
    bench.settle();
    assert!(bench.on_main(&id));
    let delivery = git(
        &bench.root,
        &["log", "-1", "--format=%H", "--", &format!("{id}.txt")],
    )
    .unwrap();
    git(&bench.root, &["revert", "--no-edit", delivery.trim()]).unwrap();
    super::super::transitions::apply_now(
        &bench.root,
        &id,
        super::super::transitions::Change::Blocked(
            "main broke after the merge (make check); the merge was reverted".into(),
        ),
    )
    .unwrap();
    let other = bench.item("Blocked for another cause", &[]);
    super::super::transitions::apply_now(
        &bench.root,
        &other,
        super::super::transitions::Change::Blocked("the person must choose a provider".into()),
    )
    .unwrap();
    bench.restart();
    bench
        .executor
        .reexamine_blocked(&[bench.root.display().to_string()]);
    assert_eq!(bench.status(&id), Status::Todo, "reexamined");
    assert_eq!(
        bench.status(&other),
        Status::Blocked,
        "its cause still holds"
    );
    bench.settle();
    assert_eq!(bench.status(&id), Status::Done);
    assert!(bench.on_main(&id), "delivered again");
}

/// 53. dfc3 (four projects of one place each on the VPS, one step running): notes-cli 47hw sat in
///     test with no step and no decision for 47 min, « taken back » at each of 470 beats, its
///     project idle. Taking it back only moved an item in progress: an item in test with nothing
///     working on it now goes back to `todo`, and delivers.
#[test]
fn an_item_in_test_that_nothing_works_on_starts_again_and_its_place_fills() {
    let mut bench = Bench::new();
    let id = bench.item("Idle in test", &[]);
    bench.store().set_status(&id, Status::Test).unwrap();
    bench.beat();
    assert_eq!(bench.status(&id), Status::Todo, "taken back for real");
    bench.settle();
    bench.check();
    assert_eq!(bench.status(&id), Status::Done);
}

/// 54. dxdg: the art direction of brained went round for 10 h with nothing on main and nothing
///     asked. An item whose step runs an hour without a commit, a merge, a proof turned green or a
///     new status goes to « À toi » with that cause, and its session stops; a commit is progress.
#[test]
fn an_item_that_does_not_move_for_an_hour_goes_to_the_person_with_its_cause() {
    let mut bench = Bench::new();
    let id = bench.item("Goes round", &[]);
    let step = bench.file(&id);
    let an_hour_ago = |bench: &mut Bench| {
        for (_, since, _) in bench.executor.progress.values_mut() {
            *since = since.checked_sub(NO_PROGRESS_AFTER).unwrap();
        }
    };
    bench.executor.audit_progress();
    assert_eq!(bench.asked(&id), 0, "it runs since less than an hour");

    an_hour_ago(&mut bench);
    let tree = PathBuf::from(bench.node(step).worktree.unwrap());
    std::fs::write(tree.join("draft.txt"), "draft\n").unwrap();
    git(&tree, &["add", "."]).unwrap();
    git(&tree, &["commit", "-qm", "draft"]).unwrap();
    bench.executor.audit_progress();
    assert_eq!(bench.asked(&id), 0, "a commit on its branch is progress");
    assert_eq!(bench.node(step).state, NodeState::Running);

    an_hour_ago(&mut bench);
    bench.executor.audit_progress();
    assert_eq!(bench.node(step).state, NodeState::WaitingDecision);
    let entry = question_of(&bench, step);
    let cause = entry.question["failed"].as_str().unwrap();
    assert!(
        cause.contains("aucune avancée depuis 1 h") && cause.contains("aucun commit"),
        "{cause}"
    );
    assert_eq!(entry.question["options"], json!([RELAUNCH, ABANDON]));
    bench.beat();
    assert!(bench.yours(&id), "« À toi »");
    bench.executor.audit_progress();
    assert_eq!(bench.asked(&id), 1, "asked once");

    choose(&bench, step, RELAUNCH);
    bench.executor.settle_grants();
    bench.settle();
    bench.check();
    assert_eq!(bench.status(&id), Status::Done);
}

/// 55. 2oak (textstat on the VPS: pilot on, four items in test since 14:51, each merge held by
///     D4a in silence): « Toujours » is « Autopilote ». Turning the pilot on `always` chooses the
///     level, so a green delivery merges alone; « Je valide » keeps each merge asked.
#[test]
fn the_pilot_on_always_is_the_autopilot_and_merges_alone() {
    let mut bench = Bench::new();
    let user = tempfile::tempdir().unwrap();
    let data = bench.journal.parent().unwrap().to_path_buf();
    bench.executor.trust = Some(super::super::trust::Trust::new(
        bench.journal.clone(),
        user.path().to_path_buf(),
    ));
    let validate = tmrw_web_types::Pilot::Validate;
    super::super::level::follow_pilot(user.path(), &data, &bench.root, validate).unwrap();
    let held = bench.item("Asked", &[]);
    bench.settle();
    assert!(!bench.on_main(&held), "« Je valide » asks the merge");
    bench.check();

    let always = tmrw_web_types::Pilot::Always;
    super::super::level::follow_pilot(user.path(), &data, &bench.root, always).unwrap();
    let store =
        tmrw_config::SettingsStore::open(tmrw_config::Schema::builtin(), &bench.root, user.path());
    assert_eq!(
        store.project_level(&bench.root).unwrap().as_deref(),
        Some(tmrw_config::Level::Autopilot.as_str())
    );
    let alone = bench.item("Alone", &[]);
    bench.settle();
    assert_eq!(bench.status(&alone), Status::Done);
    assert!(bench.on_main(&alone), "a green delivery merges alone");
}

/// 56. fqkj (brained mfbo on the VPS): its sheet kept « Aucun outil de capture sur le VPS → Sam
///     juge sur vps-dev:5173 » once `tmrw capture` worked, and its direction « Papier » went
///     against the direction B its parent ol55 had kept. A decision resting on a missing
///     capability leaves the sheet before the step reads it, and a sub-item holds to its parent.
#[test]
fn a_decision_on_a_missing_capability_or_against_the_parent_leaves_the_sheet() {
    let mut bench = Bench::new();
    let parent = bench.item("Art direction", &[]);
    let child = bench.item("Home page", &[]);
    let decided = |question: &str, answer: &str| tmrw_work::Decision {
        question: question.into(),
        options: vec![],
        recommended: None,
        reversible: true,
        why: None,
        answer: Some(answer.into()),
        due_at: None,
        asked_by: None,
    };
    bench
        .store()
        .update_item(&parent, |item| {
            item.fields
                .insert("direction".into(), "B Liste nue sur fond".into());
        })
        .unwrap();
    let kept = decided("Police des titres", "Inter");
    bench
        .store()
        .update_item(&child, |item| {
            item.parent = Some(parent.clone());
            item.sheet.decisions = vec![
                decided(
                    "Aucun outil de capture sur le VPS",
                    "Sam juge sur vps-dev:5173",
                ),
                decided("Direction artistique", "Papier"),
                kept.clone(),
            ];
            item.sheet.assumptions = vec!["Pas de navigateur headless ici".into()];
        })
        .unwrap();
    let step = bench.file(&child);
    let task = bench.args(step)["task"].as_str().unwrap().to_owned();
    assert!(
        task.contains("B Liste nue sur fond"),
        "the parent's direction: {task}"
    );
    for gone in ["Aucun outil de capture", "Papier", "navigateur headless"] {
        assert!(!task.contains(gone), "« {gone} » left the sheet: {task}");
    }
    let sheet = Executor::sheet_of(&bench.node(step));
    assert_eq!(sheet.decisions, vec![kept], "only the decision that stands");
    assert!(sheet.assumptions.is_empty());
}

/// 57. uhoz: the hour without moving of dxdg lived in memory only, and a daemon restarted more
///     than once an hour (updates, nightly) never asked. Where an item stands and since when is
///     kept beside the journal: after a restart, the hour already gone counts.
#[test]
fn the_hour_without_moving_counts_across_a_restart_of_the_daemon() {
    let mut bench = Bench::new();
    let id = bench.item("Goes round", &[]);
    let step = bench.file(&id);
    bench.executor.audit_progress();
    assert_eq!(bench.asked(&id), 0, "it runs since less than an hour");
    let half = NO_PROGRESS_AFTER / 2;
    for (_, since, _) in bench.executor.progress.values_mut() {
        *since = since.checked_sub(half).unwrap();
    }
    bench.executor.audit_progress();

    bench.restart();
    assert_eq!(bench.node(step).state, NodeState::Running);
    for (_, since, _) in bench.executor.progress.values_mut() {
        *since = since.checked_sub(half).unwrap();
    }
    bench.executor.audit_progress();
    assert_eq!(bench.node(step).state, NodeState::WaitingDecision);
    let cause = question_of(&bench, step).question["failed"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(cause.contains("aucune avancée depuis 1 h"), "{cause}");
}

/// 58. yk7t: the Fix of a step went before its session started, so a start that failed (no
/// place, a worker that did not come up) sent the next attempt to implement the step again over
/// its own work. Only a session that started takes it.
#[test]
fn a_start_that_fails_keeps_the_fix_for_the_next_one() {
    let mut bench = Bench::new();
    let id = bench.item("Fix kept", &[]);
    proved_by(
        &bench,
        &id,
        "test -f fixed.txt || { echo 'still red' >&2; exit 1; }",
    );
    let step = bench.file(&id);
    bench.work(step);
    bench.end(step, false, None);
    // Building the start twice, as a start that fails and the one after do, reads it both times.
    assert!(
        bench.args(step)["fix"]
            .as_str()
            .unwrap_or_default()
            .contains("still red")
    );
    assert!(
        bench.args(step)["fix"]
            .as_str()
            .unwrap_or_default()
            .contains("still red"),
        "kept until a session starts with it"
    );
    bench.launch(step);
    assert!(
        bench.args(step)["fix"].is_null(),
        "taken by the session that started"
    );
}

/// 59. fwo6 (brained 145af10): for want of a browser on the VPS, a step built « a gallery of
///     states for the visual review without a browser ». Its prompt refuses a workaround, its
///     review blocks one, and the step that lacks a capability stops red, naming it: its item
///     goes to the person at once.
#[test]
fn a_step_never_builds_a_workaround_for_a_missing_capability() {
    let mut bench = Bench::new();
    let id = bench.ui_item("Visual review");
    let step = bench.file(&id);
    let task = bench.args(step)["task"].as_str().unwrap().to_owned();
    assert!(
        task.contains("Never build in the project a workaround")
            && task.contains("MISSING CAPABILITY: <the capability>"),
        "{task}"
    );
    let reviewer = review::reviewer_prompt("scope", &[], "main");
    assert!(
        reviewer.contains("workaround") && reviewer.contains("`VERDICT: block`"),
        "{reviewer}"
    );

    let tree = PathBuf::from(bench.node(step).worktree.unwrap());
    std::fs::write(tree.join("gallery.html"), "states\n").unwrap();
    git(&tree, &["add", "."]).unwrap();
    git(
        &tree,
        &[
            "commit",
            "-qm",
            "feat: galerie d'états pour la relecture visuelle sans navigateur côté VPS",
        ],
    )
    .unwrap();
    bench.end(step, false, None);
    assert_eq!(bench.node(step).state, NodeState::Failed, "red at once");
    bench.beat();
    assert_eq!(bench.status(&id), Status::Blocked);
    assert!(bench.yours(&id));
    let why = bench.blocked_why(&id);
    assert!(
        why.contains("missing capability") && why.contains("sans navigateur"),
        "{why}"
    );
    assert!(!bench.on_main(&id), "the workaround is never delivered");

    let other = bench.item("Export", &[]);
    let step = bench.file(&other);
    let session = bench.node(step).session_id.unwrap();
    bench.says(
        &Journal::open(&bench.journal).unwrap(),
        &session,
        "Done what I could.\n\nMISSING CAPABILITY: Chromium",
    );
    bench.end(step, false, None);
    assert_eq!(bench.node(step).state, NodeState::Failed);
    bench.beat();
    assert_eq!(bench.status(&other), Status::Blocked);
}

/// 60. ihg4 (brained: 42 step branches kept their work uncommitted, each merged empty): a merge
/// that brings no change outside `.tmrw/` never counts as delivered. The step goes back to work
/// with why and delivers once it commits; empty again, its item is the person's with the cause.
#[test]
fn an_empty_merge_is_never_delivered() {
    let empty = |bench: &mut Bench, step: NodeId, n: u32| {
        let tree = PathBuf::from(bench.node(step).worktree.unwrap());
        std::fs::create_dir_all(tree.join(".tmrw")).unwrap();
        std::fs::write(tree.join(".tmrw/notes.md"), format!("{n}\n")).unwrap();
        git(&tree, &["add", "-f", ".tmrw/notes.md"]).unwrap();
        git(&tree, &["commit", "-qm", "notes"]).unwrap();
        let session = bench.node(step).session_id.unwrap();
        bench.executor.merge(&bench.node(step), &session).unwrap();
    };
    let mut bench = Bench::new();
    let id = bench.item("Empty merge", &[]);
    let step = bench.file(&id);
    empty(&mut bench, step, 1);
    assert_ne!(bench.node(step).state, NodeState::Done, "nothing merged");
    let told = std::fs::read_to_string(review::side_file(&bench.journal, "report", step.0));
    assert!(told.unwrap().contains("brings no change"));
    bench.beat();
    assert_ne!(bench.status(&id), Status::Done);
    bench.settle();
    bench.check();
    assert_eq!(bench.status(&id), Status::Done);

    let mut bench = Bench::new();
    let id = bench.item("Empty twice", &[]);
    let step = bench.file(&id);
    empty(&mut bench, step, 1);
    empty(&mut bench, step, 2);
    assert_eq!(bench.node(step).state, NodeState::Failed);
    bench.beat();
    assert_eq!(bench.status(&id), Status::Blocked);
    assert!(bench.yours(&id) && !bench.on_main(&id));
}

/// 61. 446k: a step sent back for anything but a red proof (here a review that blocked) does
/// not start from Fix: there is no failure output to take up, its script reviews again.
#[test]
fn a_step_sent_back_without_a_red_proof_does_not_start_from_fix() {
    let mut bench = Bench::new();
    let id = bench.item("Blocked by review", &[]);
    let step = bench.file(&id);
    let node = bench.node(step);
    bench
        .executor
        .send_back(&node, "s1", "The cold reviewer blocked:\na bug", "")
        .unwrap();
    assert!(bench.args(step)["fix"].is_null(), "{}", bench.args(step));
    let node = bench.node(step);
    bench
        .executor
        .send_back(&node, "s1", "The proof failed: `x`", "red output")
        .unwrap();
    assert!(
        bench.args(step)["fix"]
            .as_str()
            .unwrap_or_default()
            .contains("red output")
    );
}

/// 62. v4ed: an item done with no code of its own on main (its work committed by hand, under
/// another name) paused the whole pilot of the project. Only that item is put back, blocked with
/// the cause in « À toi »; the pilot stays on and delivers the others.
#[test]
fn an_item_done_without_its_code_blocks_only_itself() {
    let mut bench = Bench::new();
    let id = bench.item("Done by another name", &[]);
    std::fs::write(bench.root.join(format!("{id}.txt")), work_of(&id)).unwrap();
    git(&bench.root, &["add", "."]).unwrap();
    git(&bench.root, &["commit", "-qm", "by hand"]).unwrap();
    bench.settle();
    assert_eq!(bench.status(&id), Status::Done);
    bench.executor.audit_deliveries();
    bench.beat();
    assert_eq!(bench.status(&id), Status::Blocked);
    assert!(bench.yours(&id));
    let modes = super::super::autopilot::ModesFile::new(bench.journal.parent().unwrap()).load();
    assert_ne!(
        modes.pilot(&bench.root.display().to_string()),
        tmrw_web_types::Pilot::Off,
        "the pilot of the project stays on"
    );
    let other = bench.item("Next one", &[]);
    bench.settle();
    assert_eq!(bench.status(&other), Status::Done);
    assert!(bench.on_main(&other));
}

/// 63. wtjr (notes-cli zbps on the VPS): the check of the project passed in the worktree of the
/// step, then failed on main after the merge (« main broke after the merge (tomorrow-skills
/// check) »): the step stood on a base an item merged meanwhile (j6nn) had moved, and only
/// together do they break. The check runs before the merge with the latest base merged in: the
/// step goes back to work with its output, and main never breaks.
#[test]
fn the_check_before_a_merge_sees_the_base_main_will_have() {
    let mut bench = Bench::new();
    let first = bench.item("Lands first", &[]);
    let late = bench.item("Lands on a base that moved", &[]);
    std::fs::create_dir_all(bench.root.join(".tmrw")).unwrap();
    std::fs::write(
        bench.root.join(".tmrw/tmrw.jsonc"),
        format!(
            r#"{{ "delivery": {{ "check": "! test -f {first}.txt || ! test -f {late}.txt || test -f fixed.txt || ! echo '{first} and {late} clash' >&2" }} }}"#
        ),
    )
    .unwrap();
    let step = bench.file(&late);
    let other = bench.file(&first);
    bench.run_started(other);
    assert!(bench.on_main(&first));
    bench.run_started(step);
    bench.beat();
    assert!(!bench.on_main(&late), "not merged");
    let subjects = git(&bench.root, &["log", "--format=%s"]).unwrap();
    assert!(!subjects.contains("Revert"), "main never broke: {subjects}");
    assert_eq!(bench.node(step).state, NodeState::Ready, "back to work");
    let report =
        std::fs::read_to_string(review::side_file(&bench.journal, "report", step.0)).unwrap();
    assert!(
        report.contains("latest base") && report.contains("clash"),
        "{report}"
    );

    // The agent makes them work together on its branch, which holds the base: it merges.
    let tree = PathBuf::from(bench.node(step).worktree.unwrap());
    assert!(
        tree.join(format!("{first}.txt")).exists(),
        "the base came in"
    );
    std::fs::write(tree.join("fixed.txt"), "fixed\n").unwrap();
    git(&tree, &["add", "-A"]).unwrap();
    git(&tree, &["commit", "-qm", "fix"]).unwrap();
    bench.run(step);
    bench.settle();
    bench.check();
    assert_eq!(bench.status(&late), Status::Done);
}

/// 64. z3bv (brained: ~107 step branches and worktrees left after done): once an item is
/// delivered, no step of it keeps a worktree nor a branch; one left from before (here put back
/// by hand) goes at the next audit.
#[test]
fn a_delivered_item_leaves_no_step_branch_behind() {
    let mut bench = Bench::new();
    let id = bench.item("Leaves nothing", &[]);
    bench.settle();
    bench.check();
    assert_eq!(bench.status(&id), Status::Done);
    let ticket = bench.ticket(&id);
    let steps: Vec<TaskNode> = bench
        .executor
        .graph
        .nodes()
        .filter(|node| node.kind == NodeKind::Pr && node.ticket.as_deref() == Some(&ticket))
        .cloned()
        .collect();
    let branches = || git(&bench.root, &["branch", "--format=%(refname:short)"]).unwrap();
    assert_eq!(branches().trim(), "main", "{}", branches());

    let step = &steps[0];
    let (tree, branch) = (step.worktree.clone().unwrap(), step.branch.clone().unwrap());
    git(
        &bench.root,
        &["worktree", "add", "-q", "-b", &branch, &tree],
    )
    .unwrap();
    std::fs::write(Path::new(&tree).join("kept.txt"), "kept\n").unwrap();
    git(Path::new(&tree), &["add", "."]).unwrap();
    git(Path::new(&tree), &["commit", "-qm", "left over"]).unwrap();
    bench.executor.audit_deliveries();
    assert_eq!(branches().trim(), "main", "{}", branches());
    assert!(!Path::new(&tree).exists(), "its worktree goes");
}

/// 63. xaae: an interface step sent back after its review is taken up again; the captures of its
/// first attempt showed the code before the fix, the engine takes them again on the fixed code.
#[test]
fn the_captures_of_an_interface_step_are_taken_again_after_a_fix() {
    let mut bench = Bench::new();
    bench.reviewer = Some("The spacing is uneven.\nVERDICT: brut".into());
    let id = bench.ui_item("Settings page");
    let step = bench.file(&id);
    let tree = PathBuf::from(bench.node(step).worktree.unwrap());
    bench.run_started(step);
    let folder = tree.join(super::super::item_script::step_proof_dir(
        Some(&bench.ticket(&id)),
        step.0,
    ));
    let desktop = folder.join("desktop.png");
    std::fs::write(&desktop, b"before the fix").unwrap();
    bench.beat();
    let review: Vec<NodeId> = bench
        .executor
        .graph
        .ready()
        .iter()
        .map(|node| node.id)
        .collect();
    assert_eq!(review.len(), 1, "the visual review");
    bench.run(review[0]);
    bench.beat();
    assert_eq!(bench.node(step).state, NodeState::Ready, "back to work");
    for shot in super::outputs::STEP_SHOTS {
        assert!(
            !folder.join(shot).exists(),
            "{shot} of the old code dropped"
        );
    }
    bench.run(step);
    for shot in super::outputs::STEP_SHOTS {
        assert!(folder.join(shot).is_file(), "{shot} taken again");
    }
    assert_eq!(
        std::fs::read(&desktop).unwrap(),
        b"png",
        "on the fixed code"
    );
}

/// 65. wrqg: a merged step whose branch got work after the merge (a hand resumption, an agent
/// that went on) is archived under `refs/archive/` before its branch goes; one that brings main
/// nothing more leaves no archive.
#[test]
fn a_merged_step_with_work_added_later_is_archived_before_it_goes() {
    let mut bench = Bench::new();
    let id = bench.item("Kept after merge", &[]);
    bench.settle();
    bench.check();
    assert_eq!(bench.status(&id), Status::Done);
    let archives = || {
        git(
            &bench.root,
            &["for-each-ref", "--format=%(refname)", "refs/archive/"],
        )
        .unwrap()
    };
    assert_eq!(archives().trim(), "", "a merged step brings nothing more");

    let ticket = bench.ticket(&id);
    let step = bench
        .executor
        .graph
        .nodes()
        .find(|node| node.kind == NodeKind::Pr && node.ticket.as_deref() == Some(&ticket))
        .cloned()
        .unwrap();
    assert_eq!(step.state, NodeState::Done);
    let (tree, branch) = (step.worktree.clone().unwrap(), step.branch.clone().unwrap());
    git(
        &bench.root,
        &["worktree", "add", "-q", "-b", &branch, &tree],
    )
    .unwrap();
    std::fs::write(Path::new(&tree).join("late.txt"), "late\n").unwrap();
    git(Path::new(&tree), &["add", "."]).unwrap();
    git(
        Path::new(&tree),
        &["commit", "-qm", "added after the merge"],
    )
    .unwrap();
    bench.executor.audit_deliveries();
    assert!(!Path::new(&tree).exists(), "its worktree goes");
    let archive = format!("refs/archive/branches/{branch}");
    assert_eq!(archives().trim(), archive);
    let kept = git(&bench.root, &["show", &format!("{archive}:late.txt")]).unwrap();
    assert_eq!(kept, "late\n", "the late work is kept");
}

#[path = "framing_scenarios.rs"]
mod framing;
