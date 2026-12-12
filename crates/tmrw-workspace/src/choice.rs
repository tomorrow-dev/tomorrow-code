//! The detection: Tomorrow Source where unprivileged user namespaces work, else a git worktree.

use std::path::Path;

use futures::future::BoxFuture;
use tmrw_worktree::Worktrees;

use crate::Workspace;

/// What a workspace is made for.
#[derive(Debug, Clone, Copy)]
pub struct Spec<'a> {
    /// The root of the repository's main checkout.
    pub root: &'a Path,
    /// A name unique among the live workspaces of the repository: the agent's id.
    pub name: &'a str,
}

/// The kind of workspace of this machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    fallback: Option<String>,
}

impl Choice {
    /// Probes the machine once: Linux, user namespaces allowed by its sysctls, and one actually
    /// made. Blocks for the time of one fork.
    #[must_use]
    pub fn detect() -> Self {
        Self::on(&Host::current())
    }

    fn on(host: &Host) -> Self {
        Self {
            fallback: host.missing(),
        }
    }

    /// Tomorrow Source workspaces are used.
    #[must_use]
    pub const fn is_tsrc(&self) -> bool {
        self.fallback.is_none()
    }

    /// Why git worktrees are used instead, in a few words for a greyed line; `None` with Tomorrow
    /// Source.
    #[must_use]
    pub fn fallback(&self) -> Option<&str> {
        self.fallback.as_deref()
    }

    /// Makes the workspace `spec.name` on the current commit of `spec.root`. `worktrees` makes it
    /// when this machine falls back to git worktrees.
    pub fn create(
        &self,
        spec: Spec<'_>,
        worktrees: &Worktrees,
    ) -> BoxFuture<'static, Result<Box<dyn Workspace>, String>> {
        #[cfg(target_os = "linux")]
        if self.is_tsrc() {
            return crate::tsrc::TsrcWorkspace::create(spec);
        }
        crate::worktree::GitWorktree::create(spec, worktrees.clone())
    }
}

/// What the detection reads of the machine: a seam for the tests.
struct Host {
    linux: bool,
    sysctl: fn(&str) -> Option<String>,
    probe: fn() -> Result<(), String>,
}

impl Host {
    fn current() -> Self {
        Self {
            linux: cfg!(target_os = "linux"),
            sysctl: |name| std::fs::read_to_string(format!("/proc/sys/{name}")).ok(),
            probe: probe_user_namespace,
        }
    }

    fn missing(&self) -> Option<String> {
        if !self.linux {
            return Some("no user namespaces outside Linux".to_owned());
        }
        let set = |name: &str, value: &str| (self.sysctl)(name).is_some_and(|v| v.trim() == value);
        if set("user/max_user_namespaces", "0") {
            return Some("user namespaces disabled (user.max_user_namespaces = 0)".to_owned());
        }
        if set("kernel/unprivileged_userns_clone", "0") {
            return Some(
                "unprivileged user namespaces disabled (kernel.unprivileged_userns_clone = 0)"
                    .to_owned(),
            );
        }
        if set("kernel/apparmor_restrict_unprivileged_userns", "1") {
            return Some("AppArmor restricts unprivileged user namespaces".to_owned());
        }
        (self.probe)()
            .err()
            .map(|error| format!("cannot make a user namespace: {error}"))
    }
}

/// Makes a user and mount namespace in a child that runs `true`.
#[cfg(target_os = "linux")]
fn probe_user_namespace() -> Result<(), String> {
    use nix::sched::{CloneFlags, unshare};
    use std::os::unix::process::CommandExt;

    let mut command = std::process::Command::new("true");
    #[expect(
        unsafe_code,
        reason = "pre_exec: the child unshares itself, single-threaded after fork (ADR 0021)"
    )]
    // SAFETY: `unshare` is a plain system call, async-signal-safe.
    unsafe {
        command.pre_exec(|| {
            unshare(CloneFlags::CLONE_NEWUSER | CloneFlags::CLONE_NEWNS)
                .map_err(std::io::Error::from)
        });
    }
    match command.status() {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => Err(format!("probe exited with {status}")),
        Err(error) => Err(error.to_string()),
    }
}

#[cfg(not(target_os = "linux"))]
fn probe_user_namespace() -> Result<(), String> {
    Err("not Linux".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host(sysctl: fn(&str) -> Option<String>, probe: fn() -> Result<(), String>) -> Host {
        Host {
            linux: true,
            sysctl,
            probe,
        }
    }

    const fn none(_: &str) -> Option<String> {
        None
    }

    const fn works() -> Result<(), String> {
        Ok(())
    }

    #[test]
    fn linux_with_user_namespaces_gets_tsrc() {
        let allowed = |name: &str| {
            Some(
                if name.contains("apparmor") {
                    "0\n"
                } else {
                    "1\n"
                }
                .to_owned(),
            )
        };
        let choice = Choice::on(&host(allowed, works));
        assert!(choice.is_tsrc());
        assert_eq!(choice.fallback(), None);
    }

    #[test]
    fn missing_sysctls_do_not_stop_tsrc() {
        assert!(Choice::on(&host(none, works)).is_tsrc());
    }

    #[test]
    fn outside_linux_falls_back_without_probing() {
        let choice = Choice::on(&Host {
            linux: false,
            sysctl: |_| panic!("read a sysctl"),
            probe: || panic!("probed"),
        });
        assert!(!choice.is_tsrc());
        assert_eq!(choice.fallback(), Some("no user namespaces outside Linux"));
    }

    #[test]
    fn each_sysctl_that_forbids_says_so() {
        let cases: [(fn(&str) -> Option<String>, &str); 3] = [
            (
                |n| (n == "user/max_user_namespaces").then(|| "0\n".to_owned()),
                "max_user_namespaces",
            ),
            (
                |n| (n == "kernel/unprivileged_userns_clone").then(|| "0\n".to_owned()),
                "unprivileged_userns_clone",
            ),
            (
                |n| (n == "kernel/apparmor_restrict_unprivileged_userns").then(|| "1".to_owned()),
                "AppArmor",
            ),
        ];
        for (sysctl, word) in cases {
            let choice = Choice::on(&host(sysctl, || panic!("probed")));
            let reason = choice.fallback().unwrap_or_default();
            assert!(reason.contains(word), "{reason}");
        }
    }

    #[test]
    fn a_failed_probe_falls_back_with_its_error() {
        let choice = Choice::on(&host(none, || Err("EPERM".to_owned())));
        assert_eq!(
            choice.fallback(),
            Some("cannot make a user namespace: EPERM")
        );
    }

    #[test]
    fn this_machine_gives_a_reason_exactly_when_it_falls_back() {
        let choice = <dyn Workspace>::choose();
        assert_eq!(choice.is_tsrc(), choice.fallback().is_none());
    }
}
