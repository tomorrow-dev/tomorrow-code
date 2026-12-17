//! The end of a PR node: the guard (the proof commands of its criteria), the cold reviewer on the
//! diff since the base, and the merge of a green PR. What the executor files in the graph stays
//! with `autonomy`; this holds what runs a command or reads a verdict.

use std::path::{Path, PathBuf};
use std::process::Command;

use tmrw_context::AgentRole;
use tmrw_store::{Criterion, MissionLedger};
use super::manifest::{self, Manifest};

/// Where the diff of a PR starts when the repository does not say its default branch.
const FALLBACK: &str = "origin/main";
/// How many executors a PR gets before it fails.
pub(super) const ATTEMPTS: u32 = 3;
/// The issue of a PR node whose attempts failed twice in a row on the same cause: it stops there
/// and the pilot of its project waits for the person.
pub(super) const SAME_TWICE: &str = "same failure twice";
/// The title of a review node starts with this, then the id of the PR node it judges.
const REVIEW_OF: &str = "review of node ";
/// Files whose change is a new dependency: a person decides before the merge.
const LOCKS: [&str; 7] = [
    "Cargo.lock",
    "package-lock.json",
    "pnpm-lock.yaml",
    "yarn.lock",
    "bun.lockb",
    "uv.lock",
    "go.sum",
];

/// What a reviewer concluded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Verdict {
    Ok,
    Block,
}

impl Verdict {
    /// The last `VERDICT:` line of `text`; a text without one blocks.
    pub(super) fn of(text: &str) -> Self {
        let last = text
            .lines()
            .rev()
            .find_map(|line| line.trim().strip_prefix("VERDICT:"));
        match last.map(|rest| rest.trim().to_ascii_lowercase()) {
            Some(word) if word == "ok" => Self::Ok,
            _ => Self::Block,
        }
    }
}

/// The review node title that judges the PR node `node`, with `scope` under it.
pub(super) fn review_title(node: i64, scope: &str) -> String {
    format!("{REVIEW_OF}{node}\n\n{scope}")
}

/// The PR node a review node title names.
pub(super) fn reviewed(title: &str) -> Option<i64> {
    title
        .lines()
        .next()?
        .strip_prefix(REVIEW_OF)?
        .trim()
        .parse()
        .ok()
}

/// The task of a reviewer session on the PR scoped by `scope`, whose diff starts at `base`.
pub(super) fn reviewer_prompt(scope: &str, criteria: &[Criterion], base: &str) -> String {
    let judged: String = criteria
        .iter()
        .filter(|criterion| criterion.proof_command.is_none())
        .map(|criterion| format!("- {}: {}\n", criterion.id, criterion.text))
        .collect();
    format!(
        "{}Review the diff of this worktree since `{base}` (`git diff {base}...HEAD`).\n\n## Scope\n{scope}\n\n## Criteria you judge\n{}{NO_WORKAROUND}",
        AgentRole::reviewer().render(),
        if judged.is_empty() { "none\n" } else { &judged }
    )
}

/// What the reviewer blocks whatever the scope (fwo6): brained 145af10 built « a gallery of
/// states for the visual review without a browser on the VPS ».
const NO_WORKAROUND: &str = "\n## A workaround is never delivered\nA change that builds in the \
project a workaround for a capability this machine lacks (a gallery of states, a page, a mode, a \
script or a fake made to review or prove without a browser, a capture tool or a service) is \
outside every scope: `VERDICT: block`, whatever else the diff does.\n";

/// How many times the visual reviewer may send an item back to work: the next `brut` hands it to
/// the person.
pub(super) const VISUAL_ROUNDS: u32 = 2;

/// The task of the visual reviewer of an item of the interface: the grid, the card and the
/// captures of its proof folder `proof`, nothing else.
pub(super) fn visual_prompt(card: &str, proof: &str) -> String {
    let shots: String = ["desktop.png", "mobile.png", "dark.png"]
        .iter()
        .map(|shot| format!("- `{proof}/{shot}`\n"))
        .collect();
    format!(
        "{}\n\n## Captures\n{shots}(a capture that does not exist is missing)\n\n## Card\n{card}\n",
        tmrw_core::VISUAL_REVIEW_TASK
    )
}

/// A criterion whose proof command is red: it failed, or it could not run here.
#[derive(Debug, Clone)]
pub(super) struct RedProof {
    pub(super) criterion: Criterion,
    /// The tool the environment lacks when the proof could not run, `None` when it failed.
    missing: Option<String>,
    /// The end of what the command wrote, when it failed.
    output: String,
}

impl RedProof {
    /// What the next attempt reads of this proof: its command and the end of its output.
    pub(super) fn told(&self) -> String {
        let command = self.criterion.proof_command.as_deref().unwrap_or_default();
        told(command, &self.output)
    }

    /// The line of a report on this proof: the criterion, then why it is red.
    pub(super) fn line(&self) -> String {
        let why = match &self.missing {
            None => "proof failed".to_owned(),
            Some(tool) => format!(
                "proof cannot run here, {}: environment",
                Self::lacking(tool)
            ),
        };
        format!("- {}: {} ({why})", self.criterion.id, self.criterion.text)
    }

    /// What the environment lacks, in words.
    fn lacking(tool: &str) -> String {
        if tool.is_empty() {
            "command not found".to_owned()
        } else {
            format!("{tool} not found")
        }
    }
}

/// The proof commands of `criteria`, criteria of `mission`, run in `worktree` with the variables
/// `env` over those of the daemon; each outcome is recorded. Returns the red ones: a proof that
/// cannot run here (a tool is missing) proves nothing, it is red with the environment as cause.
pub(super) fn run_proofs(
    ledger: &MissionLedger,
    mission: &str,
    criteria: Vec<Criterion>,
    worktree: &Path,
    env: &[(String, String)],
) -> Result<Vec<RedProof>, tmrw_store::Error> {
    let mut red = Vec::new();
    let view = BranchView::of(worktree);
    for criterion in criteria {
        let Some(command) = &criterion.proof_command else {
            continue;
        };
        let script = BranchView::script(view.as_ref(), command);
        let (outcome, output) = Proof::told(&script, worktree, env);
        let passes = outcome == Proof::Passes;
        ledger.record_proof(mission, &criterion.id, passes)?;
        let said = match &outcome {
            Proof::Passes => "passes".to_owned(),
            Proof::Fails => "fails".to_owned(),
            Proof::Unrunnable(tool) => format!(
                "cannot run here ({}): red, environment",
                RedProof::lacking(tool)
            ),
        };
        ledger.engine_fact(
            mission,
            &format!("proof `{command}` of {} {said}", criterion.id),
        )?;
        let missing = match outcome {
            Proof::Passes => continue,
            Proof::Fails => None,
            Proof::Unrunnable(tool) => Some(tool),
        };
        red.push(RedProof {
            criterion,
            missing,
            output,
        });
    }
    Ok(red)
}

