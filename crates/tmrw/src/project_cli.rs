//! `tmrw project new|add|clone|list|remove` and `tmrw group list|rename|merge|detach|clone`: the
//! projects of the registry and their groups from the shell.

use std::io::Write;
use std::path::{Path, PathBuf};

use clap::{Args, Subcommand};
use tmrw_config::Dirs;

use crate::projects::ready;
use crate::projects::{Creator, GitHub, RegistryFile, Runner, System};

#[derive(Debug, Args)]
pub struct ProjectArgs {
    #[command(subcommand)]
    command: ProjectCommand,
}

#[derive(Debug, Subcommand)]
enum ProjectCommand {
    /// Create a folder in the workspace (or the folder of a group) with git and a starting .tmrw/AGENTS.md
    New {
        name: String,
        /// The group it joins, by id or name
        #[arg(long)]
        group: Option<String>,
        /// Also create a private GitHub repository, in ORG (by default the org of the group)
        #[arg(long, value_name = "ORG", num_args = 0..=1, default_missing_value = "")]
        github: Option<String>,
        /// The GitHub repository is public rather than private
        #[arg(long, requires = "github")]
        public: bool,
        /// The name git signs with in this project only, when git has none yet
        #[arg(long, requires = "git_email")]
        git_name: Option<String>,
        /// The email git signs with in this project only
        #[arg(long, requires = "git_name")]
        git_email: Option<String>,
    },
    /// Give git the name and email to sign with, in the current project only, and make its first
    /// commit when it has none
    Identity { name: String, email: String },
    /// Create a private GitHub repository for the current project and send it there; without it,
    /// deliveries are merged on this machine
    Publish,
    /// Register an existing folder (the current one by default)
    Add {
        path: Option<PathBuf>,
        #[arg(long)]
        group: Option<String>,
    },
    /// Clone a repository (a URL or org/repo) in the workspace, or the group of its org, and register it
    Clone {
        repo: String,
        #[arg(long)]
        group: Option<String>,
    },
    /// List the projects by group
    List,
    /// Propose a draft roadmap of the current project from its repository and GOAL; `--accept`
    /// approves the proposed items (with a GOAL, proposes and approves in one call)
    Goal {
        text: Vec<String>,
        #[arg(long)]
        accept: bool,
    },
    /// Add the skeleton of a new project to the current project's backlog
    Skeleton,
    /// Archive a project (by id, folder or name; the current one by default): it leaves the lists,
    /// nothing is deleted
    Remove { project: Option<String> },
    /// Delete a project for good: it leaves the registry, its pilot settings and the `.tmrw` of
    /// its worktrees go, and its sessions and decisions are hidden in the journal (which stays
    /// append-only). The folder stays unless `--files`.
    Delete {
        project: String,
        /// Also erase the project's folder and its worktrees
        #[arg(long)]
        files: bool,
        /// Do not ask for confirmation
        #[arg(long, short = 'y')]
        yes: bool,
    },
    /// The host the new sessions of a project or group go to when it is online with room
    /// (`preferredHost`); without HOST, the router chooses again
    Host {
        target: String,
        host: Option<String>,
    },
}

impl ProjectArgs {
    /// Returns the exit code.
    pub fn run(self, dirs: &Dirs, out: &mut impl Write, err: &mut impl Write) -> i32 {
        let file = RegistryFile::of_machine(dirs.data()).with_settings(dirs.config());
        let cwd = std::env::current_dir().unwrap_or_default();
        match self.command.run(&file, &System, &cwd, &trust_created, out) {
            Ok(()) => 0,
            Err(error) => {
                let _ = writeln!(err, "Error: {error}");
                1
            }
        }
    }
}

