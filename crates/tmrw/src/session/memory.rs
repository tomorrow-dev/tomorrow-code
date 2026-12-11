//! The settings of Claude Code that decide which instruction files a session reads and where its
//! auto memory lives: `claudeMdExcludes`, `autoMemoryEnabled`, `autoMemoryDirectory` and
//! `CLAUDE_CODE_DISABLE_AUTO_MEMORY`. The files and their order are those of
//! [`tmrw_policy::SettingsFiles`]; this only reads the three keys. An `autoMemoryDirectory` of
//! Claude Code's settings is a folder of Claude Code: tmrw copies its notes in, never writes there.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde_json::Value;
use tmrw_context::{AutoMemory, Instructions, Sources};
use tmrw_policy::{SettingsFiles, Source};

#[derive(Debug, Default)]
pub(super) struct MemorySettings {
    excludes: Vec<String>,
    enabled: Option<bool>,
    dir: Option<String>,
    /// The `autoMemoryDirectory` of Claude Code's settings, read only.
    claude_dir: Option<String>,
}

impl MemorySettings {
    /// Reads the settings of the project `root` and of the user's `config_dir`.
    /// `claudeMdExcludes` adds up across the files; the two others take the most specific file
    /// that sets them, and `autoMemoryDirectory` is not taken from the project's shared settings,
    /// which a cloned repository brings, as Claude Code. Only tmrw's settings choose where the
    /// memory is written.
    pub(super) fn read(
        root: &Path,
        config_dir: Option<&Path>,
        tmrw_dir: Option<&Path>,
        layers: &tmrw_policy::SettingLayers,
    ) -> Self {
        let mut settings = Self::default();
        let Some(config_dir) = config_dir else {
            return settings;
        };
        let found = layers.apply(SettingsFiles::read(root, config_dir).with_user_tmrw(tmrw_dir));
        // From the most specific: the first value found wins.
        for file in found.files().iter().rev() {
            if let Ok(json) = serde_json::from_str::<Value>(file.json()) {
                let path = file.path();
                let claude = path.starts_with(config_dir)
                    || path.parent().and_then(Path::file_name) == Some(".claude".as_ref());
                settings.take(file.source(), claude, &json);
            }
        }
        settings
    }

    fn take(&mut self, source: Source, claude: bool, json: &Value) {
        if let Some(patterns) = json.get("claudeMdExcludes").and_then(Value::as_array) {
            self.excludes
                .extend(patterns.iter().filter_map(Value::as_str).map(str::to_owned));
        }
        if self.enabled.is_none() {
            self.enabled = json.get("autoMemoryEnabled").and_then(Value::as_bool);
        }
        let dir = match claude {
            true => &mut self.claude_dir,
            false => &mut self.dir,
        };
        if dir.is_none() && source != Source::Project {
            *dir = json
                .get("autoMemoryDirectory")
                .and_then(Value::as_str)
                .filter(|dir| !dir.is_empty())
                .map(str::to_owned);
        }
    }

    pub(super) fn excludes(&self) -> &[String] {
        &self.excludes
    }

    /// The auto memory of the session, its folder created, unless it is turned off or the folder
    /// cannot be made: `CLAUDE_CODE_DISABLE_AUTO_MEMORY` set to a true value turns it off, to a
    /// false one turns it on whatever the settings say; else `autoMemoryEnabled`, on by default.
    pub(super) fn auto_memory(
        &self,
        vars: &HashMap<String, String>,
        config_dir: Option<&Path>,
        home: Option<&Path>,
        cwd: &Path,
    ) -> Option<AutoMemory> {
        let forced = vars
            .get("CLAUDE_CODE_DISABLE_AUTO_MEMORY")
            .map(|value| value.trim().to_ascii_lowercase())
            .and_then(|value| match value.as_str() {
                "1" | "true" | "yes" | "on" => Some(false),
                "0" | "false" | "no" | "off" => Some(true),
                _ => None,
            });
        if !forced.or(self.enabled).unwrap_or(true) {
            return None;
        }
        match &self.dir {
            Some(dir) => AutoMemory::open(AutoMemory::named_dir(dir, home)).ok(),
            None => {
                // tmrw keeps the notes in its data folder; the folder Claude Code gave the
                // project, or the one its settings name, is copied in the first time, and never
                // written.
                let data = tmrw_config::Dirs::from_vars(vars).ok()?;
                let legacy = match &self.claude_dir {
                    Some(dir) => Some(AutoMemory::named_dir(dir, home)),
                    None => config_dir.map(|dir| AutoMemory::project_dir(dir, cwd)),
                };
                AutoMemory::open_from(AutoMemory::project_dir(data.data(), cwd), legacy.as_deref())
                    .ok()
            }
        }
    }
}

