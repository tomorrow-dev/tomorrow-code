//! `skillSources` of the settings: which origins of skills the model sees by default (ADR 0025).

use std::collections::HashSet;

use serde_json::Value;

use super::{SkillDef, Visibility};

/// Where a skill or a command comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SkillSource {
    /// Ships in the binary.
    Bundled,
    /// The `.tmrw`, `.agents` and `.claude` of the project and of its group.
    Project,
    /// `~/.config/tmrw` and `~/.claude`.
    User,
    /// `~/.agents`, the skills folder of Codex.
    Codex,
    /// A `command` entry of an `opencode.json`.
    Opencode,
    /// The `.claude/skills` of a directory of `--add-dir`.
    Added,
    /// An enabled plugin.
    Plugin,
    /// An MCP server, or a subfolder of the project.
    Mcp,
}

impl SkillSource {
    /// The sources a user may opt into, by their name in the settings.
    const CHOOSABLE: [(&'static str, SkillSource); 3] = [
        ("bundled", Self::Bundled),
        ("codex", Self::Codex),
        ("opencode", Self::Opencode),
    ];
}

/// The bundled skills tmrw itself is made of: always shown.
const NATIVE: [&str; 3] = ["tmrw", "backlog", "roadmap"];

/// A bundled skill, and the hub skill that covers it: with the hub loaded the bundled one is off.
const COVERED_BY: [(&str, &str); 3] = [
    ("verify", "tomorrow-skills:verify"),
    ("simplify", "tomorrow-skills:code-quality"),
    ("security-review", "tomorrow-security:security"),
];

/// The default visibility of each skill, from its source: the one place that decides it.
#[derive(Debug, Clone, Default)]
pub struct SkillSources {
    chosen: HashSet<SkillSource>,
    covered: HashSet<String>,
}

impl SkillSources {
    /// The `skillSources` arrays of the settings, the most specific first: the first that is an
    /// array wins, whole. `"all"` chooses every source; a value it does not know chooses none.
    pub fn from_settings<'a>(blocks: impl IntoIterator<Item = &'a Value>) -> Self {
        let mut chosen = HashSet::new();
        if let Some(names) = blocks.into_iter().find_map(Value::as_array) {
            for name in names.iter().filter_map(Value::as_str) {
                match name {
                    "all" => chosen.extend(SkillSource::CHOOSABLE.map(|(_, source)| source)),
                    _ => chosen.extend(
                        SkillSource::CHOOSABLE
                            .iter()
                            .filter(|(known, _)| *known == name)
                            .map(|(_, source)| *source),
                    ),
                }
            }
        }
        Self {
            chosen,
            covered: HashSet::new(),
        }
    }

    /// The same, with the bundled skills the hubs among `names`, the loaded skills, cover.
    pub(crate) fn covering<'a>(self, names: impl Iterator<Item = &'a str> + Clone) -> Self {
        let covered = COVERED_BY
            .iter()
            .filter(|(_, hub)| names.clone().any(|name| name == *hub))
            .map(|(bundled, _)| (*bundled).to_owned())
            .collect();
        Self { covered, ..self }
    }

    /// How `def` is shown when no `skillOverrides` entry says.
    pub(crate) fn floor(&self, def: &SkillDef) -> Visibility {
        let source = def.source();
        if source == SkillSource::Bundled && self.covered.contains(def.name()) {
            return Visibility::Off;
        }
        let shown = match source {
            SkillSource::Bundled => NATIVE.contains(&def.name()) || self.chosen.contains(&source),
            SkillSource::Codex | SkillSource::Opencode => self.chosen.contains(&source),
            SkillSource::Project
            | SkillSource::User
            | SkillSource::Added
            | SkillSource::Plugin
            | SkillSource::Mcp => true,
        };
        match shown {
            true => Visibility::On,
            false => Visibility::UserInvocableOnly,
        }
    }
}
