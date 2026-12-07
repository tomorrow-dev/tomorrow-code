//! The web of a machine on its tailnet (decision of 2026-12-07): `tmrw daemon install` offers to
//! publish the port of the daemon with `tailscale serve` (HTTPS, the tailnet only, never Funnel),
//! adds the Tailscale name to `web.allowedHosts` and gives the address. When Serve is off on the
//! tailnet, the link that turns it on is kept and the daemon tries again by itself.

use std::fs::File;
use std::io::{self, BufRead, BufReader, IsTerminal, Read, Write};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use tmrw_config::{Lang, Schema, Scope, SettingsStore};
use tmrw_web::ServeActivation;

/// How long `tailscale serve` may run: it waits for Serve to be turned on when it is off.
const SERVE_LIMIT: Duration = Duration::from_secs(10);
/// How long the quick questions (operator, sudo) may take.
const PROBE_LIMIT: Duration = Duration::from_secs(5);
/// How often the daemon tries again while Serve waits for its activation.
pub(super) const RETRY_EVERY: Duration = Duration::from_secs(600);
/// How often the daemon looks whether a try is due.
const RETRY_BEAT: Duration = Duration::from_secs(60);

/// What a command did within its time: whether it succeeded, and what it printed (out, then err).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Ran {
    ok: bool,
    text: String,
}

/// Runs the commands of the publication; the system's, or a script in the tests.
pub(super) trait Shell: Send + Sync {
    /// Runs `program` with `args` for `limit` at most, killed after; `None` when it cannot start.
    fn run(&self, program: &str, args: &[&str], limit: Duration) -> Option<Ran>;
}

/// The commands of the system.
pub(super) struct SystemShell;

impl Shell for SystemShell {
    fn run(&self, program: &str, args: &[&str], limit: Duration) -> Option<Ran> {
        let mut child = Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .ok()?;
        let drain = |stream: Option<Box<dyn Read + Send>>| {
            std::thread::spawn(move || {
                let mut text = String::new();
                if let Some(mut stream) = stream {
                    let _ = stream.read_to_string(&mut text);
                }
                text
            })
        };
        let out = drain(
            child
                .stdout
                .take()
                .map(|s| Box::new(s) as Box<dyn Read + Send>),
        );
        let err = drain(
            child
                .stderr
                .take()
                .map(|s| Box::new(s) as Box<dyn Read + Send>),
        );
        let deadline = Instant::now() + limit;
        let ok = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status.success(),
                Ok(None) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(50));
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    break false;
                }
            }
        };
        let mut text = out.join().unwrap_or_default();
        text.push_str(&err.join().unwrap_or_default());
        Some(Ran { ok, text })
    }
}

/// How `tailscale serve` can be run as this user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Route {
    /// The user is the Tailscale operator: no sudo.
    Direct,
    /// `sudo -n` is allowed without a password.
    Sudo,
    /// Neither: the user runs the command as root.
    Manual,
}

impl Route {
    fn choose(operator: bool, sudo: bool) -> Self {
        if operator {
            Self::Direct
        } else if sudo {
            Self::Sudo
        } else {
            Self::Manual
        }
    }
}

/// Whether `tailscale debug prefs` names `user` as the operator.
fn is_operator(prefs: &str, user: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(prefs)
        .is_ok_and(|prefs| !user.is_empty() && prefs["OperatorUser"].as_str() == Some(user))
}

fn serve_args(port: u16) -> [String; 4] {
    [
        "serve".to_owned(),
        "--bg".to_owned(),
        "--https=443".to_owned(),
        format!("http://127.0.0.1:{port}"),
    ]
}

/// The command to run as root when tmrw cannot.
pub(super) fn root_command(port: u16) -> String {
    format!("sudo tailscale {}", serve_args(port).join(" "))
}

/// What the publication came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Outcome {
    Served,
    /// Serve is off on the tailnet: the link its admin follows.
    Waiting(String),
    /// tmrw may not run it: the user runs [`root_command`].
    Manual,
    Failed(String),
}

