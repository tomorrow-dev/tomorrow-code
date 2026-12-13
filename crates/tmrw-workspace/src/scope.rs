//! The cgroup of a workspace's tool server: a transient systemd user scope that caps the CPU and
//! the memory of everything the agent starts there, without root.
//!
//! `TMRW_WORKSPACE_CPU` (systemd's `CPUQuota`, `200%` by default) and `TMRW_WORKSPACE_MEMORY`
//! (`MemoryMax`, `4G` by default) set the caps; `off` lifts one. Without a user systemd, the
//! server runs uncapped.

use std::ffi::OsString;
use std::process::{Command, Stdio};
use std::sync::OnceLock;

const CPU: &str = "TMRW_WORKSPACE_CPU";
const MEMORY: &str = "TMRW_WORKSPACE_MEMORY";

/// The caps put on a workspace's tool server.
pub(crate) struct Scope {
    cpu: Option<String>,
    memory: Option<String>,
}

impl Scope {
    /// The caps of the environment, or none when the machine cannot scope.
    pub(crate) fn from_env() -> Option<Self> {
        let scope = Self {
            cpu: cap(CPU, "200%"),
            memory: cap(MEMORY, "4G"),
        };
        (scope.cpu.is_some() || scope.memory.is_some())
            .then_some(scope)
            .filter(|_| available())
    }

    /// `command` run inside the scope, with its directory and environment.
    pub(crate) fn wrap(&self, command: &Command) -> Command {
        let mut wrapped = Command::new("systemd-run");
        wrapped.args(self.arguments(command));
        if let Some(dir) = command.get_current_dir() {
            wrapped.current_dir(dir);
        }
        for (key, value) in command.get_envs() {
            match value {
                Some(value) => wrapped.env(key, value),
                None => wrapped.env_remove(key),
            };
        }
        wrapped
    }

    fn arguments(&self, command: &Command) -> Vec<OsString> {
        let mut wrapped: Vec<OsString> = ["--user", "--scope", "--quiet", "--collect"]
            .into_iter()
            .map(OsString::from)
            .collect();
        if let Some(cpu) = &self.cpu {
            wrapped.extend(["-p".into(), format!("CPUQuota={cpu}").into()]);
        }
        if let Some(memory) = &self.memory {
            wrapped.extend([
                "-p".into(),
                format!("MemoryMax={memory}").into(),
                "-p".into(),
                "MemorySwapMax=0".into(),
            ]);
        }
        wrapped.push("--".into());
        // `systemd-run` would resolve `/proc/self/exe` as itself: the helper of tsrc-ws is this binary.
        let program = command.get_program();
        match std::env::current_exe() {
            Ok(exe) if program == "/proc/self/exe" => wrapped.push(exe.into_os_string()),
            _ => wrapped.push(program.to_owned()),
        }
        wrapped.extend(command.get_args().map(ToOwned::to_owned));
        wrapped
    }
}

fn cap(name: &str, default: &str) -> Option<String> {
    match std::env::var(name) {
        Ok(value) if value.eq_ignore_ascii_case("off") => None,
        Ok(value) if !value.is_empty() => Some(value),
        _ => Some(default.to_owned()),
    }
}

/// Whether a user systemd can start scopes here, probed once.
fn available() -> bool {
    static AVAILABLE: OnceLock<bool> = OnceLock::new();
    *AVAILABLE.get_or_init(|| {
        Command::new("systemd-run")
            .args(["--user", "--scope", "--quiet", "--collect", "--", "true"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrap_puts_the_caps_before_the_command() {
        let scope = Scope {
            cpu: Some("100%".into()),
            memory: None,
        };
        let mut command = Command::new("tmrw");
        command.arg("x");
        let argv = scope.arguments(&command);
        let tail: Vec<_> = argv
            .iter()
            .skip(4)
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(tail, ["-p", "CPUQuota=100%", "--", "tmrw", "x"]);
    }
}
