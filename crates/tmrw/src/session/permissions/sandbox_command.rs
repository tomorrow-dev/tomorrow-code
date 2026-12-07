//! `/sandbox`, as Claude Code 2.1.330's command: the mode (auto-allow, regular permissions, no
//! sandbox), the override (unsandboxed fallback or strict mode), the excluded commands and what
//! the sandbox needs on this machine. What loosens the sandbox goes to the user's `tmrw.jsonc`
//! and holds for every project, what tightens it to the project's `.tmrw/tmrw.local.jsonc`
//! (decision L8-2).

use serde_json::{Value, json};
use tmrw_policy::Source;

use super::{Permissions, RuleFile, SandboxState};

/// The three modes of the Mode tab, in Claude Code's words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SandboxMode {
    AutoAllow,
    Regular,
    Off,
}

impl SandboxMode {
    const ALL: [Self; 3] = [Self::AutoAllow, Self::Regular, Self::Off];

    fn parse(word: &str) -> Option<Self> {
        match word {
            "auto-allow" | "auto" | "1" => Some(Self::AutoAllow),
            "regular" | "2" => Some(Self::Regular),
            "off" | "none" | "no-sandbox" | "3" => Some(Self::Off),
            _ => None,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::AutoAllow => "Sandbox commands, with auto-allow",
            Self::Regular => "Sandbox commands, with regular permissions",
            Self::Off => "No sandbox",
        }
    }

    fn word(self) -> &'static str {
        match self {
            Self::AutoAllow => "auto-allow",
            Self::Regular => "regular",
            Self::Off => "off",
        }
    }

    /// `sandbox.enabled` and `sandbox.autoAllowBashIfSandboxed`.
    fn flags(self) -> (bool, bool) {
        match self {
            Self::AutoAllow => (true, true),
            Self::Regular => (true, false),
            Self::Off => (false, false),
        }
    }

    fn of(enabled: bool, auto_allow: bool) -> Self {
        match (enabled, auto_allow) {
            (false, _) => Self::Off,
            (true, true) => Self::AutoAllow,
            (true, false) => Self::Regular,
        }
    }
}

const ALLOW_FALLBACK: &str = "Allow unsandboxed fallback";
const STRICT: &str = "Strict sandbox mode";

const USAGE: &str = "Usage: /sandbox [mode auto-allow|regular|off | fallback allow|strict | \
                     exclude \"<command pattern>\"]";

impl Permissions {
    /// `/sandbox args`: what the person is told.
    pub fn sandbox_command(&self, args: &str) -> String {
        let args = args.trim();
        let (verb, rest) = args.split_once(char::is_whitespace).unwrap_or((args, ""));
        let rest = rest.trim();
        match verb {
            "" | "status" => self.sandbox_status(),
            "mode" => match SandboxMode::parse(rest) {
                Some(mode) => self.set_sandbox_mode(mode),
                None => USAGE.to_owned(),
            },
            "fallback" | "override" => match rest {
                "allow" => self.set_fallback(true),
                "strict" => self.set_fallback(false),
                _ => USAGE.to_owned(),
            },
            "exclude" => self.exclude_command(rest),
            _ => USAGE.to_owned(),
        }
    }

