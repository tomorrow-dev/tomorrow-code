//! What a step of the pilot leaves behind, and what the engine makes of it once the step ends
//! (decision of 2026-12-13: tmrw uses its own capabilities by itself, without the person).
//!
//! Every step reads the skill of the harness and is offered its tools. A step that offers a
//! choice between designs must end on two published pages at least and one question whose every
//! option is linked to its page, or it is sent back with what it lacks. A mockup left as an HTML
//! file is published and captured; a question asked in text goes to « À toi » as a decision.

use std::io::{Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use tmrw_store::{ArtifactVersion, Journal, MissionLedger, TaskNode, TitleKind};
use tmrw_work::Decision;

use super::review;
use super::{Card, Executor};
use crate::artifacts::link_in as artifact_link;
use crate::daemon::pilot::tracked_item;

/// What a step of a choice between designs must leave, which its prompt says and the engine checks.
const DESIGN_CHOICE: &str = "\n\n## What this step leaves\nThis step offers the person a \
choice between designs. Publish each direction as its own page with the `Artifact` tool (one \
HTML file per direction, two at least), then ask the choice with `AskUserQuestion`: one option \
per direction, the `preview` of each option the link `/a/<id>` of its page. Never propose the \
directions in text only nor leave a mockup as a file only: nobody sees them. The engine checks \
both once the step ends and sends the step back otherwise.";

/// The line that ends the answer of a step that cannot be done for want of a capability of the
/// machine; the engine stops the step on it and names the capability to the person (fwo6).
pub(super) const MISSING_CAPABILITY: &str = "MISSING CAPABILITY:";

/// What every step reads of a capability the machine lacks (fwo6): brained 145af10 built « a
/// gallery of states for the visual review without a browser on the VPS ».
const NO_WORKAROUND: &str = "\n\n## When a capability is missing\nNever build in the project a \
workaround for a capability this machine lacks (a browser, a capture tool, a service, an access): \
no gallery of states, page, mode, script or fake made to do without it. That code is outside \
every scope and the review blocks it. Do what does not depend on the capability, then stop and \
end your answer on the line `MISSING CAPABILITY: <the capability>`: the engine stops the step and \
names the capability to the person.";

/// The kind of a step, read from its card, which says what it must leave.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum StepKind {
    /// The person chooses between designs the step proposes.
    DesignChoice,
    Other,
}

/// The words of a card about the look of a product.
const DESIGN_WORDS: [&str; 8] = [
    "direction artistique",
    "directions artistiques",
    "art direction",
    "design direction",
    "maquette",
    "mockup",
    "charte graphique",
    "identité visuelle",
];

/// The words of a card that offer a choice.
const CHOICE_WORDS: [&str; 9] = [
    "directions",
    "propos",
    "choix",
    "choisir",
    "choose",
    "pistes",
    "variantes",
    "variants",
    "alternatives",
];

impl StepKind {
    /// The kind of the step whose card is `card`: a choice between designs when it speaks of
    /// the look of the product (or of « DA ») and of options to choose from.
    pub(super) fn of(card: &str) -> Self {
        let lower = card.to_lowercase();
        let da = card
            .split(|c: char| !c.is_alphanumeric())
            .any(|word| word == "DA");
        let design = da || DESIGN_WORDS.iter().any(|word| lower.contains(word));
        match design && CHOICE_WORDS.iter().any(|word| lower.contains(word)) {
            true => Self::DesignChoice,
            false => Self::Other,
        }
    }
}

/// What every step of the pilot reads after its task: the skill of the harness, whatever the
/// settings say of the bundled skills, then what its kind must leave.
pub(super) fn instructions(node: &TaskNode) -> String {
    let mut text = format!(
        "\n\n## The capabilities of tmrw\n{}",
        tmrw_tools::bundled::instructions("tmrw").unwrap_or_default()
    );
    text.push_str(NO_WORKAROUND);
    if StepKind::of(&node.title) == StepKind::DesignChoice {
        text.push_str(DESIGN_CHOICE);
    }
    text
}

/// The capability whose lack the line `MISSING CAPABILITY: …` of `text` names, if any.
pub(super) fn missing_capability(text: &str) -> Option<String> {
    text.lines().rev().find_map(|line| {
        let line = plain(line);
        let rest = line.strip_prefix(MISSING_CAPABILITY)?.trim();
        let refused = rest.contains("ERR_CONNECTION_REFUSED")
            || rest.to_lowercase().contains("connection refused");
        (!rest.is_empty() && !refused).then(|| rest.to_owned())
    })
}

/// The subject of a commit of the step at `worktree` that builds a workaround for a capability
/// the machine lacks (« galerie d'états … sans navigateur côté VPS »), if any.
pub(super) fn workaround_commit(worktree: &Path) -> Option<String> {
    let base = review::merge_base(worktree)?;
    let out = std::process::Command::new("git")
        .args(["log", "--format=%s", &format!("{base}..HEAD")])
        .current_dir(worktree)
        .output()
        .ok()
        .filter(|out| out.status.success())?;
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .find(|subject| rests_on_missing_capability(subject))
        .map(str::to_owned)
}

/// Takes the captures of the page `body` into `shots` (desktop, mobile and dark), off the loop
/// of the engine: `tmrw capture` on the page served on loopback with the policy of `/a/<id>`
/// ([`tmrw_web::ARTIFACT_CSP`]), so that the page of an agent reaches neither the network nor
/// the files of the machine (m6ky).
pub(super) fn capture_page(shots: PathBuf, body: String) {
    std::thread::spawn(move || {
        let Ok(listener) = TcpListener::bind(("127.0.0.1", 0)) else {
            return;
        };
        let (Ok(address), Ok(exe)) = (listener.local_addr(), std::env::current_exe()) else {
            return;
        };
        if listener.set_nonblocking(true).is_err() {
            return;
        }
        let Ok(mut capture) = std::process::Command::new(exe)
            .arg("capture")
            .arg(format!("http://{address}/"))
            .arg("--out")
            .arg(&shots)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
        else {
            return;
        };
        let body: Arc<str> = body.into();
        while matches!(capture.try_wait(), Ok(None)) {
            match listener.accept() {
                Ok((stream, _)) => {
                    let body = Arc::clone(&body);
                    std::thread::spawn(move || serve_page(stream, &body));
                }
                Err(_) => std::thread::sleep(Duration::from_millis(20)),
            }
        }
    });
}