fn git(worktree: &Path, args: &[&str]) -> Option<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(worktree)
        .args(args)
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Where the diff of a PR of `worktree` starts: the default branch of `origin` (`origin/HEAD`,
/// else what `gh` says), `origin/main` when neither tells.
pub(super) fn base(worktree: &Path) -> String {
    base_with(worktree, "gh")
}

fn base_with(worktree: &Path, gh: &str) -> String {
    if !crate::projects::ready::has_origin(worktree)
        && let Some((_, branch)) = checkout_of(worktree)
    {
        return branch;
    }
    let named = |out: String| Some(out.trim().to_owned()).filter(|name| !name.is_empty());
    git(
        worktree,
        &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"],
    )
    .and_then(named)
    .or_else(|| {
        let output = Command::new(gh)
            .args(["repo", "view", "--json", "defaultBranchRef"])
            .args(["-q", ".defaultBranchRef.name"])
            .current_dir(worktree)
            .output()
            .ok()
            .filter(|output| output.status.success())?;
        named(String::from_utf8_lossy(&output.stdout).into_owned())
            .map(|branch| format!("origin/{branch}"))
    })
    .unwrap_or_else(|| FALLBACK.to_owned())
}

/// The commit the change of `worktree` starts from: its merge-base with the target branch.
pub(super) fn merge_base(worktree: &Path) -> Option<String> {
    git(worktree, &["merge-base", &base(worktree), "HEAD"]).map(|out| out.trim().to_owned())
}

/// Whether the target branch moved on since the branch of `worktree` left it: merged as it is,
/// the branch would land on code it was never checked with.
pub(super) fn behind_base(worktree: &Path) -> bool {
    git(
        worktree,
        &["rev-list", "--count", &format!("HEAD..{}", base(worktree))],
    )
    .is_some_and(|count| count.trim().parse::<u64>().is_ok_and(|count| count > 0))
}

/// Whether the session of `worktree` produced nothing: no commit since the base, no file
/// changed. `false` when git cannot tell.
pub(super) fn nothing_written(worktree: &Path) -> bool {
    let Some(base) = merge_base(worktree) else {
        return false;
    };
    let ahead = git(worktree, &["rev-list", "--count", &format!("{base}..HEAD")]);
    let dirty = git(worktree, &["status", "--porcelain"]);
    matches!((ahead, dirty), (Some(ahead), Some(dirty)) if ahead.trim() == "0" && dirty.trim().is_empty())
}

/// Whether the branch of `worktree` brings nothing the base lacks: its files are clean and
/// merging it into the base gives the tree of the base (`git merge-tree`). `false` when git
/// cannot tell.
pub(super) fn adds_nothing(worktree: &Path) -> bool {
    let target = base(worktree);
    let clean = git(worktree, &["status", "--porcelain"]).is_some_and(|out| out.trim().is_empty());
    let merged = git(worktree, &["merge-tree", "--write-tree", &target, "HEAD"]);
    let tree = git(worktree, &["rev-parse", &format!("{target}^{{tree}}")]);
    match (merged, tree) {
        (Some(merged), Some(tree)) => {
            clean && merged.lines().next().map(str::trim) == Some(tree.trim())
        }
        _ => false,
    }
}

/// What the `git` of a proof of a step sees: the branch of the step against its base, `.tmrw`
/// aside. A proof reads « the diff touches only X » (`git diff --name-only HEAD`) while the step
/// commits its work (lp7a: probe 4o36 blocked twice on an empty diff). The proof's `git` runs on a
/// git dir of its own, sharing the objects and refs of the repository, whose `HEAD` is the base
/// of the step with the `.tmrw` of the branch: the worktree and its branch are never touched.
pub(super) struct BranchView {
    dir: tempfile::TempDir,
    worktree: PathBuf,
}

impl BranchView {
    /// The view of the branch of `worktree`; `None` when git cannot tell its base.
    pub(super) fn of(worktree: &Path) -> Option<Self> {
        let base = merge_base(worktree)?;
        let paths = git(
            worktree,
            &[
                "rev-parse",
                "--path-format=absolute",
                "--git-common-dir",
                "--git-path",
                "index",
            ],
        )?;
        let mut paths = paths.lines();
        let (common, index) = (paths.next()?, paths.next()?);
        let dir = tempfile::Builder::new()
            .prefix("tmrw-proof-git")
            .tempdir()
            .ok()?;
        let head = Self::base_commit(worktree, &base, dir.path())?;
        std::fs::write(dir.path().join("commondir"), format!("{common}\n")).ok()?;
        std::fs::write(dir.path().join("HEAD"), format!("{head}\n")).ok()?;
        std::fs::write(dir.path().join("exclude"), "/.tmrw/\n").ok()?;
        let _ = std::fs::copy(index, dir.path().join("index"));
        Some(Self {
            dir,
            worktree: worktree.to_path_buf(),
        })
    }

    /// A commit of the tree of `base` with the `.tmrw` of the branch: what the step committed
    /// under `.tmrw` is no change of its diff.
    fn base_commit(worktree: &Path, base: &str, scratch: &Path) -> Option<String> {
        let index = scratch.join("base-index");
        let run = |args: &[&str]| {
            Command::new("git")
                .arg("-C")
                .arg(worktree)
                .env("GIT_INDEX_FILE", &index)
                .envs([
                    ("GIT_AUTHOR_NAME", "tmrw"),
                    ("GIT_AUTHOR_EMAIL", "tmrw@localhost"),
                    ("GIT_COMMITTER_NAME", "tmrw"),
                    ("GIT_COMMITTER_EMAIL", "tmrw@localhost"),
                ])
                .args(args)
                .output()
                .ok()
                .filter(|output| output.status.success())
                .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned())
        };
        run(&["read-tree", base])?;
        run(&[
            "rm",
            "-r",
            "-q",
            "-f",
            "--cached",
            "--ignore-unmatch",
            "--",
            ".tmrw",
        ])?;
        if run(&["rev-parse", "--verify", "-q", "HEAD:.tmrw"]).is_some() {
            run(&["read-tree", "--prefix=.tmrw/", "HEAD:.tmrw"])?;
        }
        let tree = run(&["write-tree"])?;
        let commit = run(&["commit-tree", &tree, "-p", base, "-m", "base of the step"])?;
        let _ = std::fs::remove_file(&index);
        Some(commit)
    }

    /// `command` with its `git` on the view: a shell function, so only the git the proof calls
    /// itself sees it, never the git of the programs it runs (tests making repositories of their
    /// own). Without a view, `command` as it is.
    pub(super) fn script(view: Option<&Self>, command: &str) -> String {
        let Some(view) = view else {
            return command.to_owned();
        };
        let quote =
            |path: &Path| format!("'{}'", path.display().to_string().replace('\'', r"'\''"));
        let dir = view.dir.path();
        format!(
            "git() {{ GIT_DIR={} GIT_WORK_TREE={} GIT_CONFIG_COUNT=1 \
             GIT_CONFIG_KEY_0=core.excludesFile GIT_CONFIG_VALUE_0={} command git \"$@\"; }}\n{command}",
            quote(dir),
            quote(&view.worktree),
            quote(&dir.join("exclude")),
        )
    }
}

/// The files the change of `worktree` touches since `base`, relative to its root.
pub(super) fn changed_files(worktree: &Path, base: &str) -> Vec<String> {
    git(
        worktree,
        &["diff", "--name-only", &format!("{base}...HEAD")],
    )
    .map(|names| names.lines().map(str::to_owned).collect())
    .unwrap_or_default()
}

/// What running a proof command in a worktree says.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Proof {
    Passes,
    Fails,
    /// The shell does not know a command (exit 127, or « not found »), named when it says which:
    /// the environment lacks a tool.
    Unrunnable(String),
}

impl Proof {
    /// Runs `command` in the environment of the project (`mise exec`, or the `PATH` of the
    /// login shell), with the tools the sessions find: those the projects pin (mise shims, pnpm)
    /// and the binaries the worktree installed (`node_modules/.bin`).
    pub(super) fn run(command: &str, worktree: &Path, env: &[(String, String)]) -> Self {
        Self::told(command, worktree, env).0
    }

    /// [`Self::run`], with the end of what the command wrote when it fails: what a fix reads
    /// instead of running it again to see why.
    pub(super) fn told(command: &str, worktree: &Path, env: &[(String, String)]) -> (Self, String) {
        let mut shell = tmrw_worktree::project_command(worktree, "sh");
        let path = shell
            .get_envs()
            .find(|(name, _)| *name == "PATH")
            .and_then(|(_, value)| value)
            .map(|value| value.to_string_lossy().into_owned())
            .or_else(|| std::env::var("PATH").ok())
            .unwrap_or_default();
        let installed = worktree.join("node_modules/.bin");
        let path = super::autonomy::with_project_tools(&path);
        let path = if installed.is_dir() {
            format!("{}:{path}", installed.display())
        } else {
            path
        };
        shell.env("PATH", path).arg("-c").arg(command);
        match shell
            .envs(env.iter().map(|(name, value)| (name, value)))
            .output()
        {
            Ok(output) if output.status.success() => (Self::Passes, String::new()),
            Ok(output) => {
                let stderr = String::from_utf8_lossy(&output.stderr);
                match missing_tool(&stderr) {
                    Some(tool) => (Self::Unrunnable(tool), String::new()),
                    None if output.status.code() == Some(127) => {
                        (Self::Unrunnable(String::new()), String::new())
                    }
                    None => (Self::Fails, output_tail(&output.stdout, &output.stderr)),
                }
            }
            Err(error) => (Self::Fails, error.to_string()),
        }
    }
}

/// The longest end of the output of a red command a report quotes.
const OUTPUT_TAIL: usize = 3000;

/// The end of what a command wrote, its standard output then its errors, at most
/// [`OUTPUT_TAIL`] characters.
fn output_tail(stdout: &[u8], stderr: &[u8]) -> String {
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(stdout).trim_end(),
        String::from_utf8_lossy(stderr).trim_end()
    );
    let text = text.trim();
    let start = text
        .char_indices()
        .rev()
        .nth(OUTPUT_TAIL.saturating_sub(1))
        .map_or(0, |(at, _)| at);
    text[start..].to_owned()
}

/// A red command and the end of its output, as the next attempt reads it.
pub(super) fn told(command: &str, output: &str) -> String {
    if output.is_empty() {
        return format!("`{command}`: no output");
    }
    format!("`{command}`:\n```\n{output}\n```")
}

/// The command the shell says it does not know (`sh: 1: pnpm: not found`, `bash: pnpm: command
/// not found`).
fn missing_tool(stderr: &str) -> Option<String> {
    stderr.lines().find_map(|line| {
        let line = line.trim_end();
        let head = line
            .strip_suffix(": not found")
            .or_else(|| line.strip_suffix(": command not found"))?;
        let tool = head.rsplit(": ").next()?.trim();
        (!tool.is_empty() && !tool.contains(' ')).then(|| tool.to_owned())
    })
}

/// The first of `commands` that fails in `worktree`, run by the shell in order with the variables
/// `env` over those of the daemon. A command the machine cannot run proves nothing: it fails, the
/// environment as cause, as a red proof of a criterion does.
pub(super) fn first_failing(
    commands: &[String],
    worktree: &Path,
    env: &[(String, String)],
) -> Option<String> {
    first_failure(commands, worktree, env).map(|(command, _)| command)
}

