//! The pilot end to end, on a throwaway git project: the real executor follows its steps, merges
//! them and settles the items of the backlog; scripted sessions stand for the model. Each scenario
//! replays a failure seen on a real pilot and checks the one rule of a delivery: in the end every
//! item is `done` with its code on the main branch, or waits for the person (« À toi ») with
//! something to do, never stuck and never done without its code.

use super::*;

/// What the scripted session of an item does each time it runs.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Agent {
    /// Writes the work of the item and commits it.
    Commits,
    /// Writes the work and leaves it uncommitted in the worktree.
    LeavesDirty,
    /// Dies at once, every time.
    Crashes,
    /// Commits its work and takes the desktop and mobile captures of its screen.
    Captures,
}

struct Bench {
    dir: tempfile::TempDir,
    root: PathBuf,
    journal: PathBuf,
    executor: Executor,
    agents: BTreeMap<String, Agent>,
    /// What the cold reviewer says; `None` approves.
    reviewer: Option<String>,
    sessions: u32,
}

fn git(cwd: &Path, args: &[&str]) -> Option<String> {
    let out = std::process::Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@t"])
        .args(args)
        .current_dir(cwd)
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

fn work_of(id: &str) -> String {
    format!("work of {id}\n")
}

impl Bench {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("project");
        std::fs::create_dir_all(&root).unwrap();
        for args in [
            &["init", "-q", "-b", "main"][..],
            &["config", "user.name", "t"],
            &["config", "user.email", "t@t"],
        ] {
            git(&root, args).unwrap();
        }
        std::fs::write(root.join(".gitignore"), ".tmrw/\n").unwrap();
        std::fs::write(root.join("README"), "base\n").unwrap();
        git(&root, &["add", "."]).unwrap();
        git(&root, &["commit", "-qm", "base"]).unwrap();
        let journal = dir.path().join("data/journal.db");
        std::fs::create_dir_all(journal.parent().unwrap()).unwrap();
        let executor = Self::executor(dir.path(), &journal, &root);
        Self {
            dir,
            root,
            journal,
            executor,
            agents: BTreeMap::new(),
            reviewer: None,
            sessions: 0,
        }
    }

    /// The executor as the daemon builds it when it starts, on the journal as it stands.
    fn executor(dir: &Path, journal: &Path, root: &Path) -> Executor {
        let dirs = tmrw_config::Dirs::from_env().unwrap();
        let federation = Federation::new(
            crate::remote::Ssh::from_config(&dirs),
            dir.join("remotes.json"),
            dir.join("remote-nodes.json"),
            dir.join("accounts.json"),
        );
        let mut executor = Executor::new(
            journal.to_path_buf(),
            TaskGraph::open(journal).unwrap(),
            Jobs::open(dir.join("jobs")),
            broadcast::channel(64).0,
            tmrw_core::Admission::new(None),
            AccountRegistry::new(dir.join("accounts.json")),
            Method::default(),
            Mechanics::default(),
            federation,
        );
        executor.root = root.to_path_buf();
        executor.pilots.refresh(&[root.display().to_string()]);
        executor
    }

    /// The daemon restarts: everything in memory is lost, the journal and the backlog stay.
    fn restart(&mut self) {
        let fast = self.executor.fast;
        self.executor = Self::executor(self.dir.path(), &self.journal, &self.root);
        self.executor.fast = fast;
    }

    fn store(&self) -> tmrw_work::TrackedStore {
        tmrw_work::TrackedStore::open(&self.root)
    }

    fn ticket(&self, id: &str) -> String {
        format!("tracked:{}#item:{id}", self.root.display())
    }

    /// A new item, to do, after the items `after`; its criterion has a proof that passes.
    fn item(&mut self, title: &str, after: &[&str]) -> String {
        self.item_with(title, after, "")
    }

    fn item_with(&mut self, title: &str, after: &[&str], body: &str) -> String {
        let item = self
            .store()
            .create_item(tmrw_work::NewItem {
                title: title.into(),
                status: Some(Status::Todo),
                after: after.iter().map(|id| (*id).to_owned()).collect(),
                body: body.into(),
                ..tmrw_work::NewItem::default()
            })
            .unwrap();
        MissionLedger::open(&self.journal)
            .unwrap()
            .set_criterion(
                &self.ticket(&item.id),
                &Criterion {
                    id: "c1".into(),
                    text: "it works".into(),
                    proof_command: Some("true".into()),
                    passes: true,
                },
            )
            .unwrap();
        item.id
    }

    /// A new item of the interface: its card lists a screen.
    fn ui_item(&mut self, title: &str) -> String {
        self.item_with(title, &[], "## Files\n- web/page.tsx\n")
    }

    fn status(&self, id: &str) -> Status {
        self.store()
            .items()
            .unwrap()
            .into_iter()
            .find(|item| item.id == id)
            .unwrap()
            .status
    }

    /// The pilot files a step of the item: in progress, a PR node in its own worktree, started.
    fn file(&mut self, id: &str) -> NodeId {
        self.store().set_status(id, Status::Doing).unwrap();
        let ticket = self.ticket(id);
        let count = self.executor.graph.nodes().count();
        let branch = format!("{id}-{count}");
        let worktree = self.dir.path().join("trees").join(&branch);
        git(
            &self.root,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                &branch,
                worktree.to_str().unwrap(),
            ],
        )
        .unwrap();
        let node = self
            .executor
            .graph
            .add(NewNode {
                kind: NodeKind::Pr,
                title: format!("step of {id}"),
                ticket: Some(ticket),
                depends_on: vec![],
                branch: Some(branch.clone()),
                worktree: Some(worktree.to_string_lossy().into_owned()),
            })
            .unwrap();
        self.launch(node);
        node
    }

    /// A node starts on a new session.
    /// The prompt the session of `node` would start with.
    fn prompt(&self, node: NodeId) -> String {
        let task = self.node(node);
        let cwd = PathBuf::from(task.worktree.clone().unwrap_or_default());
        self.executor
            .spec(&task, "s", cwd)
            .prompt
            .unwrap_or_default()
    }

    fn launch(&mut self, node: NodeId) {
        self.sessions += 1;
        let session = format!("s{}", self.sessions);
        self.executor
            .graph
            .start(node, &session, None, None)
            .unwrap();
    }

    fn node(&self, id: NodeId) -> TaskNode {
        self.executor.graph.node(id).unwrap().clone()
    }

    fn item_of(node: &TaskNode) -> String {
        node.ticket
            .as_deref()
            .and_then(super::super::pilot::tracked_item)
            .map(|(_, id)| id.to_owned())
            .unwrap_or_default()
    }

    /// The scripted session of a PR node works in its worktree.
    fn work(&self, node: NodeId) -> Agent {
        let node = self.node(node);
        let id = Self::item_of(&node);
        let agent = self.agents.get(&id).copied().unwrap_or(Agent::Commits);
        let tree = PathBuf::from(node.worktree.clone().unwrap());
        if agent != Agent::Crashes {
            std::fs::write(tree.join(format!("{id}.txt")), work_of(&id)).unwrap();
            // A later step of the item brings work of its own, not the first step's again.
            let before = self
                .executor
                .graph
                .nodes()
                .filter(|other| {
                    other.kind == NodeKind::Pr
                        && other.ticket == node.ticket
                        && other.id.0 < node.id.0
                })
                .count();
            if before > 0 {
                std::fs::write(tree.join(format!("{id}-{before}.txt")), work_of(&id)).unwrap();
            }
        }
        if agent == Agent::Captures {
            let folder = tree.join(super::super::item_script::proof_dir(node.ticket.as_deref()));
            std::fs::create_dir_all(&folder).unwrap();
            for shot in super::super::item_script::CAPTURES {
                std::fs::write(folder.join(shot), b"png").unwrap();
            }
        }
        if matches!(agent, Agent::Commits | Agent::Captures) {
            git(&tree, &["add", "-A"]);
            git(&tree, &["commit", "-qm", &format!("{id}: work")]);
        }
        agent
    }

    fn card(&self, node: NodeId, stopped: bool, cause: Option<&str>) -> Card {
        let node = self.node(node);
        Card {
            id: node.session_id.clone().unwrap_or_default(),
            name: node.title.clone(),
            cwd: node.worktree.map(PathBuf::from).unwrap_or_default(),
            pid: None,
            kind: super::super::jobs::Kind::Background,
            state: JobState::Exited,
            waiting_for: None,
            crashes: 0,
            started: 0,
            updated: 0,
            args: vec![],
            pilot: true,
            stopped,
            cause: cause.map(str::to_owned),
        }
    }

    /// The session of a running node ends; the executor follows it as the beat does.
    fn end(&mut self, node: NodeId, stopped: bool, cause: Option<&str>) {
        let card = self.card(node, stopped, cause);
        let task = self.node(node);
        self.executor.follow(&task, &card).unwrap();
    }

    /// One beat of the daemon past the sessions: the decisions taken, the backlog settled.
    fn beat(&mut self) {
        self.executor.graph = TaskGraph::open(&self.journal).unwrap();
        Planning::new(&mut self.executor.graph, &self.journal)
            .settle_moot(now_secs() * 1000)
            .unwrap();
        self.executor.let_go_closed();
        self.executor.revive_lost_waits();
        self.executor.settle_merges();
        self.executor.settle_decisions();
        self.executor.settle_items();
        assert!(self.executor.transitions.flush().is_empty());
    }

    /// Runs a ready node to its end, as the model would.
    fn run(&mut self, node: NodeId) {
        self.launch(node);
        match self.node(node).kind {
            NodeKind::Pr => match self.work(node) {
                Agent::Crashes => self.end(node, false, Some("exit 1: the model died")),
                _ => self.end(node, false, None),
            },
            NodeKind::Review => {
                let says = self.reviewer.clone().unwrap_or("VERDICT: OK".into());
                std::fs::write(review::side_file(&self.journal, "review", node.0), says).unwrap();
                self.end(node, false, None);
            }
            // A supervisor that decides nothing: the step fails.
            _ => self.end(node, false, None),
        }
    }

    /// The pilot goes on until nothing moves: ready nodes run, items to do whose dependencies are
    /// delivered get a new step.
    fn settle(&mut self) {
        for _ in 0..40 {
            self.beat();
            let ready: Vec<NodeId> = self
                .executor
                .graph
                .ready()
                .iter()
                .map(|node| node.id)
                .collect();
            let items = self.store().items().unwrap();
            let todo: Vec<String> = items
                .iter()
                .filter(|item| item.status == Status::Todo)
                .filter(|item| {
                    item.after.iter().all(|after| {
                        items
                            .iter()
                            .any(|other| other.id == *after && other.status == Status::Done)
                    })
                })
                .map(|item| item.id.clone())
                .collect();
            if ready.is_empty() && todo.is_empty() {
                return;
            }
            for node in ready {
                self.run(node);
            }
            for id in todo {
                let node = self.file(&id);
                self.run_started(node);
            }
        }
        panic!("the pilot never settles");
    }

    /// Runs a PR node already started.
    fn run_started(&mut self, node: NodeId) {
        match self.work(node) {
            Agent::Crashes => self.end(node, false, Some("exit 1: the model died")),
            _ => self.end(node, false, None),
        }
    }

    /// The pilot of the project is « Je valide »: every merge waits for the person.
    fn validate_by_hand(&self) {
        super::super::autopilot::ModesFile::new(self.journal.parent().unwrap())
            .set_pilot(
                &self.root.display().to_string(),
                tmrw_web_types::Pilot::Validate,
            )
            .unwrap();
    }

    /// The merge questions waiting in « À toi », by the node they ask for, with their ids.
    fn merge_questions(&self) -> Vec<(i64, String)> {
        let mut asked: Vec<(i64, String)> = Journal::open(&self.journal)
            .unwrap()
            .inbox_pending(0, 500)
            .unwrap()
            .entries
            .into_iter()
            .filter(|entry| entry.kind == InboxKind::Merge)
            .map(|entry| (entry.question["node"].as_i64().unwrap_or(0), entry.id))
            .collect();
        asked.sort();
        asked
    }

    /// The merge question waiting for `node`.
    fn merge_question(&self, node: NodeId) -> InboxEntry {
        Journal::open(&self.journal)
            .unwrap()
            .inbox_pending(0, 500)
            .unwrap()
            .entries
            .into_iter()
            .find(|entry| entry.kind == InboxKind::Merge && entry.question["node"] == node.0)
            .unwrap_or_else(|| panic!("no merge question for node {}", node.0))
    }

    /// The person answers `choice` to the merge question of `node`.
    fn answer_merge(&self, node: NodeId, choice: serde_json::Value) {
        let entry = self.merge_question(node);
        Journal::open(&self.journal)
            .unwrap()
            .record_inbox(&InboxEntry {
                state: InboxState::Settled,
                answer: Some(choice),
                ..entry
            })
            .unwrap();
    }

    fn on_main(&self, id: &str) -> bool {
        git(&self.root, &["show", &format!("main:{id}.txt")])
            .is_some_and(|text| text == work_of(id))
    }

    /// The pending questions of the inbox about the item `id`.
    fn asked(&self, id: &str) -> usize {
        let ticket = self.ticket(id);
        let nodes: Vec<i64> = self
            .executor
            .graph
            .nodes()
            .filter(|node| node.ticket.as_deref() == Some(ticket.as_str()))
            .map(|node| node.id.0)
            .collect();
        Journal::open(&self.journal)
            .unwrap()
            .inbox_pending(0, 500)
            .unwrap()
            .entries
            .iter()
            .filter(|entry| {
                entry.question["mission"].as_str() == Some(ticket.as_str())
                    || entry.question["node"]
                        .as_i64()
                        .is_some_and(|node| nodes.contains(&node))
            })
            .count()
    }

    /// Whether the item `id` waits for the person with something to do.
    fn yours(&self, id: &str) -> bool {
        let item = self
            .store()
            .items()
            .unwrap()
            .into_iter()
            .find(|item| item.id == id)
            .unwrap();
        match item.status {
            Status::Blocked => item
                .fields
                .get(super::super::transitions::BLOCKED)
                .is_some_and(|why| !why.is_empty()),
            Status::Test => self.asked(id) > 0,
            _ => false,
        }
    }

    /// The rule of a delivery, for every item: done with its code on main, or « À toi » with an
    /// action, or to do behind a dependency that is itself « À toi ».
    fn check(&self) {
        let items = self.store().items().unwrap();
        for item in &items {
            let ok = match item.status {
                Status::Done => self.on_main(&item.id),
                Status::Todo => {
                    !item.after.is_empty() && item.after.iter().any(|after| self.yours(after))
                }
                _ => self.yours(&item.id),
            };
            assert!(
                ok,
                "item {} ends {:?} (code on main: {}, questions: {}, fields: {:?}); graph: {:?}",
                item.id,
                item.status,
                self.on_main(&item.id),
                self.asked(&item.id),
                item.fields,
                self.executor
                    .graph
                    .nodes()
                    .map(|node| (node.id.0, node.kind, node.state))
                    .collect::<Vec<_>>()
            );
        }
    }
}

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
    bench.run_started(step);
    bench.settle();
    bench.check();
}

/// 9. An item of the interface delivered without its captures is not done: the visual proof is a
/// criterion it does not meet, the person gets it.
#[test]
fn an_interface_item_without_captures_is_not_done() {
    let mut bench = Bench::new();
    let id = bench.ui_item("Settings page");
    bench.settle();
    bench.check();
    assert_ne!(bench.status(&id), Status::Done);
    assert_eq!(bench.status(&id), Status::Blocked);
}

/// 10. The visual reviewer finds the rendering raw: the item goes back to work with the remarks,
/// and after the reworks it is the person's.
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
/// `refs/archive/`): the merge never blames the project folder nor loops, the kept or archived branch
/// delivers, and the lost work is the person's to relaunch.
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
/// names the files and offers to commit them or put them aside; put aside, they stay in a named
/// stash and the step delivers.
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
/// (khto, steps 3 and 8): each has its own question in « À toi », none replaces the other, and
/// each merge answered delivers the item.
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
/// « Livrer » with steps 3 and 8 waiting): that merge is a step's, never the delivery of the
/// item; only the merge of its last unmerged step delivers it, and the item is done only then.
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
/// toi »: the step stops, nothing is relaunched, and its item is not done without its code.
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

#[path = "framing_scenarios.rs"]
mod framing;
