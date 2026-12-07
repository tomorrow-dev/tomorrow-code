use std::collections::HashMap;
use std::ffi::OsString;
use std::fmt;
use std::path::{Path, PathBuf};

/// A directory of tmrw could not be placed: no XDG variable names it and `HOME` is unset or empty.
/// Falling back on the working directory would put the login and the journal in the project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoHome;

impl fmt::Display for NoHome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(
            "HOME is not set: set it, or XDG_DATA_HOME, XDG_STATE_HOME and XDG_CONFIG_HOME, \
             so that tmrw knows where to keep its files",
        )
    }
}

impl std::error::Error for NoHome {}

/// Where tmrw keeps its files, found once: the XDG directories, each with a `tmrw` segment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dirs {
    data: PathBuf,
    state: PathBuf,
    config: PathBuf,
    runtime: PathBuf,
    /// Why the runtime folder is not `$XDG_RUNTIME_DIR`, for `tmrw doctor`.
    runtime_note: Option<String>,
}

/// Who tmrw runs as and who owns a folder; `None` when that cannot be read.
trait Owners {
    fn uid(&self) -> Option<u32>;
    fn owner(&self, dir: &Path) -> Option<u32>;
}

/// The machine: the owner of `/proc/self` is the user the process runs as.
struct System;

impl Owners for System {
    fn uid(&self) -> Option<u32> {
        self.owner(Path::new("/proc/self"))
    }

    fn owner(&self, dir: &Path) -> Option<u32> {
        use std::os::unix::fs::MetadataExt;
        std::fs::metadata(dir).ok().map(|meta| meta.uid())
    }
}

/// Nothing known: `$XDG_RUNTIME_DIR` is taken as it is.
#[cfg(test)]
struct Unknown;

#[cfg(test)]
impl Owners for Unknown {
    fn uid(&self) -> Option<u32> {
        None
    }

    fn owner(&self, _dir: &Path) -> Option<u32> {
        None
    }
}

impl Dirs {
    /// From `XDG_DATA_HOME`, `XDG_STATE_HOME`, `XDG_CONFIG_HOME` (each when set and not empty),
    /// else from `HOME`: `~/.local/share`, `~/.local/state`, `~/.config`.
    pub fn from_env() -> Result<Self, NoHome> {
        Self::resolve_on(|var| std::env::var_os(var), &System)
    }

    /// The directories as the variables of a run place them, which are not always the process's.
    pub fn from_vars(vars: &HashMap<String, String>) -> Result<Self, NoHome> {
        Self::resolve_on(|var| vars.get(var).map(OsString::from), &System)
    }

    #[cfg(test)]
    fn resolve(lookup: impl Fn(&str) -> Option<OsString>) -> Result<Self, NoHome> {
        Self::resolve_on(lookup, &Unknown)
    }

    fn resolve_on(
        lookup: impl Fn(&str) -> Option<OsString>,
        owners: &dyn Owners,
    ) -> Result<Self, NoHome> {
        let xdg = |var: &str, fallback: &[&str]| -> Result<PathBuf, NoHome> {
            let base = match lookup(var).filter(|dir| !dir.is_empty()) {
                Some(dir) => PathBuf::from(dir),
                None => {
                    let home = lookup("HOME")
                        .filter(|home| !home.is_empty())
                        .ok_or(NoHome)?;
                    fallback
                        .iter()
                        .fold(PathBuf::from(home), |path, segment| path.join(segment))
                }
            };
            Ok(base.join("tmrw"))
        };
        let state = xdg("XDG_STATE_HOME", &[".local", "state"])?;
        let (runtime, runtime_note) = Self::runtime_of(
            lookup("XDG_RUNTIME_DIR")
                .filter(|dir| !dir.is_empty())
                .map(PathBuf::from),
            &state,
            owners,
        );
        Ok(Self {
            data: xdg("XDG_DATA_HOME", &[".local", "share"])?,
            state,
            config: xdg("XDG_CONFIG_HOME", &[".config"])?,
            runtime,
            runtime_note,
        })
    }

