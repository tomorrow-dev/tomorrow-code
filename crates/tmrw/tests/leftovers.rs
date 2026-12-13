//! The temporary folders of the sessions: a session removes its scratch folder (`tmrw-<pid>`) and
//! its sandbox folders (`tmrw-sandbox-*`, their process in a `pid` file) as it ends, and the
//! daemon removes those of the sessions that ended without it (killed, crashed) as it starts.
//! The VPS of Sam kept hundreds.

mod pilot_world;

use pilot_world::World;

/// Whose folders these are, as the folder names say: the processes that left them.
fn tmrw_folders(world: &World) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(world.path("tmp"))
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with("tmrw-"))
        .collect();
    names.sort();
    names
}

#[test]
fn a_session_takes_its_temporary_folders_and_the_daemon_sweeps_those_of_dead_ones() {
    let mut world = World::new();
    let ran = world.tmrw(&["-p", "--model", "mock/m", "hello"]);
    assert!(ran.status.success(), "{}", world.said(&ran));
    assert_eq!(
        tmrw_folders(&world),
        Vec::<String>::new(),
        "a session leaves nothing"
    );

    let mut child = std::process::Command::new("true").spawn().unwrap();
    let gone = child.id();
    child.wait().unwrap();
    let alive = std::process::id();
    for (name, owner) in [
        (format!("tmrw-{gone}"), None),
        ("tmrw-sandbox-gone01".to_owned(), Some(gone)),
        (format!("tmrw-{alive}"), None),
        ("tmrw-sandbox-live01".to_owned(), Some(alive)),
    ] {
        let dir = world.path("tmp").join(name);
        std::fs::create_dir_all(dir.join("tasks")).unwrap();
        if let Some(owner) = owner {
            std::fs::write(dir.join("pid"), owner.to_string()).unwrap();
        }
    }
    world.start();
    // The daemon's own folders may be there too.
    let made = [
        format!("tmrw-{gone}"),
        "tmrw-sandbox-gone01".to_owned(),
        format!("tmrw-{alive}"),
        "tmrw-sandbox-live01".to_owned(),
    ];
    let left: Vec<String> = tmrw_folders(&world)
        .into_iter()
        .filter(|name| made.contains(name))
        .collect();
    assert_eq!(
        left,
        [format!("tmrw-{alive}"), "tmrw-sandbox-live01".to_owned()],
        "the folders of a process gone are removed as the daemon starts, a live one keeps its own"
    );
}