/// [`first_failing`], with the end of what the command wrote.
pub(super) fn first_failure(
    commands: &[String],
    worktree: &Path,
    env: &[(String, String)],
) -> Option<(String, String)> {
    commands
        .iter()
        .find_map(|command| match Proof::told(command, worktree, env) {
            (Proof::Passes, _) => None,
            (Proof::Fails, output) => Some((command.clone(), output)),
            (Proof::Unrunnable(tool), _) => Some((
                command.clone(),
                format!("cannot run here ({})", RedProof::lacking(&tool)),
            )),
        })
}

/// Whether the diff of `worktree` since the base brings a new dependency: a lock file changes and
/// a manifest adds one the lock of the base does not pin yet at that version. A dependency the
/// lock pins already (another package of the workspace uses it, or another one depends on it) is
/// no new code to
/// decide on: the merge does not wait for the person on it (2vjq: 10 merges held 33 min each).
pub(super) fn adds_dependency(worktree: &Path) -> bool {
    let target = base(worktree);
    let range = format!("{target}...HEAD");
    let Some(names) = git(worktree, &["diff", "--name-only", &range]) else {
        return false;
    };
    let locks: Vec<&str> = names
        .lines()
        .filter(|name| LOCKS.iter().any(|lock| name.ends_with(lock)))
        .filter(|lock| {
            let diff = git(worktree, &["diff", "-U0", &range, "--", lock]).unwrap_or_default();
            let added: Vec<&str> = manifest::added_lines(&diff)
                .into_iter()
                .map(|(_, text)| text)
                .collect();
            manifest::locks_external(lock, &added)
        })
        .collect();
    if locks.is_empty() {
        return false;
    }
    let added = added_dependencies(worktree, &range);
    if added.is_empty() {
        // The lock moved with no manifest saying why: versions changed, the person decides.
        return true;
    }
    let pinned: String = locks
        .iter()
        .filter_map(|lock| git(worktree, &["show", &format!("{target}:{lock}")]))
        .collect();
    added.iter().any(|dep| {
        let (name, version) = dep.split_once(' ').unwrap_or((dep, ""));
        !pinned_in(&pinned, name, version)
    })
}

/// Whether the text of a lock file pins the package `name` at a version `version` starts
/// (`name = "serde"` then `version = "1.0.200"`, `axe-core@4.1.0`, `"node_modules/axe-core"` then
/// `"version": "4.1.0"`): the version is looked for on the line of the name and the three after.
/// Another major version of a package the lock has is new code all the same.
fn pinned_in(lock: &str, name: &str, version: &str) -> bool {
    lock.match_indices(name).any(|(at, _)| {
        let before = lock[..at].chars().next_back();
        let after = lock[at + name.len()..].chars().next();
        let named = before.is_none_or(|c| matches!(c, '"' | '\'' | '/' | ' ' | '\n'))
            && after.is_some_and(|c| matches!(c, '"' | '\'' | '@' | ':' | ' '));
        let entry: String = lock[at + name.len()..]
            .split_inclusive('\n')
            .take(4)
            .collect();
        named && names_version(&entry, version)
    })
}

/// Whether `text` holds a version that `version` starts, whole numbers only (`1.2` in `1.2.3`,
/// not in `11.2` nor `1.20`).
fn names_version(text: &str, version: &str) -> bool {
    text.match_indices(version).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + version.len()..].chars().next();
        before.is_none_or(|c| !c.is_ascii_digit() && c != '.')
            && after.is_none_or(|c| !c.is_ascii_digit())
    })
}

/// The manifests whose added lines name the dependencies of a change, at any depth.
const MANIFESTS: [&str; 4] = [
    ":(glob)**/package.json",
    ":(glob)**/Cargo.toml",
    ":(glob)**/pyproject.toml",
    ":(glob)**/go.mod",
];

/// The dependencies (`name version`) the manifests of `worktree` add over `range`.
fn added_dependencies(worktree: &Path, range: &str) -> Vec<String> {
    let mut args = vec!["diff", "--name-only", range, "--"];
    args.extend(MANIFESTS);
    let names = git(worktree, &args).unwrap_or_default();
    names
        .lines()
        .flat_map(|path| {
            let text = git(worktree, &["show", &format!("HEAD:{path}")]).unwrap_or_default();
            let manifest = Manifest::read(path, &text);
            let diff = git(worktree, &["diff", "-U0", range, "--", path]).unwrap_or_default();
            manifest::added_lines(&diff)
                .into_iter()
                .filter_map(|(line, added)| manifest.dependency_at(line, added))
                .collect::<Vec<_>>()
        })
        .collect()
}

/// The files a PR of `worktree` changes since the base, with the lines each adds, and the
/// dependencies its manifests add (`name version`): what a merge request shows.
pub(super) fn change(worktree: &Path) -> (Vec<(String, Option<u32>)>, Vec<String>) {
    let range = format!("{}...HEAD", base(worktree));
    let files = git(worktree, &["diff", "--numstat", &range])
        .unwrap_or_default()
        .lines()
        .filter_map(|line| {
            let mut cols = line.split('\t');
            let added = cols.next()?.parse().ok();
            Some((cols.nth(1)?.to_owned(), added))
        })
        .collect();
    (files, added_dependencies(worktree, &range))
}

pub(super) const HOLD_VALIDATE: &str = "waits for your validation (pilot « Je valide »)";
pub(super) const HOLD_TRUST: &str =
    "waits for your validation (a project that has not earned it yet)";
pub(super) const HOLD_DEPENDENCY: &str = "adds a dependency";
/// The start of the reason a merge gives when the project folder holds uncommitted changes; the
/// files follow, separated by commas.
pub(super) const DIRTY_BASE: &str = "the project folder has uncommitted changes: ";

/// The files changed and not committed in the project folder `root`, outside `.tmrw/`.
pub(super) fn dirty_base(root: &Path) -> Vec<String> {
    git(root, &["status", "--porcelain", "--untracked-files=no"])
        .unwrap_or_default()
        .lines()
        .filter_map(|line| line.get(3..))
        .filter(|path| !path.starts_with(".tmrw/"))
        .map(str::to_owned)
        .collect()
}

/// The files of `reason` when it is a merge held by uncommitted changes of the project folder.
pub(super) fn dirty_files(reason: &str) -> Vec<String> {
    reason
        .split_once(DIRTY_BASE)
        .map(|(_, files)| files.split(", ").map(str::to_owned).collect())
        .unwrap_or_default()
}

/// Settles the uncommitted changes of the project folder `root` as the person chose:
/// `commit` commits them, anything else puts them aside in a named stash; never lost.
///
/// # Errors
/// What git said.
pub(super) fn settle_dirty_base(root: &Path, commit: bool, node: i64) -> Result<(), String> {
    // Only the files the question named: `.tmrw/` (the backlog the daemon writes) stays as it is.
    let files: Vec<String> = dirty_base(root)
        .iter()
        .flat_map(|path| path.split(" -> "))
        .map(str::to_owned)
        .collect();
    if files.is_empty() {
        return Ok(());
    }
    let name = format!("tmrw: put aside before delivering node {node}");
    let mut args = if commit {
        vec![
            "commit",
            "--quiet",
            "-m",
            "chore: changes left in the project folder",
        ]
    } else {
        vec!["stash", "push", "--quiet", "-m", &name]
    };
    args.push("--");
    args.extend(files.iter().map(String::as_str));
    run_git(root, &args)?;
    Ok(())
}
const HOLD_BOUNDARY: &str = "crosses the boundary of the plugin";
const HOLD_SIZE: &str = "is of a size the plugin leaves to a person";

/// The phrase a person reads for a reason `merge_hold` gave.
pub(super) fn hold_phrase(hold: &str) -> Option<tmrw_web_types::Phrase> {
    let key = match hold {
        HOLD_DEPENDENCY => "daemon.hold_dependency",
        HOLD_BOUNDARY => "daemon.hold_boundary",
        HOLD_SIZE => "daemon.hold_size",
        HOLD_VALIDATE => "daemon.hold_validate",
        HOLD_TRUST => "daemon.hold_trust",
        _ => return None,
    };
    Some(tmrw_web_types::Phrase::new(key))
}

/// Why the merge of the green PR of `worktree` goes to a person, `None` when it merges by itself.
/// A new dependency does unless `merge.dependencies` is `auto` (`dependencies_merge`); the
/// boundary commands of a plugin only with `safe`.
pub(super) fn merge_hold(
    worktree: &Path,
    mechanics: &tmrw_core::Mechanics,
    fast: bool,
    dependencies_merge: bool,
    env: &[(String, String)],
) -> Option<&'static str> {
    if !dependencies_merge && adds_dependency(worktree) {
        return Some(HOLD_DEPENDENCY);
    }
    let base = merge_base(worktree).unwrap_or_else(|| base(worktree));
    if !fast && first_failing(&mechanics.boundary(&base), worktree, env).is_some() {
        return Some(HOLD_BOUNDARY);
    }
    mechanics.decides(size(worktree)).then_some(HOLD_SIZE)
}