/// Whether the captures of a page still lack its preview (`desktop.png`): the folder is written
/// by the capture itself, so a capture that failed is taken again at the next step (unkp).
fn lacks_preview(shots: &Path) -> bool {
    !shots.join("desktop.png").is_file()
}

/// Answers one request of the browser of the captures: the page at `/` with the headers of
/// `/a/<id>`, nothing anywhere else.
fn serve_page(mut stream: TcpStream, body: &str) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut request = Vec::new();
    let mut buffer = [0; 4096];
    while !request.windows(4).any(|end| end == b"\r\n\r\n") && request.len() < 64 * 1024 {
        match stream.read(&mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(read) => request.extend_from_slice(&buffer[..read]),
        }
    }
    let (status, body) = match request.starts_with(b"GET / ") {
        true => ("200 OK", body),
        false => ("404 Not Found", ""),
    };
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\n\
         Content-Security-Policy: {}\r\nX-Content-Type-Options: nosniff\r\n\
         Cache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        tmrw_web::ARTIFACT_CSP,
        body.len()
    );
    let _ = stream
        .write_all(head.as_bytes())
        .and_then(|()| stream.write_all(body.as_bytes()));
}

/// Why the captures of a step could not be taken: the machine lacks something, or the dev server
/// of the step never answered (which says nothing about the machine).
#[derive(Debug, PartialEq, Eq)]
pub(super) enum ShotFailure {
    Lacks(String),
    Unserved(String),
}

impl std::fmt::Display for ShotFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Lacks(cause) | Self::Unserved(cause) => f.write_str(cause),
        }
    }
}

/// How long the dev server of a step has to listen on its port before the captures.
const DEV_SERVER_WAIT: std::time::Duration = std::time::Duration::from_secs(120);

/// The shots of the visual proof of a step of the interface, which the engine takes (fb7c).
pub(super) const STEP_SHOTS: [&str; 3] = ["desktop.png", "mobile.png", "dark.png"];

/// The dev server of a worktree: the `dev` script of its `package.json`, run by the package
/// manager its lock file names, on a port of its own so that two steps never capture each other.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct DevServer {
    command: String,
    port: u16,
}

impl DevServer {
    /// The dev server of `worktree` on `port`; why there is none otherwise.
    pub(super) fn of(worktree: &Path, port: u16) -> Result<Self, String> {
        let manifest = std::fs::read_to_string(worktree.join("package.json")).map_err(|_| {
            "the worktree has no `package.json`: no dev server to capture".to_owned()
        })?;
        let manifest: Value = serde_json::from_str(&manifest)
            .map_err(|error| format!("its `package.json` does not read: {error}"))?;
        if manifest["scripts"]["dev"].as_str().is_none() {
            return Err("its `package.json` has no `dev` script: no dev server to capture".into());
        }
        let lock = |file: &str| worktree.join(file).is_file();
        let command = if lock("pnpm-lock.yaml") {
            format!("pnpm run dev --port {port}")
        } else if lock("yarn.lock") {
            format!("yarn run dev --port {port}")
        } else if lock("bun.lockb") || lock("bun.lock") {
            format!("bun run dev --port {port}")
        } else {
            format!("npm run dev -- --port {port}")
        };
        Ok(Self { command, port })
    }

