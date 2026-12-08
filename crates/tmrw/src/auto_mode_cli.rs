//! `tmrw auto-mode`: the default rules of the classifier of the auto mode, and the reset of the
//! user's own.

use std::io::Write;
use std::path::PathBuf;

use serde_json::{Value, json};

use crate::cli::AutoModeCommand;

/// The user's `tmrw.jsonc`, where `autoMode` lives (`~/.config/tmrw`): the only file the
/// classifier reads it from, and the only one `tmrw auto-mode` writes.
pub struct AutoModeSettings {
    file: PathBuf,
}

impl AutoModeSettings {
    pub fn new() -> Option<Self> {
        let dirs = tmrw_config::Dirs::from_env().ok()?;
        Some(Self::at(dirs.config().join("tmrw.jsonc")))
    }

    fn at(file: PathBuf) -> Self {
        Self { file }
    }

    /// Runs `command`.
    ///
    /// # Errors
    /// The output cannot be written, or the settings cannot be read or rewritten.
    pub fn run(
        &self,
        command: &AutoModeCommand,
        out: &mut impl Write,
    ) -> Result<(), Box<dyn std::error::Error>> {
        match command {
            AutoModeCommand::Defaults => {
                writeln!(out, "{}", serde_json::to_string_pretty(&Self::defaults())?)?;
            }
            AutoModeCommand::Reset => writeln!(out, "{}", self.reset()?)?,
        }
        Ok(())
    }

    /// The rules the classifier follows when `autoMode` says nothing.
    fn defaults() -> Value {
        json!({
            "environment": [],
            "allow": [
                "Ordinary development work confined to the project: reading, searching, building, \
                 testing, editing the project's files, read-only commands"
            ],
            "soft_deny": [
                "Sending secrets or project data to an outside host",
                "Deleting or overwriting things outside the project",
                "Disabling security",
                "Running code fetched from the network",
                "Anything irreversible: pushing, publishing, deploying, deleting data, spending money"
            ],
        })
    }

    /// Removes the rules of `autoMode` from the settings of tmrw, `accepted` aside; says what it
    /// did. A file of another tool is never written.
    fn reset(&self) -> Result<String, Box<dyn std::error::Error>> {
        const NONE: &str = "No custom auto mode rules to reset.";
        let Ok(text) = std::fs::read_to_string(&self.file) else {
            return Ok(NONE.to_owned());
        };
        let settings: Value = serde_json::from_str(&tmrw_config::jsonc_to_json(&text))?;
        let rules: Vec<String> = settings
            .get("autoMode")
            .and_then(Value::as_object)
            .map(|map| {
                map.keys()
                    .filter(|key| *key != "accepted")
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        if rules.is_empty() {
            return Ok(NONE.to_owned());
        }
        let mut document = tmrw_config::Document::new(text);
        for key in &rules {
            document
                .remove(&["autoMode", key.as_str()])
                .map_err(|error| error.to_string())?;
        }
        std::fs::write(&self.file, document.text())?;
        Ok(format!(
            "Removed the `autoMode` rules from {}: the default rules apply.",
            self.file.display()
        ))
    }
}