/// The size of the change since the base, by changed lines: `S` up to 50, `M` up to 300, else `L`.
pub(super) fn size(worktree: &Path) -> &'static str {
    let range = format!("{}...HEAD", base(worktree));
    let lines: u64 = git(worktree, &["diff", "--numstat", &range])
        .unwrap_or_default()
        .lines()
        .flat_map(|line| line.split('\t').take(2))
        .filter_map(|count| count.parse::<u64>().ok())
        .sum();
    match lines {
        0..=50 => "S",
        51..=300 => "M",
        _ => "L",
    }
}

/// The folder of the main checkout of the repository of `dir` (any folder of it that exists), and
/// the branch it stands on.
/// The main checkout of the repository of `worktree`, on a branch or not.
pub(super) fn main_checkout(worktree: &Path) -> Option<PathBuf> {
    let listed = git(worktree, &["worktree", "list", "--porcelain"])?;
    let root = listed.lines().next()?.strip_prefix("worktree ")?;
    Some(PathBuf::from(root))
}

fn checkout_of(worktree: &Path) -> Option<(PathBuf, String)> {
    let listed = git(worktree, &["worktree", "list", "--porcelain"])?;
    let mut block = listed.split("\n\n").next()?.lines();
    let root = block.next()?.strip_prefix("worktree ")?;
    let branch = block
        .find_map(|line| line.strip_prefix("branch refs/heads/"))?
        .to_owned();
    Some((PathBuf::from(root), branch))
}

/// Why a merge cannot run: the project folder is on no branch to deliver into. The cause and
/// what the person does about it follow: neither the agent of the step nor a supervisor can.
pub(super) const OFF_BRANCH: &str = "the project folder is not on a branch to deliver into: ";

/// Why the project folder `root` is on no branch, and how the person puts it back on one.
fn off_branch_cause(root: &Path) -> String {
    let Some(dir) = git(root, &["rev-parse", "--absolute-git-dir"]) else {
        return format!("{} is not a git repository", root.display());
    };
    let dir = PathBuf::from(dir.trim());
    let head = git(root, &["rev-parse", "--short", "HEAD"]).unwrap_or_default();
    let head = head.trim();
    if dir.join("rebase-merge").is_dir() || dir.join("rebase-apply").is_dir() {
        "a rebase is in progress in it: finish it (git rebase --continue) or cancel it (git rebase --abort)".to_owned()
    } else if dir.join("BISECT_LOG").is_file() {
        "a bisect is in progress in it: end it (git bisect reset)".to_owned()
    } else {
        format!("its HEAD is detached at {head}: put it back on its branch (git switch <branch>)")
    }
}

/// Puts the worktree of a step back at `worktree` from its `branch`, when the folder is gone but
/// the branch stays, or comes back from its archive under `refs/archive/` (a cleanup by hand that
/// saved the work) or from the branch of the same name on `origin`, when that brings something to
/// the main branch; whether it did.
pub(super) fn restore_worktree(root: &Path, worktree: &Path, branch: &str) -> bool {
    let _ = run_git(root, &["worktree", "prune"]);
    let heads = format!("refs/heads/{branch}");
    let remote = format!("refs/remotes/origin/{branch}");
    let kept = run_git(root, &["rev-parse", "--verify", "--quiet", &heads]).is_ok()
        || archived(root, branch)
            .into_iter()
            .chain(
                run_git(root, &["rev-parse", "--verify", "--quiet", &remote])
                    .is_ok()
                    .then_some(remote),
            )
            .any(|saved| {
                !brings_nothing_to(root, &saved)
                    && run_git(root, &["branch", branch, &saved]).is_ok()
            });
    kept && run_git(
        root,
        &[
            "worktree",
            "add",
            "--quiet",
            &worktree.to_string_lossy(),
            branch,
        ],
    )
    .is_ok()
}

/// A new worktree at `worktree` on a new `branch` from the main branch of `root`: the step starts
/// again from nothing.
pub(super) fn renew_worktree(root: &Path, worktree: &Path, branch: &str) -> Result<(), String> {
    let _ = run_git(root, &["worktree", "prune"]);
    run_git(
        root,
        &[
            "worktree",
            "add",
            "--quiet",
            "-B",
            branch,
            &worktree.to_string_lossy(),
        ],
    )
    .map(|_| ())
}

/// Keeps the work of `branch` under `refs/archive/branches/` before the branch goes: what
/// [`archived`] finds and [`restore_worktree`] brings back.
pub(super) fn archive(root: &Path, branch: &str) {
    let heads = format!("refs/heads/{branch}");
    if run_git(root, &["rev-parse", "--verify", "--quiet", &heads]).is_ok() {
        let _ = run_git(
            root,
            &[
                "update-ref",
                &format!("refs/archive/branches/{branch}"),
                &heads,
            ],
        );
    }
}

/// The archive of `branch` under `refs/archive/`, left by a cleanup that saved the work.
pub(super) fn archived(root: &Path, branch: &str) -> Option<String> {
    run_git(
        root,
        &["for-each-ref", "--format=%(refname)", "refs/archive/"],
    )
    .ok()?
    .lines()
    .find(|name| name.ends_with(&format!("/{branch}")))
    .map(str::to_owned)
}

/// Whether the commit `rev` brings nothing outside `.tmrw/` to the branch `root` stands on: merged
/// into it, only tmrw's own files would change. A conflict counts as bringing something.
pub(super) fn brings_nothing_to(root: &Path, rev: &str) -> bool {
    let Some(merged) = git(root, &["merge-tree", "--write-tree", "HEAD", rev]) else {
        return false;
    };
    let Some(tree) = merged.lines().next().map(str::trim) else {
        return false;
    };
    git(root, &["diff", "--name-only", "HEAD", tree])
        .is_some_and(|names| names.lines().all(|path| path.starts_with(".tmrw/")))
}

/// Whether the branch the checkout `root` stands on holds a delivery of the item `id` that brings
/// code: a commit titled after its handle (`<id>-…: …`) that changes a file outside `.tmrw/`.
/// `None` when git cannot tell.
pub(super) fn delivered_code(root: &Path, id: &str) -> Option<bool> {
    // The engine titles its commits `<id>-<slug>: …`; a hand reintegration names the item in its
    // message (`(reprise du worktree <id>-…)`): either counts, as a whole word.
    let pattern = format!("--grep=(^|[^[:alnum:]]){id}([^[:alnum:]]|$)");
    let files = run_git(
        root,
        &[
            "log",
            "HEAD",
            "--format=",
            "--name-only",
            "--extended-regexp",
            &pattern,
        ],
    )
    .ok()?;
    Some(
        files
            .lines()
            .any(|path| !path.is_empty() && !path.starts_with(".tmrw/")),
    )
}

fn run_git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .map_err(|error| error.to_string())?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
    }
}

/// What the sessions of an item leave to show for it (the capture of its result, the lessons
/// proposed) is committed here, once the proofs are green: committed earlier, it would sit in the
/// diff the proofs look at (`git diff --name-only`).
/// `origin` is the id of the item they were learned on: each proposed skill records it.
fn commit_artifacts(worktree: &Path, origin: Option<&str>) {
    if let Some(origin) = origin {
        crate::skills_proposed::mark_origin(worktree, origin);
    }
    let present: Vec<&str> = [".tmrw/proofs", ".tmrw/skills-proposed"]
        .into_iter()
        .filter(|path| worktree.join(path).exists())
        .collect();
    if present.is_empty() {
        return;
    }
    let mut add = vec!["add", "-f", "--"];
    add.extend(&present);
    if git(worktree, &add).is_some() && git(worktree, &["diff", "--cached", "--quiet"]).is_none() {
        let _ = git(
            worktree,
            &[
                "commit",
                "--quiet",
                "-m",
                "docs(preuve): result of the item",
            ],
        );
    }
}

/// A project without a remote delivers on the machine: the branch of `worktree` is squashed into
/// the branch of the main checkout, as one commit. No address, there is no pull request.
/// What the executor left in `worktree` without committing it is the work that was validated:
/// it is committed before the merge, never left behind on the branch.
fn commit_pending(worktree: &Path, title: Option<&str>) {
    if super::worktree::stage_work(worktree)
        && git(worktree, &["diff", "--cached", "--quiet"]).is_none()
    {
        let _ = git(
            worktree,
            &[
                "commit",
                "--quiet",
                "-m",
                title.unwrap_or("work of the step"),
            ],
        );
    }
}

