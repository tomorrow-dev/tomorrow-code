//! The first launch of a project, in three steps: the goal (with the roadmap drawn from the
//! repository, kept as a draft), a project that exists or a new one, and the level of autonomy.
//! The step the person stands at is kept in `.tmrw/first-run.json`, so that leaving halfway
//! resumes there; every step can be skipped.

use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::Error;

use super::store::TrackedStore;

/// A step of the first launch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    Goal,
    Kind,
    Autonomy,
}

impl Stage {
    fn next(self) -> Option<Self> {
        match self {
            Self::Goal => Some(Self::Kind),
            Self::Kind => Some(Self::Autonomy),
            Self::Autonomy => None,
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct State {
    stage: Stage,
    #[serde(default)]
    done: bool,
}

#[derive(Debug, Clone)]
pub struct FirstRun {
    root: PathBuf,
}

impl FirstRun {
    pub fn open(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    fn file(&self) -> PathBuf {
        self.root.join(".tmrw/first-run.json")
    }

    fn state(&self) -> Option<State> {
        let text = fs::read_to_string(self.file()).ok()?;
        serde_json::from_str(&text).ok()
    }

    /// The step the person stands at; none when the first launch is over, or when the project
    /// already has a backlog it was not made for.
    pub fn stage(&self) -> Option<Stage> {
        match self.state() {
            Some(state) => (!state.done).then_some(state.stage),
            None => {
                let store = TrackedStore::open(&self.root);
                let empty = store.items().is_ok_and(|items| items.is_empty())
                    && store.milestones().is_ok_and(|found| found.is_empty());
                empty.then_some(Stage::Goal)
            }
        }
    }

    /// Leaves the current step, answered or skipped: the next one, or the end. Returns the step
    /// now at, none when over.
    pub fn advance(&self) -> Result<Option<Stage>, Error> {
        let Some(stage) = self.stage() else {
            return Ok(None);
        };
        let next = stage.next();
        self.write(&State {
            stage: next.unwrap_or(stage),
            done: next.is_none(),
        })?;
        Ok(next)
    }

    /// Keeps the step the person stands at before anything is written for it: a draft in the
    /// backlog must not read as a backlog that was there before the first launch.
    pub fn begin(&self) -> Result<(), Error> {
        match (self.state(), self.stage()) {
            (None, Some(stage)) => self.write(&State { stage, done: false }),
            _ => Ok(()),
        }
    }

    fn write(&self, state: &State) -> Result<(), Error> {
        let text = serde_json::to_string(state).map_err(|e| Error::Invalid(e.to_string()))?;
        let file = self.file();
        let dir = file.parent().expect("a file has a folder");
        fs::create_dir_all(dir).map_err(|source| Error::Io {
            path: dir.display().to_string(),
            source,
        })?;
        fs::write(&file, text).map_err(|source| Error::Io {
            path: file.display().to_string(),
            source,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::propose::Proposal;
    use super::super::store::NewItem;
    use super::*;

    #[test]
    fn a_new_folder_starts_at_the_goal_and_resumes_where_it_was_left() {
        let dir = tempfile::tempdir().unwrap();
        let run = FirstRun::open(dir.path());
        assert_eq!(run.stage(), Some(Stage::Goal));
        assert_eq!(run.advance().unwrap(), Some(Stage::Kind));
        // The draft written by the first step does not end the first launch.
        TrackedStore::open(dir.path())
            .propose(&Proposal::goal("ship it"))
            .unwrap();
        assert_eq!(FirstRun::open(dir.path()).stage(), Some(Stage::Kind));
        assert_eq!(run.advance().unwrap(), Some(Stage::Autonomy));
        assert_eq!(run.advance().unwrap(), None);
        assert_eq!(run.stage(), None);
        assert_eq!(run.advance().unwrap(), None);
    }

    #[test]
    fn a_draft_written_after_begin_does_not_end_the_first_launch() {
        let dir = tempfile::tempdir().unwrap();
        let run = FirstRun::open(dir.path());
        run.begin().unwrap();
        TrackedStore::open(dir.path())
            .propose(&Proposal::goal("ship it"))
            .unwrap();
        assert_eq!(run.stage(), Some(Stage::Goal));
    }

    #[test]
    fn a_project_with_a_backlog_is_not_a_first_launch() {
        let dir = tempfile::tempdir().unwrap();
        TrackedStore::open(dir.path())
            .create_item(NewItem {
                title: "one".into(),
                ..NewItem::default()
            })
            .unwrap();
        assert_eq!(FirstRun::open(dir.path()).stage(), None);
    }

    #[test]
    fn the_draft_is_accepted_in_one_gesture_and_the_skeleton_adds_to_it() {
        let dir = tempfile::tempdir().unwrap();
        let store = TrackedStore::open(dir.path());
        store.propose(&Proposal::goal("ship it")).unwrap();
        let written = store.append(&Proposal::skeleton()).unwrap();
        assert_eq!((written.milestones, written.items), (1, 3));
        assert_eq!(store.accept_proposed().unwrap(), 4);
        assert_eq!(store.accept_proposed().unwrap(), 0);
    }
}
