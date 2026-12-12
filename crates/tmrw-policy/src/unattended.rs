//! The light sandbox of the pilot's sessions (ADR 0023, « Sécurité de l'Autopilot sans
//! friction »): no judge watches them, so the sandbox is the barrier.

use serde_json::{Value, json};

/// The caches the package managers and toolchains write to, besides the project.
const CACHES: [&str; 9] = [
    "~/.cache",
    "~/.npm",
    "~/.local/share/pnpm",
    "~/.pnpm-store",
    "~/.cargo/registry",
    "~/.cargo/git",
    "~/.local/share/mise",
    "~/.rustup/downloads",
    "~/.rustup/tmp",
];

/// The package registries, the only hosts reached unless the user lists more.
const REGISTRIES: [&str; 11] = [
    "registry.npmjs.org",
    "registry.yarnpkg.com",
    "crates.io",
    "index.crates.io",
    "static.crates.io",
    "static.rust-lang.org",
    "pypi.org",
    "files.pythonhosted.org",
    "proxy.golang.org",
    "sum.golang.org",
    "nodejs.org",
];

/// The `sandbox` block it stands for, as `--settings` would give it: on, Bash allowed in it,
/// the caches writable and the network closed but to the registries.
pub(crate) struct LightSandbox;

impl LightSandbox {
    pub(crate) fn settings(&self) -> Value {
        json!({ "sandbox": {
            "enabled": true,
            "autoAllowBashIfSandboxed": true,
            "filesystem": { "allowWrite": CACHES },
            "network": { "allowedDomains": REGISTRIES, "strictAllowlist": true },
        }})
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use crate::{Decision, Mode, Policy, Source};

    fn unattended(user: &str) -> Policy {
        let mut policy = Policy::new(
            Mode::BypassPermissions,
            Path::new("/work/app"),
            Some(Path::new("/home/me")),
        );
        policy
            .add_settings(Source::User, Path::new("/home/me/.config/tmrw"), user)
            .unwrap();
        policy.confine_unattended();
        policy
    }

    #[test]
    fn a_pilot_session_is_sandboxed_and_reaches_only_the_registries() {
        let policy = unattended("{}");
        assert!(policy.sandbox().enabled());
        let network = policy.network_policy();
        assert_eq!(network.check("registry.npmjs.org", 443), Decision::Allow);
        assert!(matches!(
            network.check("example.com", 443),
            Decision::Deny(_)
        ));
        assert!(
            policy
                .sandbox()
                .filesystem()
                .allow_write()
                .contains(&Path::new("/home/me/.cargo/registry").to_path_buf())
        );
    }

    #[test]
    fn a_project_set_to_sandbox_off_keeps_its_settings() {
        let policy = unattended(r#"{ "projects": { "/work/app": { "sandbox": "off" } } }"#);
        assert!(!policy.sandbox().enabled());
        assert_eq!(
            policy.network_policy().check("example.com", 443),
            Decision::Allow
        );
    }
}
