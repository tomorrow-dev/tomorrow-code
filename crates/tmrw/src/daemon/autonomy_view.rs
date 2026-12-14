//! What the Autonomy screen says of one project that the snapshot and the backlog do not: the
//! level in force, the pause or the stop of its engine, and each setting with where it comes from.

use std::path::Path;

use tmrw_config::{Config, Level, Schema, Scope, SettingsStore};
use tmrw_tui::{AutonomyDialog, Cause, EngineState, SettingRow, Source};
use tmrw_web_types::{
    AutonomyKey, AutonomySetting, AutonomyStopKind, AutonomyView, Pilot, SettingSource,
};
use tmrw_work::{Status, TrackedStore};

/// The Autonomy screen of the project at `root`, its engine state read in `data`, its settings in
/// `config_dir` (`None` when the user's folders are unknown: nothing is said of the settings).
pub(crate) struct AutonomyScreen<'a> {
    data: &'a Path,
    config_dir: Option<&'a Path>,
    root: &'a Path,
    /// The agents the daemon lets the project run at once, when it knows them.
    places: Option<usize>,
}

impl<'a> AutonomyScreen<'a> {
    pub(crate) fn new(data: &'a Path, config_dir: Option<&'a Path>, root: &'a Path) -> Self {
        Self {
            data,
            config_dir,
            root,
            places: None,
        }
    }

    /// The screen that tells `places` as the concurrency of the project: the places the daemon
    /// gives it, the ones its sessions are actually started by.
    pub(crate) fn with_places(self, places: usize) -> Self {
        Self {
            places: Some(places),
            ..self
        }
    }

    pub(crate) fn view(&self) -> AutonomyView {
        let project = self.root.display().to_string();
        let (_, pilot, stop) = super::autopilot::pilot_state(self.data, &project);
        let permission = super::web::autonomy(self.root);
        let level = super::level::in_force_with(self.config_dir, self.root, permission, pilot);
        let chosen = self
            .config_dir
            .and_then(|dir| {
                SettingsStore::open(Schema::builtin(), self.root, dir)
                    .project_level(self.root)
                    .ok()
                    .flatten()
            })
            .is_some();
        let modes = super::autopilot::ModesFile::new(self.data).load();
        let memory = modes.memory(&project);
        let pace = modes.pace(&project);
        AutonomyView {
            project,
            level: super::level::wire(level),
            chosen,
            pilot,
            stop: stop.as_deref().map(super::pilot::Stop::wire),
            memory,
            pace,
            settings: self.settings(level, chosen, pilot),
            git: crate::setup::git_state(self.root),
        }
    }