    /// What `/sandbox` shows, for the web: the mode, the override, the excluded commands and
    /// what the sandbox needs on this machine.
    pub fn sandbox_report(&self) -> tmrw_web_types::SandboxReport {
        use tmrw_web_types::{SandboxMode as Mode, SandboxNamespaces};
        let live = self.read();
        let sandbox = live.policy.sandbox();
        let enabled = sandbox.enabled();
        let bwrap = tmrw_sandbox::bwrap_path();
        tmrw_web_types::SandboxReport {
            mode: match SandboxMode::of(enabled, sandbox.auto_allow_bash()) {
                SandboxMode::AutoAllow => Mode::AutoAllow,
                SandboxMode::Regular => Mode::Regular,
                SandboxMode::Off => Mode::Off,
            },
            strict: !sandbox.allow_unsandboxed_commands(),
            excluded: sandbox.excluded_commands().to_vec(),
            bwrap: bwrap.as_ref().map(|path| path.display().to_string()),
            unix_sockets: sandbox.allow_all_unix_sockets(),
            namespaces: match (enabled, bwrap.is_some()) {
                (false, _) => SandboxNamespaces::NotChecked,
                (true, true) => SandboxNamespaces::Working,
                (true, false) => SandboxNamespaces::NotWorking,
            },
            reason: (enabled && bwrap.is_none()).then(|| {
                "bubblewrap (bwrap) is missing: install the bubblewrap package".to_owned()
            }),
        }
    }