    /// Waits until the port answers; why it does not otherwise: the server `dev` exited, or the
    /// delay `within` ran out.
    fn wait_listening(
        &self,
        dev: &mut std::process::Child,
        within: std::time::Duration,
    ) -> Result<(), String> {
        use std::net::{SocketAddr, TcpStream};
        let start = std::time::Instant::now();
        let addresses = [
            SocketAddr::from(([127, 0, 0, 1], self.port)),
            SocketAddr::from((std::net::Ipv6Addr::LOCALHOST, self.port)),
        ];
        loop {
            let up = addresses.iter().any(|address| {
                TcpStream::connect_timeout(address, std::time::Duration::from_millis(200)).is_ok()
            });
            if up {
                return Ok(());
            }
            if let Ok(Some(status)) = dev.try_wait() {
                return Err(format!(
                    "`{}` exited ({status}) before listening on port {}",
                    self.command, self.port
                ));
            }
            if start.elapsed() >= within {
                return Err(format!(
                    "`{}` did not listen on port {} within {} s",
                    self.command,
                    self.port,
                    within.as_secs()
                ));
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
    }

    /// The address the captures are taken at.
    pub(super) fn url(&self) -> String {
        format!("http://localhost:{}/", self.port)
    }
}

/// Takes the captures of the step at `worktree` into `folder` (desktop, mobile and dark): its dev
/// server started on a free port, `tmrw capture` on its address, the server stopped after. Why
/// they could not be taken otherwise.
pub(super) fn shoot_step(worktree: &Path, folder: &Path) -> Result<(), ShotFailure> {
    use ShotFailure::{Lacks, Unserved};
    use std::os::unix::process::CommandExt as _;
    let port = std::net::TcpListener::bind(("127.0.0.1", 0))
        .and_then(|listener| listener.local_addr())
        .map_err(|error| Lacks(format!("no free port: {error}")))?
        .port();
    let server = DevServer::of(worktree, port).map_err(Lacks)?;
    std::fs::create_dir_all(folder).map_err(|error| Lacks(format!("{}: {error}", folder.display())))?;
    let exe = std::env::current_exe().map_err(|error| Lacks(error.to_string()))?;
    let mut dev = std::process::Command::new("sh")
        .args(["-c", &server.command])
        .current_dir(worktree)
        .env("PORT", port.to_string())
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .process_group(0)
        .spawn()
        .map_err(|error| Lacks(format!("`{}` does not start: {error}", server.command)))?;
    let kill = |dev: &mut std::process::Child| {
        if let Ok(pid) = i32::try_from(dev.id()) {
            let _ = nix::sys::signal::killpg(
                nix::unistd::Pid::from_raw(pid),
                nix::sys::signal::Signal::SIGKILL,
            );
        }
        let _ = dev.wait();
    };
    if let Err(cause) = server.wait_listening(&mut dev, DEV_SERVER_WAIT) {
        kill(&mut dev);
        return Err(Unserved(cause));
    }
    let shot = std::process::Command::new(exe)
        .arg("capture")
        .arg(server.url())
        .arg("--out")
        .arg(folder)
        .current_dir(worktree)
        .stdin(std::process::Stdio::null())
        .output();
    kill(&mut dev);
    let shot = shot.map_err(|error| Lacks(format!("`tmrw capture` does not start: {error}")))?;
    let missing: Vec<&str> = STEP_SHOTS
        .into_iter()
        .filter(|name| !folder.join(name).is_file())
        .collect();
    match (shot.status.success(), missing.is_empty()) {
        (true, true) => Ok(()),
        _ => {
            let said = String::from_utf8_lossy(&shot.stderr);
            let tail: Vec<&str> = said.lines().rev().take(3).collect();
            let cause = format!(
                "`tmrw capture {}` on `{}` ({}) left no {}{}",
                server.url(),
                server.command,
                shot.status,
                missing.join(", "),
                match tail.is_empty() {
                    true => String::new(),
                    false => format!(": {}", tail.into_iter().rev().collect::<Vec<_>>().join(" ")),
                }
            );
            Err(match said.contains("ERR_CONNECTION_REFUSED") {
                true => Unserved(cause),
                false => Lacks(cause),
            })
        }
    }
}

/// The words that say something is missing, whole.
const LACKING: [&str; 14] = [
    "aucun",
    "aucune",
    "sans",
    "no",
    "without",
    "impossible",
    "missing",
    "manque",
    "manquant",
    "unavailable",
    "indisponible",
    "cannot",
    "absent",
    "pas",
];
/// The stems of the capabilities of the machine a step relies on: the browser and the captures.
const CAPABILITIES: [&str; 6] = [
    "captur",
    "navigateur",
    "browser",
    "chromium",
    "screenshot",
    "playwright",
];

/// Whether `text` rests on a capability of the machine that is missing (« Aucun outil de capture
/// sur le VPS »): a fact of the environment, which changes, never a choice (fqkj).
pub(super) fn rests_on_missing_capability(text: &str) -> bool {
    let lower = text.to_lowercase();
    let words: Vec<&str> = lower.split(|c: char| !c.is_alphanumeric()).collect();
    words.iter().any(|word| LACKING.contains(word))
        && words
            .iter()
            .any(|word| CAPABILITIES.iter().any(|stem| word.starts_with(stem)))
}

/// What the engine takes out of the sheet of an item before a step reads it (fqkj): a decision
/// or an assumption that rests on a missing capability of the machine (a block, not a choice;
/// the engine checks the capability itself when the step ends), and a decision that contradicts
/// one its parent took (a field of the parent it names, a question the parent answered
/// otherwise). Returns the lines taken out.
pub(super) fn reexamine(
    sheet: &mut tmrw_work::Sheet,
    parent: Option<&tmrw_work::Item>,
) -> Vec<String> {
    let mut withdrawn = Vec::new();
    let contradicts = |decision: &Decision| {
        let (Some(parent), Some(answer)) = (parent, decision.answer.as_deref()) else {
            return false;
        };
        let answer = answer.to_lowercase();
        let question = decision.question.to_lowercase();
        let agrees = |value: &str| {
            let value = value.to_lowercase();
            answer.contains(&value) || value.contains(&answer)
        };
        let names = |key: &str| {
            question
                .split(|c: char| !c.is_alphanumeric())
                .any(|word| word.starts_with(&key.to_lowercase()))
        };
        decided_fields(parent).any(|(key, value)| names(key) && !agrees(value))
            || parent.sheet.decisions.iter().any(|taken| {
                taken.question.trim().to_lowercase() == question.trim()
                    && taken.answer.as_deref().is_some_and(|value| !agrees(value))
            })
    };
    sheet.decisions.retain(|decision| {
        let line = match &decision.answer {
            Some(answer) => format!("{} → {answer}", decision.question),
            None => decision.question.clone(),
        };
        let text = format!("{line} {}", decision.why.as_deref().unwrap_or_default());
        let keep = !rests_on_missing_capability(&text) && !contradicts(decision);
        if !keep {
            withdrawn.push(line);
        }
        keep
    });
    sheet.assumptions.retain(|assumption| {
        let keep = !rests_on_missing_capability(assumption);
        if !keep {
            withdrawn.push(assumption.clone());
        }
        keep
    });
    withdrawn
}

/// The fields of `item` a person or its framing decided: not those the engine writes of its
/// state (why it is blocked, why it went back, the mark of the design base).
fn decided_fields(item: &tmrw_work::Item) -> impl Iterator<Item = (&String, &String)> {
    item.fields.iter().filter(|(key, _)| {
        ![
            crate::daemon::transitions::BLOCKED,
            crate::daemon::transitions::WHY,
            "design-base",
        ]
        .contains(&key.as_str())
    })
}

/// What the parent `parent` of an item decided, which its sub-items inherit: its fields, its
/// decisions taken and its assumptions, none that rests on a missing capability.
pub(super) fn inherited(parent: &tmrw_work::Item) -> Vec<String> {
    decided_fields(parent)
        .map(|(key, value)| format!("{key}: {value}"))
        .chain(parent.sheet.decided())
        .filter(|line| !rests_on_missing_capability(line))
        .collect()
}

/// A question a session asked in text at its end, instead of with the question tool.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct TextQuestion {
    pub question: String,
    pub options: Vec<String>,
    pub recommended: Option<String>,
}

/// How far from the end of the last words a question still ends them.
const TAIL_LINES: usize = 12;
/// How many lines may stand between a list of options and the question that follows it.
const GAP_LINES: usize = 2;
/// The words of a question that asks to choose between the items of a list, whole words.
const CHOICE_WORDS_EXACT: [&str; 12] = [
    "which",
    "lequel",
    "laquelle",
    "lesquels",
    "lesquelles",
    "quel",
    "quelle",
    "quels",
    "quelles",
    "choix",
    "or",
    "ou",
];
/// The stems of a question that asks to choose, at the start of a word.
const CHOICE_STEMS: [&str; 6] = [
    "préfér",
    "prefer",
    "choose",
    "choisi",
    "option",
    "direction",
];
/// The longest option kept from an item of a list.
const OPTION_CHARS: usize = 80;

impl TextQuestion {
    /// The question that ends `text`, with the options of the list next to it; `None` when the
    /// text does not end on a question.
    pub(super) fn of(text: &str) -> Option<Self> {
        let mut fenced = false;
        let lines: Vec<&str> = text
            .lines()
            .map(str::trim)
            .filter(|line| {
                if line.starts_with("```") {
                    fenced = !fenced;
                    return false;
                }
                !fenced && !line.is_empty()
            })
            .collect();
        let at = lines.iter().rposition(|line| {
            line.trim_end_matches(['*', '_', ' ', ')'])
                .ends_with(['?', '？'])
        })?;
        if at + TAIL_LINES < lines.len() {
            return None;
        }
        let after: Vec<&str> = lines[at + 1..]
            .iter()
            .map_while(|line| item(line).map(|_| *line))
            .collect();
        let before = {
            let mut end = at;
            let mut skipped = 0;
            while end > 0 && item(lines[end - 1]).is_none() && skipped < GAP_LINES {
                end -= 1;
                skipped += 1;
            }
            let start = lines[..end]
                .iter()
                .rposition(|line| item(line).is_none())
                .map_or(0, |at| at + 1);
            lines[start..end].to_vec()
        };
        let list = match (after.len(), before.len()) {
            (2.., _) => after,
            (_, 2..) => before,
            _ => Vec::new(),
        };
        // A list before a question that offers no choice is a report, not its options.
        let question = plain(lines[at]);
        let list = match offers_choice(&question) {
            true => list,
            false => Vec::new(),
        };
        let options: Vec<String> = list.iter().filter_map(|line| item(line)).collect();
        let recommended = list
            .iter()
            .zip(&options)
            .find(|(line, _)| {
                let lower = line.to_lowercase();
                ["recommand", "recommend", "conseill"]
                    .iter()
                    .any(|word| lower.contains(word))
            })
            .map(|(_, option)| option.clone());
        Some(Self {
            question,
            options,
            recommended,
        })
    }
}

/// Whether `question` asks to choose: one of its words is a word of choice, whole, or starts
/// with a stem of one (« quelque » is no « quel »).
fn offers_choice(question: &str) -> bool {
    question
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .any(|word| {
            CHOICE_WORDS_EXACT.contains(&word)
                || CHOICE_STEMS.iter().any(|stem| word.starts_with(stem))
        })
}

/// The option an item of a list gives (`- …`, `1. …`, `A) …`): its head, plain; `None` for a
/// line that is no item.
fn item(line: &str) -> Option<String> {
    let rest = ["- ", "* ", "• "]
        .iter()
        .find_map(|bullet| line.strip_prefix(bullet))
        .or_else(|| {
            let marks = line.trim_start_matches('*');
            let digits = marks.chars().take_while(char::is_ascii_digit).count();
            let letter =
                usize::from(digits == 0 && marks.starts_with(|c: char| c.is_ascii_uppercase()));
            let head = digits + letter;
            (head > 0 && head <= 2)
                .then(|| marks[head..].strip_prefix(['.', ')']))
                .flatten()
                .and_then(|rest| rest.strip_prefix(' ').or(rest.strip_prefix("** ")))
        })?;
    let text = plain(rest);
    let head = [" — ", " – ", " : ", ": ", " - "]
        .iter()
        .filter_map(|cut| text.split_once(cut).map(|(head, _)| head.trim()))
        .filter(|head| !head.is_empty())
        .min_by_key(|head| head.len())
        .unwrap_or(&text);
    let head: String = head.chars().take(OPTION_CHARS).collect();
    (!head.is_empty()).then_some(head)
}

/// `text` without its marks of Markdown.
fn plain(text: &str) -> String {
    text.replace(['*', '`'], "")
        .trim_start_matches(['#', '>', ' '])
        .trim()
        .to_owned()
}

/// The text of the last message of the model in `messages` that says something.
fn last_text(messages: &[tmrw_core::JournaledMessage]) -> Option<String> {
    messages
        .iter()
        .rev()
        .filter(|message| message.role == tmrw_provider::Role::Assistant)
        .find_map(|message| {
            let blocks: Vec<tmrw_provider::ContentBlock> =
                serde_json::from_str(&message.json).ok()?;
            let text = blocks
                .into_iter()
                .filter_map(|block| match block {
                    tmrw_provider::ContentBlock::Text { text, .. } => Some(text),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("\n");
            (!text.trim().is_empty()).then_some(text)
        })
}

/// The files the step changed in `worktree`: committed since its base, modified or left
/// untracked.
fn touched_files(worktree: &Path) -> Vec<String> {
    let base = review::merge_base(worktree).unwrap_or_else(|| review::base(worktree));
    let mut files = review::changed_files(worktree, &base);
    for args in [
        &["ls-files", "--others", "--exclude-standard"][..],
        &["diff", "--name-only", "HEAD"][..],
    ] {
        let out = std::process::Command::new("git")
            .args(args)
            .current_dir(worktree)
            .output()
            .ok()
            .filter(|out| out.status.success())
            .map(|out| String::from_utf8_lossy(&out.stdout).into_owned())
            .unwrap_or_default();
        files.extend(out.lines().map(str::to_owned));
    }
    files.sort();
    files.dedup();
    files
}

/// Whether `option` names one of `files`, by its path or the name of its file: the line of a
/// report, never the option of a choice.
fn names_a_file(option: &str, files: &[String]) -> bool {
    files.iter().any(|file| {
        let name = Path::new(file)
            .file_name()
            .map_or(file.as_str(), |name| name.to_str().unwrap_or(file));
        option.contains(file.as_str()) || option.contains(name)
    })
}

/// The options of a question asked at the end of a step: none that names a file the step
/// changed, mockups aside, and none at all when fewer than two remain.
fn choices(options: Vec<String>, worktree: &Path, kind: StepKind) -> Vec<String> {
    let pages = mockups(worktree, kind);
    let report: Vec<String> = touched_files(worktree)
        .into_iter()
        .filter(|file| !pages.contains(file))
        .collect();
    let options: Vec<String> = options
        .into_iter()
        .filter(|option| !names_a_file(option, &report))
        .collect();
    match options.len() {
        2.. => options,
        _ => Vec::new(),
    }
}

/// The files of a mockup the step left in `worktree`, committed or not: HTML files of the
/// change, all of them for a choice between designs, else those named as mockups.
fn mockups(worktree: &Path, kind: StepKind) -> Vec<String> {
    let files = touched_files(worktree);
    files
        .into_iter()
        .filter(|file| {
            let lower = file.to_lowercase();
            (lower.ends_with(".html") || lower.ends_with(".htm"))
                && !["node_modules/", "dist/", "build/", ".tmrw/"]
                    .iter()
                    .any(|dir| lower.contains(dir))
                && (kind == StepKind::DesignChoice
                    || ["maquette", "mockup", "direction", "moodboard", "/da/"]
                        .iter()
                        .any(|word| lower.contains(word)))
                && worktree.join(file).is_file()
        })
        .collect()
}

/// The title of a page: its `<title>`, else the name of its file.
fn title_of(file: &str, body: &str) -> String {
    let lower = body.to_lowercase();
    lower
        .find("<title>")
        .and_then(|start| {
            let start = start + "<title>".len();
            let end = start + lower[start..].find("</title>")?;
            Some(body.get(start..end)?.trim().to_owned())
        })
        .filter(|title| !title.is_empty())
        .unwrap_or_else(|| file.to_owned())
}

/// The page of `pages` that `option` offers: the one its link names, else the one whose title
/// it names or that names it.
fn page_of<'a>(option: &str, pages: &'a [ArtifactVersion]) -> Option<&'a ArtifactVersion> {
    if let Some(link) = artifact_link(option) {
        return pages.iter().find(|page| link == format!("/a/{}", page.id));
    }
    let label = option.to_lowercase();
    let label = label.trim();
    pages.iter().find(|page| {
        let title = page.title.to_lowercase();
        let title = title.trim();
        !title.is_empty() && !label.is_empty() && (label.contains(title) || title.contains(label))
    })
}

/// Whether one of `sessions` asked `decision`; one that names no session is taken as asked by
/// any (q5vf: two steps of one ticket that run together each find their own decisions).
pub(super) fn asked_in(decision: &Decision, sessions: &[String]) -> bool {
    decision
        .asked_by
        .as_ref()
        .is_none_or(|session| sessions.contains(session))
}

impl Executor {
    /// The ticket of `node` as its sessions name it (`<root>#<id>`).
    fn ticket_key(node: &TaskNode) -> Option<String> {
        let (root, id) = tracked_item(node.ticket.as_deref()?)?;
        Some(format!("{root}#{id}"))
    }

