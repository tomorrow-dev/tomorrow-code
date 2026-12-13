//! The harness as tools (`Ticket`, `Review`, `Verify`), deferred: the request lists them after the
//! cache breakpoint and `ToolSearch` loads them, so the cached prefix is the same with them.

use std::path::{Path, PathBuf};
use std::sync::Weak;

use futures::future::BoxFuture;
use serde::Deserialize;
use serde_json::{Value, json};
use tmrw_provider::ToolSpec;
use tmrw_tools::{Forker, Steering, Tool};
use tmrw_work::{Decision, Item, TrackedStore};

pub const TICKET: &str = "Ticket";
pub const REVIEW: &str = "Review";
pub const VERIFY: &str = "Verify";

/// The variable the pilot sets on the session of a tracked ticket: `<root>#<id>`.
pub const TICKET_VAR: &str = "TMRW_TICKET";

const TICKET_DESCRIPTION: &str = "Read or update the tracked ticket of this session (or the one \
`id` names). `read`: its sheet and state. `answer`: set the answer of decision `index`. `ask`: \
add an open decision with its options and recommendation; it never blocks: take the recommended \
option and go on, unless `reversible` is false: then it waits for the person and you do not act on \
it. `split`: file the sub-tasks of the sheet as sub-tickets. Name a ticket to the person by its \
title, never by its id alone.";

const REVIEW_DESCRIPTION: &str = "Run the cold review of the current diff in a fresh context: \
returns the verdict (ok or block) and the findings of each reviewer.";

const VERIFY_DESCRIPTION: &str = "Run the project's declared verification (tmrw config or \
`tomorrow.proofs`, else the command CLAUDE.md or AGENTS.md names, else `.tomorrow-skills/check`): \
returns the command, its exit code and its last lines.";

fn spec(name: &str, description: &str, input_schema: Value) -> ToolSpec {
    ToolSpec {
        defer_loading: false,
        name: name.into(),
        description: description.into(),
        input_schema,
    }
}

/// `Ticket`: the sheet of a tracked item, read and written through the backlog.
pub struct Ticket {
    cwd: PathBuf,
    /// The ticket of the session, `(root, id)`, when the pilot started it for one.
    current: Option<(PathBuf, String)>,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Action {
    Read,
    Answer,
    Ask,
    Split,
}

#[derive(Deserialize)]
struct TicketInput {
    action: Action,
    id: Option<String>,
    index: Option<usize>,
    answer: Option<String>,
    question: Option<String>,
    #[serde(default)]
    options: Vec<String>,
    recommended: Option<String>,
    #[serde(default)]
    reversible: bool,
    why: Option<String>,
}

/// The ticket `(root, id)` a `TMRW_TICKET` value (`<root>#<id>`) names.
pub fn served_ticket(var: Option<&str>) -> Option<(PathBuf, String)> {
    var.and_then(|value| value.rsplit_once('#'))
        .map(|(root, id)| (PathBuf::from(root), id.to_owned()))
}

impl Ticket {
    /// The ticket of `TMRW_TICKET` when set, else only the ones an `id` names under `cwd`.
    pub fn new(cwd: PathBuf, var: Option<&str>) -> Self {
        Self {
            cwd,
            current: served_ticket(var),
        }
    }

    fn target(&self, id: Option<&str>) -> Result<(TrackedStore, String), String> {
        match (id, &self.current) {
            (Some(id), Some((root, current))) if id == current => {
                Ok((TrackedStore::open(root), id.to_owned()))
            }
            (Some(id), _) => Ok((TrackedStore::open(&self.cwd), id.to_owned())),
            (None, Some((root, id))) => Ok((TrackedStore::open(root), id.clone())),
            (None, None) => Err("This session serves no ticket: give its `id`.".to_owned()),
        }
    }

    fn item(store: &TrackedStore, id: &str) -> Result<Item, String> {
        store
            .items()
            .map_err(|e| e.to_string())?
            .into_iter()
            .find(|item| item.id == id)
            .ok_or_else(|| format!("No ticket `{id}` in the backlog."))
    }

