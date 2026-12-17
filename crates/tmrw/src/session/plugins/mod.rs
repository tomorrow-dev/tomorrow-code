//! The Claude Code plugins of a session: those of `--plugin-dir`, then the enabled ones that
//! Claude Code installed (`enabledPlugins` of the settings, `~/.claude/plugins`). Each brings its
//! skills, commands and agents (`plugin:name`), its hooks, its MCP servers
//! (`plugin:<plugin>:<server>`), its language servers (named the same way) and its `bin` folder, which Bash adds to `PATH`. Its manifest may
//! hold other fields, `tomorrow.*` among them (spec 3): they are not read here, and say nothing.
//! (`tomorrow.method` is read by [`Plugins::method`] for the engine of the daemon.)

mod archive;
mod catalog;
mod choices;
mod command_source;
mod components;
mod manage;
mod ordered;
mod range;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};
use tmrw_hooks::Plugin;
use tmrw_policy::{SettingsFiles, Source};
use tmrw_tools::PluginParts;

pub(crate) use archive::PluginArchive;
pub use choices::PluginChoices;
pub use manage::PluginHome;
pub(crate) use manage::copy_dir;

use crate::trust::{FolderTrust, Kind};

/// Where the plugins of a session are looked for.
pub struct PluginSources<'a> {
    /// `~/.claude`, or `$CLAUDE_CONFIG_DIR`: read, never written.
    pub config_dir: Option<&'a Path>,
    /// `~/.config/tmrw`, where `tmrw plugin` installs plugins and whose settings enable them.
    pub tmrw_dir: Option<&'a Path>,
    /// The machine's managed policy folder ([`tmrw_context::managed_dir`]); `None` reads none.
    pub managed: Option<&'a Path>,
    /// The project root: its own installs win over the user's.
    pub root: &'a Path,
    /// What a relative `--plugin-dir` is relative to.
    pub cwd: &'a Path,
    /// `--plugin-dir`, and the folders of the archives `--plugin-url` fetched.
    pub dirs: &'a [PathBuf],
    /// The levels `--setting-sources` reads, and `--settings`.
    pub layers: &'a tmrw_policy::SettingLayers,
}

/// The plugins a session loads, in order: those of `--plugin-dir` first.
#[derive(Debug, Default)]
pub struct Plugins {
    loaded: Vec<LoadedPlugin>,
    /// The plugins that did not load: the `plugin_errors` of the `system/init` line.
    errors: Vec<PluginError>,
}

/// A plugin that did not load, as the `plugin_errors` of Claude Code's `system/init` line give
/// it: its source (`name@marketplace`, or `inline[N]` for a `--plugin-dir` entry that did not
/// load at all, with its `path`), the kind of error and its message.
#[derive(Debug, Clone)]
pub struct PluginError {
    plugin: String,
    kind: &'static str,
    message: String,
    path: Option<PathBuf>,
}

impl PluginError {
    fn new(plugin: &str, kind: &'static str, message: String) -> Self {
        Self {
            plugin: plugin.to_owned(),
            kind,
            message,
            path: None,
        }
    }

    /// The `--plugin-dir` entry that did not load, resolved against the working directory.
    fn at(mut self, path: &Path) -> Self {
        self.path = Some(path.to_path_buf());
        self
    }

    fn describe(&self) -> Value {
        let mut line = json!({
            "plugin": self.plugin,
            "type": self.kind,
            "message": self.message,
        });
        if let Some(path) = &self.path {
            line["path"] = path.display().to_string().into();
        }
        line
    }
}

impl Plugins {
    /// The plugins of `--plugin-dir`, then the enabled ones installed: those the user's settings
    /// enable, and those of the project's files as far as `trust` lets them (in `-p`, all). A plugin of `--plugin-dir` replaces an
    /// installed one of its name. Their data folder is made.
    pub fn load(
        sources: &PluginSources<'_>,
        trust: &FolderTrust,
        warnings: &mut Vec<String>,
    ) -> Self {
        // What `tmrw plugin` installs is kept in the folder of tmrw, and so are the data of every
        // plugin; what Claude Code installed is read where it is, never written.
        let own_dir = sources.tmrw_dir.map(|dir| dir.join("plugins"));
        let data = own_dir.clone().unwrap_or_else(|| {
            sources.config_dir.map_or_else(
                || std::env::temp_dir().join("tmrw-plugins"),
                |dir| dir.join("plugins"),
            )
        });
        let data = data.join("data");
        let mut errors = Vec::new();
        let mut loaded = catalog::inline(sources.dirs, sources.cwd, &data, warnings, &mut errors);
        if sources.config_dir.is_some() || sources.tmrw_dir.is_some() {
            let mut taken = loaded
                .iter()
                .map(|plugin| plugin.name().to_owned())
                .collect::<HashSet<_>>();
            let choices = Self::choices(sources, trust, warnings);
            if let Some(own) = &own_dir {
                let installed = catalog::Installed::new(own, &data, sources.root).lenient();
                let found = installed.load(&choices, &taken, warnings, &mut errors);
                taken.extend(found.iter().map(|plugin| plugin.name().to_owned()));
                loaded.extend(found);
            }
            if let Some(config_dir) = sources.config_dir {
                let installed =
                    catalog::Installed::new(&config_dir.join("plugins"), &data, sources.root);
                loaded.extend(installed.load(&choices, &taken, warnings, &mut errors));
            }
        }
        for plugin in &loaded {
            let data = plugin.hooks_plugin().data();
            if let Err(error) = std::fs::create_dir_all(data) {
                warnings.push(format!(
                    "plugin {}: its data folder {} cannot be made: {error}",
                    plugin.id(),
                    data.display()
                ));
            }
        }
        Self { loaded, errors }
    }