    /// The sessions the step of `card` ran: its own, then those its workflow started.
    pub(super) fn step_sessions(journal: &Journal, card: &Card) -> Vec<String> {
        let mut sessions = vec![card.id.clone()];
        sessions.extend(journal.children(&card.id).unwrap_or_default());
        sessions
    }

    /// The last words of the sessions that did the work of the step: neither the review nor the
    /// show of its result.
    fn last_words(journal: &Journal, sessions: &[String]) -> Option<String> {
        sessions.iter().rev().find_map(|session| {
            let title = journal.title(session, TitleKind::Custom).ok().flatten();
            if matches!(title.as_deref(), Some("Review" | "Show")) {
                return None;
            }
            last_text(&journal.messages(session).ok()?)
        })
    }

    /// The pages the options of a question to the person offer, which « À toi » shows beside
    /// them: those of the ticket of `node`.
    pub(super) fn previews(&self, node: &TaskNode, options: &[String]) -> Value {
        let pages = Self::ticket_key(node)
            .and_then(|ticket| {
                Journal::open(&self.journal)
                    .ok()?
                    .ticket_artifacts(&ticket)
                    .ok()
            })
            .unwrap_or_default();
        Value::Array(
            options
                .iter()
                .filter_map(|option| {
                    let page = page_of(option, &pages)?;
                    Some(json!({"option": option, "artifact": page.id, "title": page.title}))
                })
                .collect(),
        )
    }