    fn describe(item: &Item) -> String {
        let decisions = item
            .sheet
            .decisions
            .iter()
            .enumerate()
            .map(|(at, decision)| {
                let state = match &decision.answer {
                    Some(answer) => format!("answered: {answer}"),
                    None => match &decision.recommended {
                        Some(recommended) => format!("open, recommended: {recommended}"),
                        None => "open".to_owned(),
                    },
                };
                format!("{at}. {} ({state})", decision.question)
            });
        let subtasks = item
            .sheet
            .subtasks
            .iter()
            .map(|subtask| format!("- {}", subtask.title));
        let mut text = format!(
            "Ticket {}: {}\nStatus: {}",
            item.id,
            item.title,
            item.status.as_str()
        );
        let brief = item.sheet.brief();
        if !brief.is_empty() {
            text.push_str(&format!("\n{}", brief.lines().next().unwrap_or_default()));
        }
        for (title, lines) in [
            ("Decisions", decisions.collect::<Vec<_>>()),
            ("Sub-tasks", subtasks.collect()),
        ] {
            if !lines.is_empty() {
                text.push_str(&format!("\n{title}:\n{}", lines.join("\n")));
            }
        }
        text
    }

    fn run(&self, input: TicketInput) -> Result<String, String> {
        let (store, id) = self.target(input.id.as_deref())?;
        let item = Self::item(&store, &id)?;
        match input.action {
            Action::Read => Ok(Self::describe(&item)),
            Action::Answer => {
                let index = input.index.ok_or("`answer` needs the decision `index`.")?;
                let answer = input.answer.ok_or("`answer` needs the `answer`.")?;
                if index >= item.sheet.decisions.len() {
                    return Err(format!("Ticket {id} has no decision {index}."));
                }
                let mut sheet = item.sheet;
                sheet.decisions[index].answer = Some(answer.clone());
                store.set_sheet(&id, sheet).map_err(|e| e.to_string())?;
                Ok(format!("Decision {index} answered: {answer}"))
            }
            Action::Ask => {
                let question = input.question.ok_or("`ask` needs the `question`.")?;
                let mut sheet = item.sheet;
                sheet.decisions.push(Decision {
                    question,
                    options: input.options,
                    recommended: input.recommended,
                    reversible: input.reversible,
                    why: input.why,
                    answer: None,
                    due_at: None,
                });
                let index = sheet.decisions.len() - 1;
                let reversible = input.reversible;
                store.set_sheet(&id, sheet).map_err(|e| e.to_string())?;
                let title = item.title;
                Ok(match reversible {
                    true => format!(
                        "Decision {index} added to ticket « {title} ». Do not wait for it: take \
                         the recommended option and go on."
                    ),
                    false => format!(
                        "Decision {index} added to ticket « {title} ». It cannot be taken back, \
                         so it goes to the person: do not act on it. Finish and commit what does \
                         not depend on it, then stop; the work starts again with the answer."
                    ),
                })
            }
            Action::Split => {
                let made = store.split(&id).map_err(|e| e.to_string())?;
                Ok(match made.is_empty() {
                    true => "No new sub-task to file.".to_owned(),
                    false => made
                        .iter()
                        .map(|item| format!("Filed {}: {}", item.id, item.title))
                        .collect::<Vec<_>>()
                        .join("\n"),
                })
            }
        }
    }
}

impl Tool for Ticket {
    fn spec(&self) -> ToolSpec {
        spec(
            TICKET,
            TICKET_DESCRIPTION,
            json!({
                "type": "object",
                "properties": {
                    "action": {"type": "string", "enum": ["read", "answer", "ask", "split"]},
                    "id": {"type": "string", "description": "The ticket, when not the session's."},
                    "index": {"type": "integer", "minimum": 0},
                    "answer": {"type": "string"},
                    "question": {"type": "string"},
                    "options": {"type": "array", "items": {"type": "string"}},
                    "recommended": {"type": "string"},
                    "reversible": {"type": "boolean"},
                    "why": {"type": "string"},
                },
                "required": ["action"],
                "additionalProperties": false,
            }),
        )
    }

