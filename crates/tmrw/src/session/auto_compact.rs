//! Claude Code's switches for the automatic compaction: the setting `autoCompactEnabled`, the
//! most specific settings file first, and the variables `DISABLE_AUTO_COMPACT` and
//! `DISABLE_COMPACT`, which come before the files. Only the automatic rewriting stops: the
//! commands (`/compact`) and the hard ceiling of the window stay (see `Autocompact::Off`).

use std::collections::HashMap;
use std::path::Path;

use serde_json::Value;
use tmrw_policy::SettingsFiles;

/// Whether the variables `vars` or the settings of the project `root` and of the user's
/// `config_dir` turn the automatic compaction off.
pub(super) fn disabled(
    root: &Path,
    config_dir: Option<&Path>,
    vars: &HashMap<String, String>,
    layers: &tmrw_policy::SettingLayers,
) -> bool {
    let flag = |name: &str| {
        vars.get(name).is_some_and(|value| {
            matches!(
                value.trim().to_ascii_lowercase().as_str(),
                "1" | "true" | "yes" | "on"
            )
        })
    };
    if flag("DISABLE_AUTO_COMPACT") || flag("DISABLE_COMPACT") {
        return true;
    }
    let Some(config_dir) = config_dir else {
        return false;
    };
    let found = layers.apply(SettingsFiles::read(root, config_dir));
    // From the most specific: the first value found wins.
    found
        .files()
        .iter()
        .rev()
        .find_map(|file| {
            serde_json::from_str::<Value>(file.json())
                .ok()?
                .get("autoCompactEnabled")?
                .as_bool()
        })
        .is_some_and(|enabled| !enabled)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn vars(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect()
    }

    #[test]
    fn the_setting_and_the_variables_turn_the_automatic_compaction_off() {
        let dir = tempfile::tempdir().unwrap();
        let (root, config) = (dir.path().join("p"), dir.path().join("c"));
        fs::create_dir_all(root.join(".claude")).unwrap();
        fs::create_dir_all(&config).unwrap();
        let read = |pairs: &[(&str, &str)]| {
            disabled(&root, Some(&config), &vars(pairs), &Default::default())
        };
        assert!(!read(&[]), "on by default, as in Claude Code");

        fs::write(
            config.join("settings.json"),
            r#"{"autoCompactEnabled": false}"#,
        )
        .unwrap();
        assert!(read(&[]));
        fs::write(
            root.join(".claude/settings.local.json"),
            r#"{"autoCompactEnabled": true}"#,
        )
        .unwrap();
        assert!(!read(&[]), "the most specific file wins");

        assert!(read(&[("DISABLE_AUTO_COMPACT", "1")]));
        assert!(read(&[("DISABLE_COMPACT", "true")]));
        assert!(!read(&[("DISABLE_AUTO_COMPACT", "0")]));
    }
}
