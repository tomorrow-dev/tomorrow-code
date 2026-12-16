//! The extensions of the web (`GET /api/extensions?p=`, `SetExtension`): the skills, agents, MCP
//! servers and instruction files the user's sessions load, the user's and one project's, and the
//! switch that turns a skill or a server off as `/skills` and `/mcp disable` do. The skills are
//! also read and written there (`GET /api/skill`, `SaveSkill`), installed (`InstallSkill`, from
//! a marketplace or a git repository) and copied between the user and a project (`MoveSkill`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde_json::Value;
use tmrw_tools::{ExtensionRoots, SkillDef, SkillOverrides, Skills, Visibility, load_agents};
use tmrw_web_types::{
    Extension, ExtensionKind, Extensions, MarketPlugin, McpScope, McpServer, SkillText,
};

use crate::session::{PluginHome, RuleFile};

/// The scope of what the user brings, for every project.
const USER: &str = "user";

/// Where the extensions are read from: the user's folders of tmrw and Claude Code.
pub(super) struct ExtensionsPage {
    /// `~/.config/tmrw`.
    tmrw: PathBuf,
    /// `~/.claude`, or `$CLAUDE_CONFIG_DIR`.
    claude: PathBuf,
    home: Option<PathBuf>,
    env: HashMap<String, String>,
}

impl ExtensionsPage {
    pub(super) fn new(tmrw: PathBuf, claude: PathBuf, home: Option<PathBuf>) -> Self {
        Self {
            tmrw,
            claude,
            home,
            env: std::env::vars().collect(),
        }
    }

    /// The user's folders of agents, commands and skills, the one that wins first.
    fn user_roots(&self) -> Vec<PathBuf> {
        std::iter::once(self.tmrw.clone())
            .chain(self.home.iter().map(|home| home.join(".agents")))
            .chain([self.claude.clone()])
            .collect()
    }

    /// The folder the project's files are read from; the root, which holds none, without one.
    fn root(project: Option<&str>) -> PathBuf {
        PathBuf::from(project.unwrap_or("/"))
    }

    /// Where the sessions of `root` read their skills, the plugins' included.
    fn roots(&self, root: &Path) -> ExtensionRoots {
        ExtensionRoots::new(root, &self.user_roots()).with_plugins(crate::session::plugin_parts(
            root,
            &self.claude,
            &self.tmrw,
        ))
    }

    /// The folder of the skills of `project`, or of the user's without one.
    fn skills_dir(&self, project: Option<&str>) -> PathBuf {
        match project {
            Some(id) => Self::root(Some(id)).join(".tmrw").join("skills"),
            None => self.tmrw.join("skills"),
        }
    }

    /// `user`, `plugin:<name>` or `project`, for the skill `def` of the sessions of `project`.
    fn scope_of(def: &SkillDef, project: Option<&str>) -> String {
        if def.is_plugin() {
            let plugin = def
                .name()
                .split_once(':')
                .map_or(def.name(), |(plugin, _)| plugin);
            return format!("plugin:{plugin}");
        }
        match project {
            Some(id) if def.file().starts_with(Self::root(Some(id))) => id.to_owned(),
            _ => USER.to_owned(),
        }
    }

    /// The skill `name` the sessions of `project` load, and its scope; a user's skill only when
    /// `user` says so, a project's only when it does not, either when `None`.
    fn find(
        &self,
        project: Option<&str>,
        name: &str,
        user: Option<bool>,
    ) -> Option<(SkillDef, String)> {
        Skills::load(&self.roots(&Self::root(project)))
            .iter()
            .filter(|def| def.name() == name && !def.is_bundled() && !def.is_mcp())
            .map(|def| (def.clone(), Self::scope_of(def, project)))
            .find(|(_, scope)| user.is_none_or(|user| (scope == USER) == user))
    }

    /// `GET /api/skill`: the skill `name` of the sessions of `project`, its project's first.
    pub(super) fn skill(&self, project: Option<&str>, name: &str) -> Option<SkillText> {
        let (def, scope) = self
            .find(project, name, Some(false))
            .or_else(|| self.find(project, name, None))?;
        Some(SkillText {
            name: name.to_owned(),
            editable: !def.is_plugin(),
            text: std::fs::read_to_string(def.file()).ok()?,
            scope,
        })
    }

