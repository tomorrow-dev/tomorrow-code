//! The method a mission follows: the built-in one, or the one a plugin brings under
//! `tomorrow.method` (spec 3). The mechanics (proofs, boundary, cold reviewer, worktrees, budgets)
//! stay the engine's either way; the method only says which skill each phase calls.

use std::path::{Path, PathBuf};

use serde_json::Value;

/// The phases a method names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MethodPhase {
    Frame,
    Deliver,
    Verify,
    Review,
}

impl MethodPhase {
    const ALL: [(Self, &'static str); 4] = [
        (Self::Frame, "frame"),
        (Self::Deliver, "deliver"),
        (Self::Verify, "verify"),
        (Self::Review, "review"),
    ];

    /// The name of the phase, as `tomorrow.method` writes it.
    pub fn name(self) -> &'static str {
        Self::ALL[self as usize].1
    }

    /// The phase of that name, if there is one.
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .find(|(_, known)| *known == name)
            .map(|(phase, _)| *phase)
    }
}

/// The skills of a plugin, one per phase it names.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PluginMethod {
    plugin: String,
    skills: [Option<String>; 4],
    /// The plugin's folder, where its skills are read from; unknown, the phase only names them.
    root: Option<PathBuf>,
}

impl PluginMethod {
    fn skill(&self, phase: MethodPhase) -> Option<&str> {
        self.skills[phase as usize].as_deref()
    }

    /// The skill of `phase` on disk: `skills/<name>` below the plugin's folder.
    fn hub(&self, phase: MethodPhase) -> Option<Hub> {
        let skill = self.skill(phase)?;
        let folder = skill.rsplit(':').next().unwrap_or(skill);
        Hub::open(
            &self.plugin,
            &self.root.as_ref()?.join("skills").join(folder),
        )
    }

    /// `/plugin:skill`, the way the Skill tool calls it.
    fn call(&self, skill: &str) -> String {
        format!("/{}", self.qualified(skill))
    }

    /// `plugin:skill`, with the plugin's name when the skill carries none.
    fn qualified(&self, skill: &str) -> String {
        if skill.contains(':') {
            skill.to_owned()
        } else {
            format!("{}:{skill}", self.plugin)
        }
    }
}

/// A skill of a plugin on disk, with the plugin's name: `plugin:skill` for the Skill tool.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hub {
    name: String,
    dir: PathBuf,
}

impl Hub {
    /// The skill in `dir` (a folder with a `SKILL.md`) of the plugin `plugin`.
    pub fn open(plugin: &str, dir: &Path) -> Option<Self> {
        let skill = dir.file_name()?.to_str()?;
        dir.join("SKILL.md").is_file().then(|| Self {
            name: format!("{plugin}:{skill}"),
            dir: dir.to_path_buf(),
        })
    }

    /// `plugin:skill`.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Whether it is a hub (tomorrow-skills 3): it ships a `checklist.md` of what "done" means.
    pub fn is_hub(&self) -> bool {
        self.dir.join("checklist.md").is_file()
    }

    /// The capability the visual quality of an item looks for: a hub whose description, before
    /// its `Not for`, says it proves interfaces with screenshots. Never its name, which changes
    /// between versions (`tomorrow-skills:design` became `tomorrow-ui:frontend-ui` in 3.0).
    pub fn proves_interfaces(&self) -> bool {
        self.is_hub()
            && self
                .description()
                .split(" Not for ")
                .next()
                .is_some_and(|scope| scope.to_lowercase().contains("screenshot"))
    }