impl ProjectCommand {
    fn run(
        self,
        file: &RegistryFile,
        runner: &dyn Runner,
        cwd: &Path,
        trust: &dyn Fn(&Path),
        out: &mut impl Write,
    ) -> Result<(), String> {
        let creator = Creator::new(file, runner);
        let made = match self {
            Self::New {
                name,
                group,
                github,
                public,
                git_name,
                git_email,
            } => {
                let github = match github {
                    None => GitHub::Off,
                    Some(org) if org.is_empty() => GitHub::OfGroup,
                    Some(org) => GitHub::Org(org),
                };
                let remote = github != GitHub::Off;
                let creator = creator.public(public);
                let creator = match (&git_name, &git_email) {
                    (Some(name), Some(email)) => creator.signing_as(name, email),
                    _ => creator,
                };
                let made = creator.create(&name, group.as_deref(), true, github, true)?;
                let folder = &made.1;
                trust(folder);
                if ready::identity_missing(runner, folder) {
                    let given = ask_identity(out);
                    match given {
                        Some((who, email)) => {
                            ready::set_identity(runner, folder, &who, &email)?;
                            ready::first_commit(runner, folder)?;
                        }
                        None => {
                            let _ = writeln!(out, "{}", ready::IDENTITY_MISSING);
                        }
                    }
                }
                if !remote {
                    let _ = writeln!(
                        out,
                        "Deliveries stay on this machine. To also keep a private copy on GitHub: tmrw project publish"
                    );
                }
                made
            }
            Self::Identity { name, email } => {
                let root =
                    crate::projects::Checkout::root_of(cwd).unwrap_or_else(|| cwd.to_path_buf());
                ready::set_identity(runner, &root, &name, &email)?;
                ready::first_commit(runner, &root)?;
                let _ = writeln!(out, "git signs as {name} <{email}> in {}", root.display());
                return Ok(());
            }
            Self::Publish => {
                let root =
                    crate::projects::Checkout::root_of(cwd).unwrap_or_else(|| cwd.to_path_buf());
                if ready::has_origin(&root) {
                    return Err("this project already has a remote repository".to_owned());
                }
                let name = root
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .ok_or("this folder has no name")?;
                ready::publish(runner, &root, &name)?;
                let _ = writeln!(out, "private repository created and sent: {name}");
                return Ok(());
            }
            Self::Add { path, group } => {
                let path = path.map_or_else(|| cwd.to_path_buf(), |path| cwd.join(path));
                let made = creator.add(&path, group.as_deref())?;
                for line in crate::projects::detect(&made.1) {
                    let _ = writeln!(out, "  {} {}", if line.ok { "✓" } else { "·" }, line.text);
                }
                made
            }
            Self::Clone { repo, group } => creator.clone(&repo, group.as_deref())?,
            Self::List => return list(file, out),
            Self::Goal { text, accept } => {
                let root =
                    crate::projects::Checkout::root_of(cwd).unwrap_or_else(|| cwd.to_path_buf());
                let start = crate::first_run::ProjectStart::new(&root);
                let goal = text.join(" ");
                if accept && goal.trim().is_empty() {
                    let accepted = start.accept()?;
                    let _ = writeln!(out, "Accepted {accepted} items");
                    return Ok(());
                }
                if accept {
                    let (titles, accepted) = start.propose_and_accept(&goal)?;
                    for title in &titles {
                        let _ = writeln!(out, "  · {title}");
                    }
                    let _ = writeln!(out, "Accepted {accepted} items");
                    return Ok(());
                }
                let titles = start.propose(Some(&goal))?;
                if titles.is_empty() {
                    let _ = writeln!(out, "{}", tmrw_work::Proposal::QUESTION);
                } else {
                    for title in &titles {
                        let _ = writeln!(out, "  · {title}");
                    }
                    let _ = writeln!(out, "/project goal --accept to approve them");
                }
                return Ok(());
            }
            Self::Skeleton => {
                let root =
                    crate::projects::Checkout::root_of(cwd).unwrap_or_else(|| cwd.to_path_buf());
                let added = crate::first_run::ProjectStart::new(&root).skeleton()?;
                let _ = writeln!(out, "Added {added} items: the skeleton of a new project");
                return Ok(());
            }
            Self::Host { target, host } => {
                file.update(|registry, _| registry.prefer_host(&target, host.as_deref()))?;
                let _ = match host {
                    Some(host) => writeln!(out, "new sessions of {target} prefer {host}"),
                    None => writeln!(out, "new sessions of {target} go where there is most room"),
                };
                return Ok(());
            }
            Self::Delete {
                project,
                files,
                yes,
            } => return delete(file, &project, files, yes, out),
            Self::Remove { project } => {
                let project = project.unwrap_or_else(|| {
                    crate::projects::Checkout::root_of(cwd)
                        .unwrap_or_else(|| cwd.to_path_buf())
                        .display()
                        .to_string()
                });
                let name = file.update(|registry, _| {
                    let id = registry
                        .find(&project)
                        .ok_or_else(|| format!("no project {project}"))?
                        .id()
                        .as_str()
                        .to_owned();
                    registry.archive(&id, true)?;
                    Ok(id)
                })?;
                let _ = writeln!(out, "archived {name}");
                return Ok(());
            }
        };
        let _ = writeln!(out, "added {} ({})", made.0.as_str(), made.1.display());
        Ok(())
    }
}