    /// `SaveSkill`: writes the `SKILL.md` of the skill `name` of `project`, or of the user's;
    /// a new skill gets its folder in `.tmrw/skills`, and so does the edit of a skill another tool
    /// keeps: tmrw never writes in the files of another tool, its copy wins.
    pub(super) fn save(&self, project: Option<&str>, name: &str, text: &str) -> Result<(), String> {
        let named = !name.is_empty()
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
            && !name.starts_with('.');
        if !named {
            return Err(format!(
                "{name:?} is not a skill name: letters, digits, - _ ."
            ));
        }
        let file = match self.find(project, name, Some(project.is_none())) {
            Some((def, _)) if def.is_plugin() => {
                return Err(format!(
                    "{name} comes from a plugin, which an update would undo"
                ));
            }
            Some((def, _)) if def.file().starts_with(self.skills_dir(project)) => {
                def.file().to_path_buf()
            }
            _ => self.skills_dir(project).join(name).join("SKILL.md"),
        };
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir).map_err(|error| error.to_string())?;
        }
        std::fs::write(&file, text).map_err(|error| format!("{}: {error}", file.display()))
    }

    /// `InstallSkill`: the skills of `source` installed for `project`, or for the user.
    pub(super) fn install(&self, project: Option<&str>, source: &str) -> Result<String, String> {
        let root = Self::root(project);
        PluginHome::new(&self.tmrw, &root)
            .in_session()
            .install_skills(source, project.is_some(), &self.skills_dir(project))
    }

    /// The plugins the known marketplaces offer.
    pub(super) fn marketplace(&self) -> Vec<MarketPlugin> {
        PluginHome::new(&self.tmrw, Path::new("/"))
            .offered()
            .into_iter()
            .map(|(id, description)| MarketPlugin { id, description })
            .collect()
    }

    /// `MoveSkill`: the skill `name` copied from the user's skills to those of `project`
    /// (`to_project`) or back, its folder whole; `keep: false` removes it where it was.
    pub(super) fn relocate(
        &self,
        project: &str,
        name: &str,
        to_project: bool,
        keep: bool,
    ) -> Result<(), String> {
        let (def, _) = self
            .find(Some(project), name, Some(to_project))
            .ok_or_else(|| format!("{name} is not a skill of that side"))?;
        if def.is_plugin() {
            return Err(format!("{name} comes from a plugin"));
        }
        let to = self.skills_dir(to_project.then_some(project));
        // A skill is the folder of its `SKILL.md`; a command, its own file.
        let skill = def
            .file()
            .file_name()
            .is_some_and(|file| file == "SKILL.md");
        let from = match skill {
            true => def.file().parent().unwrap_or(def.file()).to_path_buf(),
            false => def.file().to_path_buf(),
        };
        let target = to.join(from.file_name().unwrap_or_default());
        if target.exists() {
            return Err(format!("{} already exists", target.display()));
        }
        std::fs::create_dir_all(&to).map_err(|error| error.to_string())?;
        match skill {
            true => crate::session::copy_dir(&from, &target)?,
            false => std::fs::copy(&from, &target)
                .map(drop)
                .map_err(|error| error.to_string())?,
        }
        let own = [self.skills_dir(None), self.skills_dir(Some(project))];
        if !keep && !own.iter().any(|dir| from.starts_with(dir)) {
            return Err(format!(
                "{name} is copied; the original is a file of another tool, which tmrw does not remove"
            ));
        }
        match (keep, skill) {
            (true, _) => Ok(()),
            (false, true) => std::fs::remove_dir_all(&from).map_err(|error| error.to_string()),
            (false, false) => std::fs::remove_file(&from).map_err(|error| error.to_string()),
        }
    }

    /// What the sessions of `project` load, the user's included; only the user's without one.
    pub(super) fn list(&self, project: Option<&str>) -> Extensions {
        let root = Self::root(project);
        let roots = self.roots(&root);
        let scope = |file: Option<&Path>| match (project, file) {
            (Some(id), Some(file)) if file.starts_with(&root) => id.to_owned(),
            _ => USER.to_owned(),
        };
        let item = |kind, name: &str, scope: String, description: &str, enabled| Extension {
            kind,
            name: name.to_owned(),
            scope,
            model: None,
            description: description.to_owned(),
            uses_7d: None,
            tokens_7d: None,
            enabled,
        };
        let overrides = self.overrides(&root);
        let mut items: Vec<Extension> = Skills::load(&roots)
            .iter()
            .filter(|def| !def.is_bundled() && !def.is_mcp())
            .map(|def| {
                item(
                    ExtensionKind::Skill,
                    def.name(),
                    Self::scope_of(def, project),
                    def.description(),
                    overrides.explicit(def) != Some(Visibility::Off),
                )
            })
            .collect();
        items.extend(load_agents(&roots).into_iter().filter_map(|agent| {
            let file = agent.file.as_deref()?;
            Some(Extension {
                model: agent.model.clone(),
                ..item(
                    ExtensionKind::Agent,
                    &agent.name,
                    match agent.name.split_once(':') {
                        Some((plugin, _)) => format!("plugin:{plugin}"),
                        None => scope(Some(file)),
                    },
                    &agent.description,
                    true,
                )
            })
        }));
        let paths = tmrw_mcp::Paths::from_env(root.clone(), &self.env);
        items.extend(
            tmrw_mcp::listed(&paths)
                .into_iter()
                .filter_map(|(name, at, off)| {
                    let scope = match (at, project) {
                        (tmrw_mcp::Scope::User, _) => USER.to_owned(),
                        (tmrw_mcp::Scope::Project | tmrw_mcp::Scope::Local, Some(id)) => {
                            id.to_owned()
                        }
                        _ => return None,
                    };
                    Some(item(ExtensionKind::Mcp, &name, scope, at.describe(), !off))
                }),
        );
        let instructions = std::iter::once((self.claude.join("CLAUDE.md"), USER.to_owned())).chain(
            project.into_iter().flat_map(|id| {
                ["CLAUDE.md", ".claude/CLAUDE.md", "CLAUDE.local.md"]
                    .map(|name| (root.join(name), id.to_owned()))
            }),
        );
        items.extend(
            instructions
                .filter(|(file, _)| file.is_file())
                .map(|(file, scope)| {
                    let name = file
                        .strip_prefix(&root)
                        .or_else(|_| file.strip_prefix(&self.claude))
                        .unwrap_or(&file)
                        .display()
                        .to_string();
                    item(
                        ExtensionKind::Instruction,
                        &name,
                        scope,
                        &file.display().to_string(),
                        true,
                    )
                }),
        );
        Extensions {
            items,
            suggestion: None,
        }
    }

    /// The `skillOverrides` of the settings of `root` and of the user, the most specific first.
    fn overrides(&self, root: &Path) -> SkillOverrides {
        let found =
            tmrw_policy::SettingsFiles::read(root, &self.claude).with_user_tmrw(Some(&self.tmrw));
        let settings: Vec<Value> = found
            .files()
            .iter()
            .rev()
            .filter_map(|file| serde_json::from_str(file.json()).ok())
            .collect();
        SkillOverrides::from_settings(
            settings
                .iter()
                .filter_map(|file| file.get("skillOverrides")),
        )
    }

    /// `SetExtension`: a skill is hidden (`skillOverrides`, `off`) or shown again, in the
    /// project's local settings or the user's; a server is cut or connected again for the project.
    pub(super) fn set(
        &self,
        name: &str,
        project: Option<&str>,
        enabled: bool,
    ) -> Result<(), String> {
        let listed = self.list(project);
        let found = listed
            .items
            .iter()
            .filter(|item| item.name == name)
            .max_by_key(|item| item.scope != USER)
            .ok_or_else(|| format!("{name} is not an extension of these sessions"))?;
        let root = Self::root(project);
        match found.kind {
            ExtensionKind::Skill => {
                let file = match project {
                    Some(_) => RuleFile::local(&root),
                    None => RuleFile::user(&self.tmrw),
                };
                set_override(&file, name, enabled)
            }
            ExtensionKind::Mcp if project.is_some() => {
                let paths = tmrw_mcp::Paths::from_env(root, &self.env);
                tmrw_mcp::set_off(&paths, name, !enabled)
            }
            ExtensionKind::Mcp => Err("a server is turned off for one project".to_owned()),
            ExtensionKind::Plugin => Err(format!(
                "{name} is turned on and off with `tmrw plugin enable` and `tmrw plugin disable`"
            )),
            _ => Err(format!("{name} cannot be turned off")),
        }
    }

    /// `AddMcpServer`: `tmrw mcp add`, or `add-json` for each server of a pasted configuration.
    pub(super) async fn add_mcp(
        &self,
        project: Option<&str>,
        name: String,
        scope: McpScope,
        server: McpServer,
    ) -> Result<String, String> {
        use tmrw_mcp::{Command, Kind, Scope};
        let scope = match (scope, project) {
            (McpScope::User, _) => Scope::User,
            (_, None) => return Err("a server of a project needs the project".to_owned()),
            (McpScope::Local, Some(_)) => Scope::Local,
            (McpScope::Project, Some(_)) => Scope::Project,
        };
        let add = |kind, command_or_url, args, env, headers| Command::Add {
            name: name.clone(),
            command_or_url,
            args,
            scope,
            kind,
            env,
            headers,
        };
        let commands = match server {
            McpServer::Stdio { command, args, env } => {
                vec![add(Kind::Stdio, command, args, env, Vec::new())]
            }
            McpServer::Http { url, headers } => {
                vec![add(Kind::Http, url, Vec::new(), Vec::new(), headers)]
            }
            McpServer::Sse { url, headers } => {
                vec![add(Kind::Sse, url, Vec::new(), Vec::new(), headers)]
            }
            McpServer::Json { json } => match serde_json::from_str::<Value>(&json) {
                Ok(Value::Object(mut block)) if block.contains_key("mcpServers") => {
                    match block.remove("mcpServers") {
                        Some(Value::Object(servers)) if !servers.is_empty() => servers
                            .into_iter()
                            .map(|(name, entry)| Command::AddJson {
                                name,
                                json: entry.to_string(),
                                scope,
                            })
                            .collect(),
                        _ => return Err("mcpServers names no server".to_owned()),
                    }
                }
                _ => vec![Command::AddJson { name, json, scope }],
            },
        };
        let several = commands.len() > 1;
        let mut said = Vec::new();
        for command in commands {
            let named = match &command {
                Command::AddJson { name, .. } => name.clone(),
                _ => String::new(),
            };
            match self.mcp(project, command).await {
                Ok(text) => said.push(text),
                Err(error) if several => return Err(format!("{named}: {error}")),
                Err(error) => return Err(error),
            }
        }
        Ok(said.join("\n"))
    }

    /// `RemoveMcpServer`: `tmrw mcp remove` from the scope the server of `project` is listed in.
    pub(super) async fn remove_mcp(
        &self,
        project: Option<&str>,
        name: String,
    ) -> Result<String, String> {
        let paths = tmrw_mcp::Paths::from_env(Self::root(project), &self.env);
        let scope = tmrw_mcp::listed(&paths)
            .into_iter()
            .find(|(listed, _, _)| *listed == name)
            .map(|(_, scope, _)| scope)
            .filter(|scope| project.is_some() || *scope == tmrw_mcp::Scope::User)
            .ok_or_else(|| format!("No MCP server found with name: {name}"))?;
        self.mcp(
            project,
            tmrw_mcp::Command::Remove {
                name,
                scope: Some(scope),
            },
        )
        .await
    }

    /// Runs a command of `tmrw mcp` in the folder of `project`: what it says, or why it refused.
    async fn mcp(
        &self,
        project: Option<&str>,
        command: tmrw_mcp::Command,
    ) -> Result<String, String> {
        let settings = tmrw_mcp::Settings::new(Self::root(project), self.env.clone());
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = tmrw_mcp::run(command, settings, &mut out, &mut err)
            .await
            .map_err(|error| error.to_string())?;
        match code {
            0 => Ok(String::from_utf8_lossy(&out).trim().to_owned()),
            _ => Err(String::from_utf8_lossy(&err).trim().to_owned()),
        }
    }
}

