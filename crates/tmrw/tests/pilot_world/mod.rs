//! The throwaway machine of the end-to-end tests of the pilot: a home of its own, a git project
//! with up to three items that wait on each other (B after A, C after B), the real daemon, and a
//! scripted model behind a local Chat Completions endpoint (nothing leaves the machine).
#![allow(dead_code, reason = "each test binary uses its part of the machine")]

use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

use serde_json::json;

#[path = "../fake_model/mod.rs"]
pub mod fake_model;
use fake_model::{FakeModel, Reply, Script, Seen};

/// How long the whole delivery may take; each wait is bounded by a condition, never a sleep.
const DEADLINE: Duration = Duration::from_secs(240);

/// An item of the backlog and what its executor does.
pub struct Item {
    /// What the executor writes in its file.
    pub key: &'static str,
    pub title: &'static str,
    pub file: &'static str,
}

pub const ITEMS: [Item; 3] = [
    Item {
        key: "alpha",
        title: "Add the alpha file",
        file: "alpha.txt",
    },
    Item {
        key: "beta",
        title: "Add the beta file",
        file: "beta.txt",
    },
    Item {
        key: "gamma",
        title: "Add the gamma file",
        file: "gamma.txt",
    },
];

/// An item that changes a screen: its executor also leaves a dev server the engine can shoot.
pub const SCREEN: Item = Item {
    key: "screen",
    title: "Restyle the home screen",
    file: "index.html",
};

/// What a request to the model was: its role and the item it works for.
#[derive(Clone, Debug)]
struct Request {
    kind: &'static str,
    item: Option<&'static str>,
    /// What the last tool answered, when the request follows a tool call: shown when a wait fails.
    #[allow(dead_code, reason = "read through Debug in the state of a failure")]
    tool: Option<String>,
}

/// The script of the pilot: answers as its roles expect.
struct PilotScript {
    world: PathBuf,
}

impl Script for PilotScript {
    fn answer(&self, request: &Seen) -> Reply {
        answer(&classify(request), &self.world)
    }
}

/// What the tests ask of the model of the pilot.
pub trait PilotModel {
    fn count(&self, kind: &str, item: &str) -> usize;
}

impl PilotModel for FakeModel {
    fn count(&self, kind: &str, item: &str) -> usize {
        self.requests()
            .iter()
            .map(classify)
            .filter(|request| request.kind == kind && request.item == Some(item))
            .count()
    }
}

/// The role of a request: the planner and the cold review answer through `StructuredOutput`, the
/// first turn of any other session is the executor of an item, the rest (tool results, the phases
/// of the item script) only say it is done.
fn classify(seen: &Seen) -> Request {
    let everything = seen.everything();
    // The item named first: a prompt names its own item before its neighbours and predecessors.
    let item = every_item()
        .filter_map(|item| everything.find(item.title).map(|at| (at, item.key)))
        .min()
        .map(|(_, key)| key);
    let kind = if let Some(properties) = seen.tool_properties("StructuredOutput") {
        if properties.get("prs").is_some() {
            "plan"
        } else if properties.get("blocking").is_some() {
            "review"
        } else {
            "structured"
        }
    } else if seen.first_user_text().contains("## Captures\n") {
        // The visual review: it names the captures of the step and answers with a verdict.
        "look"
    } else if seen.has_assistant_turn() {
        "turn"
    } else {
        "executor"
    };
    let tool = seen
        .last_tool_text()
        .map(|text| text.chars().take(400).collect());
    Request { kind, item, tool }
}

fn answer(request: &Request, world: &Path) -> Reply {
    let item = request
        .item
        .and_then(|key| every_item().find(|item| item.key == key));
    match (request.kind, item) {
        ("plan", Some(item)) => Reply::tool(
            "StructuredOutput",
            json!({ "prs": [{
                "key": "pr1", "title": item.title, "scope": item.file, "files": [item.file],
                "criteria": [{ "text": format!("{} holds {}", item.file, item.key),
                               "proof_command": format!("grep -qx {} {}", item.key, item.file) }],
            }]}),
        ),
        ("look", _) => Reply::say("The screen holds.\nVERDICT: ok"),
        ("review", _) => Reply::tool("StructuredOutput", json!({ "blocking": [], "notes": [] })),
        ("structured", _) => Reply::say("{}"),
        ("executor", Some(item)) => Reply::tool(
            "Bash",
            json!({ "command": work(item, world), "description": "do the item" }),
        ),
        _ => Reply::say("Done."),
    }
}