    /// The plugin choices of the settings files, the least specific first, as far as the folder
    /// is trusted; a file whose plugins wait for the folder's trust is named in a warning.
    fn choices(
        sources: &PluginSources<'_>,
        trust: &FolderTrust,
        warnings: &mut Vec<String>,
    ) -> PluginChoices {
        let mut found = Vec::new();
        if let Some(config_dir) = sources.config_dir {
            let mut files = sources
                .layers
                .apply(SettingsFiles::read(sources.root, config_dir));
            let held = trust
                .sift(&mut files, &[Kind::Plugin])
                .iter()
                .map(|file| file.display().to_string())
                .collect::<Vec<_>>();
            if !held.is_empty() {
                warnings.push(format!(
                    "the plugins that {} enable are not loaded: this folder is not trusted",
                    held.join(", ")
                ));
            }
            found.push(files);
        }
        if let Some(tmrw_dir) = sources.tmrw_dir {
            found.push(
                sources
                    .layers
                    .apply_user(SettingsFiles::read_user_tmrw(tmrw_dir)),
            );
        }
        let mut files = found
            .iter()
            .flat_map(SettingsFiles::files)
            .collect::<Vec<_>>();
        files.sort_by_key(|file| match file.source() {
            Source::User => 0,
            Source::Project => 1,
            Source::Local | Source::Cli => 2,
        });
        let mut choices = PluginChoices::default();
        for file in files {
            choices.add(file.json());
        }
        // The machine's administrator imposes plugins: the most specific level.
        if let Some(managed) = sources
            .managed
            .and_then(|dir| std::fs::read_to_string(dir.join("managed-settings.json")).ok())
        {
            choices.add(&managed);
        }
        choices
    }

    /// Their skills, commands and agents.
    pub fn parts(&self, warnings: &mut Vec<String>) -> Vec<PluginParts> {
        self.loaded
            .iter()
            .map(|plugin| PluginParts::new(plugin.name(), plugin.vars(), plugin.folders(warnings)))
            .collect()
    }

    /// Those that have hooks, each with the content of its hooks files.
    pub fn hooks(&self, warnings: &mut Vec<String>) -> Vec<(Plugin, Vec<Value>)> {
        self.loaded
            .iter()
            .map(|plugin| (plugin.hooks_plugin().clone(), plugin.hook_files(warnings)))
            .filter(|(_, files)| !files.is_empty())
            .collect()
    }

    /// Their MCP servers, named `plugin:<plugin>:<server>`.
    pub fn mcp_servers(&self, warnings: &mut Vec<String>) -> Map<String, Value> {
        self.loaded
            .iter()
            .flat_map(|plugin| plugin.mcp_servers(warnings))
            .collect()
    }

    /// Their language servers, named `plugin:<plugin>:<server>`, in the order of the plugins
    /// (those of one plugin by name);
    /// `env` holds the variables their entries may name, `project` is `CLAUDE_PROJECT_DIR`.
    pub fn lsp_servers(
        &self,
        env: &HashMap<String, String>,
        project: &Path,
        warnings: &mut Vec<String>,
    ) -> Vec<(String, tmrw_tools::LspServerConfig)> {
        self.loaded
            .iter()
            .flat_map(|plugin| plugin.lsp_servers(env, project, warnings))
            .collect()
    }

    /// The places of their output styles.
    pub fn output_styles(&self) -> Vec<tmrw_context::PluginStyles> {
        self.loaded
            .iter()
            .filter_map(LoadedPlugin::output_styles)
            .collect()
    }

