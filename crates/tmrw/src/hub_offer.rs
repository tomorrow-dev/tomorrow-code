//! The hub of skills `tomorrow-skills` (and `tomorrow-ui` for a web project) is not embedded: this
//! finds it absent or late, and installs or updates it in one gesture, on tmrw's side only.
//! Three parts: [`HubOffer`] orchestrates, [`LatestRelease`] reads the newest version, and
//! [`PluginHome`](crate::session::PluginHome) installs.

use std::collections::HashMap;
use std::io::{BufRead, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use tmrw_config::Lang;

use crate::cli::{MarketplaceCommand, PluginCommand, PluginScope};
use crate::session::PluginHome;

const MARKETPLACE: &str = "tomorrow-skills";
const SOURCE: &str = "tomorrow-dev/tomorrow-skills";
const REMOTE: &str = "https://github.com/tomorrow-dev/tomorrow-skills";
const TAG_PREFIX: &str = "refs/tags/tomorrow-skills--v";
const SKILLS: &str = "tomorrow-skills";
const UI: &str = "tomorrow-ui";
const DELAY: Duration = Duration::from_secs(5);

/// Where the newest version of the hub comes from.
pub(crate) trait LatestRelease {
    /// The newest version, or `None` when it cannot be read.
    fn latest(&self) -> Option<String>;
}

/// The release tags of the hub's repository, read with `git ls-remote`, 5 seconds at most.
pub(crate) struct GitTags;

impl GitTags {
    /// The greatest version among the tags of a `git ls-remote --tags` output.
    fn newest(listing: &str) -> Option<String> {
        listing
            .lines()
            .filter_map(|line| line.split_whitespace().nth(1))
            .filter_map(|name| name.strip_prefix(TAG_PREFIX))
            .map(|version| version.trim_end_matches("^{}"))
            .filter_map(|version| Some((triple(version)?, version)))
            .max()
            .map(|(_, version)| version.to_owned())
    }
}

impl LatestRelease for GitTags {
    fn latest(&self) -> Option<String> {
        let mut child = Command::new("git")
            .args(["ls-remote", "--tags", REMOTE])
            .env("GIT_TERMINAL_PROMPT", "0")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let mut stdout = child.stdout.take()?;
        let (send, receive) = mpsc::channel();
        std::thread::spawn(move || {
            let mut text = String::new();
            let _ = stdout.read_to_string(&mut text);
            let _ = send.send(text);
        });
        match receive.recv_timeout(DELAY) {
            Ok(text) => {
                let _ = child.wait();
                Self::newest(&text)
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                None
            }
        }
    }
}

/// `major.minor.patch` of a version, a pre-release or build suffix ignored.
fn triple(version: &str) -> Option<(u64, u64, u64)> {
    let core = version.split(['-', '+']).next()?;
    let mut parts = core.split('.').map(|part| part.parse::<u64>().ok());
    Some((parts.next()??, parts.next()??, parts.next()??))
}

/// Where a hub plugin stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum HubState {
    Absent,
    Late { installed: String, latest: String },
    Current(String),
    Unchecked(String),
}

impl HubState {
    fn judge(installed: Option<String>, latest: Option<&str>) -> Self {
        let Some(installed) = installed else {
            return Self::Absent;
        };
        match (
            triple(&installed),
            latest.and_then(|v| Some((triple(v)?, v))),
        ) {
            (Some(have), Some((newest, latest))) if have < newest => Self::Late {
                installed,
                latest: latest.to_owned(),
            },
            (Some(_), Some(_)) => Self::Current(installed),
            _ => Self::Unchecked(installed),
        }
    }

    fn needs_gesture(&self) -> bool {
        matches!(self, Self::Absent | Self::Late { .. })
    }
}

/// What the hub offers for a project: the state of each plugin, and the gesture that fixes it.
pub(crate) struct HubOffer {
    vars: HashMap<String, String>,
    root: PathBuf,
    lang: Lang,
    plugins: Vec<(&'static str, HubState)>,
}

impl HubOffer {
    /// Reads the plugins the project has enabled. The newest version is read only when `latest` is
    /// given; without it an installed plugin is `Unchecked`.
    pub(crate) fn detect(
        vars: &HashMap<String, String>,
        root: &Path,
        lang: Lang,
        latest: Option<&dyn LatestRelease>,
    ) -> Self {
        let mut names = vec![SKILLS];
        if crate::doctor::is_web(root) {
            names.push(UI);
        }
        let installed = names
            .iter()
            .map(|name| crate::session::installed_version_of(vars, root, name))
            .collect::<Vec<_>>();
        let newest = latest
            .filter(|_| installed.iter().any(Option::is_some))
            .and_then(LatestRelease::latest);
        let plugins = names
            .into_iter()
            .zip(installed)
            .map(|(name, installed)| (name, HubState::judge(installed, newest.as_deref())))
            .collect();
        Self {
            vars: vars.clone(),
            root: root.to_path_buf(),
            lang,
            plugins,
        }
    }

