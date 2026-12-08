//! The sessions of other coding tools, read-only (decision « Flotte multi-outils »): those of
//! Claude Code (`~/.claude/projects/<folder>/<session>.jsonl`) and of opencode/syacode
//! (`opencode-v1.db`). The index reads only what changed since its last pass, ties each session
//! to a project of the registry by its folder, and never writes nor locks what it reads.

mod adopt;
mod claude_code;
mod opencode;

use std::path::{Path, PathBuf};

pub use adopt::{Recap, adopt};
pub use claude_code::ClaudeCode;
pub use opencode::Opencode;

/// The most sessions of one tool the index keeps, the most recent.
const KEPT: usize = 300;
/// The most characters of a title or a prompt kept in the index.
const SHORT: usize = 200;

/// A tool whose sessions are read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tool {
    ClaudeCode,
    Opencode,
}

impl Tool {
    pub const ALL: [Self; 2] = [Self::ClaudeCode, Self::Opencode];

    /// The label the views show beside the session.
    pub fn label(self) -> &'static str {
        match self {
            Self::ClaudeCode => "Claude Code",
            Self::Opencode => "opencode",
        }
    }

    /// The prefix of the keys of its sessions, as `fleet.external` names the tool.
    pub fn key(self) -> &'static str {
        match self {
            Self::ClaudeCode => "claude-code",
            Self::Opencode => "opencode",
        }
    }

    fn of_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|tool| tool.key() == key)
    }

    /// The tools `fleet.external` turns on.
    pub fn enabled(setting: &str) -> Vec<Self> {
        match setting {
            "none" => Vec::new(),
            "both" => Self::ALL.to_vec(),
            one => Self::of_key(one).into_iter().collect(),
        }
    }
}

/// A session of another tool, as the index knows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternalSession {
    pub tool: Tool,
    pub id: String,
    pub title: String,
    /// The folder it ran in.
    pub cwd: String,
    /// The project of the registry that holds `cwd`.
    pub project: Option<String>,
    /// When it last moved, in milliseconds since the epoch.
    pub updated_ms: i64,
    pub messages: u32,
    pub last_prompt: String,
}

impl ExternalSession {
    /// `claude-code:<id>`: the key the views and `/resume` name it by.
    pub fn key(&self) -> String {
        format!("{}:{}", self.tool.key(), self.id)
    }
}

/// One turn of a thread, read-only: who spoke, the text, the files its tools changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Turn {
    pub assistant: bool,
    pub text: String,
    pub files: Vec<String>,
}

impl Turn {
    /// Adds to the last turn when the same side speaks again, else starts a turn.
    fn push(turns: &mut Vec<Self>, assistant: bool, text: &str, files: Vec<String>) {
        let text = text.trim();
        if text.is_empty() && files.is_empty() {
            return;
        }
        match turns.last_mut() {
            Some(last) if last.assistant == assistant => {
                if !text.is_empty() {
                    if !last.text.is_empty() {
                        last.text.push_str("\n\n");
                    }
                    last.text.push_str(text);
                }
                for file in files {
                    if !last.files.contains(&file) {
                        last.files.push(file);
                    }
                }
            }
            _ => turns.push(Self {
                assistant,
                text: text.to_owned(),
                files,
            }),
        }
    }
}

/// The reader of one tool's sessions.
pub trait Source: Send {
    fn tool(&self) -> Tool;

    /// The folder whose changes call for a pass, and whether its subfolders count.
    fn watched(&self) -> (PathBuf, bool);

    /// Reads what changed since the last pass.
    fn refresh(&mut self);

    fn sessions(&self) -> Vec<&ExternalSession>;

    /// The whole thread of the session `id`, read-only.
    ///
    /// # Errors
    /// A message for the person.
    fn thread(&self, id: &str) -> Result<Vec<Turn>, String>;

    /// The messages of the session `id` in the format of the journal (role, content as JSON),
    /// to go on with it whole.
    ///
    /// # Errors
    /// A message for the person, or when the tool's format cannot be taken whole.
    fn transcript(&self, _id: &str) -> Result<Vec<(String, String)>, String> {
        Err(format!(
            "a session of {} is taken up from its recap only",
            self.tool().label()
        ))
    }
}

/// The index of the sessions of the other tools.
pub struct ExternalIndex {
    sources: Vec<Box<dyn Source>>,
    /// The folders of the projects, the longest first, to tie a session to its project.
    projects: Vec<String>,
}

impl ExternalIndex {
    pub fn new(sources: Vec<Box<dyn Source>>) -> Self {
        Self {
            sources,
            projects: Vec::new(),
        }
    }

