//! The proposal to switch to tmrw for every day: once the parity matrix is complete (the nightly
//! leaves `b1-ready` in the data folder, with the green days of the guard), the daemon asks the person
//! in the inbox, in their language, and remembers the answer in `b1-switch.json`.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::json;
use tmrw_config::Lang;
use tmrw_core::{InboxEntry, InboxKind, InboxState, SessionId};

/// Green days of the guard that make « Yes » the recommendation.
const GREEN_DAYS: u32 = 3;
/// How long « Not now » waits before the question comes back.
const SNOOZE_MS: i64 = 30 * 24 * 3600 * 1000;

/// What the daemon remembers of the proposal: the question waiting, how many were asked, until when
/// it stays quiet, whether the person closed it for good.
#[derive(Default, Serialize, Deserialize)]
struct State {
    asked: u32,
    pending: Option<String>,
    until: i64,
    closed: bool,
}

/// The three answers, in one language.
struct Words {
    title: &'static str,
    yes: &'static str,
    later: &'static str,
    never: &'static str,
    how: &'static str,
}

const FR: Words = Words {
    title: "Prêt à passer à tmrw au quotidien ? C'est facultatif : Claude Code reste utilisable à côté.",
    yes: "Oui, voir comment",
    later: "Pas maintenant",
    never: "Ne plus me le demander",
    how: "Pour passer à tmrw : lance `tmrw doctor` pour vérifier ta configuration, puis `tmrw alias` pour voir la ligne à copier. Rien ne change tant que tu ne la copies pas.",
};

const EN: Words = Words {
    title: "Ready to use tmrw every day? It is optional: Claude Code stays usable beside it.",
    yes: "Yes, show me how",
    later: "Not now",
    never: "Don't ask again",
    how: "To switch to tmrw: run `tmrw doctor` to check your setup, then `tmrw alias` to see the line to copy. Nothing changes until you copy it.",
};

fn words(lang: Lang) -> &'static Words {
    match lang {
        Lang::Fr => &FR,
        Lang::En => &EN,
    }
}

/// The daemon side of the proposal.
pub(super) struct Switch {
    data: PathBuf,
    lang: Lang,
}

impl Switch {
    pub(super) fn new(data: PathBuf, lang: Lang) -> Self {
        Self { data, lang }
    }

    /// One beat: reads the answer of the question asked, or asks it when the matrix is complete,
    /// the delay is over and the person never closed it.
    pub(super) fn pass(&self, now: i64) {
        let mut state = self.state();
        if state.closed {
            return;
        }
        let Ok(journal) = tmrw_store::Journal::open(self.data.join("journal.db")) else {
            return;
        };
        if let Some(id) = state.pending.clone() {
            let Ok(Some(entry)) = journal.inbox_entry(&id) else {
                return;
            };
            if !matches!(entry.state, InboxState::Settled | InboxState::Applied) {
                return;
            }
            let choice = entry
                .answer
                .as_ref()
                .and_then(|answer| answer["choice"].as_str());
            state.pending = None;
            if choice == Some(FR.yes) || choice == Some(EN.yes) {
                state.closed = true;
                let _ = journal.record_inbox(&entry_of(
                    crate::session::uuid(),
                    InboxKind::Notice,
                    json!({ "notice": words(self.lang).how }),
                    None,
                    now,
                ));
            } else if choice == Some(FR.never) || choice == Some(EN.never) {
                state.closed = true;
            } else {
                state.until = now + SNOOZE_MS;
            }
            self.save(&state);
            return;
        }
        if now < state.until {
            return;
        }
        let Ok(days) = std::fs::read_to_string(self.data.join("b1-ready")) else {
            return;
        };
        let green: u32 = days.trim().parse().unwrap_or(0);
        let words = words(self.lang);
        let recommended = if green >= GREEN_DAYS {
            words.yes
        } else {
            words.later
        };
        state.asked += 1;
        let id = format!("b1-switch-{}", state.asked);
        let entry = entry_of(
            id.clone(),
            InboxKind::Framing,
            json!({ "text": words.title, "options": [words.yes, words.later, words.never] }),
            Some(json!(recommended)),
            now,
        );
        if journal.record_inbox(&entry).is_ok() {
            state.pending = Some(id);
            self.save(&state);
        }
    }