/// The shell of an executor: it logs that it ran, B waits for the gate the test opens once the
/// daemon has restarted (both in `$TMPDIR`, the one place outside its worktree the sandbox of the
/// Bash tool lets it write), then the file of the item is written and committed.
fn work(item: &Item, world: &Path) -> String {
    let runs = world.join("tmp/runs.log");
    let gate = world.join("tmp/gate");
    let wait = if item.key == "beta" {
        format!(
            "touch {waiting} && while [ ! -f {gate} ]; do sleep 0.1; done && ",
            waiting = world.join("tmp/waiting").display(),
            gate = gate.display()
        )
    } else {
        String::new()
    };
    let serve = if item.key == SCREEN.key {
        // A dev server the engine shoots: `npm run dev -- --port N` serves the page.
        "printf '%s\\n' '{\"scripts\":{\"dev\":\"node serve.js\"}}' > package.json && \
         printf '%s\\n' 'const http = require(\"node:http\"), fs = require(\"node:fs\");' \
         'const at = process.argv.indexOf(\"--port\");' \
         'http.createServer((q, r) => { r.setHeader(\"content-type\", \"text/html\"); \
r.end(fs.readFileSync(\"index.html\")); }).listen(Number(process.argv[at + 1]));' > serve.js && \
         git add package.json serve.js && "
    } else {
        ""
    };
    let content = if item.key == SCREEN.key {
        // The key alone on its line (the proof command), then the page.
        "screen' '<!doctype html><title>home</title><h1>home</h1>".to_owned()
    } else {
        item.key.to_owned()
    };
    // The session that shows the result of a screen works through the same script: only the first
    // time, before the page exists, is a run of the executor.
    let logged = if item.key == SCREEN.key {
        format!(
            "[ -f {file} ] || echo {id} >> {runs}",
            file = item.file,
            id = item.key,
            runs = runs.display()
        )
    } else {
        format!("echo {id} >> {runs}", id = item.key, runs = runs.display())
    };
    format!(
        "{logged} && {wait}{serve}printf '%s\\n' '{content}' > {file} && git add {file} && git commit -qm '{title}'",
        file = item.file,
        title = item.title,
    )
}

fn every_item() -> impl Iterator<Item = &'static Item> {
    ITEMS.iter().chain(std::iter::once(&SCREEN))
}

/// The throwaway machine: a home of its own, the project, the daemon.
pub struct World {
    dir: tempfile::TempDir,
    pub model: FakeModel,
    daemon: Option<Child>,
    /// The ids of the items filed, by key, in the order they were filed.
    ids: Vec<(&'static str, String)>,
    /// The `PATH` of the daemon and what it runs.
    path: std::ffi::OsString,
}

impl World {
    pub fn new() -> Self {
        Self::build(false)
    }

    /// The same machine with the model behind an endpoint that is not local: a local one takes the
    /// `Task` tool away and counts nothing, so the agents of an item and their cost need this one.
    pub fn new_remote() -> Self {
        Self::build(true)
    }

    fn build(remote: bool) -> Self {
        // Not under /tmp nor a cache folder: the daemon leaves those out of its projects.
        let dir = tempfile::Builder::new()
            .prefix("tmrw-autopilot.")
            .tempdir_in("/var/tmp")
            .unwrap();
        let model = FakeModel::start(PilotScript {
            world: dir.path().to_path_buf(),
        });
        let world = Self {
            dir,
            model,
            daemon: None,
            ids: Vec::new(),
            path: std::env::var_os("PATH").unwrap_or_default(),
        };
        for sub in [
            "home/config/tmrw",
            "home/data",
            "home/state",
            "home/cache",
            "run",
            "tmp",
        ] {
            std::fs::create_dir_all(world.path(sub)).unwrap();
        }
        std::fs::set_permissions(
            world.path("run"),
            std::os::unix::fs::PermissionsExt::from_mode(0o700),
        )
        .unwrap();
        std::fs::write(
            world.path("home/.gitconfig"),
            "[user]\n\tname = autopilot\n\temail = autopilot@example.test\n[init]\n\tdefaultBranch = main\n",
        )
        .unwrap();
        let web = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let (model, endpoints) = if remote {
            ("fake/claude-sonnet-5-5", world.model.endpoint_config())
        } else {
            (
                "mock/m",
                json!({ "mock": { "base_url": world.model.url(), "local": true, "models": ["m"] } }),
            )
        };
        let config = json!({
            "projects": { world.project().display().to_string(): { "level": "autopilot" } },
            "executorModel": model,
            "strongModel": model,
            "lightModel": model,
            "endpoints": endpoints,
            "web": { "port": web },
        });
        std::fs::write(
            world.path("home/config/tmrw/tmrw.jsonc"),
            serde_json::to_string_pretty(&config).unwrap(),
        )
        .unwrap();
        world.backlog();
        world
    }