impl Outcome {
    fn read(ran: Option<Ran>) -> Self {
        let Some(ran) = ran else {
            return Self::Failed("cannot run tailscale".to_owned());
        };
        if let Some(link) = ServeActivation::link_in(&ran.text) {
            return Self::Waiting(link);
        }
        if ran.ok {
            return Self::Served;
        }
        let last = ran.text.lines().rev().find(|line| !line.trim().is_empty());
        Self::Failed(last.map_or_else(
            || "no answer within 10 s".to_owned(),
            |line| line.trim().to_owned(),
        ))
    }
}

/// Publishes the port of the daemon with Serve, and keeps the name and the waiting link.
pub(super) struct Publisher<S> {
    shell: S,
    port: u16,
    user: String,
    activation: ServeActivation,
    store: SettingsStore,
}

impl<S: Shell> Publisher<S> {
    pub(super) fn new(shell: S, port: u16, dirs: &tmrw_config::Dirs) -> Self {
        Self {
            shell,
            port,
            user: std::env::var("USER").unwrap_or_default(),
            activation: ServeActivation::new(dirs.data()),
            store: SettingsStore::open(Schema::builtin(), dirs.config(), dirs.config()),
        }
    }

    fn route(&self) -> Route {
        let operator = self
            .shell
            .run("tailscale", &["debug", "prefs"], PROBE_LIMIT)
            .is_some_and(|ran| ran.ok && is_operator(&ran.text, &self.user));
        let sudo = !operator
            && self
                .shell
                .run("sudo", &["-n", "true"], PROBE_LIMIT)
                .is_some_and(|ran| ran.ok);
        Route::choose(operator, sudo)
    }

    /// Admits `name` in `web.allowedHosts`, then serves the port the way the user may.
    pub(super) fn publish(&self, name: &str) -> Outcome {
        if let Err(error) = self.allow(name) {
            return Outcome::Failed(error);
        }
        let args = serve_args(self.port);
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let ran = match self.route() {
            Route::Direct => self.shell.run("tailscale", &args, SERVE_LIMIT),
            Route::Sudo => {
                let sudo: Vec<&str> = ["-n", "tailscale"].into_iter().chain(args).collect();
                self.shell.run("sudo", &sudo, SERVE_LIMIT)
            }
            Route::Manual => return Outcome::Manual,
        };
        let outcome = Outcome::read(ran);
        match &outcome {
            Outcome::Served => self.activation.clear(),
            Outcome::Waiting(link) => {
                let _ = self.activation.wait(link);
            }
            Outcome::Manual | Outcome::Failed(_) => {}
        }
        outcome
    }

    /// Adds the Tailscale name to the user's `web.allowedHosts`, once.
    pub(super) fn allow(&self, name: &str) -> Result<(), String> {
        self.store
            .add_to_list("web", "allowedHosts", name, &Scope::User)
            .map(drop)
            .map_err(|error| error.to_string())
    }
}

/// When the daemon tries Serve again: at once, then every `every`.
pub(super) struct Retry {
    every: Duration,
    last: Option<Instant>,
}

impl Retry {
    pub(super) fn new(every: Duration) -> Self {
        Self { every, last: None }
    }

    /// Whether a try is due at `now`; if so, it counts as made.
    pub(super) fn due(&mut self, now: Instant) -> bool {
        let due = self
            .last
            .is_none_or(|last| now.saturating_duration_since(last) >= self.every);
        if due {
            self.last = Some(now);
        }
        due
    }
}

