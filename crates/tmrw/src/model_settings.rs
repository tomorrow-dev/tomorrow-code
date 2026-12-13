//! What the settings say of the models, as Claude Code 2.1.330 reads them: `availableModels`
//! restricts `--model`, `/model` and the aliases, `modelOverrides` replaces the ID sent, and
//! `model` is the default model.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use futures::future::BoxFuture;
use futures::stream::BoxStream;
use serde_json::Value;
use tmrw_policy::SettingsFiles;
use tmrw_provider::{
    Capabilities, ClaudeModel, Compacted, ContentBlock, Effort, Provider, ProviderError, Request,
    StreamEvent, SystemNotice,
};

/// The user's settings file of tmrw.
const USER_FILE: &str = "tmrw.jsonc";

/// The keys once read from `~/.config/tmrw/settings.json`.
const LEGACY_KEYS: [&str; 6] = [
    "model",
    "availableModels",
    "modelOverrides",
    "advisorModel",
    "oss_provider",
    "cleanupPeriodDays",
];

/// The `availableModels`, `modelOverrides` and `model` of the settings files, the most specific
/// file winning (`availableModels` of all the files are intersected by the most specific one).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModelSettings {
    available: Option<Vec<String>>,
    overrides: HashMap<String, String>,
    default: Option<String>,
    advisor: Option<String>,
    oss_provider: Option<String>,
    cleanup_days: Option<u64>,
    /// `settings.json` of `~/.config/tmrw`, when it still says something of the models.
    legacy: Option<PathBuf>,
}

impl ModelSettings {
    /// `cleanupPeriodDays: 0`: no transcript is kept, the session stays in memory only.
    pub fn keeps_no_transcripts(&self) -> bool {
        self.cleanup_days == Some(0)
    }

    /// `cleanupPeriodDays`: how long the prompts and transcripts are kept, 30 days when unset.
    pub fn cleanup_days(&self) -> u64 {
        self.cleanup_days.unwrap_or(30)
    }

    /// Reads the settings files of the project `root` and of the user: `tmrw.jsonc` in `tmrw_dir`
    /// (`~/.config/tmrw`) and `settings.json` of Claude Code (`CLAUDE_CONFIG_DIR`, else
    /// `~/.claude`). `settings.json` in `tmrw_dir`, where these keys were once read, still is,
    /// below all the others, with a warning.
    pub fn read(root: &Path, tmrw_dir: &Path) -> Self {
        Self::read_in(root, tmrw_dir, &std::env::vars().collect())
    }

