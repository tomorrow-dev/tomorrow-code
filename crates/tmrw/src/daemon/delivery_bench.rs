//! A throwaway git project the real executor of the daemon drives, with scripted sessions standing
//! for the model: the bench of the pilot scenarios and of the delivery test
//! (`crates/tmrw/tests/delivery.rs`). Each step runs in its own worktree, merges into `main` and
//! settles the items of the backlog as the daemon would, beat after beat.

use super::*;

/// What the scripted session of an item does each time it runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Agent {
    /// Writes the work of the item and commits it.
    Commits,
    /// Writes the work and leaves it uncommitted in the worktree.
    LeavesDirty,
    /// Dies at once, every time.
    Crashes,
    /// Commits its work and takes the desktop and mobile captures of its screen.
    Captures,
    /// Commits its work, publishes two mockups as pages and asks the choice with the question
    /// tool, each option linked to its page; once the choice is made, commits only.
    Designs,
    /// Commits two mockups as HTML files and ends on the choice asked in text; once the choice
    /// is made, commits only.
    DesignsInText,
    /// Writes nothing and ends on a question in text; once it is answered, commits its work.
    AsksInText,
    /// Commits its work and ends on the list of the files it changed and a question whether to
    /// go on.
    ReportsAndAsks,
}

/// The project, its backlog, the journal of the daemon and its executor, in a temporary folder.
pub struct DeliveryBench {
    pub(super) dir: tempfile::TempDir,
    pub(super) root: PathBuf,
    pub(super) journal: PathBuf,
    pub(super) executor: Executor,
    pub(super) agents: BTreeMap<String, Agent>,
    /// What the cold reviewer says; `None` approves.
    pub(super) reviewer: Option<String>,
    pub(super) sessions: u32,
    /// The card of the steps of an item, by its id, when not `step of <id>`.
    pub(super) cards: BTreeMap<String, String>,
}

