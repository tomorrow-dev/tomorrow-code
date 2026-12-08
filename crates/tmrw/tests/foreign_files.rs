//! tmrw never creates, changes or removes a file of Claude Code, Codex or another tool
//! (`CLAUDE.md`, `AGENTS.md`, `.claude/`, `.codex/`, `~/.claude.json`): it reads them, and writes in
//! `.tmrw/`, `~/.config/tmrw` and its data folders. A project and a `HOME` hold files of those tools;
//! the commands that write run on them; the test fails if one of those files changes (content or
//! modification time) or if a file or folder appears among them.
//!
//! The commands are those of the binary, run from `tmrw` itself: no script is written then executed
//! (ETXTBSY, see the CLAUDE.md of the repository).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::SystemTime;

type Snapshot = BTreeMap<PathBuf, Option<(Vec<u8>, SystemTime)>>;

/// The folders and files of other tools, under `base`, as `(relative path, content, mtime)`; a
/// folder has no content.
fn watch(base: &Path, names: &[&str], found: &mut Snapshot) {
    fn walk(path: &Path, found: &mut Snapshot) {
        let Ok(meta) = fs::symlink_metadata(path) else {
            return;
        };
        if meta.is_dir() {
            found.insert(path.to_path_buf(), None);
            let mut entries: Vec<_> = fs::read_dir(path)
                .map(|entries| entries.flatten().map(|entry| entry.path()).collect())
                .unwrap_or_default();
            entries.sort();
            for entry in entries {
                walk(&entry, found);
            }
        } else {
            found.insert(
                path.to_path_buf(),
                Some((fs::read(path).unwrap_or_default(), meta.modified().unwrap())),
            );
        }
    }
    for name in names {
        walk(&base.join(name), found);
    }
    // A name that does not exist yet must not appear either: its parent is listed.
    if let Ok(entries) = fs::read_dir(base) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let theirs = names.iter().any(|known| *known == name)
                || [
                    ".claude",
                    ".codex",
                    ".gemini",
                    ".claude.json",
                    "CLAUDE.md",
                    "AGENTS.md",
                ]
                .contains(&name.as_str())
                || name == "CLAUDE.local.md";
            if theirs {
                walk(&entry.path(), found);
            }
        }
    }
}

struct World {
    dir: tempfile::TempDir,
}

