//! The skills that fit a prompt, proposed in one short reminder (ADR 0025): the router scores
//! them, this object decides what to say and what to keep quiet.

use std::collections::{HashMap, HashSet};

use serde_json::Value;
use tmrw_core::{MethodPhase, Recalled, Reminders, Step};
use tmrw_tools::{DEFAULT_ROUTE_THRESHOLD, RouteRequest, Skills};

use super::phase_core::PhaseCore;
use super::skill_doctor::SkillDoctor;

/// The header of the reminder.
const ROUTED: &str = "Skills that fit this request; load one with the Skill tool if it helps:";

fn phase_terms(phase: MethodPhase) -> &'static [&'static str] {
    match phase {
        MethodPhase::Frame => &["frame", "plan", "design", "decide", "architecture"],
        MethodPhase::Deliver => &["implement", "code", "tdd", "test"],
        MethodPhase::Verify => &["verify", "test", "proof", "check"],
        MethodPhase::Review => &["review", "diff", "quality"],
    }
}

pub struct SkillRouteReminders {
    skills: Skills,
    doctor: SkillDoctor,
    phase: Option<PhaseCore>,
    loaded: HashSet<String>,
    told: HashSet<String>,
}

impl SkillRouteReminders {
    /// The reminders of a conversation whose past is `past`: the skills it was told of are not
    /// proposed again.
    pub fn new(
        skills: Skills,
        doctor: SkillDoctor,
        phase: Option<PhaseCore>,
        past: &[Recalled],
    ) -> Self {
        let told = past
            .iter()
            .filter_map(|recalled| match recalled {
                Recalled::Notice(text) if text.starts_with(ROUTED) => Some(text),
                _ => None,
            })
            .flat_map(|text| text.lines().skip(1))
            .filter_map(|line| line.strip_prefix("- ")?.split(':').next().map(str::to_owned))
            .collect();
        Self {
            skills,
            doctor,
            phase,
            loaded: HashSet::new(),
            told,
        }
    }
}

impl Reminders for SkillRouteReminders {
    fn after(&mut self, step: Step<'_>) -> Option<String> {
        let Step::Prompt(text) = step else {
            return None;
        };
        if let Some(command) = text.trim_start().strip_prefix('/') {
            if let Some(name) = command.split_whitespace().next() {
                self.loaded.insert(name.to_owned());
            }
        }
        let uses = self
            .doctor
            .uses()
            .into_iter()
            .map(|(name, (count, ..))| (name, count))
            .collect::<HashMap<_, _>>();
        let mut skip = self.loaded.union(&self.told).cloned().collect::<HashSet<_>>();
        skip.extend(self.phase.as_ref().and_then(PhaseCore::skill).map(str::to_owned));
        let terms = self.phase.as_ref().map_or(&[][..], |core| phase_terms(core.phase()));
        let routed = self.skills.route(&RouteRequest {
            text,
            phase_terms: terms,
            uses: &uses,
            skip: &skip,
            threshold: DEFAULT_ROUTE_THRESHOLD,
        });
        if routed.is_empty() {
            return None;
        }
        let lines = routed
            .iter()
            .map(|skill| format!("- {}: {}", skill.name(), skill.summary()))
            .collect::<Vec<_>>();
        self.told.extend(routed.iter().map(|skill| skill.name().to_owned()));
        Some(format!("{ROUTED}\n{}", lines.join("\n")))
    }

    fn called(&mut self, _id: &str, tool: &str, input: &Value) {
        if tool == "Skill" {
            if let Some(name) = input.get("skill").and_then(Value::as_str) {
                self.loaded.insert(name.to_owned());
            }
        }
    }

    fn summarized(&mut self) {
        self.loaded.clear();
        self.told.clear();
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use serde_json::json;
    use tmrw_tools::{Form, SkillDef};

    use super::*;

    fn reminders(phase: Option<PhaseCore>) -> SkillRouteReminders {
        let def = |name: &str, description: &str| {
            SkillDef::parse(
                &format!("---\nname: {name}\ndescription: {description}\n---\nbody"),
                name,
                PathBuf::from(format!("{name}/SKILL.md")),
                Form::Skill,
            )
        };
        let mut defs = (0..30)
            .map(|n| def(&format!("filler-{n}"), &format!("Unrelated topic{n} and widget{n} chores.")))
            .collect::<Vec<_>>();
        defs.extend([
            def(
                "debug",
                "Find the root cause of a bug, a crash, a failing test or an error before changing code.",
            ),
            def("commit", "Commit small conventional commits and explain why."),
        ]);
        let skills = Skills::from_defs(defs);
        let doctor = SkillDoctor::new(PathBuf::from("/nonexistent/journal"), None, "/".to_owned());
        SkillRouteReminders::new(skills, doctor, phase, &[])
    }

    const PROMPT: &str = "find the root cause of this crash, a bug with a failing test and an error";

    #[test]
    fn a_fitting_prompt_gets_a_short_reminder_once() {
        let mut r = reminders(None);
        let told = r.after(Step::Prompt(PROMPT)).unwrap();
        assert!(told.starts_with(ROUTED) && told.lines().count() <= 4);
        assert!(told.contains("- debug:"));
        assert_eq!(r.after(Step::Prompt(PROMPT)), None);
        assert_eq!(r.after(Step::Results), None);
    }

    #[test]
    fn a_loaded_skill_is_not_proposed_until_the_summary() {
        let mut r = reminders(None);
        r.called("1", "Skill", &json!({"skill": "debug"}));
        assert_eq!(r.after(Step::Prompt(PROMPT)), None);
        r.summarized();
        assert!(r.after(Step::Prompt(PROMPT)).is_some());
    }

    #[test]
    fn the_skill_of_the_phase_is_never_proposed() {
        let core = PhaseCore::new(MethodPhase::Deliver, Some("debug".to_owned()), String::new());
        assert_eq!(reminders(Some(core)).after(Step::Prompt(PROMPT)), None);
    }

    #[test]
    fn a_past_notice_keeps_its_skills_quiet() {
        let mut r = reminders(None);
        let past = [Recalled::Notice(format!("{ROUTED}\n- debug: Find it"))];
        r.told = SkillRouteReminders::new(Skills::default(), r.doctor.clone(), None, &past).told;
        assert_eq!(r.after(Step::Prompt(PROMPT)), None);
    }
}