    /// Its core (ADR 0025): what tmrw injects for the phase it serves in place of its whole
    /// body. The first that exists: `core.md`; the section of `SKILL.md` between `<!-- core -->`
    /// and `<!-- /core -->`; else, the hubs of tomorrow-skills 3.0 declaring none, the opening of
    /// `SKILL.md` (its iron law) with its sections of rules and steps, then `checklist.md`. Its
    /// notes for tmrw (`harness/tmrw.md`) and the index of its references follow. `None` when the
    /// skill cannot be read.
    pub fn core(&self) -> Option<String> {
        let body = std::fs::read_to_string(self.dir.join("SKILL.md")).ok()?;
        let body = strip_front_matter(&body);
        let mut core = match std::fs::read_to_string(self.dir.join("core.md")) {
            Ok(core) => core.trim().to_owned(),
            Err(_) => match marked_core(body) {
                Some(core) => core.trim().to_owned(),
                None => {
                    let mut core = rule_sections(body);
                    if let Ok(checklist) = std::fs::read_to_string(self.dir.join("checklist.md")) {
                        core.push_str("\n\n");
                        core.push_str(checklist.trim());
                    }
                    core
                }
            },
        };
        if let Ok(harness) = std::fs::read_to_string(self.dir.join("harness").join("tmrw.md")) {
            core.push_str("\n\n");
            core.push_str(harness.trim());
        }
        let mut references: Vec<PathBuf> = std::fs::read_dir(self.dir.join("references"))
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|extension| extension == "md"))
            .collect();
        references.sort();
        if !references.is_empty() {
            core.push_str("\n\nReferences, read on demand:");
            for reference in references {
                core.push_str(&format!("\n- `{}`", reference.display()));
            }
        }
        Some(core)
    }

    /// The `description` of the front matter of its `SKILL.md`.
    fn description(&self) -> String {
        std::fs::read_to_string(self.dir.join("SKILL.md"))
            .unwrap_or_default()
            .lines()
            .skip(1)
            .take_while(|line| line.trim() != "---")
            .find_map(|line| line.strip_prefix("description:"))
            .map(|text| text.trim().trim_matches('"').to_owned())
            .unwrap_or_default()
    }
}

/// The headings of the sections of a `SKILL.md` without a marked core that the core keeps: its
/// rules, laws, red flags, steps, loop and how it runs under a harness.
const CORE_SECTIONS: [&str; 6] = ["rule", "law", "red flag", "step", "loop", "harness"];

/// `text` without its front matter (`---` … `---`).
fn strip_front_matter(text: &str) -> &str {
    text.strip_prefix("---")
        .and_then(|rest| rest.split_once("\n---"))
        .map_or(text, |(_, body)| body.trim_start_matches(['-', '\n']))
}

/// The section of `body` between `<!-- core -->` and `<!-- /core -->`.
fn marked_core(body: &str) -> Option<&str> {
    let (_, rest) = body.split_once("<!-- core -->")?;
    Some(
        rest.split_once("<!-- /core -->")
            .map_or(rest, |(core, _)| core),
    )
}

/// The opening of `body`, up to its first `## `, and those of its sections whose heading names
/// one of [`CORE_SECTIONS`].
fn rule_sections(body: &str) -> String {
    let mut sections = body.split("\n## ");
    let mut core = sections.next().unwrap_or_default().trim().to_owned();
    for section in sections {
        let heading = section.lines().next().unwrap_or_default().to_lowercase();
        if CORE_SECTIONS.iter().any(|word| heading.contains(word)) {
            core.push_str("\n\n## ");
            core.push_str(section.trim_end());
        }
    }
    core
}

/// What a mission follows: the built-in method, or a plugin's, which replaces it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Method {
    #[default]
    Builtin,
    Plugin(PluginMethod),
}

impl Method {
    /// Reads `tomorrow.method` of the manifest of `plugin`. No `tomorrow` block, or no `method`
    /// in it: `None`. A `version` the engine does not know ignores the whole block, with a
    /// warning pushed to `warnings`; so does a `method` that is not an object of skill names.
    pub fn from_manifest(
        plugin: &str,
        manifest: &Value,
        warnings: &mut Vec<String>,
    ) -> Option<Self> {
        let block = manifest.get("tomorrow")?;
        let Some(block) = block.as_object() else {
            warnings.push(format!(
                "plugin {plugin}: tomorrow is not an object, ignored"
            ));
            return None;
        };
        if !block.is_empty() && block.get("version").and_then(Value::as_i64) != Some(1) {
            warnings.push(format!(
                "plugin {plugin}: tomorrow.version is missing or unknown, the block is ignored"
            ));
            return None;
        }
        let method = block.get("method")?;
        let Some(method) = method.as_object() else {
            warnings.push(format!(
                "plugin {plugin}: tomorrow.method is not an object, ignored"
            ));
            return None;
        };
        let mut skills: [Option<String>; 4] = Default::default();
        for (phase, name) in MethodPhase::ALL {
            skills[phase as usize] = method.get(name).and_then(Value::as_str).map(str::to_owned);
        }
        for key in method.keys() {
            if MethodPhase::ALL.iter().all(|(_, name)| name != key) {
                warnings.push(format!(
                    "plugin {plugin}: tomorrow.method.{key} is unknown, ignored"
                ));
            }
        }
        Some(Self::Plugin(PluginMethod {
            plugin: plugin.to_owned(),
            skills,
            root: None,
        }))
    }

