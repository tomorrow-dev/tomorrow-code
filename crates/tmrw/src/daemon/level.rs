//! The level of autonomy of a project (`docs/reference/autonomy-levels.md`): one choice that sets
//! the permissions of its sessions, its guard profile and its pilot behind it, over settings the
//! older pages showed one by one.

use std::path::Path;

use tmrw_config::{Config, Dirs, Level, Schema, Scope, SettingsStore};
use tmrw_web_types::{Autonomy, AutonomyChoice, Pilot};

/// The level in force for the project at `root`, its settings read in `config_dir`, its sessions
/// at `permission`, its pilot at `pilot`: the level chosen while the older settings still say what
/// it sets, else the one they say. A merge is held unless the project merges by itself (`merge:
/// auto`, which the level « Autopilote » stands for) and its pilot is not « Je valide ».
pub(super) fn in_force_with(
    config_dir: Option<&Path>,
    root: &Path,
    permission: Autonomy,
    pilot: Pilot,
) -> Level {
    let permission = permission_name(permission);
    let Some(config_dir) = config_dir else {
        return Level::derive(permission, "fast", pilot == Pilot::Validate);
    };
    let config = Config::load(root, config_dir);
    let store = SettingsStore::open(Schema::builtin(), root, config_dir);
    let merges_alone = super::trust::merges_alone(&store, root);
    let held = !merges_alone || pilot == Pilot::Validate;
    let guard = config
        .guard_profile_for(root)
        .ok()
        .flatten()
        .unwrap_or_else(|| config.guard_profile().unwrap_or("fast"));
    let chosen = config.project_level(root).ok().flatten();
    Level::in_force(chosen, permission, guard, held)
}

/// [`in_force_with`] for the user's own folders: the pilot is read from the data folder.
pub(crate) fn in_force(root: &Path) -> Level {
    let dirs = Dirs::from_env().ok();
    let pilot = dirs.as_ref().map_or(Pilot::Always, |dirs| {
        super::autopilot::pilot_state(dirs.data(), &root.display().to_string()).1
    });
    in_force_with(
        dirs.as_ref().map(Dirs::config),
        root,
        super::web::autonomy(root),
        pilot,
    )
}

/// The level as the wire says it.
pub(super) fn wire(level: Level) -> AutonomyChoice {
    match level {
        Level::ValidateAll => AutonomyChoice::ValidateAll,
        Level::ValidateDeliveries => AutonomyChoice::ValidateDeliveries,
        Level::Autopilot => AutonomyChoice::Autopilot,
    }
}

/// The level a client chose.
pub(crate) fn from_wire(choice: AutonomyChoice) -> Level {
    match choice {
        AutonomyChoice::ValidateAll => Level::ValidateAll,
        AutonomyChoice::ValidateDeliveries => Level::ValidateDeliveries,
        AutonomyChoice::Autopilot => Level::Autopilot,
    }
}

/// The name of the level in the language of the person, as the terminal and the web say it.
pub(crate) fn name(level: Level, french: bool) -> &'static str {
    match (level, french) {
        (Level::ValidateAll, true) => "Je valide tout",
        (Level::ValidateDeliveries, true) => "Je valide les livraisons",
        (Level::Autopilot, true) => "Autopilote",
        (Level::ValidateAll, false) => "I approve everything",
        (Level::ValidateDeliveries, false) => "I approve deliveries",
        (Level::Autopilot, false) => "Autopilot",
    }
}

