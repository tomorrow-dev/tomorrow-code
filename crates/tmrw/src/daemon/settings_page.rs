//! The Settings page of the web (`GET /api/settings?scope=`, `SetSetting`, `ResetSetting`): the
//! typed schema of `tmrw-config`, read at the user's scope (`global`) or at one project's, the
//! one `/config` and `tmrw config` read too.

use std::path::{Path, PathBuf};

use serde_json::Value;
use tmrw_config::{
    AUTO, Config, Effective, Kind, Lang, Level, Origin, Schema, Scope, SettingsStore,
};
use tmrw_web_types::{
    Control, ControlKind, ScopeInfo, Setting, SettingText, SettingValue, SettingsDoc,
    SettingsSection,
};

/// The id of the user's scope on the page.
const GLOBAL: &str = "global";
/// The setting a project's scope writes in the user's file (`projects.<path>.autonomy`), not in
/// the project's: a repository cannot raise it, the user can for one project.
const AUTONOMY: &str = "autonomy";
/// The level of autonomy of a project (`projects.<path>.level`), one choice over `autonomy`, the
/// guard profile and the pilot: written in the user's file too.
const LEVEL: &str = "level";

/// The settings of the page: the user's, and each project's.
pub(super) struct SettingsPage {
    user_dir: PathBuf,
    data: PathBuf,
    /// The projects of the daemon, by id (their folder).
    projects: Vec<String>,
}

impl SettingsPage {
    pub(super) fn new(user_dir: PathBuf, data: PathBuf, projects: Vec<String>) -> Self {
        Self {
            user_dir,
            data,
            projects,
        }
    }

    /// The store of `scope`, and the scope of the files: a project's id is its folder.
    fn store(&self, scope: &str) -> Result<(SettingsStore, Scope), String> {
        let (cwd, kind) = match scope {
            // No project: the root holds no project file.
            GLOBAL => (PathBuf::from("/"), Scope::User),
            project if self.projects.iter().any(|known| known == project) => {
                (PathBuf::from(project), Scope::Project)
            }
            other => return Err(format!("{other} is not a scope of the settings")),
        };
        let machine = tmrw_config::Probe::new(&self.data).light();
        let store =
            SettingsStore::open(Schema::builtin(), &cwd, &self.user_dir).with_machine(machine);
        Ok((store, kind))
    }

    pub(super) fn doc(&self, scope: &str) -> Result<SettingsDoc, String> {
        let (store, at) = self.store(scope)?;
        let grouped = store.list(None).map_err(|error| error.to_string())?;
        let mut modified = 0;
        let mut toml = String::new();
        let items: Vec<Setting> = grouped
            .into_iter()
            .flat_map(|(_, settings)| settings)
            .filter(|effective| effective.setting().allows(&at))
            .filter_map(|effective| self.item(&effective, &at, scope))
            .map(|item| self.users_own(item, &store, &at, scope))
            .collect();
        for item in items.iter().filter(|item| item.modified) {
            modified += 1;
            toml.push_str(&format!("{} = {}\n", item.key, toml_value(&item.value)));
        }
        let sections = Panel::ALL
            .into_iter()
            .map(|panel| {
                let mut own: Vec<Setting> = items
                    .iter()
                    .filter(|item| Panel::of(&item.key, &at) == panel)
                    .cloned()
                    .collect();
                own.sort_by_key(|item| item.key != LEVEL && item.key != AUTONOMY);
                section(panel, own)
            })
            .filter(|section| !section.items.is_empty())
            .collect();
        let mut scopes = vec![ScopeInfo {
            id: GLOBAL.to_owned(),
            label: "Global".to_owned(),
            parent: None,
            file: store.file_of(&Scope::User).display().to_string(),
            modified: 0,
        }];
        scopes.extend(self.projects.iter().map(|project| {
            ScopeInfo {
                id: project.clone(),
                label: Path::new(project).file_name().map_or_else(
                    || project.clone(),
                    |name| name.to_string_lossy().into_owned(),
                ),
                parent: Some(GLOBAL.to_owned()),
                file: SettingsStore::open(Schema::builtin(), Path::new(project), &self.user_dir)
                    .file_of(&Scope::Project)
                    .display()
                    .to_string(),
                modified: 0,
            }
        }));
        let current = scopes
            .iter_mut()
            .find(|info| info.id == scope)
            .map(|info| {
                info.modified = modified;
                info.clone()
            })
            .ok_or_else(|| format!("{scope} is not a scope of the settings"))?;
        Ok(SettingsDoc {
            scope: current,
            scopes,
            sections,
            toml,
            needs_ticket_source: None,
        })
    }

