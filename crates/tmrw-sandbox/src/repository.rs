//! The git repository a directory belongs to, read from its `.git` the way git finds it.

use std::path::{Path, PathBuf};

/// The checkout holding a directory: its top, and the common gitdir of its repository, where the
/// hooks, the config and `info/exclude` live for every worktree. Paths are canonical.
pub(crate) struct Repository {
    top: PathBuf,
    common: PathBuf,
    /// Whether the checkout is a linked worktree, whose `.git` is a file.
    linked: bool,
}

impl Repository {
    /// The repository of `dir` or of its nearest parent with a `.git`.
    pub fn holding(dir: &Path) -> Option<Self> {
        let dir = dir.canonicalize().ok()?;
        let top = dir
            .ancestors()
            .find(|top| top.join(".git").exists())?
            .to_path_buf();
        let dot_git = top.join(".git");
        if dot_git.is_dir() {
            return Some(Self {
                top,
                common: dot_git,
                linked: false,
            });
        }
        let pointer = std::fs::read_to_string(&dot_git).ok()?;
        let gitdir = top.join(pointer.strip_prefix("gitdir:")?.trim());
        let common = match std::fs::read_to_string(gitdir.join("commondir")) {
            Ok(common) => gitdir.join(common.trim()),
            Err(_) => gitdir,
        };
        Some(Self {
            top,
            common: common.canonicalize().ok()?,
            linked: true,
        })
    }

    pub fn top(&self) -> &Path {
        &self.top
    }

    pub fn common(&self) -> &Path {
        &self.common
    }

    pub fn is_linked(&self) -> bool {
        self.linked
    }
}