    pub fn path(&self, sub: &str) -> PathBuf {
        self.dir.path().join(sub)
    }

    pub fn project(&self) -> PathBuf {
        self.path("proj")
    }

    /// The project: a git checkout without a remote, its code committed on `main`.
    pub fn backlog(&self) {
        std::fs::create_dir_all(self.project()).unwrap();
        std::fs::write(self.project().join("README.md"), "# demo\n").unwrap();
        // A design base, or the pilot files one to frame before the first item of an interface.
        std::fs::write(self.project().join("tokens.json"), "{}\n").unwrap();
        self.git(&["init", "-q"]);
        self.git(&["add", "-A"]);
        self.git(&["commit", "-qm", "demo"]);
    }

    /// The first `count` items, as `tmrw ticket add` files them, `.tmrw/` left uncommitted; each one
    /// waits for the one before, written in its file as the person would.
    pub fn tickets(&mut self, count: usize) {
        for item in ITEMS.iter().take(count) {
            self.file(item);
        }
    }

    /// The single item `item`, filed as `tmrw ticket add` does, `.tmrw/` left uncommitted.
    pub fn ticket(&mut self, item: &'static Item) {
        self.file(item);
    }

    fn file(&mut self, item: &'static Item) {
        {
            let added = self.tmrw(&["ticket", "add", item.title]);
            let said = self.said(&added);
            assert!(added.status.success(), "{said}");
            let id = said.split_once(':').unwrap().0.trim().to_owned();
            if let Some((_, before)) = self.ids.last().filter(|_| item.key != SCREEN.key) {
                let file = self.file_of(&id).unwrap();
                let text = std::fs::read_to_string(&file).unwrap();
                let (front, body) = text[4..].split_once("---\n").unwrap();
                std::fs::write(
                    &file,
                    format!("---\n{front}after:\n  - {before}\n---\n{body}"),
                )
                .unwrap();
            }
            self.ids.push((item.key, id));
        }
    }

    /// The id `tmrw ticket add` gave the item.
    pub fn id(&self, item: &Item) -> &str {
        self.ids
            .iter()
            .find(|(key, _)| *key == item.key)
            .map(|(_, id)| id.as_str())
            .unwrap()
    }

    pub fn file_of(&self, id: &str) -> Option<PathBuf> {
        std::fs::read_dir(self.project().join(".tmrw/backlog"))
            .ok()?
            .flatten()
            .map(|entry| entry.path())
            .find(|path| {
                path.file_name()
                    .is_some_and(|name| name.to_string_lossy().starts_with(&format!("{id}-")))
            })
    }

    pub fn git(&self, args: &[&str]) -> Option<String> {
        let out = self.command("git").args(args).output().unwrap();
        out.status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
    }

    /// A command in the project (beside it once it is deleted), with nothing of the real home.
    pub fn command(&self, program: &str) -> Command {
        let mut command = Command::new(program);
        let project = self.project();
        command
            .current_dir(if project.is_dir() {
                project
            } else {
                self.dir.path().to_path_buf()
            })
            .env_clear()
            .env("PATH", &self.path)
            .env("LANG", "C.UTF-8")
            .env("HOME", self.path("home"))
            .env("XDG_CONFIG_HOME", self.path("home/config"))
            .env("XDG_DATA_HOME", self.path("home/data"))
            .env("XDG_STATE_HOME", self.path("home/state"))
            .env("XDG_CACHE_HOME", self.path("home/cache"))
            .env("XDG_RUNTIME_DIR", self.path("run"))
            .env("TMPDIR", self.path("tmp"));
        command
    }

    pub fn tmrw(&self, args: &[&str]) -> Output {
        self.command(env!("CARGO_BIN_EXE_tmrw"))
            .args(args)
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }

    pub fn start(&mut self) {
        let log = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.path("daemon.out"))
            .unwrap();
        let child = self
            .command(env!("CARGO_BIN_EXE_tmrw"))
            .args(["daemon", "run"])
            .stdin(Stdio::null())
            .stdout(log.try_clone().unwrap())
            .stderr(log)
            .spawn()
            .unwrap();
        self.daemon = Some(child);
        self.until("the daemon answers", || {
            self.tmrw(&["daemon", "status"]).status.success()
        });
    }