    /// Why the step of `card` cannot be delivered for want of a capability of the machine (fwo6):
    /// it said so on its last line, or one of its commits builds a workaround for it.
    pub(super) fn lacks_capability(&self, card: &Card, worktree: &Path) -> Option<String> {
        if let Some(subject) = workaround_commit(worktree) {
            return Some(format!(
                "the step built a workaround for a capability this machine lacks (« {subject} »): \
                 give the machine the capability, the workaround is never delivered"
            ));
        }
        let journal = Journal::open(&self.journal).ok()?;
        let sessions = Self::step_sessions(&journal, card);
        Self::last_words(&journal, &sessions)
            .as_deref()
            .and_then(missing_capability)
    }

    /// Publishes the mockup `file` of the worktree as a page of the ticket, a new version of the
    /// page of the same title when there is one; nothing when its content is published already.
    fn publish_mockup(
        journal: &Journal,
        ticket: &str,
        session: &str,
        worktree: &Path,
        file: &str,
    ) -> Result<bool, tmrw_store::Error> {
        let Ok(body) = std::fs::read_to_string(worktree.join(file)) else {
            return Ok(false);
        };
        let pages = journal.ticket_artifacts(ticket)?;
        if pages.iter().any(|page| page.body == body) {
            return Ok(false);
        }
        let title = title_of(file, &body);
        let id = match pages.iter().find(|page| page.title == title) {
            Some(page) => page.id.clone(),
            None => {
                let mut bytes = [0u8; 8];
                if getrandom::fill(&mut bytes).is_err() {
                    return Ok(false);
                }
                bytes.iter().map(|byte| format!("{byte:02x}")).collect()
            }
        };
        journal.publish_artifact(&id, session, &title, "html", &body)?;
        journal.link_artifact(&id, ticket)?;
        Ok(true)
    }

