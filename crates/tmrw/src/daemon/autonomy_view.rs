//! What the Autonomy screen says of one project that the snapshot and the backlog do not: the
//! level in force, the pause or the stop of its engine, and each setting with where it comes from.

use std::path::Path;

use tmrw_config::{Config, Level, Schema, Scope, SettingsStore};
use tmrw_web_types::{AutonomyKey, AutonomySetting, AutonomyView, Pilot, SettingSource};

/// The Autonomy screen of the project at `root`, its engine state read in `data`, its settings in
/// `config_dir` (`None` when the user's folders are unknown: nothing is said of the settings).
pub(super) struct AutonomyScreen<'a> {
    data: &'a Path,
    config_dir: Option<&'a Path>,
    root: &'a Path,
}

impl<'a> AutonomyScreen<'a> {
    pub(super) fn new(data: &'a Path, config_dir: Option<&'a Path>, root: &'a Path) -> Self {
        Self {
            data,
            config_dir,
            root,
        }
    }

    pub(super) fn view(&self) -> AutonomyView {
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
        AutonomyView {
            project,
            level: super::level::wire(level),
            chosen,
            pilot,
            stop: stop.as_deref().map(super::pilot::Stop::wire),
            settings: self.settings(level, chosen, pilot),
        }
    }

    fn settings(&self, level: Level, chosen: bool, pilot: Pilot) -> Vec<AutonomySetting> {
        let Some(dir) = self.config_dir else {
            return Vec::new();
        };
        let store = SettingsStore::open(Schema::builtin(), self.root, dir);
        let config = Config::load(self.root, dir);
        let source_of = |key: &str| {
            match store
                .get(key, None)
                .ok()
                .and_then(|effective| effective.decided_by().cloned())
            {
                Some(Scope::Project | Scope::Objective(_)) => SettingSource::Project,
                Some(Scope::User) => SettingSource::Account,
                None => SettingSource::Default,
            }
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
        let places = super::web::share_of(self.data, self.root).map_or(1, |share| share.places());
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
