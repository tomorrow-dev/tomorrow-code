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

/// What the toolchains read in the home besides their caches. The rest of the home (keys,
/// tokens, other projects) is hidden; the working directories are bound back over it.
const TOOLCHAINS: [&str; 10] = [
    "~/.cargo/bin",
    "~/.cargo/config.toml",
    "~/.rustup",
    "~/.local/bin",
    "~/.config/mise",
    "~/.gitconfig",
    "~/.config/git",
    "~/.nvm",
    "~/.volta",
    "~/.bun/bin",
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
/// the caches writable, the rest of the home unreadable but the toolchains, and the network closed but to the registries.
pub(crate) struct LightSandbox;

impl LightSandbox {
    pub(crate) fn settings(&self) -> Value {
        json!({ "sandbox": {
            "enabled": true,
            "autoAllowBashIfSandboxed": true,
            "filesystem": {
                "allowWrite": CACHES,
                "denyRead": ["~"],
                "allowRead": CACHES.iter().chain(&TOOLCHAINS).collect::<Vec<_>>(),
            },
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
    fn a_pilot_session_reads_the_toolchains_but_not_the_rest_of_the_home() {
        let policy = unattended("{}");
        let filesystem = policy.sandbox().filesystem();
        assert!(
            filesystem
                .deny_read()
                .contains(&Path::new("/home/me").to_path_buf())
        );
        assert!(
            filesystem
                .allow_read()
                .contains(&Path::new("/home/me/.rustup").to_path_buf())
        );
        assert!(
            !filesystem
                .allow_read()
                .contains(&Path::new("/home/me/.ssh").to_path_buf())
        );
    }

    #[test]
    fn a_worktree_session_writes_to_the_common_gitdir_in_both_sandboxes() {
        let tmp = tempfile::tempdir().unwrap();
        let common = tmp.path().join("repo/.git");
        let gitdir = common.join("worktrees/wt");
        let worktree = tmp.path().join("worktrees/wt");
        std::fs::create_dir_all(&gitdir).unwrap();
        std::fs::create_dir_all(&worktree).unwrap();
        std::fs::write(gitdir.join("commondir"), "../..\n").unwrap();
        std::fs::write(
            worktree.join(".git"),
            format!("gitdir: {}\n", gitdir.display()),
        )
        .unwrap();
        let common = common.canonicalize().unwrap();
        let gitdir = gitdir.canonicalize().unwrap();
        for light in [false, true] {
            let mut policy = Policy::new(
                Mode::BypassPermissions,
                &worktree,
                Some(Path::new("/home/me")),
            );
            if light {
                policy.confine_unattended();
            }
            let roots = policy.sandbox_write_roots();
            assert!(roots.contains(&common), "light: {light}, {roots:?}");
            assert!(roots.contains(&gitdir), "light: {light}, {roots:?}");
        }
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