    /// The daemon stops as an update restarts it: its sessions go on, the next one adopts them.
    pub fn restart(&mut self) {
        let stop = self.tmrw(&["daemon", "stop", "--keep-workers"]);
        assert!(stop.status.success(), "{}", self.said(&stop));
        let mut child = self.daemon.take().unwrap();
        let end = Instant::now() + Duration::from_secs(30);
        while child.try_wait().unwrap().is_none() {
            assert!(Instant::now() < end, "the daemon does not stop");
            std::thread::sleep(Duration::from_millis(50));
        }
        self.start();
    }

    pub fn said(&self, output: &Output) -> String {
        format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    }

    /// Waits until `condition` holds, up to the deadline of the test.
    pub fn until(&self, what: &str, condition: impl Fn() -> bool) {
        let end = Instant::now() + DEADLINE;
        while !condition() {
            let blocked = self
                .filed()
                .find(|item| self.status(item).as_deref() == Some("blocked"));
            assert!(
                blocked.is_none(),
                "{what}: {} is blocked\n{}",
                blocked.map_or("", |item| item.key),
                self.state()
            );
            assert!(
                Instant::now() < end,
                "{what}: not after {DEADLINE:?}\n{}",
                self.state()
            );
            std::thread::sleep(Duration::from_millis(200));
        }
    }

    fn filed(&self) -> impl Iterator<Item = &'static Item> + '_ {
        every_item().filter(|item| self.ids.iter().any(|(key, _)| *key == item.key))
    }

    /// The machine without any browser `tmrw` could use: the `PATH` of the daemon lacks the names
    /// of the system's browsers and a download is recorded as failed, so none is attempted.
    /// Before `start`.
    pub fn without_browser(&mut self) {
        let bin = self.path("bin");
        std::fs::create_dir_all(&bin).unwrap();
        const BROWSERS: [&str; 8] = [
            "chromium",
            "chromium-browser",
            "google-chrome",
            "google-chrome-stable",
            "chrome",
            "chrome-headless-shell",
            "microsoft-edge",
            "microsoft-edge-stable",
        ];
        for folder in std::env::split_paths(&self.path.clone()) {
            for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
                let name = entry.file_name();
                if BROWSERS.contains(&name.to_string_lossy().as_ref()) || !entry.path().is_file() {
                    continue;
                }
                let _ = std::os::unix::fs::symlink(entry.path(), bin.join(&name));
            }
        }
        self.path = bin.into_os_string();
        let shelf = self.path("home/data/tmrw/browser");
        std::fs::create_dir_all(&shelf).unwrap();
        std::fs::write(shelf.join("failed"), "no download in a test").unwrap();
    }

    /// The status of an item in the checkout of the project (`.tmrw/` is not committed).
    pub fn status(&self, item: &Item) -> Option<String> {
        status_in(&std::fs::read_to_string(self.file_of(self.id(item))?).ok()?)
    }

    pub fn pilot(&self) -> String {
        self.said(&self.tmrw(&["pilot", "status"]))
    }

    /// What to look at when a wait fails.
    pub fn state(&self) -> String {
        let statuses: Vec<String> = self
            .filed()
            .map(|item| format!("{}={:?}", item.key, self.status(item)))
            .collect();
        let daemon =
            std::fs::read_to_string(self.path("home/state/tmrw/daemon.log")).unwrap_or_default();
        let tail: Vec<&str> = daemon.lines().rev().take(60).collect();
        format!(
            "items: {}\npilot: {}\nlog of main:\n{}\nmodel: {:?}\ndaemon:\n{}",
            statuses.join(" "),
            self.pilot(),
            self.git(&["log", "--oneline", "main"]).unwrap_or_default(),
            self.model
                .requests()
                .iter()
                .map(classify)
                .collect::<Vec<_>>(),
            tail.into_iter().rev().collect::<Vec<_>>().join("\n"),
        )
    }

    pub fn runs(&self, item: &Item) -> usize {
        std::fs::read_to_string(self.path("tmp/runs.log"))
            .unwrap_or_default()
            .lines()
            .filter(|line| *line == item.key)
            .count()
    }
}

fn status_in(text: &str) -> Option<String> {
    text.lines()
        .find_map(|line| line.strip_prefix("status: "))
        .map(str::to_owned)
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = self.tmrw(&["daemon", "stop"]);
        if let Some(mut child) = self.daemon.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        // A failure keeps the machine for a look.
        if std::thread::panicking() {
            self.dir.disable_cleanup(true);
            eprintln!("kept: {}", self.dir.path().display());
        }
    }
}
