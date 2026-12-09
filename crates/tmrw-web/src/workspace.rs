//! What the HTTP API v1 reads of the workspace of the daemon: settings, providers and accounts
//! (no secret), agents, commands, skills, MCP servers, files and git. Everything is read from the
//! crates that own it; the writes of the settings go through the commands the web sends.

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use serde_json::{Value, json};
use tmrw_config::{Dirs, Origin, Schema, Scope, SettingsStore};
use tmrw_mcp::{Control, Status};
use tmrw_provider::{AccountRegistry, LoginAttempt};
use tmrw_tools::{ExtensionRoots, Glob, Grep, Skills, Tool, load_agents};
use tmrw_web_types::{Habits, ImportedAccount, Welcome};
use tokio::process::Command;

/// The aliases of the models, beside the default one.
const ALIASES: [&str; 4] = ["haiku", "sonnet", "opus", "fable"];

/// How long the `statusLine` command has to answer.
const STATUS_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(2);

/// The most a file read, or a diff, returns.
const READ_MAX: usize = 1 << 20;

pub struct Workspace {
    cwd: PathBuf,
    dirs: Dirs,
    user_roots: Vec<PathBuf>,
    mcp: Option<Control>,
    /// The `/login` begun from the web, by account name, until their code comes back.
    logins: Mutex<HashMap<String, LoginAttempt>>,
}

impl Workspace {
    /// `user_roots` are the user's directories of agents, commands and skills, the one that wins
    /// first.
    pub fn new(cwd: PathBuf, dirs: Dirs, user_roots: Vec<PathBuf>) -> Self {
        Self {
            cwd,
            dirs,
            user_roots,
            mcp: None,
            logins: Mutex::default(),
        }
    }

    #[must_use]
    pub fn with_mcp(self, mcp: Control) -> Self {
        Self {
            mcp: Some(mcp),
            ..self
        }
    }

    pub fn config(&self) -> Result<Value, String> {
        let store = SettingsStore::open(Schema::builtin(), &self.cwd, self.dirs.config());
        let groups = store.list(None).map_err(|error| error.to_string())?;
        let settings: Vec<Value> = groups
            .iter()
            .flat_map(|(_, settings)| settings)
            .map(|setting| {
                json!({
                    "key": setting.setting().key(),
                    "value": setting.value(),
                    "resolved": setting.resolved(),
                    "from": setting.decided_by().map(ToString::to_string),
                })
            })
            .collect();
        Ok(Value::Array(settings))
    }

    fn accounts_json(&self) -> Result<Vec<Value>, String> {
        let registry = AccountRegistry::new(self.dirs.accounts_registry())
            .load()
            .map_err(|error| error.to_string())?;
        Ok(registry
            .accounts
            .iter()
            .map(|account| {
                let mut value = serde_json::to_value(account).unwrap_or(Value::Null);
                if let Some(map) = value.as_object_mut() {
                    map.remove("path");
                }
                value
            })
            .collect())
    }

    /// First launch: the account and the habits already on the machine, and the repositories next
    /// to the working directory.
    pub fn welcome(&self) -> Welcome {
        let count = |value: Value| value.as_array().map_or(0, Vec::len) as u32;
        let home = self.user_roots.first().and_then(|root| root.parent());
        let has = |name: &str| home.is_some_and(|home| home.join(name).exists());
        let account = AccountRegistry::new(self.dirs.accounts_registry())
            .load()
            .ok()
            .and_then(|registry| registry.accounts.into_iter().next())
            .map(|account| ImportedAccount {
                name: account.name,
                plan: format!("{:?}", account.method).to_lowercase(),
                path: account.path.display().to_string(),
            });
        let habits = Habits {
            skills: count(self.skills(false)),
            agents: count(self.agents()),
            mcp: count(self.mcp()),
            claude_md: has("CLAUDE.md"),
            rules: has("rules"),
        };
        let mut found: Vec<String> = self
            .cwd
            .parent()
            .and_then(|parent| std::fs::read_dir(parent).ok())
            .into_iter()
            .flatten()
            .flatten()
            .filter(|entry| entry.path().join(".git").exists())
            .filter_map(|entry| entry.file_name().into_string().ok())
            .collect();
        found.sort();
        Welcome {
            account,
            habits: Some(habits),
            found,
        }
    }

    pub fn accounts(&self) -> Result<Value, String> {
        self.accounts_json().map(Value::Array)
    }