    /// The daemon's socket lives in `$XDG_RUNTIME_DIR`, which systemd makes per user and 0700.
    /// `su - sam` from root leaves it unset or root's (`/run/user/0`): then `/run/user/<uid>` when
    /// it is this user's, as the daemon systemd started sees it, else beside the state.
    fn runtime_of(
        var: Option<PathBuf>,
        state: &Path,
        owners: &dyn Owners,
    ) -> (PathBuf, Option<String>) {
        let uid = owners.uid();
        let ours = |dir: &Path| match (uid, owners.owner(dir)) {
            (Some(uid), Some(owner)) => uid == owner,
            _ => true,
        };
        if let Some(dir) = var.as_deref().filter(|dir| ours(dir)) {
            return (dir.join("tmrw"), None);
        }
        let why = match &var {
            Some(dir) => format!("XDG_RUNTIME_DIR ({}) is another user's", dir.display()),
            None => "XDG_RUNTIME_DIR is not set".to_owned(),
        };
        let fallback = uid
            .map(|uid| PathBuf::from(format!("/run/user/{uid}")))
            .filter(|dir| owners.owner(dir).is_some() && owners.owner(dir) == uid);
        match fallback {
            Some(dir) => {
                let note = format!(
                    "{why}: the daemon's socket is looked for in {}/tmrw (a login shell, `su -l` or `machinectl shell`, sets it)",
                    dir.display()
                );
                (dir.join("tmrw"), Some(note))
            }
            None if var.is_none() && uid.is_none() => (state.to_path_buf(), None),
            None => {
                let note = format!(
                    "{why}: the daemon's socket is looked for beside the state, in {}",
                    state.display()
                );
                (state.to_path_buf(), Some(note))
            }
        }
    }

    /// Why the folder of the daemon's socket is not `$XDG_RUNTIME_DIR`, when it is not.
    pub fn runtime_note(&self) -> Option<&str> {
        self.runtime_note.as_deref()
    }

    /// Where the login and the journal live.
    pub fn data(&self) -> &Path {
        &self.data
    }

    /// Where the log file lives.
    pub fn state(&self) -> &Path {
        &self.state
    }

    /// Where the user's `tmrw.jsonc` and the account registry live.
    pub fn config(&self) -> &Path {
        &self.config
    }

    pub fn journal(&self) -> PathBuf {
        self.data.join("journal.db")
    }

    /// The registry of named accounts (0600). It holds no token, only where each account's tokens
    /// are.
    pub fn accounts_registry(&self) -> PathBuf {
        self.config.join("accounts.json")
    }

    /// Where `tmrw login --account <name>` keeps the tokens it obtained.
    pub fn accounts_dir(&self) -> PathBuf {
        self.data.join("accounts")
    }

    /// The folder of the daemon's socket: `$XDG_RUNTIME_DIR/tmrw`, else the state folder.
    pub fn runtime(&self) -> &Path {
        &self.runtime
    }

    /// The daemon's control socket (0600, in a 0700 folder).
    pub fn daemon_socket(&self) -> PathBuf {
        self.runtime.join("daemon.sock")
    }

    /// The single-instance lock of the daemon, which holds its pid.
    pub fn daemon_lock(&self) -> PathBuf {
        self.state.join("daemon.lock")
    }

