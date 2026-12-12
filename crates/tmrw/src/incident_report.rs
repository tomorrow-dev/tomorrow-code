//! `tmrw doctor --session <id>`: the incidents of a session as the journal keeps them, mended
//! without the person (repairs, restarts, fallbacks), the account switches and the stagnations.
//! It shows the bugs before the person meets them.

use std::fmt::Write as _;

use tmrw_core::{Incident, Stuck};
use tmrw_provider::AccountSwitch;
use tmrw_store::{Error, Journal};

/// What the journal holds of the incidents of one session.
pub struct IncidentReport {
    session: String,
    incidents: Vec<(i64, Incident)>,
    switches: Vec<AccountSwitch>,
    stagnations: Vec<Stuck>,
}

impl IncidentReport {
    /// Reads the incidents of `session` from `journal`.
    pub fn read(journal: &Journal, session: &str) -> Result<Self, Error> {
        Ok(Self {
            session: session.to_owned(),
            incidents: journal.incidents(session)?,
            switches: journal.account_switches(session)?,
            stagnations: journal.stagnations(session)?,
        })
    }

    /// True when nothing went wrong.
    pub fn is_clean(&self) -> bool {
        self.incidents.is_empty() && self.switches.is_empty() && self.stagnations.is_empty()
    }

    /// The report, one section per kind; one line when the session is clean.
    pub fn render(&self) -> String {
        let mut text = String::new();
        if self.is_clean() {
            let _ = writeln!(text, "session {}: no incident", self.session);
            return text;
        }
        let _ = writeln!(text, "session {}", self.session);
        for kind in ["repair", "restart", "fallback"] {
            let lines: Vec<String> = self
                .incidents
                .iter()
                .filter(|(_, incident)| incident.kind() == kind)
                .map(|(_, incident)| incident.detail())
                .collect();
            section(&mut text, kind, &lines);
        }
        let switches: Vec<String> = self
            .switches
            .iter()
            .map(|s| format!("{} {} -> {} ({})", s.provider, s.from, s.to, s.reason))
            .collect();
        section(&mut text, "account switch", &switches);
        let stuck: Vec<String> = self.stagnations.iter().map(Stuck::reason).collect();
        section(&mut text, "stagnation", &stuck);
        text
    }
}

fn section(text: &mut String, title: &str, lines: &[String]) {
    if lines.is_empty() {
        return;
    }
    let _ = writeln!(text, "\n{title} ({})", lines.len());
    for line in lines {
        let _ = writeln!(text, "  - {line}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_each_kind_of_incident() {
        let dir = tempfile::tempdir().unwrap();
        let journal = Journal::open(dir.path().join("journal.db")).unwrap();
        journal
            .record_incident(
                "s1",
                &Incident::Restart {
                    reason: "idle 60s".into(),
                },
            )
            .unwrap();
        journal
            .record_incident(
                "s1",
                &Incident::Fallback {
                    from: "a".into(),
                    to: "b".into(),
                    reason: "overloaded".into(),
                },
            )
            .unwrap();
        let text = IncidentReport::read(&journal, "s1").unwrap().render();
        assert!(text.contains("restart (1)\n  - idle 60s"), "{text}");
        assert!(
            text.contains("fallback (1)\n  - a -> b (overloaded)"),
            "{text}"
        );
        let clean = IncidentReport::read(&journal, "s2").unwrap();
        assert!(clean.is_clean());
    }
}
