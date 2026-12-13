use std::path::{Path, PathBuf};

use serde_json::Value;

/// Where a new worktree starts from (`worktree.baseRef`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum BaseRef {
    /// The default branch of `origin` when the repository has one, else `HEAD`.
    #[default]
    Fresh,
    /// The local `HEAD`.
    Head,
}

/// The `worktree` settings, each field from the nearest settings file that sets it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorktreeSettings {
    pub base_ref: BaseRef,
    /// `worktree.sparsePaths`: the directories a sparse checkout keeps.
    pub sparse_paths: Vec<String>,
    /// `worktree.symlinkDirectories`: directories of the main checkout linked into each worktree
    /// instead of duplicated (`node_modules`, caches).
    pub symlink_directories: Vec<String>,
    /// `worktree.pool`: places of the warm pool; `None` is `auto`, which the engine sizes.
    pub pool: Option<usize>,
    /// `worktree.poolDiskGb`: ignored files of the free places are purged above it.
    pub pool_disk_gb: u64,
    /// `worktree.tomorrowSource`: isolated subagents get a Tomorrow Source workspace where the
    /// machine supports it (ADR 0021). Off by default until the user's sandbox settings reach the workspace.
    pub tomorrow_source: bool,
}

impl Default for WorktreeSettings {
    fn default() -> Self {
        Self {
            base_ref: BaseRef::Fresh,
            sparse_paths: Vec::new(),
            symlink_directories: Vec::new(),
            pool: None,
            pool_disk_gb: 20,
            tomorrow_source: false,
        }
    }
}

impl WorktreeSettings {
    /// From the settings files of `project` and `home`: those of tmrw first (the personal file
    /// of the project, its shared file), then those Claude Code reads, read only (the local file
    /// of the project, its shared file, then the user's).
    pub fn load(project: &Path, home: Option<&Path>) -> Self {
        let mut files: Vec<PathBuf> = vec![
            project.join(".tmrw/tmrw.local.jsonc"),
            project.join(".tmrw/tmrw.jsonc"),
            project.join(".claude/settings.local.json"),
            project.join(".claude/settings.json"),
        ];
        files.extend(home.map(|home| home.join(".claude/settings.json")));
        let sections = files
            .iter()
            .filter_map(|file| std::fs::read_to_string(file).ok())
            .filter_map(|text| {
                serde_json::from_str::<Value>(&tmrw_config::jsonc_to_json(&text)).ok()
            })
            .map(|mut value| value["worktree"].take());
        Self::from_sections(sections)
    }

    fn from_sections(sections: impl Iterator<Item = Value>) -> Self {
        let mut settings = Self::default();
        let (mut base, mut sparse, mut pool, mut disk) = (false, false, false, false);
        let (mut links, mut tsrc) = (false, false);
        for section in sections {
            if !base && let Some(name) = section["baseRef"].as_str() {
                base = true;
                settings.base_ref = if name == "head" {
                    BaseRef::Head
                } else {
                    BaseRef::Fresh
                };
            }
            if !sparse && let Some(paths) = section["sparsePaths"].as_array() {
                sparse = true;
                settings.sparse_paths = paths
                    .iter()
                    .filter_map(|path| path.as_str().map(str::to_owned))
                    .collect();
            }
            if !links && let Some(dirs) = section["symlinkDirectories"].as_array() {
                links = true;
                settings.symlink_directories = dirs
                    .iter()
                    .filter_map(|dir| dir.as_str().map(str::to_owned))
                    .collect();
            }
            if !pool && let Some(size) = section["pool"].as_u64() {
                pool = true;
                settings.pool = usize::try_from(size).ok();
            }
            if !disk && let Some(gb) = section["poolDiskGb"].as_u64() {
                disk = true;
                settings.pool_disk_gb = gb;
            }
            if !tsrc && let Some(on) = section["tomorrowSource"].as_bool() {
                tsrc = true;
                settings.tomorrow_source = on;
            }
        }
        settings
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn the_nearest_file_that_sets_a_field_wins() {
        let settings = WorktreeSettings::from_sections(
            [
                json!({"baseRef": "head"}),
                json!({"baseRef": "fresh", "sparsePaths": ["src"], "pool": 3}),
            ]
            .into_iter(),
        );
        assert_eq!(settings.base_ref, BaseRef::Head);
        assert_eq!(settings.sparse_paths, ["src"]);
        assert_eq!(settings.pool, Some(3));
        assert_eq!(settings.pool_disk_gb, 20);
        assert!(!settings.tomorrow_source);
    }

    #[test]
    fn the_files_of_tmrw_win_over_those_of_the_other_tool_which_stay_as_they_are() {
        let project = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(project.path().join(".tmrw")).unwrap();
        std::fs::create_dir_all(project.path().join(".claude")).unwrap();
        let theirs = r#"{"worktree": {"baseRef": "head", "pool": 2}}"#;
        std::fs::write(project.path().join(".claude/settings.json"), theirs).unwrap();
        std::fs::write(
            project.path().join(".tmrw/tmrw.jsonc"),
            "{ // mine\n \"worktree\": {\"baseRef\": \"fresh\"} }",
        )
        .unwrap();
        let settings = WorktreeSettings::load(project.path(), None);
        assert_eq!(settings.base_ref, BaseRef::Fresh);
        assert_eq!(
            settings.pool,
            Some(2),
            "what tmrw leaves open is read from the other"
        );
        assert_eq!(
            std::fs::read_to_string(project.path().join(".claude/settings.json")).unwrap(),
            theirs
        );
    }
}