/// The instruction and memory files a session of `cwd` reads, with the scope Claude Code names
/// each by, the user's and the project's instructions of tmrw (`AGENTS.md` of its folder and of `.tmrw`) first even before they exist; and the folder
/// of its auto memory, unless it is off. What `/memory` of the web lists.
pub fn session_memory(
    cwd: &Path,
    root: &Path,
    vars: &HashMap<String, String>,
) -> (Vec<(&'static str, PathBuf)>, Option<PathBuf>) {
    let var = |name: &str| {
        vars.get(name)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    };
    let home = var("HOME");
    let config_dir =
        var("CLAUDE_CONFIG_DIR").or_else(|| home.as_ref().map(|home| home.join(".claude")));
    let tmrw_dir = tmrw_config::Dirs::from_vars(vars)
        .ok()
        .map(|dirs| dirs.config().to_path_buf());
    // From the least specific, as the session reads them.
    let user_dirs: Vec<PathBuf> = config_dir
        .iter()
        .cloned()
        .chain(home.as_ref().map(|home| home.join(".agents")))
        .chain(tmrw_dir.clone())
        .collect();
    let user_dirs: Vec<&Path> = user_dirs.iter().map(PathBuf::as_path).collect();
    let settings = MemorySettings::read(
        root,
        config_dir.as_deref(),
        tmrw_dir.as_deref(),
        &Default::default(),
    );
    let auto = settings.auto_memory(vars, config_dir.as_deref(), home.as_deref(), cwd);
    let instructions = Instructions::load(&Sources {
        managed: Some(tmrw_context::managed_dir()),
        user_dirs: &user_dirs,
        home: home.as_deref(),
        cwd,
        additional: &[],
        excludes: settings.excludes(),
        memory: auto.as_ref(),
        group: None,
    });
    let mut files: Vec<(&'static str, PathBuf)> = tmrw_dir
        .map(|dir| ("User", dir.join("AGENTS.md")))
        .into_iter()
        .chain([("Project", cwd.join(".tmrw").join("AGENTS.md"))])
        .collect();
    for file in instructions.loaded() {
        if !files.iter().any(|(_, known)| known == file.path) {
            files.push((file.memory_type, file.path.to_path_buf()));
        }
    }
    (files, auto.map(|memory| memory.dir().to_path_buf()))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn write(path: &Path, json: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, json).unwrap();
    }

    #[test]
    fn excludes_add_up_and_the_most_specific_file_sets_the_rest() {
        let tree = tempfile::tempdir().unwrap();
        let (root, user, home) = (
            tree.path().join("repo"),
            tree.path().join("home/.claude"),
            tree.path().join("home"),
        );
        write(
            &root.join(".claude/settings.json"),
            r#"{"claudeMdExcludes": ["/p/**"], "autoMemoryDirectory": "/from/the/repo",
                "autoMemoryEnabled": false}"#,
        );
        write(
            &root.join(".claude/settings.local.json"),
            r#"{"claudeMdExcludes": ["/l/**"]}"#,
        );
        write(
            &user.join("settings.json"),
            r#"{"claudeMdExcludes": ["/u/**"], "autoMemoryDirectory": "~/mem",
                "autoMemoryEnabled": true}"#,
        );

        let settings = MemorySettings::read(&root, Some(&user), None, &Default::default());

        assert_eq!(settings.excludes(), ["/l/**", "/p/**", "/u/**"]);
        let vars = HashMap::new();
        assert_eq!(
            settings.auto_memory(&vars, Some(&user), Some(&home), &root),
            None,
            "the project turned it off"
        );
        let on = HashMap::from([
            ("CLAUDE_CODE_DISABLE_AUTO_MEMORY".into(), "0".into()),
            ("HOME".into(), home.display().to_string()),
            (
                "XDG_DATA_HOME".into(),
                tree.path().join("data").display().to_string(),
            ),
        ]);
        write(&home.join("mem/MEMORY.md"), "- [a](a.md)");
        let memory = settings
            .auto_memory(&on, Some(&user), Some(&home), &root)
            .unwrap();
        assert!(
            memory
                .dir()
                .starts_with(tree.path().join("data/tmrw/projects")),
            "tmrw's folder, not the one Claude Code's settings name"
        );
        assert_eq!(
            fs::read_to_string(memory.dir().join("MEMORY.md")).unwrap(),
            "- [a](a.md)",
            "its notes are copied in"
        );

        write(
            &root.join(".tmrw/tmrw.local.jsonc"),
            r#"{"autoMemoryDirectory": "~/own"}"#,
        );
        let settings = MemorySettings::read(&root, Some(&user), None, &Default::default());
        let memory = settings
            .auto_memory(&on, Some(&user), Some(&home), &root)
            .unwrap();
        assert_eq!(
            memory.dir(),
            home.join("own"),
            "the folder tmrw's settings name"
        );
        assert!(memory.dir().is_dir(), "created");
    }

    #[test]
    fn without_settings_the_memory_is_on_in_the_data_folder_of_tmrw_and_the_old_one_is_copied() {
        let tree = tempfile::tempdir().unwrap();
        let config = tree.path().join(".claude");
        let data = tree.path().join("data");
        let vars = HashMap::from([
            ("XDG_DATA_HOME".to_owned(), data.display().to_string()),
            ("HOME".to_owned(), tree.path().display().to_string()),
        ]);
        let work = tree.path().join("work");
        fs::create_dir_all(&work).unwrap();
        let old = AutoMemory::project_dir(&config, &work);
        write(&old.join("MEMORY.md"), "- [a](a.md)");
        let settings = MemorySettings::read(tree.path(), Some(&config), None, &Default::default());

        let memory = settings
            .auto_memory(&vars, Some(&config), None, &work)
            .unwrap();

        assert!(memory.dir().starts_with(data.join("tmrw/projects")));
        assert_eq!(
            fs::read_to_string(memory.dir().join("MEMORY.md")).unwrap(),
            "- [a](a.md)",
            "the notes of the other tool are copied in"
        );
        write(&memory.dir().join("new.md"), "mine");
        assert!(
            !old.join("new.md").exists(),
            "the old folder is not written"
        );
        let off = HashMap::from([("CLAUDE_CODE_DISABLE_AUTO_MEMORY".into(), "1".into())]);
        assert_eq!(settings.auto_memory(&off, Some(&config), None, &work), None);
    }
}