/// Writes `skillOverrides.<name>` in a file of tmrw: `off` to hide the skill, `on` to show it
/// again, which also wins over a hiding that a file of another tool says.
fn set_override(file: &RuleFile, name: &str, enabled: bool) -> Result<(), String> {
    let visibility = match enabled {
        true => Visibility::On,
        false => Visibility::Off,
    };
    file.set(["skillOverrides", name], Value::from(visibility.name()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_project_skill_is_listed_then_turned_off_and_on() {
        let home = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        let skill = project.path().join(".claude/skills/deploy");
        std::fs::create_dir_all(&skill).unwrap();
        std::fs::write(
            skill.join("SKILL.md"),
            "---\nname: deploy\ndescription: Ships it\n---\nDo it.\n",
        )
        .unwrap();
        std::fs::write(project.path().join("CLAUDE.md"), "Rules.\n").unwrap();
        let page = ExtensionsPage {
            tmrw: home.path().join("tmrw"),
            claude: home.path().join(".claude"),
            home: Some(home.path().to_path_buf()),
            env: HashMap::from([("HOME".to_owned(), home.path().display().to_string())]),
        };
        let id = project.path().display().to_string();

        let listed = page.list(Some(&id));
        let deploy = listed
            .items
            .iter()
            .find(|item| item.name == "deploy")
            .expect("the project's skill is listed");
        assert_eq!(deploy.scope, id);
        assert!(deploy.enabled);
        assert!(
            listed.items.iter().any(|item| {
                item.kind == ExtensionKind::Instruction && item.name == "CLAUDE.md"
            })
        );
        assert!(page.list(None).items.iter().all(|item| item.scope == USER));

        page.set("deploy", Some(&id), false).unwrap();
        let off = page.list(Some(&id));
        assert!(
            !off.items
                .iter()
                .find(|item| item.name == "deploy")
                .unwrap()
                .enabled
        );
        page.set("deploy", Some(&id), true).unwrap();
        let on = page.list(Some(&id));
        assert!(
            on.items
                .iter()
                .find(|item| item.name == "deploy")
                .unwrap()
                .enabled
        );
        assert!(page.set("CLAUDE.md", Some(&id), false).is_err());
        assert!(page.set("nothing", Some(&id), false).is_err());
    }

    fn page(home: &Path) -> ExtensionsPage {
        ExtensionsPage {
            tmrw: home.join("tmrw"),
            claude: home.join(".claude"),
            home: Some(home.to_path_buf()),
            env: HashMap::from([("HOME".to_owned(), home.display().to_string())]),
        }
    }

    const SKILL: &str = "---\nname: review\ndescription: Reviews\n---\nRead the diff.\n";

    #[test]
    fn a_skill_is_made_then_edited_in_its_own_file() {
        let home = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        let page = page(home.path());
        let id = project.path().display().to_string();

        page.save(Some(&id), "review", SKILL).unwrap();
        let file = project.path().join(".tmrw/skills/review/SKILL.md");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), SKILL);
        let read = page.skill(Some(&id), "review").unwrap();
        assert_eq!((read.scope.as_str(), read.editable), (id.as_str(), true));

        let edited = SKILL.replace("Read the diff.", "Read it twice.");
        page.save(Some(&id), "review", &edited).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), edited);

        page.save(None, "review", SKILL).unwrap();
        assert!(home.path().join("tmrw/skills/review/SKILL.md").is_file());
        assert_eq!(page.skill(None, "review").unwrap().scope, USER);

        // A skill another tool keeps is edited in a copy of tmrw, which wins: it is not written.
        let theirs = home.path().join(".claude/skills/other");
        std::fs::create_dir_all(&theirs).unwrap();
        let other = SKILL.replace("review", "other");
        std::fs::write(theirs.join("SKILL.md"), &other).unwrap();
        page.save(None, "other", &other.replace("diff", "tree"))
            .unwrap();
        assert_eq!(
            std::fs::read_to_string(theirs.join("SKILL.md")).unwrap(),
            other
        );
        assert!(home.path().join("tmrw/skills/other/SKILL.md").is_file());

        assert!(page.save(None, "../out", SKILL).is_err());
        assert!(page.save(None, "", SKILL).is_err());
    }

    #[test]
    fn a_skill_is_copied_to_the_project_then_moved_back() {
        let home = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        let page = page(home.path());
        let id = project.path().display().to_string();
        page.save(None, "review", SKILL).unwrap();
        let user = home.path().join("tmrw/skills/review");
        let here = project.path().join(".tmrw/skills/review");

        page.relocate(&id, "review", true, true).unwrap();
        assert!(user.join("SKILL.md").is_file() && here.join("SKILL.md").is_file());
        // The project's copy is there now: copying again would replace it.
        assert!(page.relocate(&id, "review", true, true).is_err());

        std::fs::remove_dir_all(&user).unwrap();
        page.relocate(&id, "review", false, false).unwrap();
        assert!(user.join("SKILL.md").is_file() && !here.exists());
        assert!(page.relocate(&id, "nothing", true, false).is_err());
    }
}
