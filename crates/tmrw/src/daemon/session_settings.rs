//! What the folder of a session sets, for its sheets of the web: `/sandbox` and `/permissions`,
//! read and changed as the session's own commands do, from the files of the folder.

use std::path::{Path, PathBuf};

use tmrw_policy::Behavior;
use tmrw_tools::RuleScope;
use tmrw_web_types::{PermissionRuleRow, RuleBehavior, RulePlace, SessionSettings};

use crate::session::{Audience, Env, Permissions};

/// The folder a session works in.
pub(super) struct SessionFolder {
    cwd: PathBuf,
    vars: std::collections::HashMap<String, String>,
}

impl SessionFolder {
    pub(super) fn new(cwd: &Path) -> Self {
        Self {
            cwd: cwd.to_path_buf(),
            vars: std::env::vars().collect(),
        }
    }

    #[cfg(test)]
    fn with_vars(cwd: &Path, vars: std::collections::HashMap<String, String>) -> Self {
        Self {
            cwd: cwd.to_path_buf(),
            vars,
        }
    }

    /// The permissions a session of the folder starts with, read from its settings files.
    fn permissions(&self) -> Permissions {
        let env = Env {
            cwd: self.cwd.clone(),
            journal: PathBuf::new(),
            stdin: None,
            vars: self.vars.clone(),
            account: None,
            local: false,
            trust: Default::default(),
            host: None,
            sdk_mcp: None,
        };
        Permissions::new(
            None,
            &[],
            &[],
            &[],
            &env,
            &Default::default(),
            Audience::Inbox,
        )
    }

    pub(super) fn settings(&self) -> SessionSettings {
        let permissions = self.permissions();
        let (rules, directories) = permissions.rule_rows();
        SessionSettings {
            sandbox: permissions.sandbox_report(),
            rules: rules
                .into_iter()
                .map(|(behavior, rule, origin)| PermissionRuleRow {
                    behavior: match behavior {
                        Behavior::Allow => RuleBehavior::Allow,
                        Behavior::Ask => RuleBehavior::Ask,
                        Behavior::Deny => RuleBehavior::Deny,
                    },
                    rule,
                    origin,
                })
                .collect(),
            directories: directories.into_iter().map(|(dir, _)| dir).collect(),
        }
    }

    /// Saves `rule` in the file of `place`: what the person is told.
    pub(super) fn add_rule(&self, behavior: RuleBehavior, rule: &str, place: RulePlace) -> String {
        let behavior = match behavior {
            RuleBehavior::Allow => Behavior::Allow,
            RuleBehavior::Ask => Behavior::Ask,
            RuleBehavior::Deny => Behavior::Deny,
        };
        let scope = match place {
            RulePlace::Local => RuleScope::LocalSettings,
            RulePlace::User => RuleScope::UserSettings,
        };
        self.permissions().add_rule(behavior, rule, scope)
    }

    /// Takes `rule` out of the files of tmrw that hold it: what the person is told.
    pub(super) fn remove_rule(&self, rule: &str) -> String {
        self.permissions().remove_rule(rule)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder() -> (tempfile::TempDir, tempfile::TempDir, SessionFolder) {
        let project = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        let vars = [
            ("HOME", home.path()),
            ("XDG_CONFIG_HOME", &home.path().join(".config")),
        ]
        .into_iter()
        .map(|(key, value)| (key.to_owned(), value.display().to_string()))
        .collect();
        let folder = SessionFolder::with_vars(project.path(), vars);
        (project, home, folder)
    }

    #[test]
    fn permissions_lists_adds_and_removes_the_rules_of_the_folder() {
        let (project, _home, folder) = folder();
        std::fs::create_dir(project.path().join(".claude")).unwrap();
        std::fs::write(
            project.path().join(".claude/settings.json"),
            r#"{"permissions":{"deny":["Bash(rm:*)"]}}"#,
        )
        .unwrap();
        let settings = folder.settings();
        assert!(settings.rules.iter().any(|row| row.rule == "Bash(rm:*)"
            && row.behavior == RuleBehavior::Deny
            && row.origin.ends_with("settings.json")));
        assert_eq!(
            settings.directories[0],
            project.path().display().to_string()
        );

        folder.add_rule(RuleBehavior::Ask, "Bash(git push:*)", RulePlace::Local);
        let local = std::fs::read_to_string(project.path().join(".tmrw/tmrw.local.jsonc")).unwrap();
        assert!(local.contains("Bash(git push:*)"), "{local}");
        assert!(
            folder
                .settings()
                .rules
                .iter()
                .any(|row| row.rule == "Bash(git push:*)" && row.behavior == RuleBehavior::Ask)
        );

        folder.remove_rule("Bash(git push:*)");
        assert!(
            !folder
                .settings()
                .rules
                .iter()
                .any(|row| row.rule == "Bash(git push:*)")
        );
    }

    #[test]
    fn sandbox_reads_the_mode_and_the_excluded_commands_of_the_user() {
        let (_project, home, folder) = folder();
        std::fs::create_dir(home.path().join(".claude")).unwrap();
        std::fs::write(
            home.path().join(".claude/settings.json"),
            r#"{"sandbox":{"enabled":true,"autoAllowBashIfSandboxed":false,
                "allowUnsandboxedCommands":false,"excludedCommands":["docker:*"]}}"#,
        )
        .unwrap();
        let sandbox = folder.settings().sandbox;
        assert_eq!(sandbox.mode, tmrw_web_types::SandboxMode::Regular);
        assert!(sandbox.strict);
        assert_eq!(sandbox.excluded, ["docker:*"]);
    }
}
