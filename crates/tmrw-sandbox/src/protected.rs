//! What a command must not change even inside a writable root.

use std::path::{Path, PathBuf};

use crate::repository::Repository;
use crate::scope::{NotAbsolute, absolute, absolute_all};

/// Files and directories of the working directory that a command must not change, since
/// Claude Code or the shell would later run or load them with more rights than the sandbox: the
/// settings, hooks, MCP servers and `.env` files of the project, git hooks and config, and the
/// shell and editor startup files. All absolute.
///
/// The one list of what must not change without a person's say: the sandbox keeps `Bash` out of it,
/// and the policy asks before the file tools touch it.
#[derive(Debug, Clone, Default)]
pub struct ProtectedPaths {
    paths: Vec<PathBuf>,
    /// The project whose `.env.*` files are all protected, whenever they appear.
    project: Option<PathBuf>,
    /// The `.tmrw` directory of the main checkout, when the project is the worktree of an item:
    /// its `*.json` files are protected whenever they appear.
    main_state: Option<PathBuf>,
}

/// The names of the project directory that are protected.
const PROJECT_NAMES: [&str; 13] = [
    ".claude",
    ".tmrw",
    ".agents",
    ".mcp.json",
    ".env",
    ".gitconfig",
    ".bashrc",
    ".bash_profile",
    ".zshrc",
    ".zprofile",
    ".profile",
    ".vscode",
    ".idea",
];

/// The names of the protected paths that are directories: masked while missing, they must stay
/// directories, or a session could not read nor create what lies in them.
const DIRECTORY_NAMES: [&str; 9] = [
    ".claude", ".tmrw", ".agents", ".vscode", ".idea", "hooks", "backlog", "roadmap", "jobs",
];

/// Whether the protected `path` is a directory when it exists.
pub(crate) fn names_directory(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| DIRECTORY_NAMES.contains(&name))
}