pub(super) fn git(cwd: &Path, args: &[&str]) -> Option<String> {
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

pub(super) fn work_of(id: &str) -> String {
    format!("work of {id}\n")
}

impl Default for DeliveryBench {
    fn default() -> Self {
        Self::new()
    }
}

impl DeliveryBench {
    /// A project with one commit on `main`, an empty backlog and a fresh journal.
    pub fn new() -> Self {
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
            cards: BTreeMap::new(),
        }
    }

    /// The project folder, a git repository on `main`.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// This machine has no browser: no capture can be taken.
    #[cfg(test)]
    pub(super) fn without_browser(&mut self) {
        self.executor.browser = || false;
    }

    /// The fast guard profile: a green step merges without the cold reviewer (the default).
    pub fn set_fast(&mut self, fast: bool) {
        self.executor.fast = fast;
    }

    /// What the cold reviewer says from now on; it approves by default.
    pub fn set_reviewer(&mut self, says: &str) {
        self.reviewer = Some(says.to_owned());
    }

    /// The executor as the daemon builds it when it starts, on the journal as it stands.
    pub(super) fn executor(dir: &Path, journal: &Path, root: &Path) -> Executor {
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
        executor.browser = || true;
        // The captures of a page are files the bench writes at once.
        executor.capture = |shots, _| {
            std::fs::create_dir_all(&shots).unwrap();
            for shot in ["desktop.png", "mobile.png"] {
                std::fs::write(shots.join(shot), b"png").unwrap();
            }
        };
        // The engine takes the captures of a step on its dev server: files the bench writes.
        executor.shoot = |_, folder| {
            std::fs::create_dir_all(folder).unwrap();
            for shot in super::outputs::STEP_SHOTS {
                std::fs::write(folder.join(shot), b"png").unwrap();
            }
            Ok(())
        };
        executor.pilots.refresh(&[root.display().to_string()]);
        executor
    }

    /// The dev server of the steps never serves: the engine cannot take their captures.
    #[cfg(test)]
    pub(super) fn captures_fail(&mut self) {
        self.executor.shoot = |_, _| {
            Err(super::outputs::ShotFailure::Unserved(
                "`npm run dev -- --port 4100` never answered".into(),
            ))
        };
    }

    /// The daemon restarts: everything in memory is lost, the journal and the backlog stay.
    #[cfg(test)]
    pub(super) fn restart(&mut self) {
        let (fast, browser, shoot) = (
            self.executor.fast,
            self.executor.browser,
            self.executor.shoot,
        );
        self.executor = Self::executor(self.dir.path(), &self.journal, &self.root);
        self.executor.fast = fast;
        self.executor.browser = browser;
        self.executor.shoot = shoot;
    }

    pub(super) fn store(&self) -> tmrw_work::TrackedStore {
        tmrw_work::TrackedStore::open(&self.root)
    }

    pub(super) fn ticket(&self, id: &str) -> String {
        format!("tracked:{}#item:{id}", self.root.display())
    }

    /// A new item, to do, after the items `after`; its criterion has a proof that passes.
    pub fn item(&mut self, title: &str, after: &[&str]) -> String {
        self.item_with(title, after, "")
    }

    pub(super) fn item_with(&mut self, title: &str, after: &[&str], body: &str) -> String {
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
    #[cfg(test)]
    pub(super) fn ui_item(&mut self, title: &str) -> String {
        self.item_with(title, &[], "## Files\n- web/page.tsx\n")
    }

    /// The status of the item `id` in the backlog.
    pub fn status(&self, id: &str) -> Status {
        self.store()
            .items()
            .unwrap()
            .into_iter()
            .find(|item| item.id == id)
            .unwrap()
            .status
    }

    /// The pilot files a step of the item: in progress, a PR node in its own worktree, started.
    /// An item whose earlier steps all ended starts again from a new plan, as the pilot does.
    pub fn file(&mut self, id: &str) -> NodeId {
        self.store().set_status(id, Status::Doing).unwrap();
        let ticket = self.ticket(id);
        let graph = &self.executor.graph;
        let mine: Vec<&TaskNode> = graph
            .nodes()
            .filter(|node| node.ticket.as_deref() == Some(ticket.as_str()))
            .collect();
        if !mine.is_empty()
            && mine.iter().all(|node| {
                matches!(node.state, NodeState::Done | NodeState::Failed) || graph.stranded(node.id)
            })
        {
            let plan = self
                .executor
                .graph
                .add(NewNode {
                    kind: NodeKind::Plan,
                    title: format!("plan of {id}"),
                    ticket: Some(ticket.clone()),
                    depends_on: vec![],
                    branch: None,
                    worktree: None,
                })
                .unwrap();
            let run = TaskRun {
                node: plan,
                session_id: "planner".into(),
                issue: "planned".into(),
                cost_micro_usd: None,
                proofs: vec![],
            };
            self.executor.graph.finish(plan, true, run).unwrap();
        }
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
                title: self
                    .cards
                    .get(id)
                    .cloned()
                    .unwrap_or_else(|| format!("step of {id}")),
                ticket: Some(ticket),
                depends_on: vec![],
                branch: Some(branch.clone()),
                worktree: Some(worktree.to_string_lossy().into_owned()),
            })
            .unwrap();
        self.launch(node);
        node
    }

    /// The prompt the session of `node` would start with.
    #[cfg(test)]
    pub(super) fn prompt(&self, node: NodeId) -> String {
        let task = self.node(node);
        let cwd = PathBuf::from(task.worktree.clone().unwrap_or_default());
        self.executor
            .spec(&task, "s", cwd)
            .prompt
            .unwrap_or_default()
    }

    /// The `args` the item script of the PR node `node` would start with.
    #[cfg(test)]
    pub(super) fn args(&self, node: NodeId) -> serde_json::Value {
        let task = self.node(node);
        let cwd = PathBuf::from(task.worktree.clone().unwrap_or_default());
        let args = self.executor.spec(&task, "s", cwd).args;
        let at = args.iter().position(|arg| arg == "--args").unwrap();
        serde_json::from_str(&args[at + 1]).unwrap()
    }

    /// A node starts on a new session.
    pub(super) fn launch(&mut self, node: NodeId) {
        self.sessions += 1;
        let session = format!("s{}", self.sessions);
        self.executor
            .graph
            .start(node, &session, None, None)
            .unwrap();
        self.executor.fix_taken(node);
        // The decisions its ticket had at the start, as the executor notes them.
        let known = Executor::decisions_of(&self.node(node)).len();
        std::fs::write(
            review::side_file(&self.journal, "decisions", node.0),
            known.to_string(),
        )
        .unwrap();
    }

    /// The node `id` as the graph holds it.
    pub fn node(&self, id: NodeId) -> TaskNode {
        self.executor.graph.node(id).unwrap().clone()
    }

    pub(super) fn item_of(node: &TaskNode) -> String {
        node.ticket
            .as_deref()
            .and_then(super::super::pilot::tracked_item)
            .map(|(_, id)| id.to_owned())
            .unwrap_or_default()
    }

    /// Whether the item of `node` has a choice the person made.
    fn chosen(node: &TaskNode) -> bool {
        Executor::decisions_of(node)
            .iter()
            .any(|decision| decision.answer.is_some())
    }

    /// The scripted session of a design step, before the choice is made: two pages published,
    /// or two mockups left as files, and the question.
    fn design(&self, node: &TaskNode, agent: Agent, tree: &Path) {
        let journal = Journal::open(&self.journal).unwrap();
        let session = node.session_id.clone().unwrap_or_default();
        let item = Self::item_of(node);
        let mockup =
            |name: &str| format!("<html><title>{name}</title><body>{name} of {item}</body></html>");
        match agent {
            Agent::Designs => {
                let mut options = Vec::new();
                for name in ["Brutal", "Soft"] {
                    let page = format!("{}{item}", name.to_lowercase());
                    let page: String = page.chars().filter(char::is_ascii_alphanumeric).collect();
                    journal
                        .publish_artifact(&page, &session, name, "html", &mockup(name))
                        .unwrap();
                    options.push(format!("{name} (/a/{page})"));
                }
                let store = self.store();
                let mut sheet = Executor::sheet_of(node);
                sheet.decisions.push(tmrw_work::Decision {
                    question: "Which direction?".into(),
                    options,
                    recommended: None,
                    reversible: false,
                    why: None,
                    answer: None,
                    due_at: None,
                    asked_by: None,
                });
                store.set_sheet(&item, sheet).unwrap();
            }
            _ => {
                std::fs::create_dir_all(tree.join("docs/da")).unwrap();
                for name in ["Brutal", "Soft"] {
                    let file = format!("docs/da/{}.html", name.to_lowercase());
                    std::fs::write(tree.join(file), mockup(name)).unwrap();
                }
                self.says(
                    &journal,
                    &session,
                    "Deux directions :\n\n1. Brutal — contrastes forts\n2. Soft — pastels\n\n\
                     Laquelle préfères-tu ?",
                );
            }
        }
    }

    /// The session `session` ends on `text`.
    pub(super) fn says(&self, journal: &Journal, session: &str, text: &str) {
        journal.open_session(session, "/bench").unwrap();
        let said = tmrw_provider::Message {
            role: tmrw_provider::Role::Assistant,
            content: vec![tmrw_provider::ContentBlock::Text {
                text: text.into(),
                citations: Default::default(),
            }],
        };
        journal
            .append(session, &tmrw_provider::SharedMessage::new(&said))
            .unwrap();
    }

    /// The scripted session of a PR node works in its worktree.
    pub fn work(&self, node: NodeId) -> Agent {
        let node = self.node(node);
        let id = Self::item_of(&node);
        let agent = self.agents.get(&id).copied().unwrap_or(Agent::Commits);
        let tree = PathBuf::from(node.worktree.clone().unwrap());
        let chosen = Self::chosen(&node);
        if matches!(agent, Agent::Designs | Agent::DesignsInText) && !chosen {
            self.design(&node, agent, &tree);
        }
        if agent == Agent::AsksInText && !chosen {
            let journal = Journal::open(&self.journal).unwrap();
            let session = node.session_id.clone().unwrap_or_default();
            self.says(
                &journal,
                &session,
                "Should the export keep the old columns?",
            );
            return agent;
        }
        if agent == Agent::ReportsAndAsks {
            let journal = Journal::open(&self.journal).unwrap();
            let session = node.session_id.clone().unwrap_or_default();
            self.says(
                &journal,
                &session,
                &format!(
                    "Changé :\n- {id}.txt\n- src/b.rs\nTu veux que j'ajoute des tests ou on \
                     s'arrête là ?"
                ),
            );
        }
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
            let folder = tree.join(super::super::item_script::step_proof_dir(
                node.ticket.as_deref(),
                node.id.0,
            ));
            std::fs::create_dir_all(&folder).unwrap();
            for shot in super::super::item_script::CAPTURES {
                std::fs::write(folder.join(shot), b"png").unwrap();
            }
        }
        if agent != Agent::Crashes && agent != Agent::LeavesDirty {
            git(&tree, &["add", "-A"]);
            git(&tree, &["commit", "-qm", &format!("{id}: work")]);
        }
        agent
    }

    pub(super) fn card(&self, node: NodeId, stopped: bool, cause: Option<&str>) -> Card {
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
    pub fn end(&mut self, node: NodeId, stopped: bool, cause: Option<&str>) {
        let card = self.card(node, stopped, cause);
        let task = self.node(node);
        self.executor.follow(&task, &card).unwrap();
    }

    /// One beat of the daemon past the sessions: the decisions taken, the backlog settled.
    pub fn beat(&mut self) {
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
    pub(super) fn run(&mut self, node: NodeId) {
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
    pub fn settle(&mut self) {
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
    pub fn run_started(&mut self, node: NodeId) {
        match self.work(node) {
            Agent::Crashes => self.end(node, false, Some("exit 1: the model died")),
            _ => self.end(node, false, None),
        }
    }

    /// The pilot of the project is « Je valide »: every merge waits for the person.
    pub fn validate_by_hand(&self) {
        super::super::autopilot::ModesFile::new(self.journal.parent().unwrap())
            .set_pilot(
                &self.root.display().to_string(),
                tmrw_web_types::Pilot::Validate,
            )
            .unwrap();
    }

    /// The merge questions waiting in « À toi », by the node they ask for, with their ids.
    pub fn merge_questions(&self) -> Vec<(i64, String)> {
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
    pub fn merge_question(&self, node: NodeId) -> InboxEntry {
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
    pub fn answer_merge(&self, node: NodeId, choice: serde_json::Value) {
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

    /// Whether the page of the item `id` shows the merge of `node` as being checked.
    pub fn merge_checking(&self, id: &str, node: NodeId) -> bool {
        let steps = tmrw_store::ticket_steps(&self.journal)
            .unwrap()
            .remove(&self.ticket(id))
            .unwrap_or_default();
        super::review::merges_checking(&self.journal, &steps).contains(&node.0)
    }

    /// Whether the work of the item `id` is on the main branch.
    pub fn on_main(&self, id: &str) -> bool {
        git(&self.root, &["show", &format!("main:{id}.txt")])
            .is_some_and(|text| text == work_of(id))
    }

    /// The pending questions of the inbox about the item `id`.
    pub(super) fn asked(&self, id: &str) -> usize {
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
    /// Why the item `id` is blocked; empty when it is not.
    #[cfg(test)]
    pub(super) fn blocked_why(&self, id: &str) -> String {
        self.store()
            .items()
            .unwrap()
            .into_iter()
            .find(|item| item.id == id)
            .and_then(|item| item.fields.get(super::super::transitions::BLOCKED).cloned())
            .unwrap_or_default()
    }

    pub(super) fn yours(&self, id: &str) -> bool {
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
    pub fn check(&self) {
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