    /// One row of the page; `None` for a setting the page cannot edit (a table, an object).
    fn item(&self, effective: &Effective, at: &Scope, scope: &str) -> Option<Setting> {
        let setting = effective.setting();
        let control = control(setting.kind(), effective)?;
        let value = match effective.value() {
            Some(value) if setting.is_auto(value) => SettingValue::Auto,
            Some(Value::Bool(on)) => SettingValue::Bool { v: *on },
            Some(Value::Number(number)) if number.is_i64() => SettingValue::Number {
                v: number.as_i64().unwrap_or_default(),
            },
            Some(Value::Array(items)) => SettingValue::List {
                v: items
                    .iter()
                    .filter_map(|item| item.as_str().map(str::to_owned))
                    .collect(),
            },
            Some(Value::String(text)) => SettingValue::Text { v: text.clone() },
            Some(other) => SettingValue::Text {
                v: other.to_string(),
            },
            None => match setting.kind() {
                Kind::List => SettingValue::List { v: Vec::new() },
                _ => SettingValue::Text { v: String::new() },
            },
        };
        let from = match effective.origin() {
            Origin::Default => "default".to_owned(),
            Origin::Scopes(scopes) => match scopes.last() {
                Some(Scope::User) | None => GLOBAL.to_owned(),
                Some(Scope::Project) => self.project_of(scope),
                Some(Scope::Objective(id)) => id.clone(),
            },
        };
        let text = |lang: Lang| SettingText {
            title: setting.title(lang),
            plain: setting.plain(lang),
            detail: setting.description(lang).to_owned(),
            placeholder: setting.placeholder(lang),
            unit: setting.unit(lang).map(str::to_owned),
        };
        Some(Setting {
            key: setting.key().to_owned(),
            label: setting.label(Lang::Fr).to_owned(),
            hint: setting.description(Lang::Fr).to_owned(),
            fr: Some(text(Lang::Fr)),
            en: Some(text(Lang::En)),
            control,
            modified: effective.decided_by() == Some(at),
            value,
            from,
            wide: matches!(
                setting.kind(),
                Kind::List | Kind::Text { .. } | Kind::AutoText
            ),
        })
    }

    /// `autonomy` at a project's scope: the user's level for the project when there is one.
    fn users_own(
        &self,
        mut item: Setting,
        store: &SettingsStore,
        at: &Scope,
        scope: &str,
    ) -> Setting {
        if *at != Scope::Project {
            return item;
        }
        if item.key == LEVEL {
            let root = Path::new(scope);
            let (_, pilot, _) = super::autopilot::pilot_state(&self.data, scope);
            let config = Config::load(root, &self.user_dir);
            let permission = config
                .project_autonomy(root)
                .ok()
                .flatten()
                .or_else(|| config.autonomy().ok())
                .unwrap_or("cautious");
            let level = super::level::in_force_with(
                Some(&self.user_dir),
                root,
                super::web::autonomy_level(permission),
                pilot,
            );
            item.value = SettingValue::Text {
                v: level.as_str().to_owned(),
            };
            item.modified = store.project_level(root).ok().flatten().is_some();
            item.from = scope.to_owned();
            return item;
        }
        if item.key != AUTONOMY {
            return item;
        }
        if let Ok(Some(level)) = store.project_autonomy(Path::new(scope)) {
            item.value = SettingValue::Text { v: level };
            item.modified = true;
            item.from = scope.to_owned();
        }
        item
    }