    fn call(&self, input: Value) -> BoxFuture<'_, Result<String, String>> {
        Box::pin(async move {
            let input = serde_json::from_value(input)
                .map_err(|e| format!("{TICKET}: invalid input: {e}"))?;
            self.run(input)
        })
    }
}

/// `Review`: the cold reviewers of delivery, run on demand; a general agent when none is declared.
pub struct Review {
    forker: Weak<dyn Forker>,
}

impl Review {
    pub fn new(forker: Weak<dyn Forker>) -> Self {
        Self { forker }
    }
}

impl Tool for Review {
    fn spec(&self) -> ToolSpec {
        spec(
            REVIEW,
            REVIEW_DESCRIPTION,
            json!({"type": "object", "properties": {}, "additionalProperties": false}),
        )
    }

    fn call(&self, _input: Value) -> BoxFuture<'_, Result<String, String>> {
        Box::pin(async move {
            let forker = self.forker.upgrade().ok_or("The session is ending.")?;
            let mut judges = forker.judges();
            if judges.is_empty() {
                judges.push("general-purpose".to_owned());
            }
            let mut reports = Vec::new();
            let mut blocked = false;
            for judge in judges {
                let report = forker
                    .fork(
                        &judge,
                        "Cold review",
                        tmrw_core::COLD_REVIEW_TASK.into(),
                        Steering::default(),
                    )
                    .await
                    .unwrap_or_else(|error| format!("The review failed: {error}"));
                blocked |= !tmrw_core::review_approves(&report);
                reports.push(format!("## {judge}\n{report}"));
            }
            let verdict = if blocked { "block" } else { "ok" };
            Ok(format!("VERDICT: {verdict}\n\n{}", reports.join("\n\n")))
        })
    }

    fn deadline(&self) -> Option<std::time::Duration> {
        None
    }
}

/// `Verify`: the project's declared verification.
pub struct Verify {
    cwd: PathBuf,
    proofs: tmrw_core::Mechanics,
}

/// The lines of output `Verify` returns.
const TAIL: usize = 30;

impl Verify {
    pub fn new(cwd: PathBuf, proofs: tmrw_core::Mechanics) -> Self {
        Self { cwd, proofs }
    }

    /// The commands to run, in the order of the declarations: the first source that has some.
    fn commands(&self) -> Vec<String> {
        let configured = tmrw_config::Dirs::from_env().ok().and_then(|dirs| {
            tmrw_config::Config::load(&self.cwd, dirs.config())
                .delivery_check()
                .ok()
                .flatten()
                .map(str::to_owned)
        });
        if let Some(command) = configured {
            return vec![command];
        }
        let proofs = self.proofs.proofs(&base(&self.cwd));
        if !proofs.is_empty() {
            return proofs;
        }
        if let Some(command) = ["CLAUDE.md", "AGENTS.md"]
            .iter()
            .find_map(|file| named_check(&self.cwd.join(file)))
        {
            return vec![command];
        }
        let skill = self.cwd.join(".tomorrow-skills/check");
        match skill.is_file() {
            true => vec![skill.display().to_string()],
            false => inferred_below(&self.cwd),
        }
    }
}