    /// [`Self::read`], `CLAUDE_CONFIG_DIR` and `HOME` taken from `vars`.
    pub fn read_in(root: &Path, tmrw_dir: &Path, vars: &HashMap<String, String>) -> Self {
        let claude_dir = vars
            .get("CLAUDE_CONFIG_DIR")
            .filter(|dir| !dir.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                vars.get("HOME")
                    .map(|home| PathBuf::from(home).join(".claude"))
            });
        let settings = Self::read_from(root, tmrw_dir, claude_dir.as_deref());
        if let Some(legacy) = &settings.legacy {
            static WARNED: AtomicBool = AtomicBool::new(false);
            if !WARNED.swap(true, Ordering::Relaxed) {
                tracing::warn!(
                    "{} is read for the models, but these settings belong in {}: move them there",
                    legacy.display(),
                    tmrw_dir.join(USER_FILE).display()
                );
            }
        }
        settings
    }

    pub(crate) fn read_from(root: &Path, tmrw_dir: &Path, claude_dir: Option<&Path>) -> Self {
        let legacy = tmrw_dir.join("settings.json");
        let mut settings = Self::default();
        if let Some(json) = std::fs::read_to_string(&legacy)
            .ok()
            .and_then(|text| serde_json::from_str::<Value>(&text).ok())
            .filter(|json| LEGACY_KEYS.iter().any(|key| json.get(key).is_some()))
        {
            settings.take(&json);
            settings.legacy = Some(legacy);
        }
        let user = SettingsFiles::read_user_tmrw(tmrw_dir);
        let rest = claude_dir.map_or_else(
            || SettingsFiles::read_project(root),
            |dir| SettingsFiles::read(root, dir),
        );
        for file in user.files().iter().chain(rest.files()) {
            if let Ok(json) = serde_json::from_str::<Value>(file.json()) {
                settings.take(&json);
            }
        }
        settings
    }

    fn take(&mut self, json: &Value) {
        let text = |key: &str| {
            json.get(key)
                .and_then(Value::as_str)
                .filter(|value| !value.trim().is_empty())
                .map(str::to_owned)
        };
        if let Some(list) = json.get("availableModels").and_then(Value::as_array) {
            self.available = Some(
                list.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect(),
            );
        }
        if let Some(days) = json.get("cleanupPeriodDays").and_then(Value::as_u64) {
            self.cleanup_days = Some(days);
        }
        if let Some(map) = json.get("modelOverrides").and_then(Value::as_object) {
            for (model, id) in map {
                if let Some(id) = id.as_str() {
                    self.overrides.insert(model.clone(), id.to_owned());
                }
            }
        }
        if let Some(model) = text("model") {
            self.default = Some(model);
        }
        if let Some(name) = text("oss_provider") {
            self.oss_provider = Some(name);
        }
        if let Some(model) = text("advisorModel") {
            self.advisor = Some(model);
        }
    }

    /// `/advisor <model>|off`: `advisorModel` written into the user's `tmrw.jsonc`.
    ///
    /// # Errors
    /// A message for the user.
    pub fn remember_advisor(tmrw_dir: &Path, model: Option<&str>) -> Result<(), String> {
        let user = tmrw_dir.join(USER_FILE);
        let text = match std::fs::read_to_string(&user) {
            Ok(text) if !text.trim().is_empty() => text,
            Ok(_) => "{}".to_owned(),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => "{}".to_owned(),
            Err(error) => return Err(error.to_string()),
        };
        let mut document = tmrw_config::Document::new(text);
        document
            .set(&["advisorModel"], &model.map_or(Value::Null, Value::from))
            .map_err(|error| error.to_string())?;
        std::fs::create_dir_all(tmrw_dir).map_err(|error| error.to_string())?;
        std::fs::write(user, document.text()).map_err(|error| error.to_string())
    }

    /// The `advisorModel` setting.
    pub fn advisor_model(&self) -> Option<&str> {
        self.advisor.as_deref()
    }

    /// The `oss_provider` setting: the local server `--oss` goes to.
    pub fn oss_provider(&self) -> Option<&str> {
        self.oss_provider.as_deref()
    }

    /// The `model` setting.
    pub fn default_model(&self) -> Option<&str> {
        self.default.as_deref()
    }

    /// Whether `name`, a model or an alias, may be used: always for `default`, else when the list
    /// is absent or names it, its alias, or its family (`opus` allows every Opus).
    pub fn allows(&self, name: &str) -> bool {
        let Some(list) = &self.available else {
            return true;
        };
        let name = name.trim();
        if name.eq_ignore_ascii_case("default") {
            return true;
        }
        let expand = |name: &str| {
            ClaudeModel::alias(name)
                .unwrap_or(name)
                .to_ascii_lowercase()
        };
        let wanted = expand(name);
        list.iter().any(|entry| {
            let entry = entry.trim();
            entry.eq_ignore_ascii_case(name)
                || expand(entry) == wanted
                || (ClaudeModel::alias(entry).is_some()
                    && wanted.contains(&entry.to_ascii_lowercase()))
        })
    }

    /// Whether the settings name `name` as a model of the user's: `model`, `advisorModel`, an
    /// entry of `availableModels`, or a model `modelOverrides` replaces.
    pub fn declares(&self, name: &str) -> bool {
        let name = name.trim();
        let same = |entry: &str| entry.trim().eq_ignore_ascii_case(name);
        self.default.as_deref().is_some_and(same)
            || self.advisor.as_deref().is_some_and(same)
            || self.available.iter().flatten().any(|entry| same(entry))
            || self.overrides.keys().any(|entry| same(entry))
    }

    /// The models of `all` that may be used.
    pub fn filter(&self, all: Vec<String>) -> Vec<String> {
        all.into_iter().filter(|model| self.allows(model)).collect()
    }

    /// The error of a model the list refuses.
    ///
    /// # Errors
    /// Claude Code's message for a model outside `availableModels`.
    pub fn check(&self, name: &str) -> Result<(), String> {
        if self.allows(name) {
            return Ok(());
        }
        let list = self.available.as_deref().unwrap_or_default().join(", ");
        Err(format!(
            "Model '{name}' is not available. Your organization restricts model selection to: {list}"
        ))
    }

    /// Writes the catalog of each provider, one model per line, the ones `availableModels`
    /// refuses left out, and the default model marked.
    ///
    /// # Errors
    /// The error of `out`.
    pub fn list(&self, default: &str, out: &mut impl std::io::Write) -> std::io::Result<()> {
        for provider in [
            tmrw_provider::ANTHROPIC,
            tmrw_provider::OPENAI,
            tmrw_provider::GEMINI,
        ] {
            writeln!(out, "{provider}")?;
            for model in crate::session::catalog(provider) {
                if self.allows(model) {
                    let mark = if *model == default { " (default)" } else { "" };
                    let sent = self
                        .overrides
                        .get(*model)
                        .map_or(String::new(), |id| format!(" -> {id}"));
                    writeln!(out, "  {model}{mark}{sent}")?;
                }
            }
        }
        Ok(())
    }

    /// `provider`, sending the overridden ID in place of each model `modelOverrides` names;
    /// `provider` itself when there is none.
    pub fn wrap(&self, provider: Arc<dyn Provider>) -> Arc<dyn Provider> {
        if self.overrides.is_empty() {
            return provider;
        }
        Arc::new(OverrideProvider {
            inner: provider,
            overrides: self.overrides.clone(),
        })
    }
}

