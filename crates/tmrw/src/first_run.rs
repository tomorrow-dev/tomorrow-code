//! The first launch of a project, for the web and the terminal alike: which step the project
//! stands at, and what an answer does (a draft roadmap from the repository, the skeleton of a
//! new project, the level of autonomy). The steps themselves live in `tmrw_work::FirstRun`.

use std::path::Path;

use tmrw_web_types::{FirstRunAnswer, FirstRunStage};
use tmrw_work::{FirstRun, Proposal, Stage, TrackedStore};

pub fn web_stage(stage: Stage) -> FirstRunStage {
    match stage {
        Stage::Goal => FirstRunStage::Goal,
        Stage::Kind => FirstRunStage::Kind,
        Stage::Autonomy => FirstRunStage::Autonomy,
    }
}

/// The step the project at `root` stands at, none when its first launch is over or when it
/// keeps its tickets elsewhere (a backlog file with items, a tracker).
pub fn stage(root: &Path) -> Option<Stage> {
    let stage = FirstRun::open(root).stage()?;
    // A folder that already holds code opens the session at once, as `claude` does: only an
    // empty one is asked what to do.
    if stage == Stage::Goal && holds_code(root) {
        return None;
    }
    let setting = crate::daemon::tickets_source(root);
    if setting.is_remote() {
        return None;
    }
    let stub_only = crate::daemon::backlog_of(root).is_none_or(|file| {
        std::fs::read_to_string(file.path()).is_ok_and(|text| text.trim() == "# Backlog")
    });
    (stub_only || stage != Stage::Goal).then_some(stage)
}

/// Whether the folder holds anything but a repository's bare skeleton (git, README, licence,
/// ignore file, tmrw's and Claude Code's own folders).
pub fn holds_code(root: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(root) else {
        return false;
    };
    entries.flatten().any(|entry| {
        let name = entry.file_name().to_string_lossy().to_lowercase();
        !(matches!(
            name.as_str(),
            ".git" | ".tmrw" | ".claude" | ".gitignore" | ".ds_store"
        ) || name.starts_with("readme")
            || name.starts_with("license")
            || name.starts_with("licence"))
    })
}

/// What a project's start asks for, from the web's first launch and from `/project goal|skeleton`
/// alike: a draft roadmap, its approval, the skeleton of a new project.
pub(crate) struct ProjectStart {
    root: std::path::PathBuf,
}

impl ProjectStart {
    pub(crate) fn new(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
        }
    }

    /// Files the draft the repository gives, and `goal` when told; rends the titles of the
    /// items waiting for the person's approval.
    pub(crate) fn propose(&self, goal: Option<&str>) -> Result<Vec<String>, String> {
        let failed = |error: tmrw_work::Error| error.to_string();
        let store = TrackedStore::open(&self.root);
        let empty = store.items().map_err(failed)?.is_empty()
            && store.milestones().map_err(failed)?.is_empty();
        let goal = goal.map(str::trim).filter(|g| !g.is_empty());
        // The repository is read only now, the person having asked for a proposal.
        let mut found = false;
        if empty {
            let proposal = Proposal::scan(&self.root, tmrw_work::open_issues(&self.root));
            found = !proposal.is_empty();
            if found {
                store.propose(&proposal).map_err(failed)?;
            }
        }
        if let Some(goal) = goal {
            // The starters already hold the sentence: it is not filed a second time.
            if empty && !found {
                store.append_starters(goal).map_err(failed)?;
            } else {
                store.append(&Proposal::goal(goal)).map_err(failed)?;
            }
        }
        Ok(store
            .items()
            .map_err(failed)?
            .into_iter()
            .filter(|item| item.status == tmrw_work::Status::Proposed)
            .map(|item| item.title)
            .collect())
    }

    /// Proposes for `goal` and approves at once; rends the titles and the count approved.
    pub(crate) fn propose_and_accept(&self, goal: &str) -> Result<(Vec<String>, usize), String> {
        let titles = self.propose(Some(goal))?;
        let accepted = self.accept()?;
        Ok((titles, accepted))
    }

    /// Approves every proposed item.
    pub(crate) fn accept(&self) -> Result<usize, String> {
        TrackedStore::open(&self.root)
            .accept_proposed()
            .map_err(|error| error.to_string())
    }

    /// Files the skeleton of a new project.
    pub(crate) fn skeleton(&self) -> Result<usize, String> {
        TrackedStore::open(&self.root)
            .append(&Proposal::skeleton())
            .map(|written| written.items)
            .map_err(|error| error.to_string())
    }
}

