//! The proof of a step of the interface end to end, on the real daemon: the pilot delivers a
//! screen with its captures on the ticket, and on a machine without a browser it stops naming it.

mod pilot_world;

use std::io::{Read, Write};
use std::net::TcpStream;

use pilot_world::{SCREEN, World};

/// The system browsers `tmrw` looks for in `PATH`.
const BROWSERS: [&str; 4] = [
    "chromium",
    "chromium-browser",
    "google-chrome",
    "google-chrome-stable",
];

fn has_chromium() -> bool {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path).any(|dir| BROWSERS.iter().any(|name| dir.join(name).is_file()))
}

/// `GET path` on the web port of the world: the status line and the body.
fn get(world: &World, path: &str) -> (String, Vec<u8>) {
    let config = std::fs::read_to_string(world.path("home/config/tmrw/tmrw.jsonc")).unwrap();
    let port = serde_json::from_str::<serde_json::Value>(&config).unwrap()["web"]["port"]
        .as_u64()
        .unwrap();
    let paired = world.tmrw(&["web", "pair", "--token", "test"]);
    let token = world.said(&paired);
    let mut stream = TcpStream::connect(("127.0.0.1", port as u16)).unwrap();
    write!(
        stream,
        "GET {path} HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {}\r\nConnection: close\r\n\r\n",
        token.trim()
    )
    .unwrap();
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).unwrap();
    let split = raw.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
    let head = String::from_utf8_lossy(&raw[..split]).into_owned();
    (
        head.lines().next().unwrap_or_default().to_owned(),
        raw[split..].to_vec(),
    )
}

fn file_pilot(world: &mut World) {
    world.start();
    let added = world.tmrw(&["project", "add"]);
    assert!(added.status.success(), "{}", world.said(&added));
    world.ticket(&SCREEN);
    let on = world.tmrw(&["pilot", "on"]);
    assert!(on.status.success(), "{}", world.said(&on));
}

#[test]
fn an_interface_step_is_delivered_with_its_captures_on_the_ticket() {
    assert!(
        has_chromium(),
        "la garde exige un Chromium : aucun de {BROWSERS:?} dans le PATH"
    );
    let mut world = World::new();
    file_pilot(&mut world);
    world.until("the screen is done", || {
        world.status(&SCREEN).as_deref() == Some("done")
    });
    let id = world.id(&SCREEN).to_owned();
    let state = world.state();
    let tree = world
        .git(&[
            "ls-tree",
            "-r",
            "--name-only",
            "main",
            &format!(".tmrw/proofs/{id}"),
        ])
        .unwrap_or_default();
    for shot in ["desktop.png", "mobile.png", "dark.png"] {
        assert!(
            tree.lines().any(|line| line.ends_with(&format!("/{shot}"))),
            "{shot} is on main\n{tree}\n{state}"
        );
    }
    let project = world.project().display().to_string();
    let (status, body) = get(
        &world,
        &format!("/api/backlog/proof?p={project}&id={id}&shot=desktop"),
    );
    assert!(status.contains("200"), "{status}\n{state}");
    assert!(body.starts_with(b"\x89PNG"), "a PNG is served");
    assert_eq!(world.runs(&SCREEN), 1, "{state}");
}

#[test]
fn without_a_browser_an_interface_step_stops_naming_it() {
    let mut world = World::new();
    world.without_browser();
    file_pilot(&mut world);
    world.until("the screen is blocked", || {
        world.status(&SCREEN).as_deref() == Some("blocked")
    });
    let id = world.id(&SCREEN).to_owned();
    let file = world.file_of(&id).unwrap();
    let text = std::fs::read_to_string(file).unwrap();
    assert!(text.contains("no browser"), "{text}\n{}", world.state());
    let log = world
        .git(&["log", "--format=%s", "main"])
        .unwrap_or_default();
    assert!(!log.contains(SCREEN.title), "nothing delivered\n{log}");
    let shelf: Vec<String> = std::fs::read_dir(world.path("home/data/tmrw/browser"))
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(shelf, ["failed"], "nothing downloaded");
    assert_eq!(world.runs(&SCREEN), 1, "not played again");
}
