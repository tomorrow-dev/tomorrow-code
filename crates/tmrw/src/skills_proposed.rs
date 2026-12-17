//! `tmrw skills`: the skills that the agent proposes at the end of an item
//! (`.tmrw/skills-proposed/<name>/SKILL.md`). Nothing is kept until the person accepts it, in one
//! gesture: `accept` moves it to `.tmrw/skills/`, `reject` deletes it. No skill is ever rewritten
//! silently.

use std::io::Write;
use std::path::{Path, PathBuf};

use clap::{Args, Subcommand};

#[derive(Debug, Args)]
pub struct SkillsArgs {
    #[command(subcommand)]
    pub command: SkillsCommand,
}

#[derive(Debug, Subcommand)]
pub enum SkillsCommand {
    /// List the skills proposed by the agent and waiting for you
    Proposed,
    /// Keep a proposed skill: it moves to `.tmrw/skills`
    Accept { name: String },
    /// Delete a proposed skill
    Reject { name: String },
}

/// A proposed skill: its folder name and the description of its `SKILL.md`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proposed {
    pub name: String,
    pub description: String,
    /// The id of the ticket the skill was learned on, from its `ORIGIN` file.
    pub origin: Option<String>,
    /// The folder holds only `SKILL.md` (and `ORIGIN`).
    only_skill: bool,
    /// The frontmatter declares `allowed-tools`.
    declares_tools: bool,
}

impl Proposed {
    /// Whether the skill may be kept without asking: nothing but a `SKILL.md` that asks for no tool.
    pub fn safe_to_keep(&self) -> bool {
        self.only_skill && !self.declares_tools
    }
}

/// The folder of the skills proposed in the project at `root`.
pub fn proposed_dir(root: &Path) -> PathBuf {
    root.join(".tmrw/skills-proposed")
}

/// The skills proposed in `root`, by name; a folder without a readable `SKILL.md` is left out.
pub fn proposed(root: &Path) -> Vec<Proposed> {
    let Ok(entries) = std::fs::read_dir(proposed_dir(root)) else {
        return Vec::new();
    };
    let mut found: Vec<Proposed> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_str()?.to_owned();
            let text = std::fs::read_to_string(entry.path().join("SKILL.md")).ok()?;
            let only_skill = std::fs::read_dir(entry.path())
                .ok()?
                .flatten()
                .all(|file| matches!(file.file_name().to_str(), Some("SKILL.md" | ORIGIN)));
            let origin = std::fs::read_to_string(entry.path().join(ORIGIN))
                .ok()
                .map(|id| id.trim().to_owned())
                .filter(|id| !id.is_empty());
            Some(Proposed {
                description: description(&text),
                name,
                origin,
                only_skill,
                declares_tools: declares_tools(&text),
            })
        })
        .collect();
    found.sort_by(|a, b| a.name.cmp(&b.name));
    found
}

/// The file of a proposal that names the ticket it was learned on.
const ORIGIN: &str = "ORIGIN";

/// Records in each proposal without an `ORIGIN` the ticket `origin` it was learned on.
pub fn mark_origin(root: &Path, origin: &str) {
    for skill in proposed(root) {
        let file = proposed_dir(root).join(&skill.name).join(ORIGIN);
        if !file.exists() {
            let _ = std::fs::write(file, origin);
        }
    }
}

/// Keeps every proposal that is safe to keep (see [`Proposed::safe_to_keep`]); the names kept.
pub fn keep_safe(root: &Path) -> Vec<String> {
    proposed(root)
        .into_iter()
        .filter(Proposed::safe_to_keep)
        .filter_map(|skill| accept(root, &skill.name).ok().map(|_| skill.name))
        .collect()
}

/// Forgets the skill `name` that was kept: deletes `.tmrw/skills/<name>`.
pub fn forget(root: &Path, name: &str) -> Result<(), String> {
    let dir = root.join(".tmrw/skills").join(name);
    if !valid(name) || !dir.join("SKILL.md").is_file() {
        return Err(format!("no kept skill named {name}"));
    }
    std::fs::remove_dir_all(dir).map_err(|e| e.to_string())
}

fn declares_tools(skill: &str) -> bool {
    skill
        .strip_prefix("---")
        .and_then(|rest| rest.split("---").next())
        .is_some_and(|front| front.lines().any(|line| line.starts_with("allowed-tools")))
}

fn description(skill: &str) -> String {
    skill
        .strip_prefix("---")
        .and_then(|rest| rest.split("---").next())
        .and_then(|front| {
            front
                .lines()
                .find_map(|line| line.strip_prefix("description:"))
        })
        .map(|text| text.trim().trim_matches('"').to_owned())
        .unwrap_or_default()
}