    /// Settles what the step of `node` left once its session `card` ended: the pages its sessions
    /// published linked to its ticket, its mockups left as files published (6o74), every page of
    /// the ticket captured, a question asked in text handed to the person (pd4d), then the
    /// contract of its kind checked (4bu6). `true` when the step was sent back: the guard stops.
    pub(super) fn settle_outputs(
        &mut self,
        node: &TaskNode,
        card: &Card,
        worktree: &Path,
    ) -> Result<bool, tmrw_store::Error> {
        let Some(ticket) = Self::ticket_key(node) else {
            return Ok(false);
        };
        let kind = StepKind::of(&node.title);
        let journal = Journal::open(&self.journal)?;
        let sessions = Self::step_sessions(&journal, card);
        for page in journal.artifacts()? {
            if sessions.contains(&page.session_id) {
                journal.link_artifact(&page.id, &ticket)?;
            }
        }
        let mission = Self::mission_of(node);
        let ledger = MissionLedger::open(&self.journal)?;
        let mut published = 0;
        for file in mockups(worktree, kind) {
            published += usize::from(Self::publish_mockup(
                &journal, &ticket, &card.id, worktree, &file,
            )?);
        }
        if published > 0 {
            ledger.engine_fact(
                &mission,
                &format!("{published} mockup(s) left as files were published as pages"),
            )?;
        }
        let pages = journal.ticket_artifacts(&ticket)?;
        if (self.browser)() {
            for page in &pages {
                let shots = crate::artifacts::shots_dir(&self.journal, &page.id);
                if lacks_preview(&shots) {
                    (self.capture)(shots, page.body.clone());
                }
            }
        }
        let known =
            std::fs::read_to_string(review::side_file(&self.journal, "decisions", node.id.0))
                .ok()
                .and_then(|text| text.trim().parse::<usize>().ok())
                .unwrap_or(0);
        let mut sheet = Self::sheet_of(node);
        let asked = |sheet: &tmrw_work::Sheet| {
            sheet
                .decisions
                .iter()
                .enumerate()
                .skip(known)
                .filter(|(_, decision)| asked_in(decision, &sessions))
                .rfind(|(_, decision)| decision.is_open() && decision.options.len() >= 2)
                .map(|(at, _)| at)
        };
        let open = sheet
            .decisions
            .iter()
            .skip(known)
            .any(|decision| decision.is_open() && asked_in(decision, &sessions));
        let pending = sessions.iter().any(|session| {
            journal
                .inbox_pending_of(session)
                .is_ok_and(|pending| !pending.is_empty())
        });
        // pd4d: a question asked in text reaches nobody; one that stops a step which wrote
        // nothing, or that ends a choice between designs, goes to the person as a decision of the
        // ticket. vito: a step that wrote its code and asks whether to go on is delivered: its
        // question blocks nothing, and the files of its report are no options.
        if !open
            && !pending
            && let Some((asked, mut options)) = Self::last_words(&journal, &sessions)
                .as_deref()
                .and_then(TextQuestion::of)
                .map(|mut asked| {
                    let options = choices(std::mem::take(&mut asked.options), worktree, kind);
                    (asked, options)
                })
            && (review::nothing_written(worktree)
                || (kind == StepKind::DesignChoice && options.len() >= 2))
        {
            let step_pages: Vec<&ArtifactVersion> = pages
                .iter()
                .filter(|page| sessions.contains(&page.session_id))
                .collect();
            let linked = options
                .iter()
                .any(|option| page_of(option, &pages).is_some());
            if kind == StepKind::DesignChoice && !linked && step_pages.len() == options.len() {
                for (option, page) in options.iter_mut().zip(&step_pages) {
                    option.push_str(&format!(" (/a/{})", page.id));
                }
            }
            let recommended = asked.recommended.and_then(|head| {
                options
                    .iter()
                    .find(|option| option.starts_with(&head))
                    .cloned()
            });
            let decision = Decision {
                question: asked.question,
                options,
                recommended,
                reversible: false,
                why: Some("asked in text at the end of the step".to_owned()),
                answer: None,
                due_at: None,
                asked_by: Some(card.id.clone()),
            };
            sheet.decisions.push(decision.clone());
            self.update_sheet(node, |sheet| sheet.decisions.push(decision));
            ledger.engine_fact(
                &mission,
                "the step ended on a question in text: it goes to the person in « À toi »",
            )?;
        }
        if kind != StepKind::DesignChoice
            || sheet
                .decisions
                .iter()
                .any(|decision| decision.answer.is_some() && decision.options.len() >= 2)
        {
            return Ok(false);
        }
        // 4bu6: a choice between designs leaves its pages and one question that links each of
        // its options to its page.
        let titles = pages
            .iter()
            .map(|page| format!("« {} » (/a/{})", page.title, page.id))
            .collect::<Vec<_>>()
            .join(", ");
        let lacks = if pages.len() < 2 {
            Some(format!(
                "This step offers a choice between designs and published {} page(s){}: publish \
                 each direction as its own page with the `Artifact` tool (one HTML file per \
                 direction, two at least), then ask the choice with `AskUserQuestion`, one \
                 option per direction, the `preview` of each option the link `/a/<id>` of its page.",
                pages.len(),
                if titles.is_empty() {
                    String::new()
                } else {
                    format!(" ({titles})")
                }
            ))
        } else {
            match asked(&sheet) {
                None => Some(format!(
                    "This step offers a choice between designs and asked no question: ask it with \
                     `AskUserQuestion`, one option per direction, the `preview` of each option \
                     the link `/a/<id>` of its page. The pages: {titles}."
                )),
                Some(at) => {
                    let unlinked: Vec<String> = sheet.decisions[at]
                        .options
                        .iter()
                        .filter(|option| page_of(option, &pages).is_none())
                        .cloned()
                        .collect();
                    (!unlinked.is_empty()).then(|| {
                        // The question goes again, linked: this one is withdrawn.
                        let withdrawn = sheet.decisions.remove(at);
                        self.update_sheet(node, |sheet| {
                            sheet.decisions.retain(|decision| *decision != withdrawn);
                        });
                        format!(
                            "The question of the choice has options linked to no page: {}. Ask \
                             it again with `AskUserQuestion`, the `preview` of each option the \
                             link `/a/<id>` of its page. The pages: {titles}.",
                            unlinked.join(", ")
                        )
                    })
                }
            }
        };
        match lacks {
            Some(lacks) => {
                self.retry(node, card, &lacks)?;
                Ok(true)
            }
            None => Ok(false),
        }
    }