    /// Their `bin` folders, which Bash adds to `PATH`.
    pub fn bin_dirs(&self) -> Vec<PathBuf> {
        self.loaded
            .iter()
            .map(|plugin| plugin.root().join("bin"))
            .filter(|dir| dir.is_dir())
            .collect()
    }

    /// The method the first plugin that brings one replaces the built-in method with
    /// (`tomorrow.method`); the built-in method when none does.
    pub fn method(&self, warnings: &mut Vec<String>) -> tmrw_core::Method {
        self.loaded
            .iter()
            .find_map(|plugin| {
                tmrw_core::Method::from_manifest(plugin.name(), &plugin.manifest, warnings)
                    .map(|method| method.at(plugin.root()))
            })
            .unwrap_or_default()
    }

    /// The manifest version of the loaded plugin named `name`.
    fn version_of(&self, name: &str) -> Option<String> {
        let plugin = self.loaded.iter().find(|plugin| plugin.name() == name)?;
        Some(
            plugin.manifest["version"]
                .as_str()
                .unwrap_or_default()
                .to_owned(),
        )
    }

    /// The first installed hub that proves interfaces with screenshots ([`tmrw_core::Hub`]): the
    /// skill of the visual quality of an item, found by what it does, never by its name.
    pub fn ui_hub(&self, warnings: &mut Vec<String>) -> Option<tmrw_core::Hub> {
        self.loaded.iter().find_map(|plugin| {
            plugin
                .folders(warnings)
                .skills
                .iter()
                .flat_map(|folder| {
                    std::fs::read_dir(folder)
                        .into_iter()
                        .flatten()
                        .flatten()
                        .map(|entry| entry.path())
                        .chain(std::iter::once(folder.clone()))
                })
                .filter_map(|dir| tmrw_core::Hub::open(plugin.name(), &dir))
                .find(tmrw_core::Hub::proves_interfaces)
        })
    }

    /// The proofs and boundary commands of the first plugin that brings some (`tomorrow.proofs`,
    /// `tomorrow.boundary`).
    pub fn mechanics(&self, warnings: &mut Vec<String>) -> tmrw_core::Mechanics {
        tmrw_core::Mechanics::first(self.loaded.iter().map(|plugin| {
            tmrw_core::Mechanics::from_manifest(plugin.name(), &plugin.manifest, warnings)
        }))
    }

    /// The `plugins` of the `system/init` line: name, folder, `name@marketplace`, version.
    pub fn describe(&self) -> Vec<Value> {
        self.loaded.iter().map(LoadedPlugin::describe).collect()
    }

    /// The plugins Claude Code installed that the session loads, read in place, as `plugin list`
    /// shows them.
    pub(crate) fn from_claude_code(
        vars: &HashMap<String, String>,
        root: &Path,
    ) -> Vec<ClaudeCodePlugin> {
        enabled(vars, root, &mut Vec::new())
            .loaded
            .iter()
            .filter_map(|plugin| {
                let (scope, installed) = plugin.install.as_ref()?;
                let version = plugin.manifest["version"]
                    .as_str()
                    .map(str::to_owned)
                    .or_else(|| installed.clone());
                Some(ClaudeCodePlugin {
                    id: plugin.id().to_owned(),
                    version,
                    scope: scope.clone(),
                    root: plugin.root().to_path_buf(),
                })
            })
            .collect()
    }

    /// The `plugin_errors` of the `system/init` line: the plugins that did not load.
    pub fn errors(&self) -> Vec<Value> {
        self.errors.iter().map(PluginError::describe).collect()
    }
}

/// The method and mechanics of the plugins the user has enabled, and their hub of interfaces, for
/// the engine of the daemon, which has no session of its own. Warnings go to `warn`.
pub(crate) fn method_of(
    vars: &HashMap<String, String>,
    root: &Path,
    warn: &mut Vec<String>,
) -> (
    tmrw_core::Method,
    tmrw_core::Mechanics,
    Option<tmrw_core::Hub>,
) {
    let plugins = enabled(vars, root, warn);
    (
        plugins.method(warn),
        plugins.mechanics(warn),
        plugins.ui_hub(warn),
    )
}

/// The hub of interfaces of the plugins the user has enabled for the project at `root`, for
/// `tmrw doctor`.
pub(crate) fn ui_hub_of(
    vars: &HashMap<String, String>,
    root: &Path,
    warn: &mut Vec<String>,
) -> Option<tmrw_core::Hub> {
    enabled(vars, root, warn).ui_hub(warn)
}

/// The version of the manifest of the plugin `plugin` the user has enabled for the project at
/// `root` (empty when it declares none); `None` when it is not enabled.
pub(crate) fn installed_version_of(
    vars: &HashMap<String, String>,
    root: &Path,
    plugin: &str,
) -> Option<String> {
    enabled(vars, root, &mut Vec::new()).version_of(plugin)
}

