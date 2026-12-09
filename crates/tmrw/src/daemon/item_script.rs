//! The workflow script that does a PR node: implement, verify, review cold, fix. The default is
//! built in; a project replaces it with `.tmrw/workflows/item.js`, the user for all projects with
//! `~/.config/tmrw/workflows/item.js`. The engine keeps admission, retries and the merge; the
//! script only says how one item is worked on.

use std::path::{Path, PathBuf};

use serde_json::json;

/// What `tmrw workflow` reads as the built-in script of an item.
pub const BUILTIN: &str = "builtin:item";

/// The default script, in the language of workflow scripts.
pub const DEFAULT: &str = include_str!("item_default.js");

/// The script to run for an item of the project at `root`: the project's file, then the user's,
/// then the built-in one.
pub fn script_of(root: &Path, config: Option<&Path>) -> String {
    let own: [Option<PathBuf>; 2] = [
        Some(root.join(".tmrw/workflows/item.js")),
        config.map(|dir| dir.join("workflows/item.js")),
    ];
    own.into_iter()
        .flatten()
        .find(|path| path.is_file())
        .map_or_else(|| BUILTIN.to_owned(), |path| path.display().to_string())
}

/// The folder, relative to the worktree, where the item keeps the proof of its delivery: the
/// before and after captures and the sentence of result.
pub fn proof_dir(item: Option<&str>) -> String {
    format!(".tmrw/proofs/{}", proof_name(item))
}

/// The name of the folder of the proof of `item`: its id for a tracked item, else the ticket
/// reduced to lowercase letters, digits and dashes.
pub fn proof_name(item: Option<&str>) -> String {
    let item = item.map(|ticket| super::pilot::tracked_item(ticket).map_or(ticket, |(_, id)| id));
    item.unwrap_or("item")
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect()
}

/// The command line, after the options of the client, that runs `script` on `task` with `model`.
pub fn argv(script: &str, task: &str, model: &str, item: Option<&str>) -> Vec<String> {
    vec![
        "workflow".to_owned(),
        script.to_owned(),
        "--args".to_owned(),
        json!({ "task": task, "model": model, "proof": proof_dir(item) }).to_string(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_project_script_wins_over_the_user_one_and_the_built_in() {
        let project = tempfile::tempdir().unwrap();
        let config = tempfile::tempdir().unwrap();
        assert_eq!(script_of(project.path(), Some(config.path())), BUILTIN);
        std::fs::create_dir_all(config.path().join("workflows")).unwrap();
        std::fs::write(config.path().join("workflows/item.js"), "x").unwrap();
        let user = script_of(project.path(), Some(config.path()));
        assert!(user.starts_with(config.path().to_str().unwrap()));
        std::fs::create_dir_all(project.path().join(".tmrw/workflows")).unwrap();
        std::fs::write(project.path().join(".tmrw/workflows/item.js"), "x").unwrap();
        let own = script_of(project.path(), Some(config.path()));
        assert!(own.starts_with(project.path().to_str().unwrap()));
    }

    #[test]
    fn the_proof_folder_is_named_after_the_item() {
        assert_eq!(proof_dir(Some("backlog:K7m2")), ".tmrw/proofs/backlog-k7m2");
        assert_eq!(proof_dir(None), ".tmrw/proofs/item");
    }

    #[test]
    fn the_built_in_script_is_a_valid_workflow() {
        let script = tmrw_repl::Workflow::parse(DEFAULT).unwrap();
        assert_eq!(script.meta().name, "item");
    }
}