/// The zones the person chose to protect in `.tmrw/setup.json`, inside the project: a path that
/// leaves it is ignored. Asked about whatever the level, never lifted by a bypass.
fn chosen_zones(cwd: &Path) -> Vec<PathBuf> {
    let zones = std::fs::read_to_string(cwd.join(".tmrw").join("setup.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .and_then(|saved| saved.get("protected").cloned())
        .and_then(|zones| serde_json::from_value::<Vec<String>>(zones).ok())
        .unwrap_or_default();
    zones
        .into_iter()
        .map(PathBuf::from)
        .filter(|zone| {
            zone.is_relative()
                && !zone
                    .components()
                    .any(|part| matches!(part, std::path::Component::ParentDir))
        })
        .map(|zone| cwd.join(zone))
        .collect()
}

/// The `.tmrw` directory of the main checkout when `cwd` is a linked worktree of it: in the data
/// of tmrw, or `<project>/.tmrw/worktrees/<id>` before they left the project.
fn main_state_of_worktree(cwd: &Path) -> Option<PathBuf> {
    let worktrees = cwd.parent()?;
    let state = worktrees.parent()?;
    if worktrees.file_name()? == "worktrees" && state.file_name()? == ".tmrw" {
        return Some(state.to_path_buf());
    }
    let repository = Repository::holding(cwd).filter(Repository::is_linked)?;
    Some(repository.common().parent()?.join(".tmrw"))
}

/// The hooks and the config of the repository of a linked worktree: they live in the common
/// gitdir, which a session in the worktree writes to for its commits, and git on the host would
/// run them unsandboxed.
fn common_git_files(cwd: &Path) -> Vec<PathBuf> {
    Repository::holding(cwd)
        .filter(Repository::is_linked)
        .map(|repository| {
            let common = repository.common();
            vec![common.join("hooks"), common.join("config")]
        })
        .unwrap_or_default()
}

impl ProtectedPaths {
    /// The protected paths of the project in `cwd`, plus the Claude Code config directory,
    /// `~/.claude.json`, `~/.agents` and `~/.config/tmrw` when they are known.
    ///
    /// # Errors
    /// [`NotAbsolute`] when one of the paths is not absolute.
    pub fn for_project(
        cwd: &Path,
        home: Option<&Path>,
        config_dir: Option<&Path>,
    ) -> Result<Self, NotAbsolute> {
        let env_files = std::fs::read_dir(cwd)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.file_name())
            .filter(|name| name.to_string_lossy().starts_with(".env."))
            .map(|name| cwd.join(name));
        let git = cwd.join(".git");
        let git_files = git
            .is_dir()
            .then(|| [git.join("hooks"), git.join("config")])
            .into_iter()
            .flatten();
        let main_state = absolute(cwd)
            .ok()
            .and_then(|cwd| main_state_of_worktree(&cwd));
        // Only the engine changes the status of an item: a session in its worktree cannot write
        // the backlog, the roadmap or the state of the main checkout.
        let main_files = main_state.iter().flat_map(|state| {
            let json = std::fs::read_dir(state)
                .into_iter()
                .flatten()
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| path.extension().is_some_and(|ext| ext == "json"));
            [state.join("backlog"), state.join("roadmap")]
                .into_iter()
                .chain(json)
                .collect::<Vec<_>>()
        });
        let paths = PROJECT_NAMES
            .iter()
            .map(|name| cwd.join(name))
            .chain(env_files)
            .chain(git_files)
            .chain(common_git_files(cwd))
            .chain(config_dir.map(Path::to_path_buf))
            .chain(home.map(|home| home.join(".claude.json")))
            .chain(home.map(|home| home.join(".agents")))
            .chain(home.map(|home| home.join(".config").join("tmrw")))
            .chain(chosen_zones(cwd))
            .chain(main_files)
            // The daemon's cards and its configuration: it alone writes them, so that a session
            // cannot edit what runs the other sessions (as Claude Code's jobs and daemon.json).
            .chain(home.map(|home| home.join(".claude").join("jobs")))
            .chain(home.map(|home| home.join(".claude").join("daemon.json")))
            .chain(home.map(|home| home.join(".local").join("state").join("tmrw").join("jobs")))
            .chain(home.map(|home| {
                home.join(".local")
                    .join("state")
                    .join("tmrw")
                    .join("daemon.json")
            }))
            .collect::<Vec<_>>();
        Ok(Self {
            paths: absolute_all(&paths)?,
            project: Some(absolute(cwd)?),
            main_state,
        })
    }

    /// Protects `path` too, e.g. a configuration directory learned later.
    ///
    /// # Errors
    /// [`NotAbsolute`] when `path` is not absolute.
    pub fn add(&mut self, path: &Path) -> Result<(), NotAbsolute> {
        self.paths.push(absolute(path)?);
        Ok(())
    }

    /// What the engine's own workflow writes under `.tmrw` (the proofs of an item, the skills it
    /// proposes): a session of the pilot cannot ask, so these are not protected.
    fn is_engine_output(&self, path: &Path) -> bool {
        self.engine_outputs()
            .iter()
            .any(|output| path.starts_with(output))
    }

    /// The folders of [`Self::is_engine_output`]: writable in the sandbox too, under a read-only
    /// `.tmrw` (ol55 on the VPS: `tmrw capture --out .tmrw/proofs/…` met a read-only file system).
    pub(crate) fn engine_outputs(&self) -> Vec<PathBuf> {
        let Some(project) = &self.project else {
            return Vec::new();
        };
        ["proofs", "skills-proposed"]
            .iter()
            .map(|name| project.join(".tmrw").join(name))
            .collect()
    }

    /// These paths and those of `other`; the `.env.*` files that appear later are watched in
    /// this project only.
    pub(crate) fn with(mut self, other: &Self) -> Self {
        for path in &other.paths {
            if !self.paths.contains(path) {
                self.paths.push(path.clone());
            }
        }
        self
    }

    pub fn iter(&self) -> impl Iterator<Item = &PathBuf> {
        self.paths.iter()
    }

    /// Whether `path` is one of the protected paths or lies under one. The `.env.*` files and the
    /// git hooks and config of the project count even when they did not exist yet at construction.
    pub fn covers(&self, path: &Path) -> bool {
        if self.is_engine_output(path) {
            return false;
        }
        if self
            .paths
            .iter()
            .any(|protected| path.starts_with(protected))
        {
            return true;
        }
        if let Some(state) = &self.main_state
            && path.parent() == Some(state.as_path())
            && path.extension().is_some_and(|ext| ext == "json")
        {
            return true;
        }
        let Some(project) = &self.project else {
            return false;
        };
        let Ok(inside) = path.strip_prefix(project) else {
            return false;
        };
        let mut parts = inside.components().map(|part| part.as_os_str());
        match (parts.next(), parts.next()) {
            (Some(first), _) if first.to_string_lossy().starts_with(".env.") => true,
            (Some(first), Some(second)) => {
                first == ".git" && (second == "hooks" || second == "config")
            }
            _ => false,
        }
    }

    #[cfg(test)]
    pub fn only(paths: Vec<PathBuf>) -> Self {
        Self {
            paths,
            project: None,
            main_state: None,
        }
    }

    #[cfg(test)]
    fn as_slice(&self) -> &[PathBuf] {
        &self.paths
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_zones_chosen_in_the_setup_are_protected_and_those_outside_are_not() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join(".tmrw")).unwrap();
        std::fs::write(
            dir.path().join(".tmrw/setup.json"),
            r#"{"answers":{},"protected":["migrations","../other","/etc"]}"#,
        )
        .unwrap();
        let protected = ProtectedPaths::for_project(dir.path(), None, None).unwrap();
        assert!(protected.covers(&dir.path().join("migrations/1.sql")));
        assert!(!protected.covers(&dir.path().join("src/a.rs")));
        assert!(!protected.covers(&dir.path().join("../other")));
    }

    #[test]
    fn protected_paths_cover_the_settings_and_the_env_files() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join(".git")).unwrap();
        std::fs::write(dir.path().join(".env.local"), "").unwrap();
        let protected = ProtectedPaths::for_project(dir.path(), None, None).unwrap();
        let paths = protected.as_slice();
        for name in [
            ".claude",
            ".tmrw",
            ".agents",
            ".env",
            ".env.local",
            ".git/hooks",
            ".git/config",
        ] {
            assert!(paths.contains(&dir.path().join(name)), "{name}");
        }
        let empty = tempfile::tempdir().unwrap();
        let no_git = ProtectedPaths::for_project(empty.path(), None, None).unwrap();
        assert!(
            !no_git
                .as_slice()
                .iter()
                .any(|path| path.ends_with(".git/hooks"))
        );
    }

    #[test]
    fn covers_what_lies_under_a_protected_path_and_files_that_come_later() {
        let dir = tempfile::tempdir().unwrap();
        let protected = ProtectedPaths::for_project(dir.path(), None, None).unwrap();
        let under = |name: &str| dir.path().join(name);
        for name in [
            ".tmrw/tmrw.local.jsonc",
            ".claude/settings.json",
            ".env",
            ".env.production",
            ".git/hooks/pre-commit",
            ".git/config",
        ] {
            assert!(protected.covers(&under(name)), "{name}");
        }
        for name in ["src/main.rs", ".environment", ".git/HEAD", "a/.env.local"] {
            assert!(!protected.covers(&under(name)), "{name}");
        }
        assert!(!protected.covers(Path::new("/elsewhere/.env")));
        assert!(!protected.covers(&under(".tmrw/proofs/item/result.md")));
        assert!(!protected.covers(&under(".tmrw/skills-proposed/x/SKILL.md")));
    }

    #[test]
    fn a_worktree_session_cannot_write_the_backlog_of_the_main_checkout() {
        let root = tempfile::tempdir().unwrap();
        let state = root.path().join(".tmrw");
        let worktree = state.join("worktrees/item-1");
        std::fs::create_dir_all(&worktree).unwrap();
        let protected = ProtectedPaths::for_project(&worktree, None, None).unwrap();
        for name in [
            "backlog/item-1.md",
            "roadmap/r.md",
            "autopilot.json",
            "later.json",
        ] {
            assert!(protected.covers(&state.join(name)), "{name}");
        }
        assert!(!protected.covers(&state.join("notes.md")));
        assert!(!protected.covers(&worktree.join("src/a.rs")));
        assert!(!protected.covers(&worktree.join(".tmrw/proofs/item-1/result.md")));
        let main = ProtectedPaths::for_project(root.path(), None, None).unwrap();
        assert!(main.covers(&state.join("backlog/item-1.md")));
    }

    #[test]
    fn a_linked_worktree_protects_the_hooks_and_config_of_its_repository() {
        let root = tempfile::tempdir().unwrap();
        let repo = root.path().canonicalize().unwrap().join("repo");
        let gitdir = repo.join(".git/worktrees/item");
        std::fs::create_dir_all(repo.join(".git/hooks")).unwrap();
        std::fs::create_dir_all(&gitdir).unwrap();
        std::fs::write(gitdir.join("commondir"), "../..").unwrap();
        let tree = root.path().join("data/item");
        std::fs::create_dir_all(&tree).unwrap();
        std::fs::write(tree.join(".git"), format!("gitdir: {}", gitdir.display())).unwrap();
        let protected = ProtectedPaths::for_project(&tree, None, None).unwrap();
        assert!(protected.covers(&repo.join(".git/hooks/pre-commit")));
        assert!(protected.covers(&repo.join(".git/config")));
        assert!(!protected.covers(&repo.join(".git/index.lock")));
        assert!(!protected.covers(&gitdir.join("HEAD")));
    }

    #[test]
    fn a_directory_added_later_is_covered() {
        let dir = tempfile::tempdir().unwrap();
        let mut protected = ProtectedPaths::for_project(dir.path(), None, None).unwrap();
        protected.add(Path::new("/home/me/.claude")).unwrap();
        assert!(protected.covers(Path::new("/home/me/.claude/settings.json")));
        assert!(protected.add(Path::new("rel")).is_err());
    }

    #[test]
    fn the_user_files_are_protected_when_known() {
        let dir = tempfile::tempdir().unwrap();
        let home = Path::new("/home/user");
        let config = Path::new("/home/user/.claude");
        let protected = ProtectedPaths::for_project(dir.path(), Some(home), Some(config)).unwrap();
        assert!(protected.iter().any(|path| path == config));
        assert!(
            protected
                .iter()
                .any(|path| path == Path::new("/home/user/.claude.json"))
        );
        assert!(
            protected
                .iter()
                .any(|path| path == Path::new("/home/user/.agents"))
        );
        assert!(
            protected
                .iter()
                .any(|path| path == Path::new("/home/user/.config/tmrw"))
        );
    }

    #[test]
    fn a_relative_project_is_refused_instead_of_dropping_its_rules() {
        assert!(ProtectedPaths::for_project(Path::new("work"), None, None).is_err());
        let dir = tempfile::tempdir().unwrap();
        assert!(ProtectedPaths::for_project(dir.path(), Some(Path::new("home")), None).is_err());
    }
}