    /// The item of `node` and its parent, as the backlog holds them.
    fn item_and_parent(node: &TaskNode) -> Option<(tmrw_work::Item, Option<tmrw_work::Item>)> {
        let (root, id) = tracked_item(node.ticket.as_deref()?)?;
        let items = tmrw_work::TrackedStore::open(Path::new(root))
            .items()
            .ok()?;
        let item = items.iter().find(|item| item.id == id)?.clone();
        let parent = item
            .parent
            .as_deref()
            .and_then(|parent| items.iter().find(|other| other.id == parent))
            .cloned();
        Some((item, parent))
    }

    /// What the parent of the item of `node` decided, which the step takes as given (fqkj).
    pub(super) fn inherited_of(node: &TaskNode) -> Option<(String, String, Vec<String>)> {
        let (_, parent) = Self::item_and_parent(node)?;
        let parent = parent?;
        let lines = inherited(&parent);
        (!lines.is_empty()).then_some((parent.id, parent.title, lines))
    }

    /// Reexamines the sheet of the item of `node` before a step reads it (fqkj): what rests on a
    /// missing capability, or contradicts the parent, leaves the sheet, and the mission says so.
    pub(super) fn reexamine_sheet(&self, node: &TaskNode) {
        let Some((item, parent)) = Self::item_and_parent(node) else {
            return;
        };
        let mut sheet = item.sheet;
        if reexamine(&mut sheet, parent.as_ref()).is_empty() {
            return;
        }
        // Again on the sheet as it stands under the lock: a step may have asked meanwhile.
        let mut withdrawn = Vec::new();
        self.update_sheet(node, |sheet| withdrawn = reexamine(sheet, parent.as_ref()));
        tracing::info!("sheet of {}: withdrawn {withdrawn:?}", item.id);
        // Counted, not quoted: the mission is read by the next steps, which must not read the
        // withdrawn lines again.
        if let Ok(ledger) = MissionLedger::open(&self.journal) {
            let _ = ledger.engine_fact(
                &Self::mission_of(node),
                &format!(
                    "{} line(s) withdrawn from the sheet: a missing capability is a block the \
                     engine checks, never a decision, and a sub-item holds to its parent",
                    withdrawn.len()
                ),
            );
        }
    }

    /// Changes the sheet of the ticket of `node` as it stands, under the lock of its backlog: a
    /// step of the same ticket that wrote meanwhile keeps what it wrote (q5vf).
    fn update_sheet(&self, node: &TaskNode, change: impl FnOnce(&mut tmrw_work::Sheet)) {
        if let Some((root, id)) = node.ticket.as_deref().and_then(tracked_item) {
            let _ = tmrw_work::TrackedStore::open(Path::new(root)).update_sheet(id, change);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_that_offers_designs_to_choose_from_is_a_design_choice() {
        for card in [
            "Proposer trois directions de DA pour l'accueil",
            "Propose two art direction options",
            "Maquettes au choix de la page d'accueil",
        ] {
            assert_eq!(StepKind::of(card), StepKind::DesignChoice, "{card}");
        }
        for card in [
            "Appliquer la direction artistique retenue",
            "Add a settings page",
            "Fix the DATA export",
            "Add the design options to the settings",
        ] {
            assert_eq!(StepKind::of(card), StepKind::Other, "{card}");
        }
    }

    #[test]
    fn the_question_that_ends_a_text_gives_the_options_of_its_list() {
        let text = "Voici trois directions :\n\n1. **Brutaliste** — contrastes forts\n2. Douce : \
                    pastels (recommandée)\n3. Éditoriale - serif\n\nLaquelle préfères-tu ?";
        let asked = TextQuestion::of(text).unwrap();
        assert_eq!(asked.question, "Laquelle préfères-tu ?");
        assert_eq!(asked.options, ["Brutaliste", "Douce", "Éditoriale"]);
        assert_eq!(asked.recommended.as_deref(), Some("Douce"));
        let after = TextQuestion::of("Which one?\n- A) red\n- B) blue").unwrap();
        assert_eq!(after.options, ["A) red", "B) blue"]);
        assert!(TextQuestion::of("Done.\n```\nwhy?\n```").is_none());
        assert!(TextQuestion::of("All good, the tests pass.").is_none());
        let bare = TextQuestion::of("Should I also migrate the old table?").unwrap();
        assert!(bare.options.is_empty());
        let report = TextQuestion::of("Changed:\n- a.rs\n- b.rs\nShould I add tests?").unwrap();
        assert!(report.options.is_empty(), "a report is no choice");
        let some = TextQuestion::of("Changé :\n- a.rs\n- b.rs\nQuelque chose à ajouter ?").unwrap();
        assert!(some.options.is_empty(), "« quelque » is no « quel »");
        let which = TextQuestion::of("- Rouge\n- Bleu\nQuelle couleur ?").unwrap();
        assert_eq!(which.options, ["Rouge", "Bleu"]);
    }

    #[test]
    fn a_line_on_a_missing_capture_capability_is_a_fact_of_the_machine() {
        for line in [
            "Aucun outil de capture sur le VPS → Sam juge sur vps-dev:5173",
            "No browser on the VPS",
            "Pas de navigateur headless ici",
            "galerie d'états pour la relecture visuelle sans navigateur côté VPS",
        ] {
            assert!(rests_on_missing_capability(line), "{line}");
        }
        for line in [
            "Direction artistique → Papier",
            "Capture the settings page at 390 px",
            "No dark theme in v1",
        ] {
            assert!(!rests_on_missing_capability(line), "{line}");
        }
    }

    #[test]
    fn the_dev_server_of_a_worktree_runs_its_dev_script_on_a_port_of_its_own() {
        let tree = tempfile::tempdir().unwrap();
        assert!(DevServer::of(tree.path(), 4100).is_err(), "no package.json");
        std::fs::write(
            tree.path().join("package.json"),
            r#"{"scripts":{"build":"vite build"}}"#,
        )
        .unwrap();
        let why = DevServer::of(tree.path(), 4100).unwrap_err();
        assert!(why.contains("no `dev` script"), "{why}");
        std::fs::write(
            tree.path().join("package.json"),
            r#"{"scripts":{"dev":"vite"}}"#,
        )
        .unwrap();
        let npm = DevServer::of(tree.path(), 4100).unwrap();
        assert_eq!(npm.command, "npm run dev -- --port 4100");
        assert_eq!(npm.url(), "http://localhost:4100/");
        std::fs::write(tree.path().join("pnpm-lock.yaml"), "").unwrap();
        assert_eq!(
            DevServer::of(tree.path(), 4100).unwrap().command,
            "pnpm run dev --port 4100"
        );
    }

    #[test]
    fn a_dev_server_is_waited_for_until_its_port_answers() {
        let port = std::net::TcpListener::bind(("127.0.0.1", 0))
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let holder = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(300));
            let listener = std::net::TcpListener::bind(("127.0.0.1", port)).unwrap();
            std::thread::sleep(std::time::Duration::from_secs(3));
            drop(listener);
        });
        let mut dev = std::process::Command::new("sleep").arg("5").spawn().unwrap();
        let server = DevServer {
            command: "sleep 5".into(),
            port,
        };
        let waited = server.wait_listening(&mut dev, std::time::Duration::from_secs(5));
        let _ = dev.kill();
        let _ = dev.wait();
        holder.join().unwrap();
        assert_eq!(waited, Ok(()));
    }