    /// The method, its plugin read from `root`: each phase then carries the core of its skill.
    pub fn at(self, root: &Path) -> Self {
        match self {
            Self::Plugin(method) => Self::Plugin(PluginMethod {
                root: Some(root.to_path_buf()),
                ..method
            }),
            Self::Builtin => Self::Builtin,
        }
    }

    /// The skill of `phase` as `plugin:skill`, without the `/`; none for the built-in method.
    pub fn skill_of(&self, phase: MethodPhase) -> Option<String> {
        match self {
            Self::Plugin(method) => method.skill(phase).map(|skill| method.qualified(skill)),
            Self::Builtin => None,
        }
    }

    /// What opens a phase's task, once per session: for a plugin's method the core of the
    /// phase's skill (ADR 0025), its rules, its checklist of "done" and the index of its
    /// references, never its whole body; the name of the skill alone when its core cannot be
    /// read; nothing for a phase it leaves out; the built-in guidance otherwise.
    pub fn directive(&self, phase: MethodPhase) -> Option<String> {
        match self {
            Self::Plugin(method) => method.skill(phase).map(|skill| {
                let call = method.call(skill);
                match method.hub(phase).and_then(|hub| hub.core()) {
                    Some(core) => format!(
                        "Follow the method of the plugin {}: the core of its skill `{call}` for \
                         this phase follows. Hold to it; read a reference only when you need it, \
                         and the whole skill only if the core is not enough.\n\n{core}\n\n",
                        method.plugin
                    ),
                    None => format!(
                        "Follow the method of the plugin {}: run the skill {call} for this phase.\n\n",
                        method.plugin
                    ),
                }
            }),
            Self::Builtin => Some(
                match phase {
                    MethodPhase::Frame => "Frame first: group the open questions with a recommendation each, then give a short plan.",
                    MethodPhase::Deliver => "Deliver exactly the scope, test first when a test can name the behaviour.",
                    MethodPhase::Verify => "Run every proof command and read its result before you say it is done.",
                    MethodPhase::Review => "Judge the diff cold, against the scope and the criteria only.",
                }
                .to_owned()
                    + "\n\n",
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_method_replaces_the_built_in_one_and_an_unknown_version_is_ignored() {
        let mut warnings = Vec::new();
        let manifest = json!({ "tomorrow": { "version": 1, "method": { "deliver": "p:tdd" } } });
        let method = Method::from_manifest("p", &manifest, &mut warnings).unwrap();
        assert!(
            method
                .directive(MethodPhase::Deliver)
                .unwrap()
                .contains("/p:tdd")
        );
        assert!(method.directive(MethodPhase::Frame).is_none());
        let future = json!({ "tomorrow": { "version": 9, "method": { "deliver": "x" } } });
        assert!(Method::from_manifest("p", &future, &mut warnings).is_none());
        assert_eq!(warnings.len(), 1);
    }

    #[test]
    fn phases_have_names_and_a_skill_is_qualified_by_its_plugin() {
        for phase in [
            MethodPhase::Frame,
            MethodPhase::Deliver,
            MethodPhase::Verify,
            MethodPhase::Review,
        ] {
            assert_eq!(MethodPhase::parse(phase.name()), Some(phase));
        }
        assert_eq!(MethodPhase::parse("nope"), None);
        let mut warnings = Vec::new();
        for skill in ["p:tdd", "tdd"] {
            let manifest = json!({ "tomorrow": { "version": 1, "method": { "deliver": skill } } });
            let method = Method::from_manifest("p", &manifest, &mut warnings).unwrap();
            assert_eq!(
                method.skill_of(MethodPhase::Deliver).as_deref(),
                Some("p:tdd")
            );
            assert_eq!(method.skill_of(MethodPhase::Frame), None);
        }
        assert_eq!(Method::Builtin.skill_of(MethodPhase::Deliver), None);
    }

    fn skill(root: &Path, name: &str, description: &str, checklist: bool) -> PathBuf {
        let dir = root.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("SKILL.md"),
            format!("---\nname: {name}\ndescription: {description}\n---\n\n# {name}\n"),
        )
        .unwrap();
        if checklist {
            std::fs::write(dir.join("checklist.md"), "# Done\n- [ ] proved\n").unwrap();
        }
        dir
    }

    #[test]
    fn the_hub_of_interfaces_is_found_by_what_it_does_not_by_its_name() {
        let root = tempfile::tempdir().unwrap();
        let ui = skill(
            root.path(),
            "frontend-ui",
            "Build interfaces, prove them with screenshots. Not for audits (a11y-ux).",
            true,
        );
        let a11y = skill(
            root.path(),
            "a11y-ux",
            "Accessible interfaces. Not for layout or screenshots (frontend-ui).",
            true,
        );
        let loose = skill(root.path(), "design", "Screenshots of every screen.", false);
        let hub = Hub::open("tomorrow-ui", &ui).unwrap();
        assert_eq!(hub.name(), "tomorrow-ui:frontend-ui");
        assert!(hub.proves_interfaces());
        assert!(!Hub::open("tomorrow-ui", &a11y).unwrap().proves_interfaces());
        assert!(
            !Hub::open("p", &loose).unwrap().proves_interfaces(),
            "not a hub: no checklist"
        );
        assert!(Hub::open("p", &root.path().join("none")).is_none());
    }

    #[test]
    fn the_session_of_a_step_gets_the_core_of_the_skill_and_not_its_whole_body() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("skills").join("verify");
        std::fs::create_dir_all(dir.join("references")).unwrap();
        std::fs::create_dir_all(dir.join("harness")).unwrap();
        std::fs::write(
            dir.join("SKILL.md"),
            "---\nname: verify\ndescription: Prove it.\n---\n\n# Verify\n\n**No done without \
             proof.**\n\n## What counts as proof\nLong prose on evidence.\n\n## Steps\n1. Run \
             the checks.\n\n## Red flags\nShould work.\n\n## Where it sits\nAfter execute.\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("checklist.md"),
            "# Done\n- [ ] The checks exited 0.\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("harness").join("tmrw.md"),
            "Run the Verify tool.\n",
        )
        .unwrap();
        std::fs::write(dir.join("references").join("claims.md"), "detail").unwrap();
        let manifest = json!({ "tomorrow": { "version": 1, "method": { "verify": "verify" } } });
        let method = Method::from_manifest("ts", &manifest, &mut Vec::new())
            .unwrap()
            .at(root.path());
        let task = method.directive(MethodPhase::Verify).unwrap();
        for kept in [
            "`/ts:verify`",
            "No done without proof",
            "1. Run the checks.",
            "Should work.",
            "The checks exited 0.",
            "Run the Verify tool.",
            "claims.md",
        ] {
            assert!(task.contains(kept), "{kept} missing from {task}");
        }
        for left in [
            "Long prose on evidence",
            "After execute",
            "description:",
            "detail",
        ] {
            assert!(!task.contains(left), "{left} injected in {task}");
        }
        std::fs::write(
            dir.join("SKILL.md"),
            "# Verify\n<!-- core -->Marked.<!-- /core -->Rest.",
        )
        .unwrap();
        let task = method.directive(MethodPhase::Verify).unwrap();
        assert!(task.contains("Marked.") && !task.contains("Rest."));
        assert!(
            !task.contains("exited 0"),
            "a marked core carries its own checklist"
        );
        std::fs::write(dir.join("core.md"), "From core.md.").unwrap();
        assert!(
            method
                .directive(MethodPhase::Verify)
                .unwrap()
                .contains("From core.md.")
        );
        let unread = Method::from_manifest("ts", &manifest, &mut Vec::new()).unwrap();
        assert!(
            unread
                .directive(MethodPhase::Verify)
                .unwrap()
                .contains("run the skill /ts:verify")
        );
    }
}
