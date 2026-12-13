//! Projects and worktrees end to end (journey 20 of `docs/internal/stabilization.md`), on the real
//! daemon and a scripted model: a project is added, renamed and deleted while the daemon runs; the
//! worktrees of its agents live in the data of tmrw, out of the project, each one the folder of
//! its session, and go once their work is on `main`; deleting the project takes its worktrees.

mod pilot_world;

use std::path::PathBuf;

use pilot_world::{ITEMS, World};
use serde_json::Value;
use tmrw::projects::RegistryFile;
use tmrw_store::{NodeKind, NodeState, TaskGraph};

/// The files no session may write, which the sandbox mounts over while a command runs.
const PROTECTED: [&str; 4] = [".bashrc", ".mcp.json", ".idea", ".claude"];

fn data(world: &World) -> PathBuf {
    world.path("home/data/tmrw")
}

/// The folder of the worktrees of the project, in the data of tmrw.
fn home(world: &World) -> PathBuf {
    tmrw_worktree::home_in(&data(world), &world.project())
}

/// The worktrees of the project's repository on a branch, other than its checkout: those of
/// agents at work (a place of the warm pool given back is detached).
fn agent_worktrees(world: &World) -> Vec<PathBuf> {
    let listed = world
        .git(&["worktree", "list", "--porcelain"])
        .unwrap_or_default();
    listed
        .split("\n\n")
        .filter(|block| block.lines().any(|line| line.starts_with("branch ")))
        .filter_map(|block| {
            block
                .lines()
                .find_map(|line| line.strip_prefix("worktree "))
        })
        .map(PathBuf::from)
        .filter(|path| *path != world.project())
        .collect()
}

/// The name of the project as `tmrw project list` shows it, `None` once it is gone.
fn listed_name(world: &World) -> Option<String> {
    let listed = world.said(&world.tmrw(&["project", "list"]));
    let project = world.project().display().to_string();
    listed.lines().find_map(|line| {
        let (name, path) = line.trim().split_once("  ")?;
        (path.trim() == project).then(|| name.trim().to_owned())
    })
}

/// The running step of the pilot: its worktree and its session.
fn running_step(world: &World) -> Option<(PathBuf, String)> {
    let graph = TaskGraph::open(data(world).join("journal.db")).ok()?;
    graph
        .nodes()
        .filter(|node| node.kind == NodeKind::Pr && node.state == NodeState::Running)
        .find_map(|node| {
            Some((
                PathBuf::from(node.worktree.clone()?),
                node.session_id.clone()?,
            ))
        })
}

/// The folder the session `id` works in, from its card.
fn cwd_of(world: &World, id: &str) -> Option<PathBuf> {
    let listed = world.tmrw(&["agents", "--json", "--all"]);
    let cards: Value = serde_json::from_slice(&listed.stdout).ok()?;
    cards
        .as_array()?
        .iter()
        .find(|card| card["sessionId"] == id)
        .and_then(|card| card["cwd"].as_str())
        .map(PathBuf::from)
}

fn rename(world: &World, name: &str) {
    let project = world.project().display().to_string();
    RegistryFile::of_machine(&data(world))
        .update(|registry, _| {
            let id = registry
                .find(&project)
                .ok_or("not registered")?
                .id()
                .as_str()
                .to_owned();
            registry.rename_project(&id, name)
        })
        .unwrap();
}

#[test]
fn a_project_lives_with_its_agent_worktrees_out_of_it_from_its_addition_to_its_deletion() {
    let mut world = World::new();
    world.start();
    let added = world.tmrw(&["project", "add"]);
    assert!(added.status.success(), "{}", world.said(&added));
    assert_eq!(listed_name(&world).as_deref(), Some("proj"));
    world.tickets(2);
    let on = world.tmrw(&["pilot", "on"]);
    assert!(on.status.success(), "{}", world.said(&on));
    let [alpha, beta, _] = &ITEMS;

    // B works, held at its gate: A is delivered and its worktree is gone.
    world.until("beta works", || world.path("tmp/waiting").exists());
    assert_eq!(world.status(alpha).as_deref(), Some("done"));
    let (tree, session) = running_step(&world).expect("the step of beta runs");
    assert!(
        tree.starts_with(home(&world)) && !tree.starts_with(world.project()),
        "the worktree {} lives in the data of tmrw\n{}",
        tree.display(),
        world.state()
    );
    assert_eq!(
        agent_worktrees(&world),
        std::slice::from_ref(&tree),
        "{}",
        world.state()
    );
    assert_eq!(
        cwd_of(&world, &session),
        Some(tree.clone()),
        "the folder of its session"
    );

    // Renamed while its step works: the name changes, nothing else.
    rename(&world, "Carnet");
    assert_eq!(listed_name(&world).as_deref(), Some("Carnet"));
    assert_eq!(home(&world), tree.parent().unwrap());
    std::fs::write(world.path("tmp/gate"), "").unwrap();

    // Delivered: no worktree nor branch of a step left, no mount point of the sandbox on main.
    world.until("beta is delivered and leaves nothing behind", || {
        let branches = world
            .git(&["branch", "--format=%(refname:short)"])
            .unwrap_or_default();
        world.status(beta).as_deref() == Some("done")
            && agent_worktrees(&world).is_empty()
            && branches.trim() == "main"
    });
    let on_main = world
        .git(&["ls-tree", "-r", "--name-only", "main"])
        .unwrap();
    for file in PROTECTED {
        assert!(
            !on_main.lines().any(|line| line.starts_with(file)),
            "{file} on main"
        );
    }

    // Deleted with its files while the daemon runs: the folder, its worktrees and their place go.
    let home = home(&world);
    assert!(home.is_dir());
    let deleted = world.tmrw(&["project", "delete", "Carnet", "--files", "--yes"]);
    assert!(deleted.status.success(), "{}", world.said(&deleted));
    assert_eq!(listed_name(&world), None);
    assert!(!world.project().exists(), "the folder of the project");
    assert!(!home.exists(), "the worktrees of the project");
    let settings =
        std::fs::read_to_string(world.path("home/config/tmrw/tmrw.jsonc")).unwrap_or_default();
    assert!(
        !settings.contains(&world.project().display().to_string()),
        "{settings}"
    );
    let status = world.tmrw(&["daemon", "status"]);
    assert!(status.status.success(), "{}", world.said(&status));
}