    /// The tools of `setting` (`fleet.external`) found on this machine: `claude_dir` is the
    /// configuration folder of Claude Code (holding `projects/`), `data_home` holds `opencode/`.
    pub fn of_machine(setting: &str, claude_dir: &Path, data_home: &Path) -> Self {
        let claude = claude_dir.join("projects");
        let opencode = data_home.join("opencode").join("opencode-v1.db");
        let sources = Tool::enabled(setting)
            .into_iter()
            .filter_map(|tool| -> Option<Box<dyn Source>> {
                match tool {
                    Tool::ClaudeCode if claude.is_dir() => Some(Box::new(ClaudeCode::new(&claude))),
                    Tool::Opencode if opencode.is_file() => {
                        Some(Box::new(Opencode::new(&opencode)))
                    }
                    _ => None,
                }
            })
            .collect();
        Self::new(sources)
    }

    /// The index this user's settings ask for, from the environment.
    pub fn from_env(cwd: &Path) -> Self {
        let Ok(dirs) = tmrw_config::Dirs::from_env() else {
            return Self::new(Vec::new());
        };
        let config = tmrw_config::Config::load(cwd, dirs.config());
        let setting = config.fleet_external().unwrap_or("both").to_owned();
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_default();
        let data_home = std::env::var_os("XDG_DATA_HOME")
            .map_or_else(|| home.join(".local/share"), PathBuf::from);
        let claude_dir = std::env::var_os("CLAUDE_CONFIG_DIR")
            .map_or_else(|| home.join(".claude"), PathBuf::from);
        Self::of_machine(&setting, &claude_dir, &data_home)
    }

    /// Whether no tool is read.
    pub fn is_empty(&self) -> bool {
        self.sources.is_empty()
    }

    /// What a watch of the files should cover: the folder of each tool, and whether its
    /// subfolders count.
    pub fn watched(&self) -> Vec<(PathBuf, bool)> {
        self.sources.iter().map(|source| source.watched()).collect()
    }

    /// The folders of the projects sessions are tied to.
    pub fn set_projects(&mut self, mut projects: Vec<String>) {
        projects.sort_by_key(|project| std::cmp::Reverse(project.len()));
        self.projects = projects;
    }

    pub fn refresh(&mut self) {
        for source in &mut self.sources {
            source.refresh();
        }
    }

    /// The sessions, the most recent first, each tied to its project.
    pub fn sessions(&self) -> Vec<ExternalSession> {
        let mut sessions: Vec<ExternalSession> = self
            .sources
            .iter()
            .flat_map(|source| source.sessions())
            .map(|session| ExternalSession {
                project: self.project_of(&session.cwd),
                ..session.clone()
            })
            .collect();
        sessions.sort_by_key(|session| std::cmp::Reverse(session.updated_ms));
        sessions
    }

    /// The sessions that ran in the project of `folder`.
    pub fn sessions_of(&self, folder: &str) -> Vec<ExternalSession> {
        let project = self.project_of(folder).unwrap_or_else(|| folder.to_owned());
        self.sessions()
            .into_iter()
            .filter(|session| {
                session.project.as_deref() == Some(project.as_str()) || session.cwd == folder
            })
            .collect()
    }

    /// The session of `key` (`claude-code:<id>`).
    pub fn find(&self, key: &str) -> Option<ExternalSession> {
        self.sessions()
            .into_iter()
            .find(|session| session.key() == key)
    }

    /// The thread of the session of `key`, read-only.
    ///
    /// # Errors
    /// A message for the person.
    pub fn thread(&self, key: &str) -> Result<Vec<Turn>, String> {
        let (source, id) = self.source_of(key)?;
        source.thread(id)
    }

    /// The messages of the session of `key`, whole, in the format of the journal.
    ///
    /// # Errors
    /// A message for the person.
    pub fn transcript(&self, key: &str) -> Result<Vec<(String, String)>, String> {
        let (source, id) = self.source_of(key)?;
        source.transcript(id)
    }

    fn source_of<'a>(&self, key: &'a str) -> Result<(&dyn Source, &'a str), String> {
        let (tool, id) = key
            .split_once(':')
            .ok_or_else(|| format!("{key} names no session of another tool"))?;
        let tool = Tool::of_key(tool).ok_or_else(|| format!("{tool} is not a tool tmrw reads"))?;
        let source = self
            .sources
            .iter()
            .find(|source| source.tool() == tool)
            .ok_or_else(|| format!("the sessions of {} are not read", tool.label()))?;
        Ok((source.as_ref(), id))
    }

    fn project_of(&self, cwd: &str) -> Option<String> {
        self.projects
            .iter()
            .find(|project| {
                cwd == project.as_str()
                    || cwd
                        .strip_prefix(project.as_str())
                        .is_some_and(|rest| rest.starts_with('/'))
            })
            .cloned()
    }
}

/// The first `SHORT` characters of `text`, on one line.
fn short(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match line.char_indices().nth(SHORT) {
        Some((at, _)) => format!("{}…", &line[..at]),
        None => line,
    }
}

#[cfg(test)]
mod tests;