fn merge_locally(
    worktree: &Path,
    root: &Path,
    title: Option<&str>,
    origin: Option<&str>,
) -> Result<String, String> {
    commit_pending(worktree, title);
    commit_artifacts(worktree, origin);
    if checkout_of(root).is_none() {
        return Err(format!("{OFF_BRANCH}{}", off_branch_cause(root)));
    }
    let dirty = dirty_base(root);
    if !dirty.is_empty() {
        return Err(format!("{DIRTY_BASE}{}", dirty.join(", ")));
    }
    let branch = run_git(worktree, &["rev-parse", "--abbrev-ref", "HEAD"])?;
    let branch = branch.trim();
    // What the person left unsaved stays as it is: the merge refuses by itself when it overlaps.
    if run_git(root, &["diff", "--cached", "--quiet"]).is_err() {
        let files = run_git(root, &["diff", "--cached", "--name-only"]).unwrap_or_default();
        return Err(format!(
            "the project folder is modified (files: {}): commit or unstage them, then deliver again",
            files.split_whitespace().collect::<Vec<_>>().join(", ")
        ));
    }
    if let Err(why) = run_git(root, &["merge", "--squash", branch]) {
        let _ = run_git(root, &["reset", "--merge"]);
        return Err(format!("the work does not merge cleanly: {why}"));
    }
    // A merge that brings no change outside `.tmrw/` delivers nothing: recorded as merged, the
    // item would pass done while its work stays on the branch.
    let staged = run_git(root, &["diff", "--cached", "--name-only"])?;
    if !staged
        .lines()
        .any(|path| !path.is_empty() && !path.starts_with(".tmrw/"))
    {
        let _ = run_git(root, &["reset", "--merge"]);
        return Err(format!("{EMPTY_MERGE}{branch}"));
    }
    let message = title.unwrap_or(branch);
    run_git(root, &["commit", "--quiet", "-m", message])?;
    Ok(String::new())
}

/// Why a local merge refuses: the branch brings no change outside `.tmrw/` to the main branch, so
/// it would deliver nothing.
pub(super) const EMPTY_MERGE: &str =
    "no change outside .tmrw/ to deliver on the main branch, from ";

/// Why the worktree of a step cannot be merged from: it no longer exists.
pub(super) const WORKTREE_MISSING: &str = "the worktree of the step is missing";

/// Merges the pull request of the branch of `worktree`, squashed; its address. `root` is the
/// project folder, found from the ticket: the worktree may be gone. `title` names the pull
/// request when it is opened here, `body` describes it.
///
/// # Errors
/// What `gh` said.
pub(super) fn merge(
    worktree: &Path,
    root: &Path,
    title: Option<&str>,
    body: Option<&str>,
    origin: Option<&str>,
) -> Result<String, String> {
    if !worktree.is_dir() {
        return Err(format!("{WORKTREE_MISSING}: {}", worktree.display()));
    }
    if !crate::projects::ready::has_origin(worktree) {
        return merge_locally(worktree, root, title, origin);
    }
    commit_pending(worktree, title);
    let url = publish(worktree, "gh", title, body, origin)?;
    let output = Command::new("gh")
        .args(["pr", "merge", "--squash", "--delete-branch"])
        .current_dir(worktree)
        .output()
        .map_err(|error| error.to_string())?;
    if output.status.success() {
        Ok(url)
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
    }
}

/// Removes the worktree of a step whose work is on the main branch, then its branch: a merged
/// step leaves nothing behind. The branch is deleted only once its worktree is gone. Commits it
/// holds that the main branch lacks, and that bring it something (work added after the merge),
/// are archived under `refs/archive/` first (wrqg).
pub(super) fn discard(worktree: &Path, root: &Path, branch: &str) {
    let Some((root, main)) = checkout_of(root) else {
        return;
    };
    if branch == main || (worktree.exists() && super::worktree::remove(worktree).is_err()) {
        return;
    }
    let heads = format!("refs/heads/{branch}");
    let ahead = git(&root, &["rev-list", "--count", &format!("{main}..{heads}")])
        .is_some_and(|count| count.trim() != "0");
    if ahead && !brings_nothing_to(&root, &heads) {
        archive(&root, branch);
    }
    let _ = run_git(&root, &["branch", "-D", branch]);
}

/// The failed attempts of a PR node, kept next to the journal: the executor moves to the strong
/// model after two, and the PR runs out of attempts after [`ATTEMPTS`].
pub(super) struct Failures {
    file: PathBuf,
    /// The cause the last attempt failed on.
    cause: PathBuf,
}

impl Failures {
    pub(super) fn of(journal: &Path, node: i64) -> Self {
        Self {
            file: side_file(journal, "failures", node),
            cause: side_file(journal, "cause", node),
        }
    }

    /// Notes that an attempt with `met` criteria met failed on `cause`; true when the attempt
    /// before failed on the same and this one met no new criterion.
    pub(super) fn again(&self, cause: &str, met: usize) -> bool {
        let progressed = met > self.read().1;
        let same =
            !progressed && std::fs::read_to_string(&self.cause).is_ok_and(|before| before == cause);
        let _ = std::fs::write(&self.cause, cause);
        same
    }

    /// The failed attempts, and the most criteria met at the end of an attempt.
    fn read(&self) -> (u32, usize) {
        let text = std::fs::read_to_string(&self.file).unwrap_or_default();
        let mut numbers = text.split_whitespace();
        let count = numbers.next().and_then(|n| n.parse().ok()).unwrap_or(0);
        let met = numbers.next().and_then(|n| n.parse().ok()).unwrap_or(0);
        (count, met)
    }

    /// How many attempts of the PR failed.
    pub(super) fn count(&self) -> u32 {
        self.read().0
    }

    /// Settles an attempt that ended unfinished with `met` criteria met: it failed only when it
    /// met no new criterion, since an executor works on every criterion of its step; a new
    /// criterion is progress and starts the count again. Returns the failed attempts.
    pub(super) fn settle(&self, met: usize) -> u32 {
        let (count, best) = self.read();
        let count = if met > best { 0 } else { count + 1 };
        let _ = std::fs::write(&self.file, format!("{count} {}", met.max(best)));
        count
    }
}

/// Pushes the branch of `worktree` and opens its pull request with `gh` when it has none, so
/// that the merge finds one: the executor only commits. `title` is the title of the pull request
/// it opens, the first commit's by default; `body` its description, written from the sheet of
/// the item (ADR 0023), the commits' by default. Returns the address of the pull request (empty when
/// `gh` did not say).
pub(super) fn publish(
    worktree: &Path,
    gh: &str,
    title: Option<&str>,
    body: Option<&str>,
    origin: Option<&str>,
) -> Result<String, String> {
    commit_artifacts(worktree, origin);
    git(worktree, &["push", "--quiet", "-u", "origin", "HEAD"])
        .ok_or("the branch did not push to origin")?;
    let existing = Command::new(gh)
        .args(["pr", "view", "--json", "url", "-q", ".url"])
        .current_dir(worktree)
        .output()
        .ok()
        .filter(|output| output.status.success());
    if let Some(output) = existing {
        return Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned());
    }
    let mut create = Command::new(gh);
    create.args(["pr", "create", "--fill"]);
    if let Some(title) = title {
        create.args(["--title", title]);
    }
    if let Some(body) = body {
        create.args(["--body", body]);
    }
    let output = create
        .current_dir(worktree)
        .output()
        .map_err(|error| error.to_string())?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout)
            .lines()
            .last()
            .unwrap_or_default()
            .trim()
            .to_owned())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
    }
}

/// Brings the project checkout up to its remote after a merge, so the pilot reads the box the
/// merged PR checked: only a clean checkout on the default branch, and only by fast-forward.
pub(super) fn fast_forward(checkout: &Path) -> Result<(), String> {
    if !crate::projects::ready::has_origin(checkout) {
        return Ok(());
    }
    let branch = git(checkout, &["symbolic-ref", "--short", "HEAD"])
        .map(|out| out.trim().to_owned())
        .ok_or("the checkout is not on a branch")?;
    let default = git(
        checkout,
        &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"],
    )
    .and_then(|out| out.trim().strip_prefix("origin/").map(str::to_owned))
    .unwrap_or_else(|| "main".to_owned());
    if branch != default {
        return Err(format!("the checkout is on {branch}, not {default}"));
    }
    if git(checkout, &["status", "--porcelain", "--untracked-files=no"])
        .is_none_or(|out| !out.trim().is_empty())
    {
        return Err("the checkout has uncommitted changes".to_owned());
    }
    git(
        checkout,
        &["pull", "--ff-only", "--quiet", "origin", &default],
    )
    .map(|_| ())
    .ok_or_else(|| format!("{default} does not fast-forward to origin/{default}"))
}

/// How a conflicted file of a merge of the base is settled without anyone: the version of the
/// step for a proof, the base then a fresh install for a lockfile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Mechanical {
    Proof,
    Lock(&'static [&'static str]),
}

impl Mechanical {
    /// How `path`, conflicted, settles; `None` for a source file, which needs the intent of its
    /// change.
    pub(super) fn of(path: &str) -> Option<Self> {
        if path.starts_with(".tmrw/proofs/") {
            return Some(Self::Proof);
        }
        let install: &'static [&'static str] = match path.rsplit('/').next()? {
            "pnpm-lock.yaml" => &["pnpm", "install"],
            "package-lock.json" => &["npm", "install"],
            "yarn.lock" => &["yarn", "install"],
            "Cargo.lock" => &["cargo", "update", "--workspace"],
            "poetry.lock" => &["poetry", "lock", "--no-update"],
            "go.sum" => &["go", "mod", "tidy"],
            _ => return None,
        };
        Some(Self::Lock(install))
    }
}

/// What bringing the base into the branch of a worktree came to.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum BaseMerge {
    /// Merged and committed; what was settled by hand, one line each (empty when nothing
    /// conflicted).
    Settled(Vec<String>),
    /// A source file conflicts: the merge is undone, these files are named.
    Source(Vec<String>),
    /// The merge could not be tried.
    Failed(String),
}