    /// The project a value read at `scope` comes from: `scope` itself when it is a project.
    fn project_of(&self, scope: &str) -> String {
        match scope {
            GLOBAL => GLOBAL.to_owned(),
            project => project.to_owned(),
        }
    }

    /// `SetSetting`: the value the page sent, checked by the schema, in the file of `scope`.
    pub(super) fn set(&self, scope: &str, key: &str, value: &SettingValue) -> Result<(), String> {
        let (store, at) = self.store(scope)?;
        if key == LEVEL && at == Scope::Project {
            let level = match value {
                SettingValue::Text { v } => Level::parse(v),
                _ => None,
            }
            .ok_or("level is validate_all, validate_deliveries or autopilot")?;
            return super::level::choose(&self.user_dir, &self.data, Path::new(scope), level);
        }
        if key == AUTONOMY && at == Scope::Project {
            let SettingValue::Text { v } = value else {
                return Err("autonomy is cautious, balanced or autonomous".to_owned());
            };
            return store
                .set_project_autonomy(Path::new(scope), Some(v))
                .map_err(|error| error.to_string());
        }
        let setting = store
            .schema()
            .get(key)
            .ok_or_else(|| format!("{key} is not a setting"))?;
        let raw = match value {
            SettingValue::Auto => AUTO.to_owned(),
            SettingValue::Bool { v } => v.to_string(),
            SettingValue::Number { v } => v.to_string(),
            SettingValue::List { v } => serde_json::to_string(v).unwrap_or_default(),
            SettingValue::Text { v } => match setting.kind() {
                Kind::Text { .. } | Kind::Choice { .. } | Kind::AutoText => v.clone(),
                _ => v.trim().to_owned(),
            },
        };
        store.set(key, &raw, &at).map_err(|error| error.to_string())
    }

    /// `ResetSetting`: the value set at `scope` goes; the one above applies again.
    pub(super) fn reset(&self, scope: &str, key: &str) -> Result<(), String> {
        let (store, at) = self.store(scope)?;
        if key == LEVEL && at == Scope::Project {
            return store
                .set_project_level(Path::new(scope), None)
                .map_err(|error| error.to_string());
        }
        if key == AUTONOMY && at == Scope::Project {
            return store
                .set_project_autonomy(Path::new(scope), None)
                .map_err(|error| error.to_string());
        }
        store
            .reset(key, &at)
            .map(drop)
            .map_err(|error| error.to_string())
    }
}

/// The five groups of the page, by what a person wants to do, and what is rarely touched.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Panel {
    Autonomy,
    Look,
    Notifications,
    Account,
    Privacy,
    Advanced,
}

impl Panel {
    /// In the order shown.
    const ALL: [Panel; 6] = [
        Self::Autonomy,
        Self::Look,
        Self::Notifications,
        Self::Account,
        Self::Privacy,
        Self::Advanced,
    ];

    /// The group of the setting `key` read at `at`: the level of autonomy of a project, or the
    /// autonomy of the user; the finer ones are in « Avancé ».
    fn of(key: &str, at: &Scope) -> Self {
        match key {
            LEVEL => Self::Autonomy,
            AUTONOMY if *at == Scope::User => Self::Autonomy,
            "budget" => Self::Autonomy,
            "lang" | "prefersReducedMotion" => Self::Look,
            "notifications.push.question"
            | "notifications.push.permission"
            | "notifications.push.failure"
            | "notifications.push.batch"
            | "channels.quietHours" => Self::Notifications,
            "account" => Self::Account,
            "cleanupPeriodDays" => Self::Privacy,
            _ => Self::Advanced,
        }
    }

    /// The id, the icon, and the name in French and in English.
    fn parts(self) -> (&'static str, &'static str, &'static str, &'static str) {
        match self {
            Self::Autonomy => ("autonomie", "bot", "Autonomie", "Autonomy"),
            Self::Look => (
                "apparence",
                "contrast",
                "Apparence et langue",
                "Appearance and language",
            ),
            Self::Notifications => ("notifications", "zap", "Notifications", "Notifications"),
            Self::Account => ("compte", "gauge", "Compte et offre", "Account and plan"),
            Self::Privacy => (
                "confidentialite",
                "layers",
                "Confidentialité et données",
                "Privacy and data",
            ),
            Self::Advanced => ("avance", "server", "Avancé", "Advanced"),
        }
    }
}