    fn logins(&self) -> std::sync::MutexGuard<'_, HashMap<String, LoginAttempt>> {
        self.logins.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `/login <name>`: the URL to open to sign in to the Anthropic account `name`; the code it
    /// shows comes back through [`Self::finish_login`].
    pub fn login(&self, name: &str) -> Result<String, String> {
        if !tmrw_provider::is_valid_name(name) {
            return Err(format!(
                "'{name}' is not an account name: use a-z, 0-9, '-' and '_'"
            ));
        }
        let attempt = LoginAttempt::begin().map_err(|error| error.message)?;
        let url = attempt.url().to_owned();
        self.logins().insert(name.to_owned(), attempt);
        Ok(url)
    }

    /// The code the browser showed for the `/login` of `name`: the account is registered.
    pub async fn finish_login(&self, name: &str, code: &str) -> Result<Value, String> {
        let attempt = self
            .logins()
            .remove(name)
            .ok_or_else(|| format!("no login of '{name}' waits for a code: begin it again"))?;
        let registry = AccountRegistry::new(self.dirs.accounts_registry());
        let account = tmrw_provider::finish_account_login(
            attempt,
            &registry,
            &self.dirs.accounts_dir(),
            name,
            code,
        )
        .await
        .map_err(|error| error.message)?;
        Ok(json!({"name": account.name, "provider": account.provider}))
    }

    /// `/logout <name>`: forgets the account; its tokens go with it if tmrw made them. `false`
    /// when no account has that name.
    pub async fn logout(&self, name: &str) -> Result<bool, String> {
        let registry = AccountRegistry::new(self.dirs.accounts_registry());
        let state = registry.load().map_err(|error| error.message)?;
        let Some(account) = state.accounts.iter().find(|account| account.name == name) else {
            return Ok(false);
        };
        tmrw_provider::logout_account(&registry, &account.provider, name)
            .await
            .map(|_| true)
            .map_err(|error| error.message)
    }

    /// The user's `statusLine` command: tmrw's setting of the user, else that of Claude Code's
    /// `~/.claude/settings.json`. A project's own is left out: the daemon holds no trust of the
    /// folder to run it.
    fn status_command(&self) -> Option<String> {
        let store = SettingsStore::open(Schema::builtin(), &self.cwd, self.dirs.config());
        let own = store.get("statusLine", None).ok().filter(|effective| {
            matches!(effective.origin(), Origin::Scopes(scopes) if scopes.iter().all(|scope| *scope == Scope::User))
        });
        let claude = || {
            let dir = self
                .user_roots
                .iter()
                .find(|root| root.ends_with(".claude"))?;
            let text = std::fs::read_to_string(dir.join("settings.json")).ok()?;
            serde_json::from_str::<Value>(&text)
                .ok()?
                .get("statusLine")
                .cloned()
        };
        let line = own
            .and_then(|effective| effective.value().cloned())
            .or_else(claude)?;
        if line.get("type").and_then(Value::as_str) != Some("command") {
            return None;
        }
        let command = line.get("command")?.as_str()?.trim();
        (!command.is_empty()).then(|| command.to_owned())
    }

