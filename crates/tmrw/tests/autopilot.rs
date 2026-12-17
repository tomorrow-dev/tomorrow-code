//! The autopilot end to end, on the real daemon: a throwaway git project with three items that
//! wait on each other (B after A, C after B), a scripted model behind a local Chat Completions
//! endpoint (nothing leaves the machine). The pilot takes the items, its sessions play them, the
//! deliveries land on `main` and the items end `done` without anyone answering anything; the
//! daemon restarts while B works, and nothing is played twice nor paused.

mod pilot_world;

use pilot_world::{ITEMS, PilotModel, World};

#[test]
fn the_autopilot_delivers_three_dependent_items_across_a_restart_of_the_daemon() {
    let mut world = World::new();
    world.start();
    // The project is added while the daemon runs, its tickets filed after.
    let added = world.tmrw(&["project", "add"]);
    assert!(added.status.success(), "{}", world.said(&added));
    world.tickets(ITEMS.len());
    let on = world.tmrw(&["pilot", "on"]);
    assert!(on.status.success(), "{}", world.said(&on));
    let [alpha, beta, gamma] = &ITEMS;

    // B works, held at its gate: the daemon restarts under it.
    world.until("beta works", || world.path("tmp/waiting").exists());
    assert_eq!(world.status(alpha).as_deref(), Some("done"), "A before B");
    assert_eq!(
        world.status(gamma).as_deref(),
        Some("todo"),
        "C waits for B"
    );
    world.restart();
    std::fs::write(world.path("tmp/gate"), "").unwrap();

    world.until("the three items are done", || {
        ITEMS
            .iter()
            .all(|item| world.status(item).as_deref() == Some("done"))
    });

    let log = world
        .git(&["log", "--format=%s", "main"])
        .unwrap_or_default();
    for item in [alpha, beta, gamma] {
        let state = world.state();
        assert_eq!(
            world
                .git(&["show", &format!("main:{}", item.file)])
                .as_deref(),
            Some(format!("{}\n", item.key).as_str()),
            "the work of {} is on main\n{state}",
            item.key,
        );
        assert_eq!(
            log.lines()
                .filter(|line| line.starts_with(&format!("{}-", world.id(item))))
                .count(),
            1,
            "{} delivered once\n{state}",
            item.key,
        );
        assert_eq!(world.runs(item), 1, "{} played once\n{state}", item.key);
        assert_eq!(
            world.model.count("plan", item.key),
            1,
            "{} planned once\n{state}",
            item.key,
        );
    }
    let pilot = world.pilot();
    assert!(
        pilot.contains("on, day and night") && !pilot.contains("stopped"),
        "the pilot goes on: {pilot}"
    );
}

/// 2oak: « Toujours » is « Autopilote ». `tmrw autopilot on always` chooses the level of the
/// project, which merges its green deliveries alone; `on validate` leaves it, each merge asked.
#[test]
fn the_pilot_on_always_chooses_the_autopilot_level() {
    let world = World::new();
    std::fs::write(world.path("home/config/tmrw/tmrw.jsonc"), "{}\n").unwrap();
    let added = world.tmrw(&["project", "add"]);
    assert!(added.status.success(), "{}", world.said(&added));
    let project = world.project();
    let level = || {
        tmrw_config::SettingsStore::open(
            tmrw_config::Schema::builtin(),
            &project,
            &world.path("home/config/tmrw"),
        )
        .project_level(&project)
        .unwrap()
    };

    let validate = world.tmrw(&["autopilot", "on", "validate"]);
    assert!(validate.status.success(), "{}", world.said(&validate));
    assert_eq!(level(), None, "« Je valide » asks each merge");

    let always = world.tmrw(&["autopilot", "on", "always"]);
    assert!(always.status.success(), "{}", world.said(&always));
    assert_eq!(level().as_deref(), Some("autopilot"));
}