    /// The daemon's log, unless `--log-file` names another.
    pub fn daemon_log(&self) -> PathBuf {
        self.state.join("daemon.log")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lookup(vars: &[(&'static str, &'static str)]) -> impl Fn(&str) -> Option<OsString> {
        let vars = vars.to_vec();
        move |name| {
            vars.iter()
                .find(|(var, _)| *var == name)
                .map(|(_, value)| OsString::from(value))
        }
    }

    #[test]
    fn home_places_the_three_directories() {
        let dirs = Dirs::resolve(lookup(&[("HOME", "/home/a")])).unwrap();
        assert_eq!(dirs.data(), Path::new("/home/a/.local/share/tmrw"));
        assert_eq!(dirs.state(), Path::new("/home/a/.local/state/tmrw"));
        assert_eq!(dirs.config(), Path::new("/home/a/.config/tmrw"));
        assert_eq!(
            dirs.journal(),
            Path::new("/home/a/.local/share/tmrw/journal.db")
        );
        assert_eq!(
            dirs.accounts_registry(),
            Path::new("/home/a/.config/tmrw/accounts.json")
        );
        assert_eq!(
            dirs.accounts_dir(),
            Path::new("/home/a/.local/share/tmrw/accounts")
        );
    }

    #[test]
    fn the_variables_of_a_run_place_the_directories() {
        let vars = HashMap::from([("HOME".to_owned(), "/home/b".to_owned())]);
        assert_eq!(
            Dirs::from_vars(&vars).unwrap().config(),
            Path::new("/home/b/.config/tmrw")
        );
        assert_eq!(Dirs::from_vars(&HashMap::new()), Err(NoHome));
    }

    #[test]
    fn a_non_empty_xdg_variable_wins_and_an_empty_one_is_ignored() {
        let dirs = Dirs::resolve(lookup(&[
            ("HOME", "/home/a"),
            ("XDG_DATA_HOME", "/data"),
            ("XDG_STATE_HOME", ""),
            ("XDG_CONFIG_HOME", "/conf"),
        ]))
        .unwrap();
        assert_eq!(dirs.data(), Path::new("/data/tmrw"));
        assert_eq!(dirs.state(), Path::new("/home/a/.local/state/tmrw"));
        assert_eq!(dirs.config(), Path::new("/conf/tmrw"));
    }

    #[test]
    fn the_daemon_socket_is_in_the_runtime_folder_else_beside_the_state() {
        let dirs = Dirs::resolve(lookup(&[
            ("HOME", "/h"),
            ("XDG_RUNTIME_DIR", "/run/user/1"),
        ]))
        .unwrap();
        assert_eq!(
            dirs.daemon_socket(),
            Path::new("/run/user/1/tmrw/daemon.sock")
        );
        assert_eq!(
            dirs.daemon_log(),
            Path::new("/h/.local/state/tmrw/daemon.log")
        );
        let dirs = Dirs::resolve(lookup(&[("HOME", "/h")])).unwrap();
        assert_eq!(
            dirs.daemon_socket(),
            Path::new("/h/.local/state/tmrw/daemon.sock")
        );
    }

    #[test]
    fn a_runtime_folder_of_another_user_gives_way_to_this_users() {
        struct Fake(&'static [(&'static str, u32)]);
        impl Owners for Fake {
            fn uid(&self) -> Option<u32> {
                Some(1000)
            }
            fn owner(&self, dir: &Path) -> Option<u32> {
                self.0
                    .iter()
                    .find(|(path, _)| Path::new(path) == dir)
                    .map(|(_, uid)| *uid)
            }
        }
        let state = Path::new("/h/.local/state/tmrw");
        let both = Fake(&[("/run/user/0", 0), ("/run/user/1000", 1000)]);
        let root = Some(PathBuf::from("/run/user/0"));
        let (dir, note) = Dirs::runtime_of(root.clone(), state, &both);
        assert_eq!(dir, Path::new("/run/user/1000/tmrw"), "su - sam from root");
        assert!(note.unwrap().contains("another user's"));
        let (dir, note) = Dirs::runtime_of(None, state, &both);
        assert_eq!(dir, Path::new("/run/user/1000/tmrw"));
        assert!(note.unwrap().contains("not set"));
        let mine = Some(PathBuf::from("/run/user/1000"));
        assert_eq!(
            Dirs::runtime_of(mine, state, &both),
            (PathBuf::from("/run/user/1000/tmrw"), None)
        );
        let (dir, note) = Dirs::runtime_of(root, state, &Fake(&[("/run/user/0", 0)]));
        assert_eq!(dir, state, "no folder of this user's: beside the state");
        assert!(note.is_some());
    }

    #[test]
    fn without_home_the_directories_are_an_error_unless_xdg_names_them_all() {
        assert_eq!(Dirs::resolve(lookup(&[])), Err(NoHome));
        assert_eq!(Dirs::resolve(lookup(&[("HOME", "")])), Err(NoHome));
        assert_eq!(
            Dirs::resolve(lookup(&[("XDG_DATA_HOME", "/data")])),
            Err(NoHome)
        );
        let all = [
            ("XDG_DATA_HOME", "/d"),
            ("XDG_STATE_HOME", "/s"),
            ("XDG_CONFIG_HOME", "/c"),
        ];
        assert!(Dirs::resolve(lookup(&all)).is_ok());
    }
}