    /// The sandbox mode in force, as `/sandbox mode` names it: `auto-allow`, `regular` or `off`.
    pub fn sandbox_mode(&self) -> &'static str {
        self.current_mode().word()
    }

    fn current_mode(&self) -> SandboxMode {
        let live = self.read();
        let sandbox = live.policy.sandbox();
        SandboxMode::of(sandbox.enabled(), sandbox.auto_allow_bash())
    }

    /// The three tabs of Claude Code's screen, as text.
    fn sandbox_status(&self) -> String {
        let current = self.current_mode();
        let user = self.user_file_shown();
        let mut text = String::from("Sandbox\n\nMode:\n");
        for (index, mode) in SandboxMode::ALL.iter().enumerate() {
            let mark = if *mode == current { "\u{276f}" } else { " " };
            text.push_str(&format!(
                "{mark} {}. {} (/sandbox mode {})\n",
                index + 1,
                mode.label(),
                mode.word()
            ));
        }
        text.push_str(&format!(
            "  auto-allow and No sandbox are saved in {user} and apply to every project.\n"
        ));
        let (fallback, excluded) = {
            let live = self.read();
            let sandbox = live.policy.sandbox();
            (
                sandbox.allow_unsandboxed_commands(),
                sandbox.excluded_commands().to_vec(),
            )
        };
        text.push_str("\nOverrides:\n");
        for (on, label, word) in [
            (fallback, ALLOW_FALLBACK, "allow"),
            (!fallback, STRICT, "strict"),
        ] {
            let mark = if on { "\u{276f}" } else { " " };
            text.push_str(&format!("{mark} {label} (/sandbox fallback {word})\n"));
        }
        text.push_str("\nExcluded commands:\n");
        if excluded.is_empty() {
            text.push_str("  (none)\n");
        }
        for pattern in &excluded {
            text.push_str(&format!("  {pattern}\n"));
        }
        text.push_str("\nDependencies:\n");
        text.push_str(&match tmrw_sandbox::bwrap_path() {
            Some(path) => format!("  bubblewrap (bwrap): {}\n", path.display()),
            None => "  bubblewrap (bwrap): not found, install the bubblewrap package\n".to_owned(),
        });
        let sockets = match self.read().policy.sandbox().allow_all_unix_sockets() {
            true => "Unix sockets allowed by allowAllUnixSockets",
            false => "creating Unix sockets refused",
        };
        text.push_str(&format!("  seccomp filter: built in, {sockets}\n"));
        text.push_str(&match &*self.sandbox_state() {
            SandboxState::On(_) => {
                "  namespaces: working\n\nStatus: commands run in the sandbox".to_owned()
            }
            SandboxState::Unavailable(reason) => {
                format!("  namespaces: not working\n\nStatus: unavailable, {reason}")
            }
            SandboxState::Off => "  namespaces: not checked\n\nStatus: off".to_owned(),
        });
        text
    }

    /// The mode goes to the user's settings, where both switches can be set either way.
    fn set_sandbox_mode(&self, mode: SandboxMode) -> String {
        let Some(file) = &self.user else {
            return "There is no user folder of tmrw to save the sandbox mode in".to_owned();
        };
        let (enabled, auto_allow) = mode.flags();
        let saved = file
            .set(["sandbox", "enabled"], json!(enabled))
            .and_then(|()| file.set(["sandbox", "autoAllowBashIfSandboxed"], json!(auto_allow)));
        if let Err(error) = saved {
            return error;
        }
        let block = json!({ "enabled": enabled, "autoAllowBashIfSandboxed": auto_allow });
        self.apply_sandbox(Source::User, block);
        let built = matches!(&*self.sandbox_state(), SandboxState::On(_));
        let notes = match self.read().policy.sandbox().enabled() && !built {
            true => self.build_sandbox(&self.cwd, self.home.as_deref(), self.config_dir.as_deref()),
            false => Vec::new(),
        };
        let mut text = format!(
            "Sandbox mode: {} (saved in {}, for every project)",
            mode.label(),
            file.path().display()
        );
        let now = self.current_mode();
        if now != mode {
            text.push_str(&format!(
                "\nThis project's settings keep {} here",
                now.label()
            ));
        } else if let SandboxState::Unavailable(reason) = &*self.sandbox_state()
            && enabled
        {
            text.push_str(&format!(
                "\nThe sandbox is unavailable ({reason}); Bash commands run without it"
            ));
        }
        for note in notes {
            text.push_str(&format!("\n{note}"));
        }
        text
    }

    /// Strict mode tightens and goes to the project's local file; the fallback is allowed there
    /// again, which another file that sets it to `false` still overrides.
    fn set_fallback(&self, allowed: bool) -> String {
        let file = &self.local;
        if let Err(error) = file.set(["sandbox", "allowUnsandboxedCommands"], json!(allowed)) {
            return error;
        }
        let shown = file.path().display();
        match allowed {
            false => {
                self.apply_sandbox(Source::Local, json!({ "allowUnsandboxedCommands": false }));
                format!("{STRICT} (saved in {shown})")
            }
            true => format!(
                "{ALLOW_FALLBACK} (saved in {shown}); it applies from the next session, unless \
                 another settings file sets sandbox.allowUnsandboxedCommands to false"
            ),
        }
    }

    /// `/sandbox exclude "<pattern>"`: the pattern joins `excludedCommands` of the user's
    /// settings.
    fn exclude_command(&self, pattern: &str) -> String {
        let pattern = pattern.trim().trim_matches(['"', '\'']).trim();
        if pattern.is_empty() {
            return "Nothing excluded: give a command pattern, as in /sandbox exclude \"docker:*\""
                .to_owned();
        }
        let Some(file) = &self.user else {
            return "There is no user folder of tmrw to save the excluded commands in".to_owned();
        };
        let mut new = false;
        let saved = file.edit_list(["sandbox", "excludedCommands"], |list| {
            new = !list.iter().any(|entry| entry == pattern);
            if new {
                list.push(json!(pattern));
            }
            new
        });
        if let Err(error) = saved {
            return error;
        }
        let shown = file.path().display();
        if !new {
            return format!("\"{pattern}\" is already excluded in {shown}");
        }
        self.apply_sandbox(Source::User, json!({ "excludedCommands": [pattern] }));
        format!("Added \"{pattern}\" to excluded commands in {shown}")
    }

    /// Applies `block` to the session's sandbox as if `source` held it.
    fn apply_sandbox(&self, source: Source, block: Value) {
        let settings = json!({ "sandbox": block }).to_string();
        let cwd = self.cwd.clone();
        let mut live = self.write();
        let _ = live.policy.add_settings(source, &cwd, &settings);
        live.changes.send_replace(());
    }

    fn user_file_shown(&self) -> String {
        self.user
            .as_ref()
            .map(RuleFile::path)
            .map_or("the user settings".to_owned(), |path| {
                path.display().to_string()
            })
    }
}