/// Offers to publish the web at `tmrw daemon install`: when Tailscale runs and the port is not
/// served yet. `choice` is `--serve` or `--no-serve`; without one, the question is asked on a
/// terminal, and skipped with none.
pub(super) async fn offer(
    choice: Option<bool>,
    dirs: &tmrw_config::Dirs,
    port: u16,
    out: &mut dyn Write,
) {
    if choice == Some(false) {
        return;
    }
    let Some(name) = tmrw_web::dns_name().await else {
        return;
    };
    let publisher = Publisher::new(SystemShell, port, dirs);
    if tmrw_web::served_url(port).await.is_some() {
        let _ = publisher.allow(&name);
        let _ = writeln!(out, "The web is served on your tailnet: https://{name}");
        return;
    }
    let yes = match choice {
        Some(yes) => yes,
        None => match ask(&name) {
            Some(yes) => yes,
            None => {
                let _ = writeln!(
                    out,
                    "Tailscale runs here: 'tmrw daemon install --serve' publishes the web on your tailnet."
                );
                return;
            }
        },
    };
    if yes {
        let outcome = tokio::task::spawn_blocking(move || (publisher.publish(&name), name)).await;
        if let Ok((outcome, name)) = outcome {
            tell(&outcome, &name, port, out);
        }
    }
}

/// Asks on the terminal, Enter meaning yes; `None` with no terminal (a script, a pipe).
fn ask(name: &str) -> Option<bool> {
    let question = format!(
        "Tailscale runs here. Publish the web on your tailnet only, at https://{name} \
         (tailscale serve, never Funnel)? [Y/n] "
    );
    let mut line = String::new();
    if io::stdin().is_terminal() {
        print!("{question}");
        let _ = io::stdout().flush();
        io::stdin().lock().read_line(&mut line).ok()?;
    } else if io::stdout().is_terminal() {
        // `curl … | sh`: stdin is the script; the person is on the terminal.
        let mut tty = File::options()
            .read(true)
            .write(true)
            .open("/dev/tty")
            .ok()?;
        let _ = tty.write_all(question.as_bytes());
        BufReader::new(tty).read_line(&mut line).ok()?;
    } else {
        return None;
    }
    Some(!matches!(line.trim(), "n" | "N" | "no" | "non"))
}

/// What the publication means for the person.
fn tell(outcome: &Outcome, name: &str, port: u16, out: &mut dyn Write) {
    let _ = match outcome {
        Outcome::Served => writeln!(out, "The web is served on your tailnet: https://{name}"),
        Outcome::Waiting(link) => writeln!(
            out,
            "Serve is not enabled on your tailnet. Its admin turns it on at:\n  {link}\n\
             To pass on: \"Please enable Tailscale Serve (HTTPS) on our tailnet, it only takes \
             this link: {link}\"\n\
             The daemon tries again by itself every 10 minutes; the address then shows in System \
             and 'tmrw web pair'."
        ),
        Outcome::Manual => writeln!(
            out,
            "tmrw may not run tailscale serve (not the Tailscale operator, no passwordless sudo). \
             Run as root:\n  {}\nThe web is then at https://{name}",
            root_command(port)
        ),
        Outcome::Failed(reason) => writeln!(
            out,
            "tailscale serve failed: {reason}\nRun as root:\n  {}",
            root_command(port)
        ),
    };
}

/// The daemon's side: while Serve waits for its activation, tries again at start and then every
/// 10 minutes, until it serves.
pub(super) async fn retry(dirs: tmrw_config::Dirs, port: u16, log: impl Fn(&str) + Send + Sync) {
    let activation = ServeActivation::new(dirs.data());
    let mut retry = Retry::new(RETRY_EVERY);
    let mut beat = tokio::time::interval(RETRY_BEAT);
    loop {
        beat.tick().await;
        if activation.link().is_none() || !retry.due(Instant::now()) {
            continue;
        }
        let Some(name) = tmrw_web::dns_name().await else {
            continue;
        };
        let publisher = Publisher::new(SystemShell, port, &dirs);
        let tried = name.clone();
        if let Ok(Outcome::Served) =
            tokio::task::spawn_blocking(move || publisher.publish(&tried)).await
        {
            log(&format!("[web] served on the tailnet: https://{name}"));
        }
    }
}