/// A provider that sends the ID `modelOverrides` gives for the model of a request.
struct OverrideProvider {
    inner: Arc<dyn Provider>,
    overrides: HashMap<String, String>,
}

impl Provider for OverrideProvider {
    fn stream(
        &self,
        mut request: Request,
    ) -> BoxStream<'static, Result<StreamEvent, ProviderError>> {
        if let Some(id) = self.overrides.get(&request.model) {
            request.model.clone_from(id);
        }
        self.inner.stream(request)
    }

    fn capabilities(&self, model: &str) -> Capabilities {
        self.inner.capabilities(model)
    }

    fn effort_update(&self, model: &str, effort: Effort) -> Option<ContentBlock> {
        self.inner.effort_update(model, effort)
    }

    fn effort_notice(&self, model: &str, effort: Effort) -> Option<SystemNotice> {
        self.inner.effort_notice(model, effort)
    }

    fn fast_mode(&self, model: &str) -> bool {
        self.inner.fast_mode(model)
    }

    fn efforts(&self, model: &str) -> Vec<Effort> {
        self.inner.efforts(model)
    }

    fn compact(
        &self,
        mut request: Request,
    ) -> BoxFuture<'static, Result<Compacted, ProviderError>> {
        if let Some(id) = self.overrides.get(&request.model) {
            request.model.clone_from(id);
        }
        self.inner.compact(request)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn reads_the_user_files_of_tmrw_and_claude_code() {
        let dir = tempfile::tempdir().unwrap();
        let (root, tmrw, claude) = (
            dir.path().join("p"),
            dir.path().join("tmrw"),
            dir.path().join("claude"),
        );
        write(
            &tmrw.join("tmrw.jsonc"),
            "{\n  // mine\n  \"model\": \"opus\", \"cleanupPeriodDays\": 7 }",
        );
        write(
            &claude.join("settings.json"),
            r#"{"advisorModel": "sonnet", "oss_provider": "ollama"}"#,
        );
        let settings = ModelSettings::read_from(&root, &tmrw, Some(&claude));
        assert_eq!(settings.default_model(), Some("opus"));
        assert_eq!(settings.cleanup_days(), 7);
        assert_eq!(settings.advisor_model(), Some("sonnet"));
        assert_eq!(settings.oss_provider(), Some("ollama"));
        assert_eq!(settings.legacy, None);
    }

    #[test]
    fn the_old_file_is_still_read_below_the_others() {
        let dir = tempfile::tempdir().unwrap();
        let (root, tmrw) = (dir.path().join("p"), dir.path().join("tmrw"));
        write(
            &tmrw.join("settings.json"),
            r#"{"model": "haiku", "availableModels": ["haiku"]}"#,
        );
        write(&tmrw.join("tmrw.jsonc"), r#"{"model": "opus"}"#);
        let settings = ModelSettings::read_from(&root, &tmrw, None);
        assert_eq!(settings.default_model(), Some("opus"));
        assert!(!settings.allows("sonnet"));
        assert_eq!(settings.legacy, Some(tmrw.join("settings.json")));
    }

    #[test]
    fn the_advisor_is_remembered_in_tmrw_jsonc() {
        let dir = tempfile::tempdir().unwrap();
        ModelSettings::remember_advisor(dir.path(), Some("opus")).unwrap();
        let settings = ModelSettings::read_from(dir.path(), dir.path(), None);
        assert_eq!(settings.advisor_model(), Some("opus"));
        assert_eq!(settings.legacy, None);
    }
}
