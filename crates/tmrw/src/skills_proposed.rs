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
            Some(Proposed {
                description: description(&text),
                name,
            })
        })
        .collect();
    found.sort_by(|a, b| a.name.cmp(&b.name));
    found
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
}