    /// The lines of `tmrw doctor`, one per plugin.
    pub(crate) fn lines(&self) -> Vec<String> {
        let lang = self.lang;
        self.plugins
            .iter()
            .map(|(name, state)| match state {
                HubState::Absent => lang.pick(
                    format!("{name} absent : `tmrw doctor` propose de l'installer"),
                    format!("{name} not installed: `tmrw doctor` offers to install it"),
                ),
                HubState::Late { installed, latest } => lang.pick(
                    format!("{name} en retard ({installed} → {latest})"),
                    format!("{name} is late ({installed} → {latest})"),
                ),
                HubState::Current(version) => lang.pick(
                    format!("{name} {version}, à jour"),
                    format!("{name} {version}, up to date"),
                ),
                HubState::Unchecked(version) => lang.pick(
                    format!("{name} {version} : version non vérifiée"),
                    format!("{name} {version}: version not checked"),
                ),
            })
            .collect()
    }

    /// The plugins to install, for the screen of the first launch.
    pub(crate) fn absent(&self) -> Vec<String> {
        self.plugins
            .iter()
            .filter(|(_, state)| *state == HubState::Absent)
            .map(|(name, _)| format!("{name}@{MARKETPLACE}"))
            .collect()
    }

    /// Whether a plugin is absent or late.
    pub(crate) fn pending(&self) -> bool {
        self.plugins.iter().any(|(_, state)| state.needs_gesture())
    }

    /// Asks on the terminal, Enter meaning yes, then does it.
    pub(crate) fn ask(&self, input: &mut dyn BufRead, out: &mut dyn Write) -> Result<(), String> {
        let _ = write!(
            out,
            "{} ",
            self.lang.pick(
                "Installer ou mettre à jour le hub de skills tomorrow-skills (chez tmrw seulement) ? [O/n]",
                "Install or update the tomorrow-skills hub (tmrw's side only)? [Y/n]",
            )
        );
        let _ = out.flush();
        let mut line = String::new();
        input
            .read_line(&mut line)
            .map_err(|error| error.to_string())?;
        if matches!(line.trim(), "n" | "N" | "no" | "non") {
            let _ = writeln!(out, "{}", self.lang.pick("pas installé", "not installed"));
            return Ok(());
        }
        let report = self.apply()?;
        let _ = writeln!(out, "{report}");
        Ok(())
    }

    /// Adds the marketplace when tmrw does not know it, updates it, then installs the absent
    /// plugins and updates the late ones, in tmrw's own folder.
    pub(crate) fn apply(&self) -> Result<String, String> {
        let home =
            PluginHome::from_env(&self.root, &self.vars).ok_or("no home folder to install into")?;
        let mut report = String::new();
        let mut step = |command: PluginCommand| -> Result<(), String> {
            let (mut out, mut err) = (Vec::new(), Vec::new());
            let code = home.run(command, &mut out, &mut err);
            report.push_str(&String::from_utf8_lossy(&out));
            if code != 0 {
                return Err(String::from_utf8_lossy(&err).trim().to_owned());
            }
            Ok(())
        };
        let (mut listed, mut ignored) = (Vec::new(), Vec::new());
        home.run(
            PluginCommand::Marketplace(MarketplaceCommand::List { json: true }),
            &mut listed,
            &mut ignored,
        );
        if !String::from_utf8_lossy(&listed).contains(&format!("\"{MARKETPLACE}\"")) {
            step(PluginCommand::Marketplace(MarketplaceCommand::Add {
                source: SOURCE.to_owned(),
                scope: PluginScope::User,
                sparse: Vec::new(),
                json: false,
            }))?;
        }
        step(PluginCommand::Marketplace(MarketplaceCommand::Update {
            name: Some(MARKETPLACE.to_owned()),
            json: false,
        }))?;
        for (name, state) in &self.plugins {
            let plugin = format!("{name}@{MARKETPLACE}");
            match state {
                HubState::Absent => step(PluginCommand::Install {
                    plugin,
                    scope: PluginScope::User,
                    config: Vec::new(),
                    marketplace: None,
                    json: false,
                    yes: true,
                    accept_command: None,
                })?,
                HubState::Late { .. } => step(PluginCommand::Update {
                    plugin,
                    scope: Some(PluginScope::User.name().to_owned()),
                    json: false,
                    yes: true,
                    accept_command: None,
                })?,
                _ => {}
            }
        }
        Ok(report.trim().to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_tag_is_the_greatest_version_of_the_hub() {
        let listing = "a1\trefs/tags/tomorrow-skills--v2.0.0\n\
                       b2\trefs/tags/tomorrow-skills--v3.0.0\n\
                       c3\trefs/tags/tomorrow-skills--v3.0.0^{}\n\
                       d4\trefs/tags/tomorrow-skills--v10.1.0\n\
                       e5\trefs/tags/other--v99.0.0\n\
                       f6\trefs/tags/tomorrow-skills--v9.9.9\n";
        assert_eq!(GitTags::newest(listing).as_deref(), Some("10.1.0"));
        assert_eq!(GitTags::newest("x\trefs/tags/v1\n"), None);
    }

    #[test]
    fn states_follow_the_installed_and_the_newest_version() {
        assert_eq!(HubState::judge(None, Some("3.0.0")), HubState::Absent);
        assert_eq!(
            HubState::judge(Some("2.0.0".into()), Some("3.0.0")),
            HubState::Late {
                installed: "2.0.0".into(),
                latest: "3.0.0".into()
            }
        );
        assert_eq!(
            HubState::judge(Some("3.0.0".into()), Some("3.0.0")),
            HubState::Current("3.0.0".into())
        );
        assert_eq!(
            HubState::judge(Some("2.0.0".into()), None),
            HubState::Unchecked("2.0.0".into())
        );
    }
}