/// The worktrees of the repository at `root`, other than `root` itself.
fn worktrees_of(root: &Path) -> Vec<PathBuf> {
    let Ok(output) = std::process::Command::new("git")
        .args(["worktree", "list", "--porcelain"])
        .current_dir(root)
        .output()
    else {
        return Vec::new();
    };
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| line.strip_prefix("worktree "))
        .map(PathBuf::from)
        .filter(|path| path != root)
        .collect()
}

/// `tmrw project delete`: see [`ProjectCommand::Delete`].
fn delete(
    file: &RegistryFile,
    key: &str,
    files: bool,
    yes: bool,
    out: &mut impl Write,
) -> Result<(), String> {
    let registry = file.load()?;
    let project = registry
        .find(key)
        .ok_or_else(|| format!("no project {key}"))?;
    let id = project.id().as_str().to_owned();
    let name = project.name().to_owned();
    let root = project.local_path().map(PathBuf::from);
    if !yes {
        let _ = write!(
            out,
            "Delete {name}{}? [y/N] ",
            if files { " and its files" } else { "" }
        );
        let _ = out.flush();
        let mut answer = String::new();
        let _ = std::io::stdin().read_line(&mut answer);
        if !matches!(answer.trim(), "y" | "Y" | "yes") {
            return Err("not deleted".to_owned());
        }
    }
    let worktrees = root.as_deref().map(worktrees_of).unwrap_or_default();
    // Before the folder goes: the place of the worktrees is named after its real path.
    let home = root
        .as_deref()
        .map(|root| tmrw_worktree::home_in(file.data(), root));
    for path in worktrees.iter().chain(root.iter()) {
        let _ = std::fs::remove_dir_all(path.join(".tmrw"));
    }
    let journal = tmrw_store::Journal::open(file.data().join("journal.db"))
        .map_err(|error| error.to_string())?;
    for path in worktrees.iter().chain(root.iter()) {
        journal
            .bury_project(&path.to_string_lossy())
            .map_err(|error| error.to_string())?;
    }
    if let Some(root) = &root {
        crate::daemon::autopilot::forget_project(file.data(), &root.to_string_lossy())?;
    }
    crate::daemon::autopilot::forget_project(file.data(), &id)?;
    if let (Some(user_dir), Some(root)) = (file.settings(), &root) {
        tmrw_config::SettingsStore::open(tmrw_config::Schema::builtin(), root, user_dir)
            .forget_project(root)
            .map_err(|error| error.to_string())?;
    }
    file.update(|registry, _| registry.forget(&id))?;
    if files && let Some(root) = &root {
        for path in worktrees.iter().chain(home.iter()) {
            let _ = std::fs::remove_dir_all(path);
        }
        std::fs::remove_dir_all(root).map_err(|error| format!("{}: {error}", root.display()))?;
        let _ = std::process::Command::new("git")
            .args(["worktree", "prune"])
            .current_dir(root.parent().unwrap_or(root))
            .output();
    }
    let _ = writeln!(out, "deleted {name}");
    Ok(())
}

/// Asks for the name and email of git on a terminal; `None` without one or without an answer.
fn ask_identity(out: &mut impl Write) -> Option<(String, String)> {
    use std::io::{BufRead, IsTerminal};
    let stdin = std::io::stdin();
    if !stdin.is_terminal() {
        return None;
    }
    let _ = writeln!(
        out,
        "Git needs your name and email to save work. They stay in this project only."
    );
    let mut line = |question: &str| {
        let _ = write!(out, "{question}");
        let _ = out.flush();
        let mut text = String::new();
        stdin.lock().read_line(&mut text).ok()?;
        Some(text.trim().to_owned()).filter(|text| !text.is_empty())
    };
    let name = line("Your name: ")?;
    let email = line("Your email: ")?;
    Some((name, email))
}

