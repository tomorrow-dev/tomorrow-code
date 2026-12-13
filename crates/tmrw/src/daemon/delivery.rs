//! What happens after a merge, in the background: the commit of the delivery is kept, the project
//! checks run on the default branch, and a delivery that breaks it is reverted at once. The person
//! can revert a delivery in one gesture too. Nothing here stops an agent before the merge.

use std::path::Path;
use std::process::Command;

use super::review::first_failure;
use super::transitions::{Change, apply_now};

/// The file next to the journal where the commit of the delivery of item `id` is kept.
fn kept(journal: &Path, id: &str) -> std::path::PathBuf {
    journal.with_file_name(format!("delivered-{id}.txt"))
}

fn git(root: &Path, args: &[&str]) -> Result<String, String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .map_err(|error| error.to_string())?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
    }
}

/// Keeps the commit the checkout `root` stands on as the delivery of item `id`.
pub(super) fn keep(journal: &Path, root: &Path, id: &str) {
    if let Ok(sha) = git(root, &["rev-parse", "HEAD"]) {
        let _ = std::fs::write(kept(journal, id), sha);
    }
}

/// The first of `commands` that fails on the checkout `root`, which stands on the delivery, run
/// with the variables `env`, with the end of what it wrote.
pub(super) fn broken_by(
    root: &Path,
    commands: &[String],
    env: &[(String, String)],
) -> Option<(String, String)> {
    first_failure(commands, root, env)
}

/// Puts the work a revert took off the default branch of `root` back into the worktree of its
/// step: the worktree stands on the default branch, then reverts the revert. The step goes on
/// from there, its work whole over the current base.
pub(super) fn restore_reverted(worktree: &Path, root: &Path) -> Result<(), String> {
    let revert = git(root, &["rev-parse", "HEAD"])?;
    git(worktree, &["reset", "-q", "--hard", &revert])?;
    if let Err(why) = git(worktree, &["revert", "--no-edit", &revert]) {
        let _ = git(worktree, &["revert", "--abort"]);
        return Err(why);
    }
    Ok(())
}

/// The configuration of the project at `root`.
fn config(root: &Path) -> Option<tmrw_config::Config> {
    let dirs = tmrw_config::Dirs::from_env().ok()?;
    Some(tmrw_config::Config::load(root, dirs.config()))
}

/// The commands that check the default branch after a merge: the `delivery.check` setting of the
/// project when it has one, else the `proofs` of its plugin.
pub(super) fn checks(root: &Path, proofs: Vec<String>) -> Vec<String> {
    match config(root).and_then(|config| config.delivery_check().ok().flatten().map(str::to_owned))
    {
        Some(command) => vec![command],
        None => proofs,
    }
}

/// The URL of the deployed preview the project declares: the `delivery.preview` setting, else
/// `.tmrw/delivery.json` (`{ "preview": "https://..." }`, the former place), if any.
pub(super) fn preview_url(root: &Path) -> Option<String> {
    let valid = |url: &str| url.starts_with("http://") || url.starts_with("https://");
    if let Some(url) =
        config(root).and_then(|config| config.delivery_preview().ok().flatten().map(str::to_owned))
        && valid(&url)
    {
        return Some(url);
    }
    let text = std::fs::read_to_string(root.join(".tmrw/delivery.json")).ok()?;
    let found: serde_json::Value = serde_json::from_str(&text).ok()?;
    found["preview"]
        .as_str()
        .filter(|url| valid(url))
        .map(str::to_owned)
}

/// Calls the deployed preview `url` after a merge: the deploy takes a while, so it is tried
/// `tries` times, `wait` apart. Returns why it does not answer 2xx, `None` when it does.
pub(super) fn preview_down(url: &str, tries: u32, wait: std::time::Duration) -> Option<String> {
    let mut why = String::new();
    for attempt in 0..tries {
        if attempt > 0 {
            std::thread::sleep(wait);
        }
        let output = Command::new("curl")
            .args(["-fsS", "-L", "-m", "15", "-o", "/dev/null", url])
            .output();
        match output {
            Ok(out) if out.status.success() => return None,
            Ok(out) => why = String::from_utf8_lossy(&out.stderr).trim().to_owned(),
            Err(error) => why = error.to_string(),
        }
    }
    Some(why)
}

/// The start of the cause of a block the former rule wrote when a merge broke main and was
/// reverted (before 37cb50215, which sends the step back to work instead).
const REVERTED_BLOCK: &str = "main broke after the merge (";

/// The items of `root` blocked under a rule since changed, reexamined under the current one at the
/// start of the daemon. Returns their ids. 3r2p: notes-cli zbps, blocked on « main broke after the
/// merge (tomorrow-skills check); the merge was reverted » before a reverted merge sent its step
/// back to work, stayed blocked for good. Its work is off main: the item goes back to `todo`, with
/// the cause in its `why` field, and its next step delivers it again with the check green.
pub(super) fn reexamine_blocked(root: &Path) -> Vec<String> {
    let Ok(items) = tmrw_work::TrackedStore::open(root).items() else {
        return vec![];
    };
    items
        .into_iter()
        .filter(|item| item.status == tmrw_work::Status::Blocked)
        .filter_map(|item| {
            let cause = item.fields.get(super::transitions::BLOCKED)?;
            if !cause.starts_with(REVERTED_BLOCK) || !cause.ends_with("the merge was reverted") {
                return None;
            }
            let why = format!("{cause}: deliver it again with this check green");
            apply_now(root, &item.id, Change::Undone(why)).ok()?;
            Some(item.id)
        })
        .collect()
}