    /// The first line the user's `statusLine` command prints, given `session` as JSON in `cwd`,
    /// without its colours; `None` without a command, or when it fails or takes too long.
    pub async fn status_line(&self, session: &Value, cwd: &Path) -> Option<String> {
        use tokio::io::AsyncWriteExt;
        let command = self.status_command()?;
        let mut child = Command::new("sh")
            .arg("-c")
            .arg(&command)
            .current_dir(cwd)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .ok()?;
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(session.to_string().as_bytes()).await;
        }
        let output = tokio::time::timeout(STATUS_TIMEOUT, child.wait_with_output())
            .await
            .ok()?
            .ok()?;
        if !output.status.success() {
            return None;
        }
        let text = String::from_utf8_lossy(&output.stdout);
        let line = strip_ansi(text.lines().next()?);
        (!line.trim().is_empty()).then_some(line)
    }

    pub fn providers(&self) -> Result<Value, String> {
        let registry = AccountRegistry::new(self.dirs.accounts_registry())
            .load()
            .map_err(|error| error.to_string())?;
        let mut names: Vec<&str> = registry
            .accounts
            .iter()
            .map(|a| a.provider.as_str())
            .collect();
        names.sort_unstable();
        names.dedup();
        Ok(Value::Array(
            names
                .into_iter()
                .map(|provider| {
                    json!({
                        "id": provider,
                        "default_account": registry.default.get(provider),
                        "accounts": registry.of(provider).iter().map(|a| &a.name).collect::<Vec<_>>(),
                    })
                })
                .collect(),
        ))
    }

    pub fn models(&self) -> Value {
        let default = tmrw_config::default_model();
        let mut models = vec![json!({"id": default, "default": true})];
        models.extend(ALIASES.map(|alias| json!({"id": alias, "default": false})));
        Value::Array(models)
    }

    fn roots(&self) -> ExtensionRoots {
        ExtensionRoots::new(&self.cwd, &self.user_roots)
    }

    pub fn agents(&self) -> Value {
        Value::Array(
            load_agents(&self.roots())
                .into_iter()
                .map(|agent| {
                    json!({
                        "name": agent.name,
                        "description": agent.description,
                        "model": agent.model,
                        "tools": agent.tools,
                        "file": agent.file,
                    })
                })
                .collect(),
        )
    }

    /// The skills, or with `commands` the commands: the skills and commands the user may invoke.
    pub fn skills(&self, commands: bool) -> Value {
        let skills = Skills::load(&self.roots());
        let names = skills.skill_names();
        let invocable = skills.command_names();
        Value::Array(
            skills
                .iter()
                .filter(|def| invocable.iter().any(|name| name == def.name()))
                .filter(|def| commands != names.iter().any(|name| name == def.name()))
                .map(|def| {
                    json!({
                        "name": def.name(),
                        "description": def.description(),
                        "bundled": def.is_bundled(),
                        "file": def.file(),
                    })
                })
                .collect(),
        )
    }

    /// The resources and templates the `@` menu offers, `server:uri` with their names, from the
    /// servers the daemon keeps.
    pub async fn resources(&self) -> Value {
        let Some(mcp) = &self.mcp else {
            return Value::Array(Vec::new());
        };
        let mut listed = mcp.mentionable_resources().await;
        listed.extend(mcp.mentionable_templates().await);
        Value::Array(
            listed
                .into_iter()
                .map(|(label, name)| json!({ "label": label, "name": name }))
                .collect(),
        )
    }

    /// The resource `uri` of `server`, or why it cannot be read; `None` when no server has that name.
    pub async fn resource(&self, server: &str, uri: &str) -> Option<Result<String, String>> {
        self.mcp.as_ref()?.read_resource(server, uri).await
    }

    pub fn mcp(&self) -> Value {
        Value::Array(
            self.mcp
                .iter()
                .flat_map(Control::servers)
                .map(|server| {
                    let mut entry = json!({
                        "name": server.name,
                        "scope": format!("{:?}", server.scope).to_lowercase(),
                        "status": server.status.name(),
                    });
                    match server.status {
                        Status::Reconnecting { attempt, next_in } => {
                            entry["restarting"] = json!({
                                "attempt": attempt,
                                "next_in_s": next_in.map(|wait| wait.as_secs()),
                            });
                        }
                        Status::Failed(why) => entry["error"] = json!(why),
                        _ => {}
                    }
                    entry
                })
                .collect(),
        )
    }

    /// Connects a server, enabled again if it was cut, or restarts it now if it was not;
    /// `None` for an undeclared server.
    pub async fn connect(&self, name: &str) -> Result<Option<Value>, String> {
        let Some(mcp) = &self.mcp else {
            return Ok(None);
        };
        let status = match mcp.status(name) {
            None => None,
            Some(Status::Disabled) => mcp.enable(name).await?,
            Some(_) => mcp.reconnect(name).await,
        };
        Ok(status.map(|status| json!({"name": name, "status": status.name()})))
    }

    /// Cuts a server; `false` for an undeclared server.
    pub fn disconnect(&self, name: &str) -> Result<bool, String> {
        self.mcp.as_ref().map_or(Ok(false), |mcp| mcp.disable(name))
    }

    pub async fn find_files(&self, pattern: &str) -> Result<String, String> {
        Glob::new(self.cwd.clone())
            .call(json!({"pattern": pattern}))
            .await
    }

    pub async fn find_text(&self, pattern: &str) -> Result<String, String> {
        Grep::new(self.cwd.clone())
            .call(json!({"pattern": pattern, "output_mode": "content", "-n": true}))
            .await
    }

    /// A file of the project, cut at 1 MiB.
    pub async fn read(&self, path: &str) -> Result<String, String> {
        let relative = Path::new(path);
        if relative
            .components()
            .any(|part| !matches!(part, Component::Normal(_)))
        {
            return Err(format!("not a path inside the project: {path}"));
        }
        let bytes = tokio::fs::read(self.cwd.join(relative))
            .await
            .map_err(|error| error.to_string())?;
        let text = String::from_utf8_lossy(&bytes[..bytes.len().min(READ_MAX)]);
        Ok(text.into_owned())
    }

    /// `git status` of the project: the branch and the changed files.
    pub async fn status(&self) -> Result<Value, String> {
        let out = self.git(&["status", "--porcelain=v1", "--branch"]).await?;
        let mut lines = out.lines();
        let branch = lines
            .next()
            .and_then(|line| line.strip_prefix("## "))
            .unwrap_or_default()
            .to_owned();
        let files: Vec<Value> = lines
            .filter(|line| line.len() > 3)
            .map(|line| json!({"status": line[..2].trim(), "path": &line[3..]}))
            .collect();
        Ok(json!({"branch": branch, "files": files}))
    }

    /// The diff of the working tree against `HEAD`, cut at 1 MiB.
    pub async fn diff(&self) -> Result<String, String> {
        let mut diff = self.git(&["diff", "HEAD"]).await?;
        let mut end = READ_MAX.min(diff.len());
        while !diff.is_char_boundary(end) {
            end -= 1;
        }
        diff.truncate(end);
        Ok(diff)
    }

    async fn git(&self, args: &[&str]) -> Result<String, String> {
        let output = Command::new("git")
            .args(args)
            .current_dir(&self.cwd)
            .output()
            .await
            .map_err(|error| error.to_string())?;
        if output.status.success() {
            Ok(String::from_utf8_lossy(&output.stdout).into_owned())
        } else {
            Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
        }
    }
}