/// Chooses `level` for the project at `root`: it is written in the user file, the older settings
/// it replaces (`autonomy` of the project, its `guardProfile`, its `merge`) are set or go with it.
///
/// # Errors
/// A file cannot be read or written.
pub(crate) fn choose(
    user_dir: &Path,
    data: &Path,
    root: &Path,
    level: Level,
) -> Result<(), String> {
    let store = SettingsStore::open(Schema::builtin(), root, user_dir);
    let failed = |error: tmrw_config::SettingsError| error.to_string();
    store
        .set_project_level(root, Some(level.as_str()))
        .map_err(failed)?;
    store.set_project_autonomy(root, None).map_err(failed)?;
    store
        .reset("guardProfile", &Scope::Project)
        .map_err(failed)?;
    if level.holds_merge() {
        store.clear_project_merge(root).map_err(failed)?;
    } else {
        store.set_project_merge(root, "auto").map_err(failed)?;
    }
    // The old « Je valide » pilot stopped everything at one merge; the merge is held now by the
    // project's trust, so the pilot goes on. A pilot cut by hand stays cut.
    let project = root.display().to_string();
    if super::autopilot::pilot_state(data, &project).1 == Pilot::Validate {
        super::autopilot::set_pilot_of(data, &project, Pilot::Always)?;
    }
    Ok(())
}

/// « Toujours » is « Autopilote » (decision of 2026-12-14): turning the pilot of `root` on at
/// `pilot` chooses that level when it is `Always`, so its green deliveries merge by themselves
/// and the earned trust (D4a) no longer holds them. Any other pilot leaves the level as it is:
/// « Je valide » asks each merge.
///
/// # Errors
/// A file cannot be read or written.
pub(crate) fn follow_pilot(
    user_dir: &Path,
    data: &Path,
    root: &Path,
    pilot: Pilot,
) -> Result<(), String> {
    if pilot == Pilot::Always {
        choose(user_dir, data, root, Level::Autopilot)
    } else {
        Ok(())
    }
}

fn permission_name(autonomy: Autonomy) -> &'static str {
    match autonomy {
        Autonomy::Cautious => "cautious",
        Autonomy::Balanced => "balanced",
        Autonomy::Autonomous => "autonomous",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choosing_a_level_replaces_the_older_settings_it_sets() {
        let user = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        let store = SettingsStore::open(Schema::builtin(), project.path(), user.path());
        store
            .set_project_autonomy(project.path(), Some("autonomous"))
            .unwrap();
        store.set("guardProfile", "fast", &Scope::Project).unwrap();

        choose(user.path(), data.path(), project.path(), Level::ValidateAll).unwrap();

        assert_eq!(store.project_autonomy(project.path()).unwrap(), None);
        assert_eq!(
            store.project_level(project.path()).unwrap().as_deref(),
            Some("validate_all")
        );
        let config = Config::load(project.path(), user.path());
        assert_eq!(
            config.project_level(project.path()).ok().flatten(),
            Some(Level::ValidateAll)
        );
        assert_eq!(
            config.project_autonomy(project.path()).ok().flatten(),
            Some("cautious")
        );
        assert_eq!(
            config.guard_profile_for(project.path()).ok().flatten(),
            Some("safe")
        );
        assert_eq!(store.project_merge(project.path()).unwrap(), None);
        assert!(!super::super::trust::merges_alone(&store, project.path()));

        choose(user.path(), data.path(), project.path(), Level::Autopilot).unwrap();
        assert!(super::super::trust::merges_alone(&store, project.path()));
        assert_eq!(
            Config::load(project.path(), user.path())
                .guard_profile_for(project.path())
                .ok()
                .flatten(),
            Some("fast")
        );
    }

    #[test]
    fn choosing_a_level_ends_the_pilot_that_stops_at_one_merge() {
        let user = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        let id = project.path().display().to_string();
        super::super::autopilot::set_pilot_of(data.path(), &id, Pilot::Validate).unwrap();
        choose(
            user.path(),
            data.path(),
            project.path(),
            Level::ValidateDeliveries,
        )
        .unwrap();
        let (on, pilot, _) = super::super::autopilot::pilot_state(data.path(), &id);
        assert!(on);
        assert_eq!(pilot, Pilot::Always);
    }

    #[test]
    fn the_levels_are_named_in_both_languages() {
        for level in Level::ALL {
            assert_ne!(name(level, true), name(level, false));
        }
    }
}