/// What `answer` does for the project at `root`; an answer for a step the project is not at is
/// ignored (a second tap).
///
/// # Errors
/// A message for the person.
pub fn answer(root: &Path, answer: &FirstRunAnswer) -> Result<Option<Stage>, String> {
    let run = FirstRun::open(root);
    let Some(at) = run.stage() else {
        return Ok(None);
    };
    run.begin().map_err(|e| e.to_string())?;
    let failed = |error: tmrw_work::Error| error.to_string();
    let wanted = match answer {
        FirstRunAnswer::Draft { .. } | FirstRunAnswer::Accept => Stage::Goal,
        FirstRunAnswer::Kind { .. } => Stage::Kind,
        FirstRunAnswer::Autonomy { .. } => Stage::Autonomy,
        FirstRunAnswer::Skip => at,
    };
    if wanted != at {
        return Ok(Some(at));
    }
    let start = ProjectStart::new(root);
    match answer {
        FirstRunAnswer::Draft { goal } => {
            start.propose(goal.as_deref())?;
            return Ok(Some(at));
        }
        FirstRunAnswer::Accept => {
            start.accept()?;
        }
        FirstRunAnswer::Kind { greenfield: true } => {
            start.skeleton()?;
        }
        FirstRunAnswer::Autonomy { level } => {
            let dirs = tmrw_config::Dirs::from_env().map_err(|e| e.to_string())?;
            crate::daemon::level::choose(
                dirs.config(),
                dirs.data(),
                root,
                crate::daemon::level::from_wire(*level),
            )?;
        }
        FirstRunAnswer::Kind { greenfield: false } | FirstRunAnswer::Skip => {}
    }
    run.advance().map_err(failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_launch_goes_from_the_draft_to_the_end_and_each_step_can_be_skipped() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("README.md"), "- [ ] pay\n- [ ] sign in\n").unwrap();
        let root = dir.path();
        let items = || {
            TrackedStore::open(root)
                .items()
                .unwrap()
                .into_iter()
                .map(|item| item.status)
                .collect::<Vec<_>>()
        };
        answer(root, &FirstRunAnswer::Draft { goal: None }).unwrap();
        assert_eq!(items().len(), 2);
        assert!(
            items().iter().all(|s| *s == tmrw_work::Status::Proposed),
            "the pilot takes nothing before the person accepts"
        );
        let goal = FirstRunAnswer::Draft {
            goal: Some("ship the shop".into()),
        };
        answer(root, &goal).unwrap();
        assert_eq!(items().len(), 3);
        // An answer for another step is ignored.
        assert_eq!(
            answer(root, &FirstRunAnswer::Kind { greenfield: true }).unwrap(),
            Some(Stage::Goal)
        );
        assert_eq!(
            answer(root, &FirstRunAnswer::Accept).unwrap(),
            Some(Stage::Kind)
        );
        assert!(items().iter().all(|s| *s == tmrw_work::Status::Todo));
        assert_eq!(
            answer(root, &FirstRunAnswer::Kind { greenfield: true }).unwrap(),
            Some(Stage::Autonomy)
        );
        assert_eq!(items().len(), 6, "the skeleton and its first element");
        assert_eq!(answer(root, &FirstRunAnswer::Skip).unwrap(), None);
        assert_eq!(FirstRun::open(root).stage(), None);
    }

    #[test]
    fn a_folder_with_code_is_not_asked_what_to_do_but_an_empty_one_is() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("README.md"), "# x\n").unwrap();
        std::fs::create_dir(dir.path().join(".git")).unwrap();
        assert!(!holds_code(dir.path()));
        assert_eq!(stage(dir.path()), Some(Stage::Goal));
        std::fs::write(dir.path().join("main.rs"), "fn main() {}\n").unwrap();
        assert!(holds_code(dir.path()));
        assert_eq!(stage(dir.path()), None);
    }
}
