//! "Show me": the local address of the app a session runs, which the web opens in a tab. A
//! background command of the session that printed a local URL and still listens on its port comes
//! first; else the `dev` script of the project's `package.json`, on the port it names or the one
//! of its tool, when something listens there.

use std::io::{Read as _, Seek as _, SeekFrom};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::Path;
use std::time::Duration;

use tmrw_web_types::SessionDetail;

/// The most of a command's output read to find its address: its end.
const TAIL: u64 = 32 * 1024;

/// How long a port has to answer.
const PROBE: Duration = Duration::from_millis(300);

/// The hosts of a local URL, as dev servers print them.
const HOSTS: [&str; 4] = ["localhost", "127.0.0.1", "0.0.0.0", "[::1]"];

/// The port of a dev server when its script names none, by a word of the script.
const DEFAULT_PORTS: [(&str, u16); 7] = [
    ("next", 3000),
    ("nuxt", 3000),
    ("react-scripts", 3000),
    ("astro", 4321),
    ("ng serve", 4200),
    ("vite", 5173),
    ("svelte-kit", 5173),
];

/// The app a session runs, as what the session shows tells it.
pub(crate) struct RunningApp<'a> {
    detail: &'a SessionDetail,
}

impl<'a> RunningApp<'a> {
    pub(crate) fn of(detail: &'a SessionDetail) -> Self {
        Self { detail }
    }

    /// Its local URL, when something answers there. Blocking: it reads files and opens sockets.
    pub(crate) fn url(&self) -> Option<String> {
        self.printed_by_commands()
            .or_else(|| self.served_by_dev_script())
    }

    /// The last local URL a running background command printed, the latest command first.
    fn printed_by_commands(&self) -> Option<String> {
        self.detail
            .tasks
            .iter()
            .rev()
            .filter(|task| task.kind == "command" && task.ended_at.is_none())
            .filter_map(|task| task.output.as_deref())
            .filter_map(|path| last_url(&tail(Path::new(path))?))
            .find(|(_, port)| listens(*port))
            .map(|(url, _)| url)
    }

    fn served_by_dev_script(&self) -> Option<String> {
        let manifest = Path::new(&self.detail.head.worktree).join("package.json");
        let manifest: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(manifest).ok()?).ok()?;
        let script = manifest["scripts"]["dev"].as_str()?;
        let port = named_port(script).or_else(|| {
            DEFAULT_PORTS
                .iter()
                .find(|(word, _)| script.contains(word))
                .map(|(_, port)| *port)
        })?;
        listens(port).then(|| format!("http://localhost:{port}/"))
    }
}

/// The end of the file at `path`, its terminal colours taken out.
fn tail(path: &Path) -> Option<String> {
    let mut file = std::fs::File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    file.seek(SeekFrom::Start(len.saturating_sub(TAIL))).ok()?;
    let mut bytes = Vec::new();
    file.take(TAIL).read_to_end(&mut bytes).ok()?;
    Some(plain(&String::from_utf8_lossy(&bytes)))
}

/// `text` without its escape sequences (`ESC [ … letter`), which dev servers put inside a URL to
/// colour its port.
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        if ch != '\u{1b}' {
            out.push(ch);
            continue;
        }
        if chars.next() == Some('[') {
            for next in chars.by_ref() {
                if next.is_ascii_alphabetic() {
                    break;
                }
            }
        }
    }
    out
}

/// The last local URL of `text`, `localhost` for any host, with its port.
fn last_url(text: &str) -> Option<(String, u16)> {
    let mut found = None;
    for (at, _) in text.match_indices("http") {
        let rest = &text[at..];
        let (scheme, rest) = match (rest.strip_prefix("http://"), rest.strip_prefix("https://")) {
            (Some(rest), _) => ("http", rest),
            (_, Some(rest)) => ("https", rest),
            _ => continue,
        };
        let Some(after) = HOSTS
            .iter()
            .find_map(|host| rest.strip_prefix(host)?.strip_prefix(':'))
        else {
            continue;
        };
        let digits: String = after.chars().take_while(char::is_ascii_digit).collect();
        let Ok(port) = digits.parse::<u16>() else {
            continue;
        };
        let path: String = after[digits.len()..]
            .chars()
            .take_while(|ch| !ch.is_whitespace() && !matches!(ch, '"' | '\'' | ')' | '>' | ','))
            .collect();
        let path = if path.starts_with('/') {
            path
        } else {
            "/".to_owned()
        };
        found = Some((format!("{scheme}://localhost:{port}{path}"), port));
    }
    found
}

/// The port a script names: `--port N`, `--port=N`, `-p N`, `PORT=N`.
fn named_port(script: &str) -> Option<u16> {
    let words: Vec<&str> = script.split_whitespace().collect();
    words.iter().enumerate().find_map(|(at, word)| {
        let value = match *word {
            "--port" | "-p" => words.get(at + 1).copied(),
            _ => word
                .strip_prefix("--port=")
                .or_else(|| word.strip_prefix("PORT=")),
        }?;
        value.parse().ok()
    })
}

/// Something listens on `port` of this machine.
fn listens(port: u16) -> bool {
    TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, port)), PROBE).is_ok()
}