    fn state(&self) -> State {
        std::fs::read_to_string(self.data.join("b1-switch.json"))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    fn save(&self, state: &State) {
        if let Ok(text) = serde_json::to_string(state) {
            let _ = std::fs::write(self.data.join("b1-switch.json"), text);
        }
    }
}

fn entry_of(
    id: String,
    kind: InboxKind,
    question: serde_json::Value,
    recommendation: Option<serde_json::Value>,
    now: i64,
) -> InboxEntry {
    InboxEntry {
        id,
        session: SessionId(String::new()),
        project: String::new(),
        kind,
        question,
        recommendation,
        reversible: true,
        due_at: None,
        state: InboxState::Pending,
        answer: None,
        settled_by: None,
        created_at: now,
        updated_at: now,
    }
}

/// The language of the person: the `lang` setting, else the locale.
pub(super) fn lang_of(config_dir: &Path) -> Lang {
    let cwd = std::env::current_dir().unwrap_or_default();
    tmrw_config::SettingsStore::open(tmrw_config::Schema::builtin(), &cwd, config_dir)
        .lang(|var| std::env::var(var).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settle(data: &Path, id: &str, choice: &str) {
        let journal = tmrw_store::Journal::open(data.join("journal.db")).unwrap();
        let entry = journal.inbox_entry(id).unwrap().unwrap();
        journal
            .record_inbox(&InboxEntry {
                state: InboxState::Settled,
                answer: Some(json!({ "choice": choice })),
                ..entry
            })
            .unwrap();
    }

    fn pending(data: &Path) -> Vec<InboxEntry> {
        tmrw_store::Journal::open(data.join("journal.db"))
            .unwrap()
            .inbox_pending(0, 10)
            .unwrap()
            .entries
    }

    #[test]
    fn nothing_is_asked_before_the_matrix_is_complete() {
        let data = tempfile::tempdir().unwrap();
        Switch::new(data.path().to_path_buf(), Lang::En).pass(1);
        assert!(pending(data.path()).is_empty());
    }

    #[test]
    fn it_is_asked_once_in_one_language_and_recommends_waiting_before_three_green_days() {
        let data = tempfile::tempdir().unwrap();
        std::fs::write(data.path().join("b1-ready"), "1\n").unwrap();
        let switch = Switch::new(data.path().to_path_buf(), Lang::Fr);
        switch.pass(1);
        switch.pass(2);
        let asked = pending(data.path());
        assert_eq!(asked.len(), 1);
        assert_eq!(asked[0].question["text"], FR.title);
        assert_eq!(
            asked[0].question["options"],
            json!([FR.yes, FR.later, FR.never])
        );
        assert_eq!(asked[0].recommendation, Some(json!(FR.later)));
    }

    #[test]
    fn three_green_days_recommend_yes() {
        let data = tempfile::tempdir().unwrap();
        std::fs::write(data.path().join("b1-ready"), "3\n").unwrap();
        Switch::new(data.path().to_path_buf(), Lang::En).pass(1);
        assert_eq!(pending(data.path())[0].recommendation, Some(json!(EN.yes)));
    }

    #[test]
    fn not_now_comes_back_after_thirty_days_only() {
        let data = tempfile::tempdir().unwrap();
        std::fs::write(data.path().join("b1-ready"), "3\n").unwrap();
        let switch = Switch::new(data.path().to_path_buf(), Lang::En);
        switch.pass(1);
        settle(data.path(), "b1-switch-1", EN.later);
        switch.pass(2);
        switch.pass(SNOOZE_MS);
        assert!(pending(data.path()).is_empty());
        switch.pass(SNOOZE_MS + 3);
        let again = pending(data.path());
        assert_eq!(again.len(), 1);
        assert_eq!(again[0].id, "b1-switch-2");
    }

    #[test]
    fn never_ask_again_closes_it_for_good() {
        let data = tempfile::tempdir().unwrap();
        std::fs::write(data.path().join("b1-ready"), "3\n").unwrap();
        let switch = Switch::new(data.path().to_path_buf(), Lang::En);
        switch.pass(1);
        settle(data.path(), "b1-switch-1", EN.never);
        switch.pass(2);
        switch.pass(10 * SNOOZE_MS);
        assert!(pending(data.path()).is_empty());
    }

    #[test]
    fn yes_leaves_a_notice_that_names_the_commands_and_is_not_asked_again() {
        let data = tempfile::tempdir().unwrap();
        std::fs::write(data.path().join("b1-ready"), "3\n").unwrap();
        let switch = Switch::new(data.path().to_path_buf(), Lang::Fr);
        switch.pass(1);
        settle(data.path(), "b1-switch-1", FR.yes);
        switch.pass(2);
        switch.pass(10 * SNOOZE_MS);
        let left = pending(data.path());
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].kind, InboxKind::Notice);
        let text = left[0].question["notice"].as_str().unwrap();
        assert!(text.contains("tmrw doctor") && text.contains("tmrw alias"));
    }
}