fn valid(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

/// Keeps the proposed skill `name`: moves it to `.tmrw/skills/<name>`.
pub fn accept(root: &Path, name: &str) -> Result<PathBuf, String> {
    let from = existing(root, name)?;
    let to = root.join(".tmrw/skills").join(name);
    if to.exists() {
        return Err(format!(
            "a skill named {name} is already kept in .tmrw/skills: reject the proposal or rename it"
        ));
    }
    std::fs::create_dir_all(root.join(".tmrw/skills")).map_err(|e| e.to_string())?;
    std::fs::rename(&from, &to).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(to.join(ORIGIN));
    Ok(to)
}

/// Deletes the proposed skill `name`.
pub fn reject(root: &Path, name: &str) -> Result<(), String> {
    std::fs::remove_dir_all(existing(root, name)?).map_err(|e| e.to_string())
}

fn existing(root: &Path, name: &str) -> Result<PathBuf, String> {
    let dir = proposed_dir(root).join(name);
    if !valid(name) || !dir.join("SKILL.md").is_file() {
        return Err(format!("no proposed skill named {name}"));
    }
    Ok(dir)
}

impl SkillsArgs {
    /// Returns the exit code.
    pub fn run(&self, root: &Path, out: &mut dyn Write) -> i32 {
        let result = match &self.command {
            SkillsCommand::Proposed => {
                let found = proposed(root);
                if found.is_empty() {
                    let _ = writeln!(out, "no skill proposed");
                }
                for skill in found {
                    let _ = writeln!(out, "{}: {}", skill.name, skill.description);
                }
                return 0;
            }
            SkillsCommand::Accept { name } => {
                accept(root, name).map(|to| format!("kept as {}", to.display()))
            }
            SkillsCommand::Reject { name } => {
                reject(root, name).map(|()| format!("{name} deleted"))
            }
        };
        match result {
            Ok(done) => {
                let _ = writeln!(out, "{done}");
                0
            }
            Err(error) => {
                let _ = writeln!(out, "{error}");
                1
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn propose(root: &Path, name: &str) {
        let dir = proposed_dir(root).join(name);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("SKILL.md"),
            format!("---\nname: {name}\ndescription: Does {name}\n---\nBody\n"),
        )
        .unwrap();
    }

    #[test]
    fn a_proposal_is_kept_or_deleted_by_the_person_only() {
        let root = tempfile::tempdir().unwrap();
        propose(root.path(), "deploy");
        propose(root.path(), "migrate");
        let found = proposed(root.path());
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].description, "Does deploy");

        accept(root.path(), "deploy").unwrap();
        assert!(root.path().join(".tmrw/skills/deploy/SKILL.md").is_file());
        reject(root.path(), "migrate").unwrap();
        assert!(proposed(root.path()).is_empty());

        propose(root.path(), "deploy");
        assert!(accept(root.path(), "deploy").is_err());
        assert!(accept(root.path(), "../etc").is_err());
    }

    #[test]
    fn a_proposal_knows_its_ticket_and_a_kept_skill_can_be_forgotten() {
        let root = tempfile::tempdir().unwrap();
        propose(root.path(), "deploy");
        assert_eq!(proposed(root.path())[0].origin, None);
        mark_origin(root.path(), "k7m2");
        assert_eq!(proposed(root.path())[0].origin.as_deref(), Some("k7m2"));
        assert!(proposed(root.path())[0].safe_to_keep());
        accept(root.path(), "deploy").unwrap();
        assert!(!root.path().join(".tmrw/skills/deploy/ORIGIN").exists());
        forget(root.path(), "deploy").unwrap();
        assert!(!root.path().join(".tmrw/skills/deploy").exists());
        assert!(forget(root.path(), "../x").is_err());
    }

    #[test]
    fn only_a_plain_skill_is_kept_by_itself() {
        let root = tempfile::tempdir().unwrap();
        propose(root.path(), "plain");
        propose(root.path(), "tools");
        std::fs::write(
            proposed_dir(root.path()).join("tools/SKILL.md"),
            "---\nname: tools\ndescription: d\nallowed-tools: Bash\n---\n",
        )
        .unwrap();
        propose(root.path(), "script");
        std::fs::write(proposed_dir(root.path()).join("script/run.sh"), "x").unwrap();
        assert_eq!(keep_safe(root.path()), vec!["plain".to_owned()]);
        assert_eq!(proposed(root.path()).len(), 2);
    }
}