    /// What `/autonomy` shows in the terminal: the same view as the web screen, the items counted
    /// at each of its six steps.
    pub(crate) fn dialog(&self) -> AutonomyDialog {
        let view = self.view();
        let items = TrackedStore::open(self.root)
            .items()
            .unwrap_or_default()
            .into_iter()
            .filter(|item| item.status != Status::Proposed)
            .collect::<Vec<_>>();
        let mut stages = [0usize; 6];
        for item in &items {
            let proven =
                !item.criteria.is_empty() && item.criteria.iter().all(|c| c.proof.is_some());
            let stage = match item.status {
                Status::Done => 5,
                Status::Test => 4,
                Status::Blocked => 1,
                Status::Todo | Status::Proposed | Status::Framing | Status::Ready => 0,
                Status::Doing if proven => 3,
                Status::Doing => 2,
            };
            stages[stage] += 1;
        }
        let working = items
            .iter()
            .filter(|item| item.status == Status::Doing)
            .count();
        let next = items
            .iter()
            .find(|item| item.status == Status::Todo)
            .map(|item| item.title.clone());
        let stop = view.stop.as_ref();
        let kind = stop.map(|stop| stop.kind);
        let state = if view.pilot == Pilot::Off {
            EngineState::Paused
        } else if kind == Some(AutonomyStopKind::Quota) {
            EngineState::Quota
        } else if matches!(
            kind,
            Some(AutonomyStopKind::Question | AutonomyStopKind::Irreversible)
        ) {
            EngineState::Waiting
        } else if stop.is_some() {
            EngineState::Blocked
        } else if stages[..5].iter().sum::<usize>() == 0 {
            EngineState::Empty
        } else if working > 0 {
            EngineState::Running
        } else {
            EngineState::Ready
        };
        let detail = stop
            .and_then(|stop| stop.detail.clone())
            .unwrap_or_default();
        let conflicts = view.settings.iter().filter(|s| s.chosen.is_some()).count();
        let cautious = view
            .settings
            .iter()
            .any(|s| s.key == AutonomyKey::Permissions && s.value == "cautious");
        let mut causes = Vec::new();
        if view.pilot == Pilot::Off {
            causes.push(Cause::Paused);
        }
        match kind {
            Some(AutonomyStopKind::Question) => causes.push(Cause::Question),
            Some(AutonomyStopKind::Irreversible) => causes.push(Cause::Irreversible),
            Some(AutonomyStopKind::Failures) => causes.push(Cause::Failures(detail.clone())),
            Some(AutonomyStopKind::Quota) => causes.push(Cause::Quota),
            Some(AutonomyStopKind::Sources) => causes.push(Cause::Sources(detail.clone())),
            None => {}
        }
        if kind == Some(AutonomyStopKind::Failures) && cautious {
            causes.push(Cause::Headless);
        }
        if conflicts > 0 {
            causes.push(Cause::Conflict(conflicts));
        }
        if stages[4] > 0 {
            causes.push(Cause::Review(stages[4]));
        }
        if !items.is_empty() {
            if view.git.identity_missing {
                causes.push(Cause::IdentityMissing);
            }
            if !view.git.has_origin && view.git.can_publish {
                causes.push(Cause::NoRemote);
            }
        }
        let key = |key| match key {
            AutonomyKey::Permissions => "permissions",
            AutonomyKey::Merge => "merge",
            AutonomyKey::Guard => "guard",
            AutonomyKey::Concurrency => "concurrency",
        };
        AutonomyDialog {
            project: self
                .root
                .file_name()
                .map_or_else(String::new, |name| name.to_string_lossy().into_owned()),
            state,
            working,
            queued: stages[0],
            next,
            stages,
            causes,
            settings: view
                .settings
                .into_iter()
                .map(|s| SettingRow {
                    key: key(s.key).to_owned(),
                    value: s.value,
                    source: match s.source {
                        SettingSource::Project => Source::Project,
                        SettingSource::Level => Source::Level,
                        SettingSource::Account => Source::Account,
                        SettingSource::Default => Source::Default,
                        SettingSource::Legacy => Source::Legacy,
                    },
                    chosen: s.chosen,
                })
                .collect(),
        }
    }

    /// Pauses the work of the project, or resumes it: the same pause as the web button. Resuming
    /// turns the pilot on « Toujours », which is the level « Autopilote » (`level::follow_pilot`).
    pub(crate) fn pause(&self, paused: bool) -> Result<(), String> {
        let pilot = if paused { Pilot::Off } else { Pilot::Always };
        super::autopilot::ModesFile::new(self.data)
            .set_pilot(&self.root.display().to_string(), pilot)?;
        match self.config_dir {
            Some(dir) => super::level::follow_pilot(dir, self.data, self.root, pilot),
            None => Ok(()),
        }
    }