/// Reverts the delivery of item `id` on the default branch of `root`, pushes the revert, and puts
/// the item back with `change` (why in its body).
pub(super) fn revert(journal: &Path, root: &Path, id: &str, change: Change) -> Result<(), String> {
    let file = kept(journal, id);
    let sha = std::fs::read_to_string(&file)
        .map_err(|_| "no delivery of this item is kept to undo".to_owned())?;
    let sha = sha.trim();
    if !git(root, &["status", "--porcelain", "--untracked-files=no"])?.is_empty() {
        return Err("the checkout has uncommitted changes".to_owned());
    }
    if let Err(why) = git(root, &["revert", "--no-edit", sha]) {
        let _ = git(root, &["revert", "--abort"]);
        return Err(format!("the delivery cannot be reverted cleanly: {why}"));
    }
    let branch = git(root, &["symbolic-ref", "--short", "HEAD"])?;
    if crate::projects::ready::has_origin(root) {
        git(root, &["push", "origin", &format!("HEAD:{branch}")])?;
    }
    let _ = std::fs::remove_file(file);
    apply_now(root, id, change)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(dir: &Path, args: &[&str]) {
        assert!(
            Command::new("git")
                .arg("-C")
                .arg(dir)
                .args(args)
                .output()
                .unwrap()
                .status
                .success(),
            "{args:?}"
        );
    }

    /// A checkout on `main` with a bare `origin`, and one item file.
    fn project() -> (tempfile::TempDir, std::path::PathBuf, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let (origin, work) = (dir.path().join("origin.git"), dir.path().join("work"));
        std::fs::create_dir_all(&origin).unwrap();
        run(&origin, &["init", "--bare", "-b", "main"]);
        std::fs::create_dir_all(&work).unwrap();
        run(&work, &["init", "-b", "main"]);
        run(&work, &["config", "user.email", "t@t"]);
        run(&work, &["config", "user.name", "t"]);
        run(
            &work,
            &["remote", "add", "origin", origin.to_str().unwrap()],
        );
        let store = tmrw_work::TrackedStore::open(&work);
        let item = store
            .create_item(tmrw_work::NewItem {
                title: "login".into(),
                status: Some(tmrw_work::Status::Done),
                ..tmrw_work::NewItem::default()
            })
            .unwrap();
        run(&work, &["add", "-A"]);
        run(&work, &["commit", "-m", "start"]);
        std::fs::write(work.join("feature.txt"), "x").unwrap();
        run(&work, &["add", "-A"]);
        run(&work, &["commit", "-m", "feat: login"]);
        run(&work, &["push", "origin", "main"]);
        (dir, work, std::path::PathBuf::from(item.id))
    }

    #[test]
    fn a_delivery_is_reverted_pushed_and_the_item_goes_back_with_why() {
        let (dir, work, id) = project();
        let journal = dir.path().join("journal.db");
        let id = id.to_str().unwrap();
        keep(&journal, &work, id);
        revert(
            &journal,
            &work,
            id,
            Change::Undone("main broke after it: cargo check".to_owned()),
        )
        .unwrap();
        assert!(!work.join("feature.txt").exists());
        let item = tmrw_work::TrackedStore::open(&work)
            .items()
            .unwrap()
            .remove(0);
        assert_eq!(item.status, tmrw_work::Status::Todo);
        assert!(
            item.fields
                .get("why")
                .is_some_and(|why| why.contains("main broke after it"))
        );
        let origin = dir.path().join("origin.git");
        assert!(
            git(&origin, &["log", "--oneline", "main"])
                .unwrap()
                .contains("Revert")
        );
        assert!(revert(&journal, &work, id, Change::Undone(String::new())).is_err());
    }

    #[test]
    fn the_preview_url_comes_from_the_project_file_and_a_dead_one_is_told() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(preview_url(dir.path()), None);
        std::fs::create_dir_all(dir.path().join(".tmrw")).unwrap();
        std::fs::write(
            dir.path().join(".tmrw/delivery.json"),
            r#"{"preview":"http://127.0.0.1:9/ok"}"#,
        )
        .unwrap();
        let url = preview_url(dir.path()).unwrap();
        assert!(preview_down(&url, 1, std::time::Duration::ZERO).is_some());
        std::fs::write(
            dir.path().join(".tmrw/delivery.json"),
            r#"{"preview":"ftp://x"}"#,
        )
        .unwrap();
        assert_eq!(preview_url(dir.path()), None);
    }

    #[test]
    fn the_check_setting_replaces_the_proofs_and_the_preview_setting_wins_over_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let proofs = vec!["cargo test".to_owned()];
        assert_eq!(checks(dir.path(), proofs.clone()), proofs);
        std::fs::create_dir_all(dir.path().join(".git")).unwrap();
        std::fs::create_dir_all(dir.path().join(".tmrw")).unwrap();
        std::fs::write(
            dir.path().join(".tmrw/tmrw.jsonc"),
            r#"{ "delivery": { "check": "make check", "preview": "https://new.example" } }"#,
        )
        .unwrap();
        std::fs::write(
            dir.path().join(".tmrw/delivery.json"),
            r#"{"preview":"https://old.example"}"#,
        )
        .unwrap();
        assert_eq!(checks(dir.path(), proofs), vec!["make check".to_owned()]);
        assert_eq!(
            preview_url(dir.path()).as_deref(),
            Some("https://new.example")
        );
    }

    #[test]
    fn the_checks_name_the_command_that_fails() {
        let dir = tempfile::tempdir().unwrap();
        let commands = ["true".to_owned(), "echo broken >&2; exit 3".to_owned()];
        assert_eq!(
            broken_by(dir.path(), &commands, &[]),
            Some((commands[1].clone(), "broken".to_owned()))
        );
        assert_eq!(broken_by(dir.path(), &[], &[]), None);
    }
}