/// The plugins the user has enabled for the project at `root`, outside a session.
fn enabled(vars: &HashMap<String, String>, root: &Path, warn: &mut Vec<String>) -> Plugins {
    let config_dir = vars
        .get("CLAUDE_CONFIG_DIR")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            vars.get("HOME")
                .filter(|home| !home.is_empty())
                .map(|home| PathBuf::from(home).join(".claude"))
        });
    let layers = tmrw_policy::SettingLayers::default();
    let tmrw_dir = tmrw_config::Dirs::from_vars(vars)
        .ok()
        .map(|dirs| dirs.config().to_path_buf());
    Plugins::load(
        &PluginSources {
            config_dir: config_dir.as_deref(),
            tmrw_dir: tmrw_dir.as_deref(),
            managed: Some(tmrw_context::managed_dir()),
            root,
            cwd: root,
            dirs: &[],
            layers: &layers,
        },
        &FolderTrust::default(),
        warn,
    )
}

/// A plugin of Claude Code the session loads: its id, version, install scope and folder.
pub(crate) struct ClaudeCodePlugin {
    pub(crate) id: String,
    pub(crate) version: Option<String>,
    pub(crate) scope: String,
    pub(crate) root: PathBuf,
}

/// A plugin the session loads: where it is, its data folder, and its manifest.
#[derive(Debug)]
struct LoadedPlugin {
    /// Its id, root and data folder, as its hooks know them.
    plugin: Plugin,
    /// The name its definitions are prefixed with: the id before `@`.
    name: String,
    /// `.claude-plugin/plugin.json`, or `null` when it has none.
    manifest: Value,
    /// The scope and version of the install Claude Code recorded and the session retained.
    install: Option<(String, Option<String>)>,
}

impl LoadedPlugin {
    /// The plugin `id` at `root`, its data in `data_dir`; `None`, with a warning, when its
    /// manifest cannot be read or its root is not an absolute folder.
    fn open(
        id: &str,
        root: &Path,
        data_dir: &Path,
        warnings: &mut Vec<String>,
        errors: &mut Vec<PluginError>,
    ) -> Option<Self> {
        if !root.is_dir() {
            warnings.push(format!(
                "plugin {id}: its folder {} is missing",
                root.display()
            ));
            let message = format!("Path not found: {}", root.display());
            errors.push(PluginError::new(id, "path-not-found", message));
            return None;
        }
        let manifest = match read_json(&root.join(".claude-plugin/plugin.json")) {
            Ok(manifest) => manifest.unwrap_or_default(),
            Err(error) => {
                warnings.push(format!("plugin {id}: {error}"));
                let message = format!("Manifest parse error: {error}");
                errors.push(PluginError::new(id, "manifest-parse-error", message));
                return None;
            }
        };
        if let Some(reason) = range::engine_failure(&manifest) {
            warnings.push(format!("plugin {id}: {reason}"));
            errors.push(PluginError::new(id, "generic-error", reason));
            return None;
        }
        let plugin = match Plugin::new(id, root, &data_dir.join(data_folder(id))) {
            Ok(plugin) => plugin,
            Err(error) => {
                warnings.push(format!("plugin {id}: {error}"));
                errors.push(PluginError::new(id, "generic-error", error.to_string()));
                return None;
            }
        };
        Some(Self {
            name: id.split('@').next().unwrap_or(id).to_owned(),
            plugin,
            manifest,
            install: None,
        })
    }

    fn id(&self) -> &str {
        self.plugin.id()
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn root(&self) -> &Path {
        self.plugin.root()
    }

    fn hooks_plugin(&self) -> &Plugin {
        &self.plugin
    }

    fn describe(&self) -> Value {
        let mut line = json!({
            "name": self.name,
            "path": self.root().display().to_string(),
            "source": self.id(),
        });
        if let Some(version) = self.manifest["version"].as_str() {
            line["version"] = version.into();
        }
        line
    }
}

/// The folder of the data of the plugin `id`: `name@marketplace` keeps it in `name-marketplace`.
fn data_folder(id: &str) -> String {
    id.chars()
        .map(
            |c| match c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                true => c,
                false => '-',
            },
        )
        .collect()
}

/// The JSON of the file at `path`; `None` when there is no such file.
fn read_json(path: &Path) -> Result<Option<Value>, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("{} cannot be read: {error}", path.display())),
    };
    serde_json::from_str(&text)
        .map(Some)
        .map_err(|error| format!("{} is not valid JSON: {error}", path.display()))
}

#[cfg(test)]
mod tests;
