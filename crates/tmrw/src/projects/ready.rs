//! What a project needs before an agent can deliver anything: a first commit, the name and email
//! git signs with, and a place to deliver (a remote repository, else the machine itself).

use std::path::Path;
use std::process::Command;

use super::create::Runner;

/// What a person reads when git does not know who they are.
pub const IDENTITY_MISSING: &str = "Git does not know your name and email yet, so it cannot save work. \
Give them for this project only: tmrw project identity \"Your Name\" you@example.com";

/// Whether git has no name or no email to sign with in `dir`.
pub fn identity_missing(runner: &dyn Runner, dir: &Path) -> bool {
    ["user.name", "user.email"].iter().any(|key| {
        let known = runner
            .output(dir, "git", &["config", key])
            .is_ok_and(|value| !value.trim().is_empty());
        !known
    })
}

/// Sets the name and email of git for the repository of `dir` only, never for the machine.
pub fn set_identity(
    runner: &dyn Runner,
    dir: &Path,
    name: &str,
    email: &str,
) -> Result<(), String> {
    if name.trim().is_empty() || !email.contains('@') {
        return Err("give a name and an email (name@example.com)".to_owned());
    }
    runner.run(dir, "git", &["config", "--local", "user.name", name.trim()])?;
    runner.run(
        dir,
        "git",
        &["config", "--local", "user.email", email.trim()],
    )
}

/// Whether the repository of `dir` has at least one commit.
pub fn has_commit(runner: &dyn Runner, dir: &Path) -> bool {
    runner
        .run(dir, "git", &["rev-parse", "--verify", "--quiet", "HEAD"])
        .is_ok()
}

/// Commits what `dir` holds as the first commit when it has none. `Ok(false)` when git has no
/// identity yet: nothing is committed, the person is asked for one.
pub fn first_commit(runner: &dyn Runner, dir: &Path) -> Result<bool, String> {
    if has_commit(runner, dir) {
        return Ok(true);
    }
    if identity_missing(runner, dir) {
        return Ok(false);
    }
    runner.run(dir, "git", &["add", "-A"])?;
    runner.run(
        dir,
        "git",
        &[
            "commit",
            "--quiet",
            "--allow-empty",
            "-m",
            "Start the project",
        ],
    )?;
    Ok(true)
}

/// Whether the repository of `dir` has a remote named `origin`: without one, a delivery stays on
/// the machine, merged locally.
pub fn has_origin(dir: &Path) -> bool {
    Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["remote", "get-url", "origin"])
        .output()
        .is_ok_and(|output| output.status.success())
}

/// Creates a private GitHub repository for the project in `dir`, named `name`, as its `origin`,
/// and sends what it holds. Only on the explicit request of the person.
pub fn publish(runner: &dyn Runner, dir: &Path, name: &str) -> Result<(), String> {
    runner.run(
        dir,
        "gh",
        &[
            "repo",
            "create",
            name,
            "--private",
            "--source",
            ".",
            "--remote",
            "origin",
            "--push",
        ],
    )
}

/// Why nothing can be delivered from `dir` yet, in plain words; `None` when it is ready.
pub fn blocker(runner: &dyn Runner, dir: &Path) -> Option<&'static str> {
    if identity_missing(runner, dir) {
        Some(IDENTITY_MISSING)
    } else if !has_commit(runner, dir) {
        Some("The project has no first commit yet: run tmrw project identity to make it.")
    } else {
        None
    }
}