/// Merges the base into the branch of `worktree` and settles the conflicts that are mechanical
/// (proofs, lockfiles), committing the merge; any other conflict undoes it.
pub(super) fn bring_base(worktree: &Path) -> BaseMerge {
    let base = base(worktree);
    if crate::projects::ready::has_origin(worktree) {
        let _ = run_git(worktree, &["fetch", "--quiet", "origin"]);
    }
    if run_git(worktree, &["merge", "--no-edit", "--quiet", &base]).is_ok() {
        return BaseMerge::Settled(Vec::new());
    }
    let conflicted: Vec<String> = git(worktree, &["diff", "--name-only", "--diff-filter=U"])
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect();
    if conflicted.is_empty() {
        let _ = run_git(worktree, &["merge", "--abort"]);
        return BaseMerge::Failed(format!("{base} does not merge into the branch"));
    }
    let source: Vec<String> = conflicted
        .iter()
        .filter(|path| Mechanical::of(path).is_none())
        .cloned()
        .collect();
    if !source.is_empty() {
        let _ = run_git(worktree, &["merge", "--abort"]);
        return BaseMerge::Source(source);
    }
    let mut done = Vec::new();
    for path in &conflicted {
        let settled = match Mechanical::of(path) {
            Some(Mechanical::Proof) => run_git(worktree, &["checkout", "--ours", "--", path])
                .map(|_| format!("{path}: version of the step kept")),
            Some(Mechanical::Lock(install)) => {
                run_git(worktree, &["checkout", "--theirs", "--", path]).and_then(|_| {
                    let dir = Path::new(path)
                        .parent()
                        .map_or_else(|| worktree.to_path_buf(), |dir| worktree.join(dir));
                    let output = tmrw_worktree::project_command(&dir, install[0])
                        .args(&install[1..])
                        .output()
                        .map_err(|error| format!("{}: {error}", install[0]))?;
                    if output.status.success() {
                        Ok(format!(
                            "{path}: base kept, regenerated by `{}`",
                            install.join(" ")
                        ))
                    } else {
                        Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
                    }
                })
            }
            None => unreachable!("source files were sorted out above"),
        };
        match settled.and_then(|line| run_git(worktree, &["add", "--", path]).map(|_| line)) {
            Ok(line) => done.push(line),
            Err(why) => {
                let _ = run_git(worktree, &["merge", "--abort"]);
                return BaseMerge::Failed(format!("{path} did not settle: {why}"));
            }
        }
    }
    match run_git(worktree, &["commit", "--quiet", "--no-edit"]) {
        Ok(_) => BaseMerge::Settled(done),
        Err(why) => {
            let _ = run_git(worktree, &["merge", "--abort"]);
            BaseMerge::Failed(why)
        }
    }
}

/// The file next to the journal where a node keeps `what`, as text.
/// The folder of the node `node` its sessions may read and write (`--add-dir`): the files the
/// engine reads back from them, the report of the mission first. A side file beside the journal
/// was out of reach of a session whose machine blocks what lies outside its working directories
/// (98 reads and writes refused on the VPS).
pub(super) fn node_dir(journal: &Path, node: i64) -> PathBuf {
    journal.with_file_name("nodes").join(node.to_string())
}

/// The nodes among `steps` whose merge the person accepted: the daemon verifies the work before it
/// merges it. A step waiting on a merge question that is settled, with a choice other than `rework`.
pub(super) fn merges_checking(
    journal: &Path,
    steps: &[tmrw_store::TicketStep],
) -> std::collections::HashSet<i64> {
    let waiting: Vec<(i64, String)> = steps
        .iter()
        .filter(|step| step.state == tmrw_store::NodeState::WaitingDecision)
        .filter_map(|step| {
            let question = std::fs::read_to_string(side_file(journal, "merge", step.node)).ok()?;
            Some((step.node, question))
        })
        .collect();
    if waiting.is_empty() {
        return Default::default();
    }
    let Ok(store) = tmrw_store::Journal::open(journal) else {
        return Default::default();
    };
    waiting
        .into_iter()
        .filter(|(_, question)| {
            store
                .inbox_entry(question)
                .ok()
                .flatten()
                .filter(|entry| {
                    matches!(
                        entry.state,
                        tmrw_core::InboxState::Settled | tmrw_core::InboxState::Applied
                    )
                })
                .is_some_and(|entry| {
                    entry.answer.as_ref().map(|answer| &answer["choice"])
                        != Some(&serde_json::Value::from("rework"))
                })
        })
        .map(|(node, _)| node)
        .collect()
}

