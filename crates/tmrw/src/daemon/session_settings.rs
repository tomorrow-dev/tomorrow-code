//! What the folder of a session sets, for its sheets of the web: `/sandbox` and `/permissions`,
//! read and changed as the session's own commands do, from the files of the folder; `/hooks`,
//! read only; `/memory`, its files read and written.

use std::path::{Path, PathBuf};

use serde_json::Value;
use tmrw_policy::{Behavior, SettingsFiles, Source};
use tmrw_tools::RuleScope;
use tmrw_web_types::{
    HookRow, MemoryFile, PermissionRuleRow, RuleBehavior, RulePlace, SessionSettings,
};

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
            managed: Some(tmrw_context::managed_dir().to_path_buf()),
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
        let (files, auto) = self.memory(&permissions.project_root());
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
            hooks: self.hooks(&permissions.project_root()),
            memory: files
                .into_iter()
                .map(|(scope, path)| MemoryFile {
                    scope: scope.to_owned(),
                    text: std::fs::read_to_string(&path).ok(),
                    path: path.display().to_string(),
                })
                .collect(),
            auto_memory: auto.map(|dir| dir.display().to_string()),
        }
    }

    fn memory(&self, root: &Path) -> (Vec<(&'static str, PathBuf)>, Option<PathBuf>) {
        crate::session::session_memory(&self.cwd, root, &self.vars)
    }

    /// Writes `text` to `path`, one of the memory files of the session only, its folder created.
    pub(super) fn save_memory(&self, path: &str, text: &str) -> Result<(), String> {
        let root = self.permissions().project_root();
        let path = Path::new(path);
        let (files, _) = self.memory(&root);
        if !files.iter().any(|(_, known)| known == path) {
            return Err(format!(
                "{} is not a memory file of the session",
                path.display()
            ));
        }
        if belongs_to_another_tool(path) {
            return Err(format!(
                "{} belongs to another tool, which tmrw reads and never writes: keep the \
                 instructions in .tmrw/AGENTS.md or ~/.config/tmrw/AGENTS.md",
                path.display()
            ));
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("{}: {error}", parent.display()))?;
        }
        std::fs::write(path, text).map_err(|error| format!("{}: {error}", path.display()))
    }

    /// Writes `autoMemoryEnabled` in the user's `tmrw.jsonc`, as `/memory` of the terminal does:
    /// the sessions that start next read it. A file of another tool is never written.
    pub(super) fn set_auto_memory(&self, on: bool) -> Result<(), String> {
        let file = tmrw_config::Dirs::from_vars(&self.vars)
            .map_err(|error| error.to_string())?
            .config()
            .join("tmrw.jsonc");
        let text = match std::fs::read_to_string(&file) {
            Ok(text) if !text.trim().is_empty() => text,
            Ok(_) => "{}".to_owned(),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => "{}".to_owned(),
            Err(error) => return Err(format!("{}: {error}", file.display())),
        };
        let mut document = tmrw_config::Document::new(text);
        document
            .set(&["autoMemoryEnabled"], &Value::Bool(on))
            .map_err(|error| error.to_string())?;
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir).map_err(|error| format!("{}: {error}", dir.display()))?;
        }
        std::fs::write(&file, document.text())
            .map_err(|error| format!("{}: {error}", file.display()))
    }

    /// The hooks of the settings files of Claude Code and tmrw, user ones first, by event and
    /// matcher as `/hooks` lists them.
    fn hooks(&self, root: &Path) -> Vec<HookRow> {
        let var = |name: &str| {
            self.vars
                .get(name)
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
        };
        let config_dir =
            var("CLAUDE_CONFIG_DIR").or_else(|| var("HOME").map(|home| home.join(".claude")));
        let tmrw_dir = tmrw_config::Dirs::from_vars(&self.vars)
            .ok()
            .map(|dirs| dirs.config().to_path_buf());
        let found: Vec<SettingsFiles> = tmrw_dir
            .iter()
            .map(|dir| SettingsFiles::read_user_tmrw(dir))
            .chain(config_dir.iter().map(|dir| SettingsFiles::read(root, dir)))
            .collect();
        let mut rows = Vec::new();
        for file in found.iter().flat_map(SettingsFiles::files) {
            let Ok(json) = serde_json::from_str::<Value>(file.json()) else {
                continue;
            };
            let Some(events) = json.get("hooks").and_then(Value::as_object) else {
                continue;
            };
            let source = match file.source() {
                Source::User => "user",
                Source::Project => "project",
                Source::Local => "local",
                Source::Cli => "session",
            };
            for (event, groups) in events {
                for group in groups.as_array().into_iter().flatten() {
                    let matcher = group
                        .get("matcher")
                        .and_then(Value::as_str)
                        .filter(|matcher| !matcher.is_empty())
                        .unwrap_or("*");
                    for hook in group
                        .get("hooks")
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                    {
                        let kind = hook
                            .get("type")
                            .and_then(Value::as_str)
                            .unwrap_or("command");
                        let what = ["command", "url", "prompt"]
                            .iter()
                            .find_map(|key| hook.get(*key).and_then(Value::as_str))
                            .unwrap_or_default();
                        rows.push(HookRow {
                            event: event.clone(),
                            matcher: matcher.to_owned(),
                            handler: format!("{kind}: {what}"),
                            source: source.to_owned(),
                            file: file.path().display().to_string(),
                        });
                    }
                }
            }
        }
        rows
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

/// Whether `path` is a file of Claude Code, Codex or another tool: in their folders, or an
/// instruction file at the root of a project, outside the folders of tmrw.
fn belongs_to_another_tool(path: &Path) -> bool {
    let named = |name: &str| path.components().any(|part| part.as_os_str() == name);
    let tmrw = named(".tmrw")
        || path
            .parent()
            .and_then(Path::file_name)
            .is_some_and(|dir| dir == "tmrw");
    named(".claude")
        || named(".codex")
        || (!tmrw
            && path.file_name().is_some_and(|name| {
                matches!(
                    name.to_str(),
                    Some("CLAUDE.md" | "CLAUDE.local.md" | "AGENTS.md")
                )
            }))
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
    fn memory_lists_the_files_of_the_session_and_writes_only_those_of_tmrw() {
        let (project, _home, folder) = folder();
        std::fs::write(project.path().join("CLAUDE.md"), "Be brief.").unwrap();
        std::fs::create_dir_all(project.path().join(".tmrw")).unwrap();
        std::fs::write(project.path().join(".tmrw/AGENTS.md"), "Be short.").unwrap();
        let memory = folder.settings().memory;
        let own = project.path().join(".tmrw/AGENTS.md").display().to_string();
        let claude = project.path().join("CLAUDE.md").display().to_string();
        let row = memory.iter().find(|file| file.path == own).unwrap();
        assert_eq!(
            (row.scope.as_str(), row.text.as_deref()),
            ("Project", Some("Be short."))
        );
        assert!(memory.iter().any(|file| file.path == claude), "read");
        assert!(
            memory
                .iter()
                .any(|file| file.scope == "User" && file.text.is_none())
        );

        folder.save_memory(&own, "Be terse.").unwrap();
        assert_eq!(std::fs::read_to_string(&own).unwrap(), "Be terse.");
        assert!(folder.save_memory(&claude, "Be terse.").is_err());
        assert_eq!(std::fs::read_to_string(&claude).unwrap(), "Be brief.");
        let elsewhere = project.path().join("notes.md").display().to_string();
        assert!(folder.save_memory(&elsewhere, "x").is_err());
        assert!(!project.path().join("notes.md").exists());
    }

    #[test]
    fn hooks_lists_each_handler_with_its_event_matcher_and_source() {
        let (project, home, folder) = folder();
        std::fs::create_dir(home.path().join(".claude")).unwrap();
        std::fs::write(
            home.path().join(".claude/settings.json"),
            r#"{"hooks":{"Stop":[{"hooks":[{"type":"command","command":"notify"}]}]}}"#,
        )
        .unwrap();
        std::fs::create_dir(project.path().join(".claude")).unwrap();
        std::fs::write(
            project.path().join(".claude/settings.json"),
            r#"{"hooks":{"PreToolUse":[{"matcher":"Bash","hooks":[{"type":"http","url":"http://x"}]}]}}"#,
        )
        .unwrap();
        let hooks = folder.settings().hooks;
        assert_eq!(hooks.len(), 2, "{hooks:?}");
        assert_eq!(
            (
                hooks[0].event.as_str(),
                hooks[0].matcher.as_str(),
                hooks[0].source.as_str()
            ),
            ("Stop", "*", "user")
        );
        assert_eq!(hooks[0].handler, "command: notify");
        assert_eq!(
            (
                hooks[1].event.as_str(),
                hooks[1].matcher.as_str(),
                hooks[1].source.as_str()
            ),
            ("PreToolUse", "Bash", "project")
        );
        assert_eq!(hooks[1].handler, "http: http://x");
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