/// The section of the page for `panel`.
fn section(panel: Panel, items: Vec<Setting>) -> SettingsSection {
    let (id, icon, fr, en) = panel.parts();
    SettingsSection {
        id: id.to_owned(),
        icon: icon.to_owned(),
        name: fr.to_owned(),
        name_en: Some(en.to_owned()),
        desc: String::new(),
        items,
    }
}

/// How the page edits a setting of `kind`; `None` when it cannot.
fn control(kind: &Kind, effective: &Effective) -> Option<Control> {
    let mut control = Control {
        kind: ControlKind::Text,
        options: Vec::new(),
        mono: false,
        min: None,
        max: None,
        step: None,
        unit: None,
        auto: None,
        link: None,
    };
    match *kind {
        Kind::Text { .. } | Kind::AutoText => {}
        Kind::Bool { .. } => control.kind = ControlKind::Switch,
        Kind::Integer { min, max, .. } | Kind::AutoInteger { min, max } => {
            control.kind = ControlKind::Number;
            control.min = Some(min);
            control.max = Some(max);
            control.step = Some(1);
            if matches!(kind, Kind::AutoInteger { .. }) {
                control.auto = effective.resolved().and_then(Value::as_i64);
            }
        }
        Kind::Choice { options, .. } => {
            control.kind = match options.len() {
                0..=3 => ControlKind::Seg,
                _ => ControlKind::Select,
            };
            control.options = options.iter().map(|option| (*option).to_owned()).collect();
        }
        Kind::List => {
            control.kind = ControlKind::Tags;
            control.mono = true;
        }
        Kind::Usd => {
            control.mono = true;
            control.unit = Some("$".to_owned());
        }
        Kind::Table | Kind::Object | Kind::Section | Kind::Number { .. } => return None,
    }
    Some(control)
}