    fn settings(&self, level: Level, chosen: bool, pilot: Pilot) -> Vec<AutonomySetting> {
        let Some(dir) = self.config_dir else {
            return Vec::new();
        };
        let store = SettingsStore::open(Schema::builtin(), self.root, dir);
        let config = Config::load(self.root, dir);
        let source_of = |key: &str| match store
            .get(key, None)
            .ok()
            .and_then(|effective| effective.decided_by().cloned())
        {
            Some(Scope::Project | Scope::Objective(_)) => SettingSource::Project,
            Some(Scope::User) => SettingSource::Account,
            None => SettingSource::Default,
        };
        let permission = match super::web::autonomy(self.root) {
            tmrw_web_types::Autonomy::Cautious => "cautious",
            tmrw_web_types::Autonomy::Balanced => "balanced",
            tmrw_web_types::Autonomy::Autonomous => "autonomous",
        };
        let held = !super::trust::merges_alone(&store, self.root) || pilot == Pilot::Validate;
        let guard = config
            .guard_profile_for(self.root)
            .ok()
            .flatten()
            .or_else(|| config.guard_profile().ok())
            .unwrap_or("fast");
        let merge_source = if store.project_merge(self.root).ok().flatten().is_some() {
            SettingSource::Project
        } else {
            SettingSource::Default
        };
        // Its own share, else the ceiling of the daemon: never a place it does not have.
        let places = self.places.unwrap_or_else(|| {
            super::web::share_of(self.data, self.root)
                .map_or_else(|| super::web::session_cap(0), |share| share.places())
        });
        let row = |key, value: &str, wanted: &str, own: SettingSource| {
            // A level chosen sets the setting; one that says otherwise is an older setting that wins.
            let (source, chosen_value) = match (chosen, value == wanted) {
                (false, _) => (own, None),
                (true, true) => (SettingSource::Level, None),
                (true, false) => (SettingSource::Legacy, Some(wanted.to_owned())),
            };
            AutonomySetting {
                key,
                value: value.to_owned(),
                source,
                chosen: chosen_value,
            }
        };
        let held_word = |held| if held { "held" } else { "auto" };
        vec![
            row(
                AutonomyKey::Permissions,
                permission,
                level.permission(),
                source_of("autonomy"),
            ),
            row(
                AutonomyKey::Merge,
                held_word(held),
                held_word(level.holds_merge()),
                merge_source,
            ),
            row(
                AutonomyKey::Guard,
                guard,
                level.guard(),
                source_of("guardProfile"),
            ),
            AutonomySetting {
                key: AutonomyKey::Concurrency,
                value: places.to_string(),
                source: source_of("maxConcurrent"),
                chosen: None,
            },
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(root: &Path, user: &Path, data: &Path) -> AutonomyView {
        AutonomyScreen::new(data, Some(user), root).view()
    }

    #[test]
    fn a_level_chosen_sets_its_settings_and_an_older_one_that_wins_is_told() {
        let user = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        super::super::level::choose(user.path(), data.path(), project.path(), Level::Autopilot)
            .unwrap();
        let view = screen(project.path(), user.path(), data.path());
        assert!(view.chosen);
        assert!(
            view.settings
                .iter()
                .filter(|s| s.key != AutonomyKey::Concurrency)
                .all(|s| s.source == SettingSource::Level && s.chosen.is_none()),
            "{:?}",
            view.settings
        );

        let store = SettingsStore::open(Schema::builtin(), project.path(), user.path());
        store.set("guardProfile", "safe", &Scope::Project).unwrap();
        let view = screen(project.path(), user.path(), data.path());
        let guard = view
            .settings
            .iter()
            .find(|s| s.key == AutonomyKey::Guard)
            .unwrap();
        assert_eq!(guard.source, SettingSource::Legacy);
        assert_eq!(guard.value, "safe");
        assert_eq!(guard.chosen.as_deref(), Some("fast"));
    }

    #[test]
    fn a_project_without_a_level_says_it_comes_from_the_defaults() {
        let user = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        let view = screen(project.path(), user.path(), data.path());
        assert!(!view.chosen);
        assert!(view.stop.is_none());
        assert_eq!(view.settings.len(), 4);
        assert!(view.settings.iter().all(|s| s.chosen.is_none()));
    }

    #[test]
    fn the_terminal_screen_pauses_and_says_so() {
        let user = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        let screen = AutonomyScreen::new(data.path(), Some(user.path()), project.path());
        assert_eq!(screen.dialog().state, EngineState::Empty);
        screen.pause(true).unwrap();
        let dialog = screen.dialog();
        assert_eq!(dialog.state, EngineState::Paused);
        assert!(dialog.causes.contains(&Cause::Paused));
        screen.pause(false).unwrap();
        assert_ne!(screen.dialog().state, EngineState::Paused);
    }

    #[test]
    fn resuming_the_pilot_chooses_the_autopilot_level() {
        let user = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        let screen = AutonomyScreen::new(data.path(), Some(user.path()), project.path());
        screen.pause(true).unwrap();
        let store = SettingsStore::open(Schema::builtin(), project.path(), user.path());
        assert!(!super::super::trust::merges_alone(&store, project.path()));
        screen.pause(false).unwrap();
        assert_eq!(
            screen.view().level,
            tmrw_web_types::AutonomyChoice::Autopilot
        );
        assert!(super::super::trust::merges_alone(&store, project.path()));
    }

    #[test]
    fn the_stop_of_the_engine_is_told() {
        let user = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        let id = project.path().display().to_string();
        super::super::autopilot::ModesFile::new(data.path())
            .set_stop(
                &id,
                Some(&super::super::pilot::Stop::Quota(String::new()).reason()),
            )
            .unwrap();
        let view = screen(project.path(), user.path(), data.path());
        assert_eq!(
            view.stop.map(|stop| stop.kind),
            Some(tmrw_web_types::AutonomyStopKind::Quota)
        );
    }
}
