//! The project to offer instead of the home folder: the one of the registry whose session was
//! active last, its folder still there.

use std::path::Path;

pub struct LastProject {
    path: String,
    shown: String,
}

impl LastProject {
    /// `None` when `folder` is not the home folder, or no project of the registry has a session.
    pub fn instead_of(folder: &Path, data: &Path, home: Option<&Path>) -> Option<Self> {
        let home = home?;
        if folder != home {
            return None;
        }
        let projects = super::RegistryFile::of_machine(data)
            .load()
            .ok()?
            .local_paths();
        let journal = tmrw_store::Journal::open(data.join("journal.db")).ok()?;
        let path = journal
            .history_sessions(&projects, None, 16)
            .ok()?
            .into_iter()
            .map(|session| session.cwd)
            .find(|path| Path::new(path) != home && Path::new(path).is_dir())?;
        let shown = match Path::new(&path).strip_prefix(home) {
            Ok(rest) => format!("~/{}", rest.display()),
            Err(_) => path.clone(),
        };
        Some(Self { path, shown })
    }

    pub fn path(&self) -> &str {
        &self.path
    }

    /// The path with `~` for the home folder.
    pub fn shown(&self) -> &str {
        &self.shown
    }
}
