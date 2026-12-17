//! `tmrw web` and `tmrw web pair`: a one-time pairing link (five minutes) for the browser of this
//! machine, or its QR code and code in the terminal for the phone, on the Tailscale Serve address
//! when there is one. The code goes into the store of devices; the server of the daemon spends it
//! when the browser comes back with it.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use clap::{Args, Subcommand};
use tmrw_web::{CODE_TTL, DEFAULT_PORT, Devices, ServeActivation, detect_access, qr_text};
use tmrw_web_types::{Access, AccessState};

#[derive(Debug, Args)]
pub struct WebArgs {
    #[command(subcommand)]
    command: Option<WebCommand>,
}

#[derive(Debug, Subcommand)]
enum WebCommand {
    /// Show the QR code and the code that pair a phone, or with `--token` print the token of a
    /// script, once, for `Authorization: Bearer` on `/api/v1` (`TMRW_TOKEN` for the SDK)
    Pair {
        /// Name of the script in the list of devices
        #[arg(long, value_name = "NAME")]
        token: Option<String>,
    },
    /// List the paired devices and scripts
    Devices,
    /// Revoke a device or a script by its name
    Revoke { name: String },
}

/// The port of the daemon's web server: `web.port` of the settings seen from `cwd`, else 7420.
pub(crate) fn port(cwd: &Path) -> u16 {
    tmrw_config::Dirs::from_env()
        .ok()
        .and_then(|dirs| tmrw_config::Config::load(cwd, dirs.config()).web().ok())
        .and_then(|web| web.port)
        .unwrap_or(DEFAULT_PORT)
}

impl WebArgs {
    /// Whether the command hands out a pairing link or code, which only the daemon's server spends.
    pub fn pairs(&self) -> bool {
        matches!(self.command, None | Some(WebCommand::Pair { token: None }))
    }

    /// Returns the exit code.
    pub async fn run(&self, data: &Path, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
        if let Some(WebCommand::Pair { token: Some(name) }) = &self.command {
            return match Devices::new(data).issue(name) {
                Some(token) => {
                    let _ = writeln!(out, "{token}");
                    0
                }
                None => {
                    let _ = writeln!(err, "tmrw web: cannot write the token");
                    1
                }
            };
        }
        match &self.command {
            Some(WebCommand::Devices) => {
                for (name, kind) in Devices::new(data).names() {
                    let _ = writeln!(out, "{name}\t{kind:?}");
                }
                return 0;
            }
            Some(WebCommand::Revoke { name }) => {
                return match Devices::new(data).revoke_named(name) {
                    Ok(()) => 0,
                    Err(reason) => {
                        let _ = writeln!(err, "tmrw web: {reason}");
                        1
                    }
                };
            }
            _ => {}
        }
        let port = port(Path::new("."));
        let loopback = format!("http://127.0.0.1:{port}");
        // The phone cannot reach the loopback: its QR code takes the HTTPS address of Serve.
        let (origin, warning) = match self.command {
            Some(_) => {
                let access = detect_access(port, ServeActivation::new(data).link()).await;
                phone_origin(&access, loopback)
            }
            None => (loopback, None),
        };
        let base = format!("{origin}/pair");
        let pairing = match Devices::new(data).mint(&base) {
            Ok(pairing) => pairing,
            Err(error) => {
                let _ = writeln!(err, "tmrw web: cannot write the pairing code: {error}");
                return 1;
            }
        };
        let link = format!("{base}#{}", pairing.code);
        let minutes = CODE_TTL / 60;
        match self.command {
            Some(_) => {
                let _ = writeln!(out, "{}", qr_text(&link));
                let _ = writeln!(out, "Code: {}\nLink: {link}", pairing.code);
            }
            None => {
                let _ = writeln!(out, "Link: {link}");
                let _ = Command::new("xdg-open")
                    .arg(&link)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn();
            }
        }
        let _ = writeln!(out, "Valid {minutes} minutes, once.");
        if let Some(warning) = warning {
            let _ = writeln!(err, "{warning}");
        }
        0
    }
}

/// The origin of the link for a phone and, when the phone will not reach it, the warning that
/// says what to run (or which link to follow when Serve waits for its activation).
fn phone_origin(access: &Access, loopback: String) -> (String, Option<String>) {
    let prefix = "tmrw web: a phone cannot reach this loopback link;";
    match (&access.state, &access.url) {
        (AccessState::Served, Some(url)) => (url.clone(), None),
        _ => {
            let warning = match (&access.state, &access.activation_url) {
                (_, Some(link)) => {
                    format!("{prefix} follow {link} to enable Tailscale Serve, then pair again")
                }
                (AccessState::Absent, None) => {
                    format!("{prefix} run `{}` and pair again", access.ssh_command)
                }
                _ => format!("{prefix} run `{}` and pair again", access.serve_command),
            };
            (loopback, Some(warning))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn access(state: AccessState, url: Option<&str>, activation: Option<&str>) -> Access {
        Access {
            state,
            url: url.map(str::to_owned),
            qr_svg: None,
            serve_command: "tailscale serve --bg http://127.0.0.1:7420".into(),
            ssh_command: "ssh -L 7420:127.0.0.1:7420 <host>".into(),
            install_url: String::new(),
            funnel: false,
            activation_url: activation.map(str::to_owned),
        }
    }

    const LOOP: &str = "http://127.0.0.1:7420";

    #[test]
    fn served_uses_its_https_origin_without_warning() {
        let a = access(AccessState::Served, Some("https://box.ts.net"), None);
        assert_eq!(
            phone_origin(&a, LOOP.into()),
            ("https://box.ts.net".into(), None)
        );
    }

    #[test]
    fn not_served_warns_with_the_serve_command() {
        let (origin, warning) =
            phone_origin(&access(AccessState::NotServed, None, None), LOOP.into());
        assert_eq!(origin, LOOP);
        assert!(
            warning
                .unwrap()
                .contains("tailscale serve --bg http://127.0.0.1:7420")
        );
    }

    #[test]
    fn absent_warns_with_the_ssh_tunnel() {
        let (_, warning) = phone_origin(&access(AccessState::Absent, None, None), LOOP.into());
        assert!(warning.unwrap().contains("ssh -L"));
    }

    #[test]
    fn waiting_activation_gives_its_link() {
        let a = access(
            AccessState::NotServed,
            None,
            Some("https://login.tailscale.com/f/serve"),
        );
        let (_, warning) = phone_origin(&a, LOOP.into());
        assert!(
            warning
                .unwrap()
                .contains("https://login.tailscale.com/f/serve")
        );
    }
}