/// The commands the manifests of the project at `cwd` imply when nothing declares any: the
/// `check` and `test` scripts of `package.json`, `cargo check`, `go test ./...`.
fn inferred(cwd: &Path) -> Vec<String> {
    let has = |name: &str| cwd.join(name).is_file();
    if let Some(manifest) = std::fs::read_to_string(cwd.join("package.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
    {
        let runner = if has("pnpm-lock.yaml") {
            "pnpm"
        } else if has("yarn.lock") {
            "yarn"
        } else if has("bun.lockb") || has("bun.lock") {
            "bun run"
        } else {
            "npm run"
        };
        let scripts: Vec<String> = ["check", "test"]
            .iter()
            .filter(|script| manifest["scripts"][**script].is_string())
            .map(|script| format!("{runner} {script}"))
            .collect();
        if !scripts.is_empty() {
            return scripts;
        }
    }
    [
        ("Cargo.toml", "cargo check --all-targets"),
        ("go.mod", "go test ./..."),
        ("pyproject.toml", "pytest"),
    ]
    .iter()
    .find(|(manifest, _)| has(manifest))
    .map(|(_, command)| vec![(*command).to_owned()])
    .unwrap_or_default()
}

/// [`inferred`] at `cwd`, or else in the folders of a monorepo two levels down (`web/app`,
/// `backend`), each run from its folder.
fn inferred_below(cwd: &Path) -> Vec<String> {
    let here = inferred(cwd);
    if !here.is_empty() {
        return here;
    }
    let children = |dir: &Path| -> Vec<PathBuf> {
        let mut dirs: Vec<PathBuf> = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                path.is_dir()
                    && path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|name| {
                            !name.starts_with('.')
                                && !matches!(name, "node_modules" | "target" | "dist")
                        })
            })
            .collect();
        dirs.sort();
        dirs
    };
    let mut commands = Vec::new();
    for child in children(cwd) {
        let mut found = inferred(&child)
            .into_iter()
            .map(|command| (child.clone(), command))
            .collect::<Vec<_>>();
        if found.is_empty() {
            found = children(&child)
                .into_iter()
                .flat_map(|grand| {
                    inferred(&grand)
                        .into_iter()
                        .map(move |c| (grand.clone(), c))
                })
                .collect();
        }
        for (dir, command) in found {
            let relative = dir.strip_prefix(cwd).unwrap_or(&dir).display().to_string();
            commands.push(format!("cd '{relative}' && {command}"));
        }
    }
    commands
}

/// Where the branch left the default one: what the proofs compare with.
fn base(cwd: &Path) -> String {
    std::process::Command::new("git")
        .args(["merge-base", "HEAD", "origin/main"])
        .current_dir(cwd)
        .output()
        .ok()
        .filter(|out| out.status.success())
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_owned())
        .unwrap_or_else(|| "HEAD".to_owned())
}

/// The first command in backticks on a line of `file` that speaks of verification.
fn named_check(file: &Path) -> Option<String> {
    let text = std::fs::read_to_string(file).ok()?;
    text.lines()
        .filter(|line| {
            let line = line.to_lowercase();
            ["verif", "v\u{e9}rif", "check"]
                .iter()
                .any(|word| line.contains(word))
        })
        .find_map(|line| {
            let (_, rest) = line.split_once('`')?;
            let (command, _) = rest.split_once('`')?;
            (command.contains(' ') && !command.trim().is_empty()).then(|| command.trim().to_owned())
        })
}

impl Tool for Verify {
    fn spec(&self) -> ToolSpec {
        spec(
            VERIFY,
            VERIFY_DESCRIPTION,
            json!({"type": "object", "properties": {}, "additionalProperties": false}),
        )
    }