pub(super) fn side_file(journal: &Path, what: &str, node: i64) -> PathBuf {
    journal.with_file_name(format!("{what}-{node}.txt"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_proofs_and_lockfiles_settle_without_anyone() {
        assert_eq!(
            Mechanical::of(".tmrw/proofs/enmt/result.md"),
            Some(Mechanical::Proof)
        );
        assert_eq!(
            Mechanical::of("web/app/pnpm-lock.yaml"),
            Some(Mechanical::Lock(&["pnpm", "install"]))
        );
        for lock in [
            "package-lock.json",
            "yarn.lock",
            "Cargo.lock",
            "poetry.lock",
            "go.sum",
        ] {
            assert!(
                matches!(Mechanical::of(lock), Some(Mechanical::Lock(_))),
                "{lock}"
            );
        }
        for source in ["src/main.rs", "package.json", "proofs/x.md", "Cargo.toml"] {
            assert_eq!(Mechanical::of(source), None, "{source}");
        }
    }

    #[test]
    fn a_missing_tool_is_named() {
        assert_eq!(
            missing_tool("sh: 1: pnpm: not found\n").as_deref(),
            Some("pnpm")
        );
        assert_eq!(
            missing_tool("bash: line 1: mise: command not found").as_deref(),
            Some("mise")
        );
        assert_eq!(missing_tool("error: test failed"), None);
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            Proof::run("true && no-such-tool-here test", dir.path(), &[]),
            Proof::Unrunnable("no-such-tool-here".into())
        );
        assert_eq!(Proof::run("exit 1", dir.path(), &[]), Proof::Fails);
    }

    fn run(dir: &Path, args: &[&str]) {
        let status = Command::new("git")
            .args([
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "-c",
                "init.defaultBranch=main",
            ])
            .args(args)
            .current_dir(dir)
            .output()
            .unwrap();
        assert!(
            status.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&status.stderr)
        );
    }

    #[test]
    fn a_proof_whose_command_does_not_exist_is_red() {
        let dir = tempfile::tempdir().unwrap();
        let first = |command: &str| first_failure(&[command.to_owned()], dir.path(), &[]);
        let (command, said) = first("tmrw-no-such-command check").unwrap();
        assert_eq!(command, "tmrw-no-such-command check");
        assert!(said.contains("cannot run here"), "{said}");
        assert_eq!(
            first("test -f nothing")
                .map(|(command, _)| command)
                .as_deref(),
            Some("test -f nothing")
        );
        assert_eq!(first("true"), None);
    }

    #[test]
    fn a_lock_pins_a_dependency_only_at_its_version() {
        let cargo = "[[package]]\nname = \"serde\"\nversion = \"1.0.200\"\n";
        assert!(pinned_in(cargo, "serde", "1.0"));
        assert!(
            !pinned_in(cargo, "serde", "2.0"),
            "another major version is new"
        );
        assert!(
            !pinned_in(cargo, "serde", "1.0.20"),
            "not a prefix of a number"
        );
        let pnpm = "  axe-core@4.10.0:\n    resolution: {}\n";
        assert!(pinned_in(pnpm, "axe-core", "4.10"));
        assert!(!pinned_in(pnpm, "axe-core", "4.1"));
        assert!(!pinned_in(pnpm, "core", "4.10"), "the name stands whole");
    }

    #[test]
    fn the_capture_of_an_item_is_committed_late_and_out_of_the_proofs_diff() {
        let dir = tempfile::tempdir().unwrap();
        run(dir.path(), &["init", "-q", "-b", "main"]);
        run(dir.path(), &["commit", "-q", "--allow-empty", "-m", "base"]);
        std::fs::create_dir_all(dir.path().join(".tmrw/proofs/x")).unwrap();
        std::fs::write(dir.path().join(".tmrw/proofs/x/result.md"), "ok").unwrap();
        std::fs::write(dir.path().join("a.txt"), "a").unwrap();
        run(dir.path(), &["add", "a.txt"]);
        run(dir.path(), &["commit", "-q", "-m", "work"]);
        let names = || git(dir.path(), &["diff", "--name-only", "HEAD~1...HEAD"]).unwrap();
        assert_eq!(names(), "a.txt\n");
        commit_artifacts(dir.path(), None);
        let committed = git(dir.path(), &["show", "--name-only", "--format=", "HEAD"]).unwrap();
        assert_eq!(committed, ".tmrw/proofs/x/result.md\n");
    }

    /// A project without a remote, and the worktree of a step on `branch`.
    fn local_step(dir: &Path, branch: &str) -> (PathBuf, PathBuf) {
        let root = dir.join("project");
        std::fs::create_dir_all(&root).unwrap();
        run(&root, &["init", "-q", "-b", "main"]);
        run(&root, &["config", "user.name", "t"]);
        run(&root, &["config", "user.email", "t@t"]);
        run(&root, &["commit", "-q", "--allow-empty", "-m", "base"]);
        let worktree = dir.join(branch);
        run(
            &root,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                branch,
                worktree.to_str().unwrap(),
            ],
        );
        (root, worktree)
    }

    #[test]
    fn an_archive_already_on_main_but_for_tmrw_files_brings_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let (root, worktree) = local_step(dir.path(), "ab12-item-3");
        std::fs::write(worktree.join("a.ts"), "x\n").unwrap();
        run(&worktree, &["add", "-A"]);
        run(&worktree, &["commit", "-q", "-m", "a"]);
        assert!(!brings_nothing_to(&root, "ab12-item-3"));
        std::fs::write(root.join("a.ts"), "x\n").unwrap();
        run(&root, &["add", "-A"]);
        run(&root, &["commit", "-q", "-m", "a, by hand"]);
        std::fs::create_dir_all(worktree.join(".tmrw")).unwrap();
        std::fs::write(worktree.join(".tmrw/note.md"), "n\n").unwrap();
        run(&worktree, &["add", "-A"]);
        run(&worktree, &["commit", "-q", "-m", "note"]);
        assert!(brings_nothing_to(&root, "ab12-item-3"));
    }

    #[test]
    fn validated_work_left_uncommitted_is_merged_and_its_branch_goes() {
        let dir = tempfile::tempdir().unwrap();
        let (root, worktree) = local_step(dir.path(), "ab12-item-7");
        std::fs::write(worktree.join("feature.ts"), "export {}\n").unwrap();
        merge(&worktree, &root, Some("ab12: feature"), None, None).unwrap();
        let delivered = git(&root, &["show", "--name-only", "--format=", "main"]).unwrap();
        assert_eq!(delivered, "feature.ts\n");
        discard(&worktree, &root, "ab12-item-7");
        assert!(!worktree.exists());
        assert_eq!(
            git(&root, &["branch", "--list", "ab12-item-7"]).unwrap(),
            ""
        );
    }

    #[test]
    fn an_item_is_delivered_only_by_a_commit_of_its_own_that_brings_code() {
        let dir = tempfile::tempdir().unwrap();
        let (root, _) = local_step(dir.path(), "unused");
        assert_eq!(delivered_code(&root, "ab12"), Some(false));
        std::fs::create_dir_all(root.join(".tmrw/backlog")).unwrap();
        std::fs::write(root.join(".tmrw/backlog/ab12-x.md"), "done").unwrap();
        run(&root, &["add", "-A"]);
        run(&root, &["commit", "-q", "-m", "ab12-x: feature"]);
        assert_eq!(delivered_code(&root, "ab12"), Some(false), "only .tmrw/");
        std::fs::write(root.join("app.ts"), "x").unwrap();
        run(&root, &["add", "-A"]);
        run(&root, &["commit", "-q", "-m", "cd34-y: other"]);
        assert_eq!(delivered_code(&root, "ab12"), Some(false), "another item");
        std::fs::write(root.join("app.ts"), "y").unwrap();
        run(&root, &["add", "-A"]);
        run(
            &root,
            &["commit", "-q", "-m", "ab12-x: feature, second step"],
        );
        assert_eq!(delivered_code(&root, "ab12"), Some(true));
        // A hand reintegration names the item in its message; a longer word containing it does not.
        let (other, _) = local_step(&dir.path().join("hand"), "unused");
        std::fs::write(other.join("undo.ts"), "x").unwrap();
        run(&other, &["add", "-A"]);
        run(
            &other,
            &[
                "commit",
                "-q",
                "-m",
                "feat: undo the last delete (reprise du worktree ef56)",
            ],
        );
        assert_eq!(delivered_code(&other, "ef56"), Some(true));
        assert_eq!(delivered_code(&other, "f56"), Some(false));
    }

    #[test]
    fn a_dirty_project_folder_names_its_files_and_merges_once_put_aside() {
        let dir = tempfile::tempdir().unwrap();
        let (root, worktree) = local_step(dir.path(), "ab12-item-8");
        std::fs::write(root.join("README.md"), "base\n").unwrap();
        run(&root, &["add", "-A"]);
        run(&root, &["commit", "-q", "-m", "readme"]);
        std::fs::write(root.join("README.md"), "edited by hand\n").unwrap();
        std::fs::write(worktree.join("feature.ts"), "export {}\n").unwrap();
        let reason = merge(&worktree, &root, Some("ab12: feature"), None, None).unwrap_err();
        assert_eq!(dirty_files(&reason), vec!["README.md".to_owned()]);
        settle_dirty_base(&root, false, 8).unwrap();
        merge(&worktree, &root, Some("ab12: feature"), None, None).unwrap();
        let stash = git(&root, &["stash", "list"]).unwrap();
        assert!(
            stash.contains("put aside before delivering node 8"),
            "{stash}"
        );
    }

    #[test]
    fn a_merge_that_brings_nothing_is_refused_not_recorded() {
        let dir = tempfile::tempdir().unwrap();
        let (root, worktree) = local_step(dir.path(), "ab12-item-9");
        std::fs::create_dir_all(worktree.join(".tmrw/proofs/ab12")).unwrap();
        std::fs::write(worktree.join(".tmrw/proofs/ab12/result.md"), "ok").unwrap();
        let before = git(&root, &["rev-parse", "main"]).unwrap();
        assert!(merge(&worktree, &root, Some("ab12: feature"), None, None).is_err());
        assert_eq!(git(&root, &["rev-parse", "main"]).unwrap(), before);
    }

    #[test]
    fn a_session_that_wrote_nothing_is_no_delivery() {
        let dir = tempfile::tempdir().unwrap();
        let work = dir.path().join("work");
        run(dir.path(), &["init", "--bare", "-b", "main", "origin"]);
        run(dir.path(), &["clone", "-q", "origin", "work"]);
        run(&work, &["commit", "-q", "--allow-empty", "-m", "base"]);
        run(&work, &["push", "-q", "origin", "HEAD:main"]);
        run(&work, &["fetch", "-q"]);
        run(&work, &["remote", "set-head", "origin", "main"]);
        run(&work, &["checkout", "-q", "-b", "pr/1"]);
        assert!(nothing_written(&work));
        std::fs::write(work.join("a.txt"), "x").unwrap();
        assert!(!nothing_written(&work));
        run(&work, &["add", "."]);
        run(&work, &["commit", "-q", "-m", "a"]);
        assert!(!nothing_written(&work));
    }

    #[test]
    fn a_step_whose_content_is_already_on_main_adds_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let work = dir.path().join("work");
        run(dir.path(), &["init", "--bare", "-b", "main", "origin"]);
        run(dir.path(), &["clone", "-q", "origin", "work"]);
        run(&work, &["commit", "-q", "--allow-empty", "-m", "base"]);
        run(&work, &["push", "-q", "origin", "HEAD:main"]);
        run(&work, &["fetch", "-q"]);
        run(&work, &["remote", "set-head", "origin", "main"]);
        run(&work, &["checkout", "-q", "-b", "pr/1"]);
        std::fs::write(work.join("a.txt"), "x").unwrap();
        run(&work, &["add", "."]);
        run(&work, &["commit", "-q", "-m", "a"]);
        assert!(!adds_nothing(&work));
        // The same content landed on main by another commit: the branch brings nothing.
        run(&work, &["checkout", "-q", "-b", "other", "origin/main"]);
        std::fs::write(work.join("a.txt"), "x").unwrap();
        run(&work, &["add", "."]);
        run(&work, &["commit", "-q", "-m", "a, again"]);
        run(&work, &["push", "-q", "origin", "HEAD:main"]);
        run(&work, &["fetch", "-q"]);
        run(&work, &["checkout", "-q", "pr/1"]);
        assert!(adds_nothing(&work));
        std::fs::write(work.join("b.txt"), "y").unwrap();
        assert!(!adds_nothing(&work));
    }

    #[test]
    fn publishing_pushes_the_branch_and_needs_a_pull_request() {
        let dir = tempfile::tempdir().unwrap();
        let work = dir.path().join("work");
        run(dir.path(), &["init", "--bare", "-b", "main", "origin"]);
        run(dir.path(), &["clone", "-q", "origin", "work"]);
        run(&work, &["checkout", "-q", "-b", "pr/7"]);
        run(&work, &["commit", "-q", "--allow-empty", "-m", "change"]);

        // `true` stands for a `gh` that finds the pull request of the branch.
        publish(&work, "true", None, None, None).unwrap();
        let origin = dir.path().join("origin");
        assert!(git(&origin, &["rev-parse", "--verify", "pr/7"]).is_some());
        // `false` stands for a `gh` that finds none and cannot open one.
        assert!(publish(&work, "false", None, None, None).is_err());
    }

    #[test]
    fn a_clean_checkout_on_the_default_branch_fast_forwards_and_a_dirty_one_does_not() {
        let dir = tempfile::tempdir().unwrap();
        let (checkout, other) = (dir.path().join("checkout"), dir.path().join("other"));
        run(dir.path(), &["init", "--bare", "-b", "main", "origin"]);
        run(dir.path(), &["clone", "-q", "origin", "other"]);
        run(&other, &["commit", "-q", "--allow-empty", "-m", "one"]);
        run(&other, &["push", "-q", "origin", "HEAD:main"]);
        run(dir.path(), &["clone", "-q", "origin", "checkout"]);
        run(&other, &["commit", "-q", "--allow-empty", "-m", "two"]);
        run(&other, &["push", "-q", "origin", "HEAD:main"]);
        let head = |repo: &Path| git(repo, &["rev-parse", "HEAD"]).unwrap();

        fast_forward(&checkout).unwrap();
        assert_eq!(head(&checkout), head(&other));

        run(&other, &["commit", "-q", "--allow-empty", "-m", "three"]);
        run(&other, &["push", "-q", "origin", "HEAD:main"]);
        std::fs::write(checkout.join("f"), "x").unwrap();
        run(&checkout, &["add", "f"]);
        assert!(fast_forward(&checkout).is_err());
        assert_ne!(head(&checkout), head(&other));
    }

    #[test]
    fn the_last_verdict_line_decides_and_none_blocks() {
        assert_eq!(Verdict::of("fine\nVERDICT: ok\n"), Verdict::Ok);
        assert_eq!(
            Verdict::of("VERDICT: ok\nbut\nVERDICT: block"),
            Verdict::Block
        );
        assert_eq!(Verdict::of("no line"), Verdict::Block);
        assert_eq!(reviewed(&review_title(7, "x")), Some(7));
    }

    #[test]
    fn an_attempt_fails_only_when_it_meets_no_new_criterion() {
        let dir = tempfile::tempdir().unwrap();
        let journal = dir.path().join("journal.db");
        let failures = Failures::of(&journal, 4);
        assert_eq!(failures.count(), 0);
        for met in 1..=5 {
            assert_eq!(failures.settle(met), 0, "a new criterion met is progress");
        }
        assert_eq!(failures.settle(5), 1);
        assert_eq!(failures.settle(4), 2);
        assert_eq!(Failures::of(&journal, 4).count(), 2);
        assert_eq!(Failures::of(&journal, 5).count(), 0);
        assert_eq!(
            failures.settle(6),
            0,
            "a proven criterion starts the count again"
        );
    }

    #[test]
    fn a_pr_stops_at_the_second_failure_of_the_same_cause() {
        let dir = tempfile::tempdir().unwrap();
        let journal = dir.path().join("journal.db");
        let failures = Failures::of(&journal, 4);
        let red = "The proof commands failed:\n- web-2: the page calls the API (proof failed)";
        assert!(!failures.again(red, 0), "a first failure is tried again");
        assert!(
            Failures::of(&journal, 4).again(red, 0),
            "the same cause twice stops"
        );
        assert!(
            !failures.again("The proof failed: `npm test`", 0),
            "another cause"
        );
        assert!(!Failures::of(&journal, 5).again(red, 0), "another node");
        failures.again(red, 0);
        failures.settle(0);
        assert!(
            !failures.again(red, 1),
            "a session that delivered a criterion then stopped is no repeat"
        );
    }

    #[test]
    fn the_base_is_the_default_branch_of_the_repository() {
        let dir = tempfile::tempdir().unwrap();
        let work = dir.path().join("work");
        run(dir.path(), &["init", "--bare", "-b", "trunk", "origin"]);
        run(dir.path(), &["clone", "-q", "origin", "work"]);
        // `false` stands for a `gh` that cannot tell.
        assert_eq!(base_with(&work, "false"), FALLBACK, "an empty clone");
        run(&work, &["commit", "-q", "--allow-empty", "-m", "one"]);
        run(&work, &["push", "-q", "origin", "HEAD:trunk"]);
        run(&work, &["remote", "set-head", "origin", "--auto"]);
        assert_eq!(base_with(&work, "false"), "origin/trunk");
        // `echo` stands for a `gh` that answers with the name it prints.
        run(&work, &["remote", "set-head", "origin", "--delete"]);
        assert!(base_with(&work, "echo").starts_with("origin/repo view"));
    }

    #[test]
    fn a_new_dependency_goes_to_a_person_in_every_profile() {
        let dir = tempfile::tempdir().unwrap();
        let run = |args: &[&str]| {
            let status = Command::new("git")
                .args(["-c", "user.name=t", "-c", "user.email=t@t"])
                .args(args)
                .current_dir(dir.path())
                .output()
                .unwrap()
                .status;
            assert!(status.success(), "git {args:?}");
        };
        run(&["init", "-q"]);
        run(&["remote", "add", "origin", "."]);
        std::fs::write(dir.path().join("Cargo.toml"), "[package]\n").unwrap();
        run(&["add", "."]);
        run(&["commit", "-qm", "base"]);
        run(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
        let mechanics = tmrw_core::Mechanics::default();
        std::fs::write(dir.path().join("src.rs"), "fn main() {}\n").unwrap();
        run(&["add", "."]);
        run(&["commit", "-qm", "code"]);
        assert_eq!(merge_hold(dir.path(), &mechanics, true, false, &[]), None);
        std::fs::write(
            dir.path().join("Cargo.lock"),
            "version = 4\n\n[[package]]\nname = \"x\"\nversion = \"1.0.0\"\nsource = \"registry+https://github.com/rust-lang/crates.io-index\"\n",
        )
        .unwrap();
        run(&["add", "."]);
        run(&["commit", "-qm", "dependency"]);
        for fast in [true, false] {
            assert_eq!(
                merge_hold(dir.path(), &mechanics, fast, false, &[]),
                Some("adds a dependency")
            );
        }
        assert_eq!(merge_hold(dir.path(), &mechanics, true, true, &[]), None);

        // A dependency the lock of the base pins already merges by itself; a new one waits.
        run(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
        std::fs::write(
            dir.path().join("Cargo.lock"),
            "version = 4\n\n[[package]]\nname = \"serde\"\nversion = \"1.0.2\"\n",
        )
        .unwrap();
        run(&["add", "."]);
        run(&["commit", "-qm", "serde pinned"]);
        run(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
        let depend = |name: &str| {
            std::fs::write(
                dir.path().join("Cargo.toml"),
                format!("[package]\n\n[dependencies]\n{name} = \"1\"\n"),
            )
            .unwrap();
            std::fs::write(
                dir.path().join("Cargo.lock"),
                format!(
                    "version = 4\n\n[[package]]\nname = \"serde\"\nversion = \"1.0.2\"\n# {name}\nsource = \"registry+https://github.com/rust-lang/crates.io-index\"\n"
                ),
            )
            .unwrap();
            run(&["add", "."]);
            run(&["commit", "-qm", name]);
            let hold = merge_hold(dir.path(), &mechanics, true, false, &[]);
            run(&["reset", "-q", "--hard", "origin/main"]);
            hold
        };
        assert_eq!(depend("serde"), None, "pinned already");
        assert_eq!(depend("tokio"), Some("adds a dependency"));
    }

    #[test]
    fn a_new_project_without_external_package_merges_by_itself() {
        let dir = tempfile::tempdir().unwrap();
        let run = |args: &[&str]| {
            let status = Command::new("git")
                .args(["-c", "user.name=t", "-c", "user.email=t@t"])
                .args(args)
                .current_dir(dir.path())
                .output()
                .unwrap()
                .status;
            assert!(status.success(), "git {args:?}");
        };
        run(&["init", "-q"]);
        run(&["remote", "add", "origin", "."]);
        std::fs::write(dir.path().join(".gitignore"), "target\n").unwrap();
        run(&["add", "."]);
        run(&["commit", "-qm", "base"]);
        run(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
        let mechanics = tmrw_core::Mechanics::default();
        std::fs::write(
            dir.path().join("Cargo.toml"),
            "[package]\nname = \"mdtoc\"\nversion = \"0.1.0\"\nedition = \"2021\"\nrust-version = \"1.80\"\n\n[dependencies]\n",
        )
        .unwrap();
        let lock = "version = 4\n\n[[package]]\nname = \"mdtoc\"\nversion = \"0.1.0\"\n";
        std::fs::write(dir.path().join("Cargo.lock"), lock).unwrap();
        run(&["add", "."]);
        run(&["commit", "-qm", "project"]);
        assert_eq!(merge_hold(dir.path(), &mechanics, true, false, &[]), None);
        assert!(change(dir.path()).1.is_empty());

        std::fs::write(
            dir.path().join("Cargo.toml"),
            "[package]\nname = \"mdtoc\"\nversion = \"0.1.0\"\nedition = \"2021\"\nrust-version = \"1.80\"\n\n[dependencies]\ntokio = \"1\"\n",
        )
        .unwrap();
        std::fs::write(
            dir.path().join("Cargo.lock"),
            format!("{lock}\n[[package]]\nname = \"tokio\"\nversion = \"1.0.0\"\nsource = \"registry+https://github.com/rust-lang/crates.io-index\"\n"),
        )
        .unwrap();
        run(&["add", "."]);
        run(&["commit", "-qm", "tokio"]);
        assert_eq!(
            merge_hold(dir.path(), &mechanics, true, false, &[]),
            Some("adds a dependency")
        );
        assert_eq!(change(dir.path()).1, ["tokio 1"]);
    }
}