#[derive(Debug, Args)]
pub struct GroupArgs {
    #[command(subcommand)]
    command: GroupCommand,
}

#[derive(Debug, Subcommand)]
enum GroupCommand {
    /// List the groups with their folder, org and projects
    List,
    /// Rename a group (by id or name)
    Rename { group: String, name: String },
    /// Move the projects of FROM into INTO; FROM is gone
    Merge { into: String, from: String },
    /// Take a project (by id, folder or name) out of its group
    Detach { project: String },
    /// Clone a repository of the GitHub org of a group (NAME or ORG/NAME) in its folder
    Clone {
        repo: String,
        /// The group, by id or name; by default the group of the org of ORG/NAME
        #[arg(long)]
        group: Option<String>,
    },
}

impl GroupArgs {
    /// Returns the exit code.
    pub fn run(self, dirs: &Dirs, out: &mut impl Write, err: &mut impl Write) -> i32 {
        let file = RegistryFile::of_machine(dirs.data());
        match self.command.run(&file, &System, out) {
            Ok(()) => 0,
            Err(error) => {
                let _ = writeln!(err, "Error: {error}");
                1
            }
        }
    }
}

impl GroupCommand {
    fn run(
        self,
        file: &RegistryFile,
        runner: &dyn Runner,
        out: &mut impl Write,
    ) -> Result<(), String> {
        let id = |registry: &crate::projects::Registry, key: &str| {
            registry
                .group(key)
                .map(|group| group.id().to_owned())
                .ok_or_else(|| format!("no group {key}"))
        };
        match self {
            Self::List => {
                let registry = file.load()?;
                if registry.groups().is_empty() {
                    let _ = writeln!(out, "No groups.");
                }
                for group in registry.groups() {
                    let place = [group.folder(), group.org()]
                        .into_iter()
                        .flatten()
                        .collect::<Vec<_>>()
                        .join(" · ");
                    let _ = writeln!(out, "{}  {}  ({place})", group.id(), group.name());
                    for path in registry.group_paths(group) {
                        let _ = writeln!(out, "  {}", path.display());
                    }
                }
            }
            Self::Rename { group, name } => {
                file.update(|registry, _| registry.rename_group(&id(registry, &group)?, &name))?;
                let _ = writeln!(out, "renamed {group} to {name}");
            }
            Self::Merge { into, from } => {
                file.update(|registry, _| {
                    let (into, from) = (id(registry, &into)?, id(registry, &from)?);
                    registry.merge_groups(&into, &from)
                })?;
                let _ = writeln!(out, "merged {from} into {into}");
            }
            Self::Detach { project } => {
                let group = file.update(|registry, _| {
                    let found = registry
                        .find(&project)
                        .ok_or_else(|| format!("no project {project}"))?;
                    let id = found.id().clone();
                    let group = registry
                        .group_of(&id)
                        .ok_or_else(|| format!("{project} is in no group"))?
                        .id()
                        .to_owned();
                    registry.detach(&group, id.as_str())?;
                    Ok(group)
                })?;
                let _ = writeln!(out, "detached {project} from {group}");
            }
            Self::Clone { repo, group } => {
                let creator = Creator::new(file, runner);
                let (id, folder) = match group {
                    Some(group) => creator.clone_in_group(&repo, &group)?,
                    None => creator.clone(&repo, None)?,
                };
                let _ = writeln!(out, "added {} ({})", id.as_str(), folder.display());
            }
        }
        Ok(())
    }
}

/// A project tmrw creates is trusted: its first session asks nothing.
fn trust_created(folder: &Path) {
    crate::trust::Folder::new(folder, &std::env::vars().collect()).trust_created();
}