/// The lines of `tmrw doctor` for the web, and the problems among them. Nothing is written.
pub fn health(dirs: &tmrw_config::Dirs, port: u16, lang: Lang) -> (Vec<String>, Vec<String>) {
    let activation = ServeActivation::new(dirs.data()).link();
    // On a thread of its own: the report is also made from within a runtime.
    let access = std::thread::scope(|scope| {
        scope
            .spawn(|| {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .ok()?;
                Some(runtime.block_on(tmrw_web::detect_access(port, activation)))
            })
            .join()
            .ok()
            .flatten()
    });
    let mut problems = Vec::new();
    let Some(access) = access else {
        return (Vec::new(), problems);
    };
    let mut lines = vec![match (&access.url, &access.activation_url) {
        (Some(url), _) => {
            lang.pick("servi sur le tailnet : ", "served on the tailnet: ")
                .to_owned()
                + url
        }
        (None, Some(link)) => {
            lang.pick(
                "Serve en attente d'activation : ",
                "Serve waiting for activation: ",
            )
            .to_owned()
                + link
        }
        (None, None) if access.state == tmrw_web_types::AccessState::Absent => lang
            .pick("non servi (pas de Tailscale)", "not served (no Tailscale)")
            .to_owned(),
        (None, None) => format!(
            "{}{}",
            lang.pick("non servi : ", "not served: "),
            root_command(port)
        ),
    }];
    if access.funnel {
        let alert = lang
            .pick(
                "Funnel détecté : le port est ouvert sur Internet. Coupe-le : tailscale funnel reset",
                "Funnel detected: the port is open to the Internet. Turn it off: tailscale funnel reset",
            )
            .to_owned();
        lines.push(alert.clone());
        problems.push(alert);
    }
    (lines, problems)
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    /// Answers each program by its first word, and keeps what was run.
    struct Script {
        answers: Vec<(&'static str, Option<Ran>)>,
        calls: Mutex<Vec<String>>,
    }

    impl Script {
        fn new(answers: Vec<(&'static str, Option<Ran>)>) -> Self {
            Self {
                answers,
                calls: Mutex::new(Vec::new()),
            }
        }
    }

    impl Shell for &Script {
        fn run(&self, program: &str, args: &[&str], _limit: Duration) -> Option<Ran> {
            let call = format!("{program} {}", args.join(" "));
            self.calls.lock().unwrap().push(call.clone());
            self.answers
                .iter()
                .find(|(start, _)| call.starts_with(start))
                .and_then(|(_, ran)| ran.clone())
        }
    }

    fn ran(ok: bool, text: &str) -> Option<Ran> {
        Some(Ran {
            ok,
            text: text.to_owned(),
        })
    }

    struct Fixture {
        dirs: tmrw_config::Dirs,
        _home: tempfile::TempDir,
    }

    fn fixture() -> Fixture {
        let home = tempfile::tempdir().unwrap();
        let vars = [("HOME".to_owned(), home.path().display().to_string())].into();
        let dirs = tmrw_config::Dirs::from_vars(&vars).unwrap();
        Fixture { dirs, _home: home }
    }

    fn publisher<'a>(script: &'a Script, fixture: &Fixture) -> Publisher<&'a Script> {
        let mut publisher = Publisher::new(script, 7420, &fixture.dirs);
        publisher.user = "sam".to_owned();
        publisher
    }

    const SERVED: &str = "Available within your tailnet:\n\nhttps://box.tail1.ts.net/\n|-- proxy http://127.0.0.1:7420\n";
    const OFF: &str = "Serve is not enabled on your tailnet.\nTo enable, visit:\n\n         https://login.tailscale.com/f/serve?node=n1\n";

    #[test]
    fn the_route_is_the_operator_then_sudo_then_the_person() {
        assert_eq!(Route::choose(true, true), Route::Direct);
        assert_eq!(Route::choose(false, true), Route::Sudo);
        assert_eq!(Route::choose(false, false), Route::Manual);
        assert!(is_operator(r#"{"OperatorUser": "sam"}"#, "sam"));
        assert!(!is_operator(r#"{"OperatorUser": ""}"#, "sam"));
        assert!(!is_operator("not json", "sam"));
    }

    #[test]
    fn the_operator_serves_without_sudo() {
        let fixture = fixture();
        let script = Script::new(vec![
            (
                "tailscale debug prefs",
                ran(true, r#"{"OperatorUser":"sam"}"#),
            ),
            ("tailscale serve", ran(true, SERVED)),
        ]);
        assert_eq!(
            publisher(&script, &fixture).publish("box.tail1.ts.net"),
            Outcome::Served
        );
        let calls = script.calls.lock().unwrap();
        assert_eq!(
            calls.last().unwrap(),
            "tailscale serve --bg --https=443 http://127.0.0.1:7420"
        );
        assert!(!calls.iter().any(|call| call.starts_with("sudo")));
    }

    #[test]
    fn without_the_operator_sudo_serves_when_allowed_and_else_the_person_does() {
        let fixture = fixture();
        let script = Script::new(vec![
            ("tailscale debug prefs", ran(true, r#"{"OperatorUser":""}"#)),
            ("sudo -n true", ran(true, "")),
            ("sudo -n tailscale serve", ran(true, SERVED)),
        ]);
        assert_eq!(
            publisher(&script, &fixture).publish("box.tail1.ts.net"),
            Outcome::Served
        );
        assert_eq!(
            script.calls.lock().unwrap().last().unwrap(),
            "sudo -n tailscale serve --bg --https=443 http://127.0.0.1:7420"
        );
        let script = Script::new(vec![
            ("tailscale debug prefs", ran(false, "")),
            ("sudo -n true", ran(false, "sudo: a password is required")),
        ]);
        assert_eq!(
            publisher(&script, &fixture).publish("box.tail1.ts.net"),
            Outcome::Manual
        );
        assert!(root_command(7420).starts_with("sudo tailscale serve --bg --https=443"));
    }

    #[test]
    fn serve_off_on_the_tailnet_keeps_the_link_until_it_serves() {
        let fixture = fixture();
        let activation = ServeActivation::new(fixture.dirs.data());
        let off = Script::new(vec![
            (
                "tailscale debug prefs",
                ran(true, r#"{"OperatorUser":"sam"}"#),
            ),
            ("tailscale serve", ran(false, OFF)),
        ]);
        assert_eq!(
            publisher(&off, &fixture).publish("box.tail1.ts.net"),
            Outcome::Waiting("https://login.tailscale.com/f/serve?node=n1".to_owned())
        );
        assert_eq!(
            activation.link().as_deref(),
            Some("https://login.tailscale.com/f/serve?node=n1")
        );
        let on = Script::new(vec![
            (
                "tailscale debug prefs",
                ran(true, r#"{"OperatorUser":"sam"}"#),
            ),
            ("tailscale serve", ran(true, SERVED)),
        ]);
        assert_eq!(
            publisher(&on, &fixture).publish("box.tail1.ts.net"),
            Outcome::Served
        );
        assert_eq!(activation.link(), None);
    }

    #[test]
    fn a_silent_timeout_is_a_failure() {
        assert_eq!(
            Outcome::read(ran(false, "")),
            Outcome::Failed("no answer within 10 s".to_owned())
        );
        assert_eq!(
            Outcome::read(None),
            Outcome::Failed("cannot run tailscale".to_owned())
        );
    }

    #[test]
    fn the_name_joins_the_allowed_hosts_once() {
        let fixture = fixture();
        let script = Script::new(vec![]);
        let publisher = publisher(&script, &fixture);
        publisher.allow("box.tail1.ts.net").unwrap();
        publisher.allow("box.tail1.ts.net").unwrap();
        let web = tmrw_config::Config::load(fixture.dirs.config(), fixture.dirs.config())
            .web()
            .unwrap();
        assert_eq!(web.allowed_hosts, vec!["box.tail1.ts.net".to_owned()]);
    }

    #[test]
    fn the_retry_is_at_once_then_every_ten_minutes() {
        let start = Instant::now();
        let mut retry = Retry::new(RETRY_EVERY);
        assert!(retry.due(start));
        assert!(!retry.due(start + Duration::from_secs(60)));
        assert!(!retry.due(start + Duration::from_secs(599)));
        assert!(retry.due(start + Duration::from_secs(600)));
        assert!(!retry.due(start + Duration::from_secs(601)));
    }
}