impl World {
    fn new() -> Self {
        let world = Self {
            dir: tempfile::tempdir().unwrap(),
        };
        let (home, project) = (world.home(), world.project());
        let put = |base: &Path, path: &str, text: &str| {
            let file = base.join(path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text).unwrap();
        };
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(&project).unwrap();
        for (path, text) in [
            (
                ".claude/settings.json",
                r#"{"model": "opus", "enabledPlugins": {}}"#,
            ),
            (".claude/CLAUDE.md", "be brief\n"),
            (".claude/keybindings.json", r#"{"bindings": []}"#),
            (
                ".claude/agents/a.md",
                "---\nname: a\ndescription: A\nmemory: user\n---\nDo.\n",
            ),
            (".claude/commands/c.md", "Hello\n"),
            (
                ".claude/skills/s/SKILL.md",
                "---\nname: s\ndescription: S\n---\nBody.\n",
            ),
            (".claude/projects/-x/memory/MEMORY.md", "- [a](a.md)\n"),
            (
                ".claude.json",
                r#"{"numStartups": 3, "mcpServers": {"theirs": {"command": "true"}}}"#,
            ),
            (".codex/AGENTS.md", "codex rules\n"),
            (
                ".codex/config.toml",
                "model = \"x\"\n[mcp_servers.cx]\ncommand = \"true\"\n",
            ),
            (".codex/prompts/p.md", "A prompt\n"),
            (
                ".codex/skills/cs/SKILL.md",
                "---\nname: cs\ndescription: C\n---\nBody.\n",
            ),
            (".codex/rules/default.rules", "# rules\n"),
        ] {
            put(&home, path, text);
        }
        for (path, text) in [
            ("CLAUDE.md", "project rules\n"),
            ("CLAUDE.local.md", "mine\n"),
            ("AGENTS.md", "agents rules\n"),
            (
                ".mcp.json",
                r#"{"mcpServers": {"shared": {"command": "true"}}}"#,
            ),
            (".claude/settings.json", r#"{"model": "sonnet"}"#),
            (
                ".claude/settings.local.json",
                r#"{"outputStyle": "default"}"#,
            ),
            (".claude/scheduled_tasks.json", r#"{"tasks": []}"#),
            (".claude/rules/r.md", "a rule\n"),
            (
                ".claude/agents/p.md",
                "---\nname: p\ndescription: P\nmemory: project\n---\nDo.\n",
            ),
            (
                ".claude/skills/ps/SKILL.md",
                "---\nname: ps\ndescription: P\n---\nBody.\n",
            ),
            (".codex/rules/project.rules", "# rules\n"),
        ] {
            put(&project, path, text);
        }
        // The files are older than anything the run could write, so that a rewrite shows in the
        // modification time even when the content does not change.
        let past = SystemTime::now() - std::time::Duration::from_secs(3600);
        for base in [&home, &project] {
            let mut files = Snapshot::new();
            watch(base, &[], &mut files);
            for (path, content) in files {
                if content.is_some() {
                    fs::File::options()
                        .write(true)
                        .open(path)
                        .unwrap()
                        .set_modified(past)
                        .unwrap();
                }
            }
        }
        world
    }

    fn home(&self) -> PathBuf {
        self.dir.path().join("home")
    }

    fn project(&self) -> PathBuf {
        self.dir.path().join("project")
    }

    fn snapshot(&self) -> Snapshot {
        let mut found = Snapshot::new();
        for base in [self.home(), self.project()] {
            watch(&base, &[], &mut found);
        }
        found
    }

    /// Runs `tmrw args` in the project, `HOME` the witness one, with no variable that would send
    /// it to another folder.
    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_tmrw"))
            .args(args)
            .current_dir(self.project())
            .env_clear()
            .env("HOME", self.home())
            .env("PATH", "/usr/bin:/bin")
            .output()
            .unwrap()
    }
}

fn changes(before: &Snapshot, after: &Snapshot) -> Vec<String> {
    let mut problems = Vec::new();
    for (path, was) in before {
        match after.get(path) {
            None => problems.push(format!("removed: {}", path.display())),
            Some(now) if now != was => problems.push(format!("changed: {}", path.display())),
            Some(_) => {}
        }
    }
    for path in after.keys().filter(|path| !before.contains_key(*path)) {
        problems.push(format!("appeared: {}", path.display()));
    }
    problems
}

#[test]
fn the_commands_that_write_never_touch_the_files_of_another_tool() {
    let world = World::new();
    let before = world.snapshot();
    let market = world.dir.path().join("market");
    fs::create_dir_all(market.join(".claude-plugin")).unwrap();
    fs::create_dir_all(market.join("demo/.claude-plugin")).unwrap();
    fs::write(
        market.join(".claude-plugin/marketplace.json"),
        r#"{"name":"mk","owner":{"name":"me"},"plugins":[{"name":"demo","source":"./demo"}]}"#,
    )
    .unwrap();
    fs::write(
        market.join("demo/.claude-plugin/plugin.json"),
        r#"{"name":"demo","version":"1.0.0"}"#,
    )
    .unwrap();
    let market_path = market.display().to_string();

    let commands: Vec<Vec<&str>> = vec![
        // Scheduled tasks: the durable file and its lock.
        vec!["schedule", "add", "0 9 * * 1-5", "Check", "the", "build"],
        vec!["schedule", "list"],
        // MCP servers in each scope, then one removed.
        vec!["mcp", "add", "one", "true", "-s", "project"],
        vec!["mcp", "add", "two", "true", "-s", "user"],
        vec!["mcp", "add", "three", "true", "-s", "local"],
        vec!["mcp", "remove", "one", "-s", "project"],
        // What is kept from the other tools.
        vec!["import"],
        // The rules of the classifier of the auto mode.
        vec!["auto-mode", "reset"],
        // Plugins: marketplace, install, enable, disable, uninstall.
        vec!["plugin", "marketplace", "add", &market_path],
        vec!["plugin", "install", "demo@mk"],
        vec!["plugin", "disable", "demo@mk"],
        vec!["plugin", "enable", "demo@mk"],
        vec!["plugin", "uninstall", "demo@mk"],
        // Settings, and what a session writes for a command typed in it.
        vec!["config", "set", "lang", "en"],
        vec!["-p", "/output-style Concise"],
        vec!["-p", "/skills"],
        // The rules `/fewer-permission-prompts` proposes and saves go to `.tmrw/`, never to `.claude/settings`.
        vec!["-p", "/fewer-permission-prompts"],
        vec!["-p", "/fewer-permission-prompts apply all"],
    ];
    for args in commands {
        let out = world.run(&args);
        let after = world.snapshot();
        let problems = changes(&before, &after);
        assert!(
            problems.is_empty(),
            "`tmrw {}` wrote in the files of another tool: {problems:#?}\nstdout: {}\nstderr: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr),
        );
    }
    // The commands did write, in the folders of tmrw.
    let (home, project) = (world.home(), world.project());
    for file in [
        project.join(".tmrw/scheduled_tasks.json"),
        project.join(".tmrw/mcp.json"),
        home.join(".config/tmrw/mcp.json"),
        home.join(".config/tmrw/AGENTS.md"),
        home.join(".config/tmrw/commands/p.md"),
        home.join(".config/tmrw/skills/cs"),
        home.join(".config/tmrw/plugins/known_marketplaces.json"),
        project.join(".tmrw/tmrw.local.jsonc"),
    ] {
        assert!(file.exists(), "{} was not written", file.display());
    }
}

#[test]
fn the_tasks_the_commands_wrote_are_in_the_folders_of_tmrw() {
    let world = World::new();
    let out = world.run(&["schedule", "add", "0 9 * * 1-5", "Check", "the", "build"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(world.project().join(".tmrw/scheduled_tasks.json").is_file());
    let theirs = fs::read_to_string(world.project().join(".claude/scheduled_tasks.json")).unwrap();
    assert_eq!(theirs, r#"{"tasks": []}"#);

    let out = world.run(&["mcp", "add", "two", "true", "-s", "user"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(world.home().join(".config/tmrw/mcp.json").is_file());
}

#[test]
fn the_logins_of_other_tools_are_read_never_renewed_in_place() {
    let world = World::new();
    let home = world.home();
    for (path, text) in [
        (
            ".claude/.credentials.json",
            r#"{"claudeAiOauth": {"accessToken": "a", "refreshToken": "r", "expiresAt": 1000}}"#,
        ),
        (
            ".codex/auth.json",
            r#"{"auth_mode": "chatgpt", "tokens": {"access_token": "a", "refresh_token": "r"}}"#,
        ),
        (
            ".gemini/oauth_creds.json",
            r#"{"access_token": "a", "refresh_token": "r", "expiry_date": 1000}"#,
        ),
    ] {
        let file = home.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, text).unwrap();
        fs::File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_modified(SystemTime::now() - std::time::Duration::from_secs(3600))
            .unwrap();
    }
    let before = world.snapshot();
    for args in [
        vec!["auth", "import", "--source", "claude-code"],
        vec!["auth", "import", "--source", "codex"],
        vec!["auth", "import", "--source", "gemini-cli"],
        vec!["auth", "list"],
        vec!["-p", "hi"],
        vec!["-p", "hi", "--provider", "openai"],
        vec!["-p", "hi", "--provider", "gemini"],
    ] {
        let out = world.run(&args);
        let problems = changes(&before, &world.snapshot());
        assert!(
            problems.is_empty(),
            "`tmrw {}` wrote a login of another tool: {problems:#?}\nstderr: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr),
        );
    }
    let out = world.run(&["-p", "hi"]);
    let said =
        String::from_utf8_lossy(&out.stderr).into_owned() + &String::from_utf8_lossy(&out.stdout);
    assert!(said.contains("tmrw login"), "{said}");
}