/// `/project <args>` of the TUI: the same commands, from a line; what they print.
pub fn run_line(
    file: &RegistryFile,
    runner: &dyn Runner,
    cwd: &Path,
    line: &str,
) -> Result<String, String> {
    #[derive(clap::Parser)]
    #[command(name = "/project", no_binary_name = true)]
    struct Line {
        #[command(subcommand)]
        command: ProjectCommand,
    }
    let words = line.split_whitespace();
    let parsed = <Line as clap::Parser>::try_parse_from(words).map_err(|error| {
        error
            .render()
            .to_string()
            .lines()
            .next()
            .unwrap_or_default()
            .trim_start_matches("error: ")
            .to_owned()
    })?;
    let mut out = Vec::new();
    parsed
        .command
        .run(file, runner, cwd, &trust_created, &mut out)?;
    Ok(String::from_utf8_lossy(&out).trim_end().to_owned())
}

/// The projects by group, then those of no group; archived ones left out.
fn list(file: &RegistryFile, out: &mut impl Write) -> Result<(), String> {
    let registry = file.load()?;
    if registry.projects().iter().all(|project| project.archived()) {
        let _ = writeln!(
            out,
            "No projects. Add one with `tmrw project add <folder>`."
        );
    }
    let line = |out: &mut dyn Write, project: &crate::projects::Project| {
        let _ = writeln!(
            out,
            "  {}  {}",
            project.name(),
            project.local_path().unwrap_or(project.id().as_str())
        );
    };
    let live = |id: &crate::projects::ProjectId| {
        registry
            .projects()
            .iter()
            .find(|project| project.id() == id && !project.archived())
    };
    for group in registry.groups() {
        let _ = writeln!(out, "{}", group.name());
        for project in group.projects().iter().filter_map(live) {
            line(out, project);
        }
    }
    let alone: Vec<_> = registry
        .projects()
        .iter()
        .filter(|project| !project.archived() && registry.group_of(project.id()).is_none())
        .collect();
    if !alone.is_empty() && !registry.groups().is_empty() {
        let _ = writeln!(out, "—");
    }
    for project in alone {
        line(out, project);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use clap::Parser;

    use super::*;
    use crate::projects::Folders;
    use crate::projects::create::tests::Fake;

    #[derive(Parser)]
    struct Cli {
        #[command(subcommand)]
        command: ProjectCommand,
    }

    fn run(file: &RegistryFile, fake: &Fake, cwd: &Path, args: &[&str]) -> Result<String, String> {
        let cli = Cli::try_parse_from(std::iter::once("project").chain(args.iter().copied()))
            .map_err(|error| error.to_string())?;
        let mut out = Vec::new();
        cli.command.run(file, fake, cwd, &|_| {}, &mut out)?;
        Ok(String::from_utf8(out).unwrap())
    }

    #[test]
    fn a_project_goal_proposes_a_draft_and_accepts_it() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("README.md"), "- [ ] pay\n").unwrap();
        let home = tempfile::tempdir().unwrap();
        let file = RegistryFile::new(
            &home.path().join("data"),
            Folders::new(home.path().to_path_buf(), None, vec![]),
        );
        let fake = Fake::default();
        let statuses = || {
            tmrw_work::TrackedStore::open(dir.path())
                .items()
                .unwrap()
                .into_iter()
                .map(|item| (item.title, item.status))
                .collect::<Vec<_>>()
        };
        let said = run(&file, &fake, dir.path(), &["goal", "ship", "the", "shop"]).unwrap();
        assert!(said.contains("--accept"), "{said}");
        let items = statuses();
        assert!(
            items
                .iter()
                .any(|(title, _)| title.contains("Ship the shop"))
        );
        assert!(items.iter().all(|(_, s)| *s == tmrw_work::Status::Proposed));
        run(&file, &fake, dir.path(), &["goal", "--accept"]).unwrap();
        assert!(
            statuses()
                .iter()
                .all(|(_, s)| *s == tmrw_work::Status::Todo)
        );
    }

    #[test]
    fn a_project_goal_with_accept_proposes_and_accepts_in_one_call() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("README.md"), "- [ ] pay\n").unwrap();
        let home = tempfile::tempdir().unwrap();
        let file = RegistryFile::new(
            &home.path().join("data"),
            Folders::new(home.path().to_path_buf(), None, vec![]),
        );
        let said = run(
            &file,
            &Fake::default(),
            dir.path(),
            &["goal", "ship", "the", "shop", "--accept"],
        )
        .unwrap();
        assert!(said.contains("Accepted 2 items"), "{said}");
        let items = tmrw_work::TrackedStore::open(dir.path()).items().unwrap();
        assert_eq!(items.len(), 2);
        assert!(items.iter().all(|i| i.status == tmrw_work::Status::Todo));
    }

    #[test]
    fn a_project_skeleton_adds_the_items_of_a_new_project() {
        let dir = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        let file = RegistryFile::new(
            &home.path().join("data"),
            Folders::new(home.path().to_path_buf(), None, vec![]),
        );
        let said = run(&file, &Fake::default(), dir.path(), &["skeleton"]).unwrap();
        assert!(said.contains("Added 3 items"), "{said}");
    }

    #[test]
    fn new_add_clone_list_and_remove_on_a_temporary_home() {
        let home = tempfile::tempdir().unwrap();
        let workspace = home.path().join("Workspace");
        std::fs::create_dir_all(workspace.join("notes")).unwrap();
        let file = RegistryFile::new(
            &home.path().join(".local/share/tmrw"),
            Folders::new(workspace.clone(), Some(home.path().to_path_buf()), vec![]),
        );
        let fake = Fake::default();

        run(&file, &fake, &workspace, &["new", "app", "--github"]).unwrap();
        run(
            &file,
            &fake,
            &workspace,
            &["new", "lib", "--github", "acme"],
        )
        .unwrap();
        let added = run(&file, &fake, &workspace, &["add", "notes"]).unwrap();
        assert!(added.contains("no git"), "{added}");
        run(&file, &fake, &workspace, &["clone", "acme/site"]).unwrap();
        assert!(run(&file, &fake, &workspace, &["new", "x", "--group", "none"]).is_err());

        let listed = run(&file, &fake, &workspace, &["list"]).unwrap();
        for name in ["app", "lib", "notes", "site"] {
            assert!(listed.contains(name), "{listed}");
        }
        run(&file, &fake, &workspace, &["remove", "notes"]).unwrap();
        let listed = run(&file, &fake, &workspace, &["list"]).unwrap();
        assert!(!listed.contains("notes"), "{listed}");
        assert!(run(&file, &fake, &workspace, &["remove", "nope"]).is_err());
        let removed = run_line(&file, &fake, &workspace.join("app"), "remove").unwrap();
        assert!(removed.starts_with("archived "), "{removed}");
        assert!(run_line(&file, &fake, &workspace, "frobnicate").is_err());

        let calls = fake.calls.lock().unwrap();
        assert!(
            calls.contains(&"gh repo create app --private --source . --remote origin".to_owned())
        );
        assert!(
            calls.contains(
                &"gh repo create acme/lib --private --source . --remote origin".to_owned()
            )
        );
        assert!(workspace.join("app/.tmrw/AGENTS.md").is_file());
    }

    #[test]
    fn a_deleted_project_recreated_at_the_same_path_gets_nothing_back() {
        let home = tempfile::tempdir().unwrap();
        let workspace = home.path().join("Workspace");
        std::fs::create_dir_all(&workspace).unwrap();
        let data = home.path().join(".local/share/tmrw");
        let file = RegistryFile::new(
            &data,
            Folders::new(workspace.clone(), Some(home.path().to_path_buf()), vec![]),
        )
        .with_settings(&home.path().join(".config/tmrw"));
        let fake = Fake::default();
        run(&file, &fake, &workspace, &["new", "acceptance-a"]).unwrap();
        let root = workspace.join("acceptance-a");
        let path = root.to_string_lossy().into_owned();
        let notice = |at: i64| tmrw_core::InboxEntry {
            id: format!("n{at}"),
            session: tmrw_core::SessionId(String::new()),
            project: path.clone(),
            kind: tmrw_core::InboxKind::Notice,
            question: serde_json::json!({ "notice": "old" }),
            recommendation: None,
            reversible: true,
            due_at: None,
            state: tmrw_core::InboxState::Pending,
            answer: None,
            settled_by: None,
            created_at: at,
            updated_at: at,
        };
        let journal = tmrw_store::Journal::open(data.join("journal.db")).unwrap();
        journal.record_inbox(&notice(1)).unwrap();
        std::fs::write(
            data.join("autopilot.json"),
            format!(r#"{{"version":2,"global":true,"stops":{{"{path}":"old stop"}}}}"#),
        )
        .unwrap();

        let user_file = home.path().join(".config/tmrw/tmrw.jsonc");
        std::fs::create_dir_all(user_file.parent().unwrap()).unwrap();
        std::fs::write(
            &user_file,
            format!(r#"{{ "projects": {{ "{path}": {{ "level": "autopilot" }}, "/other": {{ "level": "autopilot" }} }} }}"#),
        )
        .unwrap();

        run(&file, &fake, &workspace, &["delete", "acceptance-a", "-y"]).unwrap();
        assert!(root.is_dir(), "the folder stays without --files");
        let settings = std::fs::read_to_string(&user_file).unwrap();
        assert!(
            !settings.contains(path.as_str()) && settings.contains("/other"),
            "{settings}"
        );
        assert!(journal.inbox_pending(0, 10).unwrap().entries.is_empty());
        let modes = std::fs::read_to_string(data.join("autopilot.json")).unwrap();
        assert!(!modes.contains("old stop"), "{modes}");
        assert!(file.load().unwrap().find("acceptance-a").is_none());

        run(&file, &fake, &workspace, &["delete", "acceptance-a", "-y"]).unwrap_err();
        std::fs::remove_dir_all(&root).unwrap();
        run(&file, &fake, &workspace, &["new", "acceptance-a"]).unwrap();
        assert!(journal.inbox_pending(0, 10).unwrap().entries.is_empty());
        run(
            &file,
            &fake,
            &workspace,
            &["delete", "acceptance-a", "-y", "--files"],
        )
        .unwrap();
        assert!(!root.exists());
    }

    #[derive(Parser)]
    struct GroupCli {
        #[command(subcommand)]
        command: GroupCommand,
    }

    fn group(file: &RegistryFile, args: &[&str]) -> Result<String, String> {
        let cli = GroupCli::try_parse_from(std::iter::once("group").chain(args.iter().copied()))
            .map_err(|error| error.to_string())?;
        let mut out = Vec::new();
        cli.command.run(file, &Fake::default(), &mut out)?;
        Ok(String::from_utf8(out).unwrap())
    }

    #[test]
    fn groups_are_listed_renamed_merged_and_left_on_a_temporary_home() {
        let home = tempfile::tempdir().unwrap();
        let workspace = home.path().join("Workspace");
        crate::projects::folders::tests::repo(
            &workspace.join("a/x"),
            Some("git@github.com:a/x.git"),
        );
        crate::projects::folders::tests::repo(
            &workspace.join("a/y"),
            Some("git@github.com:a/y.git"),
        );
        crate::projects::folders::tests::repo(
            &workspace.join("b/z"),
            Some("git@github.com:b/z.git"),
        );
        crate::projects::folders::tests::repo(
            &workspace.join("b/w"),
            Some("git@github.com:b/w.git"),
        );
        let file = RegistryFile::new(
            &home.path().join(".local/share/tmrw"),
            Folders::new(workspace.clone(), Some(home.path().to_path_buf()), vec![]),
        );
        file.update(|registry, folders| {
            registry.propose_groups(vec![workspace.join("a"), workspace.join("b")], folders);
            for key in registry
                .proposals()
                .iter()
                .map(|p| p.key())
                .collect::<Vec<_>>()
            {
                registry.answer(&key, true, folders)?;
            }
            Ok(())
        })
        .unwrap();
        group(&file, &["rename", "a", "Alpha"]).unwrap();
        assert!(group(&file, &["list"]).unwrap().contains("Alpha"));
        group(&file, &["merge", "Alpha", "b"]).unwrap();
        assert_eq!(file.load().unwrap().groups().len(), 1);
        group(&file, &["detach", "z"]).unwrap();
        assert!(group(&file, &["detach", "z"]).is_err());
        let listed = group(&file, &["list"]).unwrap();
        assert_eq!(listed.lines().count(), 4, "{listed}");
        assert!(group(&file, &["rename", "nope", "x"]).is_err());
        let cloned = group(&file, &["clone", "v", "--group", "Alpha"]).unwrap();
        assert!(cloned.contains("github.com/a/v"), "{cloned}");
        assert!(workspace.join("a/v").is_dir());
    }
}
