//! The first launch of a project, for the web and the terminal alike: which step the project
//! stands at, and what an answer does (a draft roadmap from the repository, the skeleton of a
//! new project, the level of autonomy). The steps themselves live in `tmrw_work::FirstRun`.

use std::path::Path;

use tmrw_web_types::{AutonomyChoice, FirstRunAnswer, FirstRunStage};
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
    let store = TrackedStore::open(root);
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
    match answer {
        FirstRunAnswer::Draft { goal } => {
            let empty = store.items().map_err(failed)?.is_empty()
                && store.milestones().map_err(failed)?.is_empty();
            let goal = goal.as_deref().map(str::trim).filter(|g| !g.is_empty());
            // The repository is read only now, the person having asked for a proposal.
            let mut found = false;
            if empty {
                let proposal = Proposal::scan(root, tmrw_work::open_issues(root));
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
            return Ok(Some(at));
        }
        FirstRunAnswer::Accept => {
            store.accept_proposed().map_err(failed)?;
        }
        FirstRunAnswer::Kind { greenfield: true } => {
            store.append(&Proposal::skeleton()).map_err(failed)?;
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

/// The terminal's side of the first launch of the project at `root`.
pub struct Terminal<'a> {
    root: &'a Path,
}

impl<'a> Terminal<'a> {
    pub fn new(root: &'a Path) -> Self {
        Self { root }
    }

    /// Puts the screen up when the first launch of the project is not over.
    ///
    /// # Errors
    /// The terminal cannot be set up, drawn on or read.
    pub async fn run(&self) -> std::io::Result<()> {
        let Some(stage) = stage(self.root) else {
            return Ok(());
        };
        tmrw_tui::ask_first_run(self, tui_step(stage), tmrw_tui::Theme::default()).await
    }
}

fn tui_step(stage: Stage) -> tmrw_tui::FirstStep {
    match stage {
        Stage::Goal => tmrw_tui::FirstStep::Goal,
        Stage::Kind => tmrw_tui::FirstStep::Kind,
        Stage::Autonomy => tmrw_tui::FirstStep::Autonomy,
    }
}

impl tmrw_tui::FirstRunHost for Terminal<'_> {
    fn draft(&self) -> Vec<String> {
        TrackedStore::open(self.root)
            .items()
            .unwrap_or_default()
            .into_iter()
            .filter(|item| item.status == tmrw_work::Status::Proposed)
            .map(|item| item.title)
            .collect()
    }

    fn answer(&self, answer: tmrw_tui::FirstAnswer) -> Result<Option<tmrw_tui::FirstStep>, String> {
        use tmrw_tui::FirstAnswer as Said;
        let answer = match answer {
            Said::Draft(goal) => FirstRunAnswer::Draft { goal },
            Said::Accept => FirstRunAnswer::Accept,
            Said::Kind { greenfield } => FirstRunAnswer::Kind { greenfield },
            Said::Autonomy(index) => FirstRunAnswer::Autonomy {
                level: match index {
                    0 => AutonomyChoice::ValidateAll,
                    2 => AutonomyChoice::Autopilot,
                    _ => AutonomyChoice::ValidateDeliveries,
                },
            },
            Said::Skip => FirstRunAnswer::Skip,
        };
        self::answer(self.root, &answer).map(|next| next.map(tui_step))
    }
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