/// `text` without its ANSI escapes (colours, styles).
fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        if ch == '\u{1b}' {
            if chars.next() == Some('[') {
                for next in chars.by_ref() {
                    if next.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
        } else {
            out.push(ch);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn workspace(home: &Path) -> Workspace {
        let vars = HashMap::from([("HOME".to_owned(), home.display().to_string())]);
        Workspace::new(
            home.to_path_buf(),
            Dirs::from_vars(&vars).unwrap(),
            Vec::new(),
        )
    }

    #[tokio::test]
    async fn a_web_login_gives_its_url_and_waits_for_the_code_of_its_own_name() {
        let home = tempfile::tempdir().unwrap();
        let workspace = workspace(home.path());

        assert!(workspace.login("Not A Name").is_err());
        let url = workspace.login("web").unwrap();
        assert!(url.contains("state="), "{url}");
        let other = workspace.finish_login("other", "code#x").await;
        assert!(other.unwrap_err().contains("no login of 'other'"));
    }

    #[tokio::test]
    async fn the_status_line_is_the_first_line_of_the_users_command_without_its_colours() {
        let home = tempfile::tempdir().unwrap();
        let claude = home.path().join(".claude");
        std::fs::create_dir_all(&claude).unwrap();
        let vars = HashMap::from([("HOME".to_owned(), home.path().display().to_string())]);
        let workspace = Workspace::new(
            home.path().to_path_buf(),
            Dirs::from_vars(&vars).unwrap(),
            vec![claude.clone()],
        );
        let session = json!({"session_id": "abc"});
        assert_eq!(workspace.status_line(&session, home.path()).await, None);

        let command = r#"id=$(sed -n 's/.*"session_id":"\([^"]*\)".*/\1/p'); printf '\033[31m%s\033[0m ok\nmore' "$id""#;
        let settings = json!({"statusLine": {"type": "command", "command": command}});
        std::fs::write(claude.join("settings.json"), settings.to_string()).unwrap();
        assert_eq!(
            workspace
                .status_line(&session, home.path())
                .await
                .as_deref(),
            Some("abc ok")
        );
    }

    #[tokio::test]
    async fn logging_out_of_an_unknown_account_says_so() {
        let home = tempfile::tempdir().unwrap();
        assert_eq!(workspace(home.path()).logout("ghost").await, Ok(false));
    }
}