    #[test]
    fn a_dev_server_that_exits_before_listening_is_unserved() {
        let port = std::net::TcpListener::bind(("127.0.0.1", 0))
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let mut dev = std::process::Command::new("true").spawn().unwrap();
        let server = DevServer {
            command: "true".into(),
            port,
        };
        let start = std::time::Instant::now();
        let waited = server.wait_listening(&mut dev, std::time::Duration::from_secs(5));
        assert!(waited.unwrap_err().contains("exited"));
        assert!(start.elapsed() < std::time::Duration::from_secs(2));
    }

    #[test]
    fn the_last_line_of_a_step_names_the_capability_it_lacks() {
        assert_eq!(
            missing_capability("I did the rest.\n\n**MISSING CAPABILITY: Chromium**").as_deref(),
            Some("Chromium")
        );
        assert_eq!(missing_capability("All done."), None);
        assert_eq!(
            missing_capability("MISSING CAPABILITY: capture (net::ERR_CONNECTION_REFUSED)"),
            None
        );
        assert_eq!(missing_capability("MISSING CAPABILITY:"), None);
    }

    #[test]
    fn an_option_that_names_a_file_of_the_change_is_a_line_of_a_report() {
        let files = ["src/a.rs".to_owned(), "docs/da/soft.html".to_owned()];
        assert!(names_a_file("src/a.rs", &files));
        assert!(names_a_file("a.rs (parser)", &files));
        assert!(!names_a_file("Soft", &files));
    }

    #[test]
    fn an_option_finds_its_page_by_link_or_by_title() {
        let page = |id: &str, title: &str| ArtifactVersion {
            id: id.into(),
            version: 1,
            session_id: "s".into(),
            title: title.into(),
            kind: "html".into(),
            body: String::new(),
            at_ms: 0,
        };
        let pages = [page("ab12", "Brutaliste"), page("cd34", "Douce")];
        assert_eq!(page_of("Bold (/a/cd34)", &pages).unwrap().id, "cd34");
        assert_eq!(page_of("Direction brutaliste", &pages).unwrap().id, "ab12");
        assert!(page_of("Éditoriale", &pages).is_none());
        assert!(page_of("Bold (/a/ffff)", &pages).is_none());
    }

    #[test]
    fn the_page_captured_is_served_with_the_policy_of_its_link() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let address = listener.local_addr().unwrap();
        let fetch = |path: &'static str| {
            std::thread::spawn(move || {
                let mut client = TcpStream::connect(address).unwrap();
                write!(client, "GET {path} HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
                let mut answer = String::new();
                client.read_to_string(&mut answer).unwrap();
                answer
            })
        };
        let page = fetch("/");
        serve_page(listener.accept().unwrap().0, "<h1>Page</h1>");
        let page = page.join().unwrap();
        assert!(page.starts_with("HTTP/1.1 200 OK"), "{page}");
        assert!(
            page.contains(&format!(
                "Content-Security-Policy: {}\r\n",
                tmrw_web::ARTIFACT_CSP
            )),
            "{page}"
        );
        assert!(page.ends_with("\r\n\r\n<h1>Page</h1>"), "{page}");
        let other = fetch("/favicon.ico");
        serve_page(listener.accept().unwrap().0, "<h1>Page</h1>");
        let other = other.join().unwrap();
        assert!(other.starts_with("HTTP/1.1 404"), "{other}");
        assert!(!other.contains("Page"), "{other}");
    }

    #[test]
    fn a_page_whose_capture_failed_is_captured_again() {
        let dir = tempfile::tempdir().unwrap();
        let shots = dir.path().join("abc");
        assert!(lacks_preview(&shots));
        std::fs::create_dir_all(&shots).unwrap();
        assert!(lacks_preview(&shots), "an empty folder is no capture");
        std::fs::write(shots.join("desktop.png"), b"png").unwrap();
        assert!(!lacks_preview(&shots));
    }
}