    fn call(&self, _input: Value) -> BoxFuture<'_, Result<String, String>> {
        Box::pin(async move {
            let commands = self.commands();
            if commands.is_empty() {
                return Err(
                    "The project declares no verification and no manifest implies one: run its \
                     checks with Bash."
                        .to_owned(),
                );
            }
            let mut reports = Vec::new();
            for command in commands {
                let out = tokio::process::Command::new("sh")
                    .args(["-c", &command])
                    .current_dir(&self.cwd)
                    .output()
                    .await
                    .map_err(|e| format!("`{command}` did not start: {e}"))?;
                let text = format!(
                    "{}{}",
                    String::from_utf8_lossy(&out.stdout),
                    String::from_utf8_lossy(&out.stderr)
                );
                let lines: Vec<&str> = text.lines().collect();
                let tail = lines[lines.len().saturating_sub(TAIL)..].join("\n");
                let code = out
                    .status
                    .code()
                    .map_or("signal".to_owned(), |c| c.to_string());
                let failed = !out.status.success();
                reports.push(format!("$ {command}\nexit {code}\n{tail}"));
                if failed {
                    break;
                }
            }
            Ok(reports.join("\n\n"))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verify_infers_the_command_from_the_manifests() {
        let dir = tempfile::tempdir().unwrap();
        assert!(inferred(dir.path()).is_empty());
        std::fs::write(dir.path().join("Cargo.toml"), "").unwrap();
        assert_eq!(inferred(dir.path()), ["cargo check --all-targets"]);
        std::fs::write(
            dir.path().join("package.json"),
            r#"{"scripts":{"test":"vitest","check":"tsc"}}"#,
        )
        .unwrap();
        std::fs::write(dir.path().join("pnpm-lock.yaml"), "").unwrap();
        assert_eq!(inferred(dir.path()), ["pnpm check", "pnpm test"]);
        let mono = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(mono.path().join("web/app")).unwrap();
        std::fs::write(mono.path().join("web/app/go.mod"), "").unwrap();
        assert_eq!(
            inferred_below(mono.path()),
            ["cd 'web/app' && go test ./..."]
        );
    }

    fn store_with_ticket() -> (tempfile::TempDir, String) {
        let dir = tempfile::tempdir().unwrap();
        let store = TrackedStore::open(dir.path());
        let item = store
            .create_item(tmrw_work::NewItem {
                title: "Ship it".into(),
                ..tmrw_work::NewItem::default()
            })
            .unwrap();
        (dir, item.id)
    }

    fn call(tool: &Ticket, input: Value) -> Result<String, String> {
        tool.run(serde_json::from_value(input).unwrap())
    }

    #[test]
    fn ask_then_answer_writes_the_sheet_of_the_session_ticket() {
        let (dir, id) = store_with_ticket();
        let var = format!("{}#{id}", dir.path().display());
        let tool = Ticket::new(PathBuf::from("/nowhere"), Some(&var));
        let asked = call(
            &tool,
            json!({"action": "ask", "question": "which?", "options": ["a", "b"], "recommended": "a"}),
        )
        .unwrap();
        assert!(asked.starts_with("Decision 0 added"), "{asked}");
        let read = call(&tool, json!({"action": "read"})).unwrap();
        assert!(read.contains("0. which? (open, recommended: a)"), "{read}");
        let answered = call(
            &tool,
            json!({"action": "answer", "index": 0, "answer": "b"}),
        )
        .unwrap();
        assert_eq!(answered, "Decision 0 answered: b");
        let item = Ticket::item(&TrackedStore::open(dir.path()), &id).unwrap();
        assert_eq!(item.sheet.decisions[0].answer.as_deref(), Some("b"));
        assert_eq!(item.title, "Ship it");
        assert!(
            call(
                &tool,
                json!({"action": "answer", "index": 3, "answer": "x"})
            )
            .is_err()
        );
    }

    #[test]
    fn without_a_session_ticket_an_id_is_needed() {
        let (dir, id) = store_with_ticket();
        let tool = Ticket::new(dir.path().to_path_buf(), None);
        assert!(call(&tool, json!({"action": "read"})).is_err());
        assert!(
            call(&tool, json!({"action": "read", "id": id}))
                .unwrap()
                .contains("Ship it")
        );
    }

    #[test]
    fn the_check_named_in_the_instructions_is_found() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("CLAUDE.md");
        std::fs::write(
            &file,
            "# x\nRun `cargo check -p x` before each push (verification).\n",
        )
        .unwrap();
        assert_eq!(named_check(&file).as_deref(), Some("cargo check -p x"));
    }
}
