//! The core of the skill of the phase of a step of the pilot (ADR 0025), told again to the
//! session of the step after each compaction: the summary keeps no more of it.

use std::io;
use std::path::Path;

use serde_json::{Value, json};
use tmrw_core::{MethodPhase, Reminders, Step};

/// The variable that holds the path of the file the daemon wrote for a session of a step.
pub const PHASE_CORE_VAR: &str = "TMRW_PHASE_CORE";

/// The header of the core, told again after the summary of the conversation.
const RETOLD: &str =
    "The method of the pilot for this phase, told again after the summary of the conversation:";

/// The phase of a step, the skill it calls, and the text of its core.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhaseCore {
    phase: MethodPhase,
    skill: Option<String>,
    text: String,
}

impl PhaseCore {
    pub fn new(phase: MethodPhase, skill: Option<String>, text: String) -> Self {
        Self { phase, skill, text }
    }

    pub fn phase(&self) -> MethodPhase {
        self.phase
    }

    pub fn skill(&self) -> Option<&str> {
        self.skill.as_deref()
    }

    pub fn write(&self, path: &Path) -> io::Result<()> {
        let value = json!({
            "phase": self.phase.name(),
            "skill": self.skill,
            "core": self.text,
        });
        std::fs::write(path, value.to_string())
    }

    /// What `write` left in `path`; nothing when the file is absent or is not one of its own.
    pub fn read(path: &Path) -> Option<Self> {
        let value: Value = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
        Some(Self {
            phase: MethodPhase::parse(value.get("phase")?.as_str()?)?,
            skill: value.get("skill")?.as_str().map(str::to_owned),
            text: value.get("core")?.as_str()?.to_owned(),
        })
    }

    /// What the model is told again: the header, then the core.
    pub fn retold(&self) -> String {
        format!("{RETOLD}\n\n{}", self.text.trim_end())
    }
}

/// Tells the core of the phase once after each compaction.
pub struct PhaseCoreReminders {
    core: PhaseCore,
    pending: bool,
}

impl PhaseCoreReminders {
    pub fn new(core: PhaseCore) -> Self {
        Self {
            core,
            pending: false,
        }
    }
}

impl Reminders for PhaseCoreReminders {
    fn after(&mut self, _step: Step<'_>) -> Option<String> {
        std::mem::take(&mut self.pending).then(|| self.core.retold())
    }

    fn summarized(&mut self) {
        self.pending = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn core() -> PhaseCore {
        PhaseCore::new(
            MethodPhase::Deliver,
            Some("p:tdd".to_owned()),
            "Test first.\n\n".to_owned(),
        )
    }

    #[test]
    fn it_tells_the_core_once_after_each_compaction() {
        let mut reminders = PhaseCoreReminders::new(core());
        assert_eq!(reminders.after(Step::Results), None);
        for _ in 0..2 {
            reminders.summarized();
            let told = reminders.after(Step::Results).unwrap();
            assert!(told.starts_with(RETOLD) && told.ends_with("Test first."));
            assert_eq!(reminders.after(Step::Results), None);
        }
    }

    #[test]
    fn it_reads_back_what_it_wrote_and_nothing_else() {
        let dir = std::env::temp_dir().join(format!("tmrw-phase-core-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("core.txt");
        core().write(&path).unwrap();
        assert_eq!(PhaseCore::read(&path), Some(core()));
        std::fs::write(&path, "not json").unwrap();
        assert_eq!(PhaseCore::read(&path), None);
        assert_eq!(PhaseCore::read(&dir.join("absent.txt")), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