fn toml_value(value: &SettingValue) -> String {
    match value {
        SettingValue::Text { v } => format!("{v:?}"),
        SettingValue::Bool { v } => v.to_string(),
        SettingValue::Number { v } => v.to_string(),
        SettingValue::Auto => "\"auto\"".to_owned(),
        SettingValue::List { v } => format!("{v:?}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_set_on_the_page_is_read_back_modified_then_reset() {
        let home = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        let id = project.path().display().to_string();
        let page = SettingsPage::new(
            home.path().join("tmrw"),
            home.path().join("data"),
            vec![id.clone()],
        );

        let doc = page.doc(GLOBAL).unwrap();
        assert_eq!(doc.scope.id, GLOBAL);
        assert_eq!(doc.scopes.len(), 2);
        assert!(doc.toml.is_empty());
        let lang = doc
            .sections
            .iter()
            .flat_map(|section| &section.items)
            .find(|item| item.key == "lang")
            .expect("lang is on the page");
        assert_eq!(lang.from, "default");
        assert!(!lang.modified);

        page.set(GLOBAL, "lang", &SettingValue::Text { v: "fr".into() })
            .unwrap();
        let doc = page.doc(GLOBAL).unwrap();
        assert_eq!(doc.scope.modified, 1);
        assert_eq!(doc.toml, "lang = \"fr\"\n");
        let project_doc = page.doc(&id).unwrap();
        let inherited = project_doc
            .sections
            .iter()
            .flat_map(|section| &section.items)
            .find(|item| item.key == "lang");
        if let Some(inherited) = inherited {
            assert_eq!(inherited.from, GLOBAL);
            assert!(!inherited.modified);
        }

        page.reset(GLOBAL, "lang").unwrap();
        assert!(page.doc(GLOBAL).unwrap().toml.is_empty());
        assert!(page.doc("/nowhere").is_err());
        assert!(
            page.set(
                GLOBAL,
                "lang",
                &SettingValue::Text {
                    v: "klingon".into()
                }
            )
            .is_err()
        );
    }

    #[test]
    fn the_level_of_a_project_is_one_choice_that_sets_the_older_settings() {
        let home = tempfile::tempdir().unwrap();
        std::fs::create_dir(home.path().join("data")).unwrap();
        let project = tempfile::tempdir().unwrap();
        let id = project.path().display().to_string();
        let page = SettingsPage::new(
            home.path().join("tmrw"),
            home.path().join("data"),
            vec![id.clone()],
        );
        let level = |page: &SettingsPage| {
            page.doc(&id)
                .unwrap()
                .sections
                .into_iter()
                .flat_map(|section| section.items)
                .find(|item| item.key == LEVEL)
                .expect("level is on the page")
        };

        // Nothing chosen: cautious sessions and a merge that asks (D4a) add up to « Je valide tout »,
        // and it is not a value set here.
        let item = level(&page);
        assert_eq!(
            item.value,
            SettingValue::Text {
                v: "validate_all".into()
            }
        );
        assert!(!item.modified);

        page.set(
            &id,
            LEVEL,
            &SettingValue::Text {
                v: "validate_all".into(),
            },
        )
        .unwrap();
        let item = level(&page);
        assert_eq!(
            item.value,
            SettingValue::Text {
                v: "validate_all".into()
            }
        );
        assert!(item.modified);
        assert!(
            !project.path().join(".tmrw").exists(),
            "nothing in the repository"
        );
        assert!(
            page.set(
                &id,
                LEVEL,
                &SettingValue::Text {
                    v: "reckless".into()
                }
            )
            .is_err()
        );

        page.reset(&id, LEVEL).unwrap();
        assert!(!level(&page).modified);
    }

    #[test]
    fn the_autonomy_of_a_project_is_written_in_the_user_file() {
        let home = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        let id = project.path().display().to_string();
        let page = SettingsPage::new(
            home.path().join("tmrw"),
            home.path().join("data"),
            vec![id.clone()],
        );
        let level = |page: &SettingsPage| {
            page.doc(&id)
                .unwrap()
                .sections
                .into_iter()
                .flat_map(|section| section.items)
                .find(|item| item.key == AUTONOMY)
                .expect("autonomy is on the page")
        };

        page.set(
            &id,
            AUTONOMY,
            &SettingValue::Text {
                v: "autonomous".into(),
            },
        )
        .unwrap();
        let item = level(&page);
        assert_eq!(
            item.value,
            SettingValue::Text {
                v: "autonomous".into()
            }
        );
        assert!(item.modified);
        assert!(
            !project.path().join(".tmrw").exists(),
            "nothing in the repository"
        );
        let user = std::fs::read_to_string(home.path().join("tmrw/tmrw.jsonc")).unwrap();
        assert!(user.contains(&id), "{user}");

        page.reset(&id, AUTONOMY).unwrap();
        assert!(!level(&page).modified);
    }

    #[test]
    fn the_page_puts_autonomy_first_and_the_rare_settings_last() {
        let home = tempfile::tempdir().unwrap();
        std::fs::create_dir(home.path().join("data")).unwrap();
        let project = tempfile::tempdir().unwrap();
        let id = project.path().display().to_string();
        let page = SettingsPage::new(
            home.path().join("tmrw"),
            home.path().join("data"),
            vec![id.clone()],
        );
        for scope in [GLOBAL, id.as_str()] {
            let doc = page.doc(scope).unwrap();
            let ids: Vec<&str> = doc.sections.iter().map(|s| s.id.as_str()).collect();
            assert_eq!(ids.first(), Some(&"autonomie"), "{ids:?}");
            assert_eq!(ids.last(), Some(&"avance"), "{ids:?}");
            let first = &doc.sections[0].items[0];
            assert_eq!(first.key, if scope == GLOBAL { AUTONOMY } else { LEVEL });
            for item in doc.sections.iter().flat_map(|s| &s.items) {
                let text = item.en.as_ref().expect("a plain text in English");
                assert!(!text.title.is_empty() && text.plain.chars().count() <= 120);
            }
        }
    }
}
