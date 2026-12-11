//! The words of the agents' questions: their announce over the input, the form that asks them and
//! the review of the answers before they go.

use tmrw_config::{Lang, Localized};

const ASKS_ONE: Localized = Localized::new("{} pose 1 question", "{} asks 1 question");
const ASKS_TO_USE: Localized = Localized::new("{} demande à utiliser {}", "{} asks to use {}");
const ASKS: Localized = Localized::new("{} pose {} questions", "{} asks {} questions");
const OPEN_QUESTIONS: Localized = Localized::new("entrée pour répondre", "enter to answer");
const ASKED_BY: Localized = Localized::new("Demandé par", "Asked by");
const SUBAGENT: Localized = Localized::new("(sous-agent)", "(subagent)");
const THE_SESSION: Localized = Localized::new("la session", "the session");
const WHILE: Localized = Localized::new("pendant : {}", "while {}");
const CONTEXT_KEY: Localized = Localized::new("ctrl+o contexte", "ctrl+o context");
const RECOMMENDED: Localized = Localized::new("recommandé", "recommended");
const APPLIED_ALONE: Localized = Localized::new(
    "Recommandé · appliqué seul après 15 min",
    "Recommended · applied by itself after 15 min",
);
const TYPE_SOMETHING: Localized = Localized::new("Écris ta réponse.", "Type something.");
const NEXT: Localized = Localized::new("Suivant", "Next");
const SUBMIT: Localized = Localized::new("Envoyer", "Submit");
const CHAT: Localized = Localized::new("En parler d'abord", "Chat about this");
const SELECT: Localized = Localized::new("Entrée pour choisir", "Enter to select");
const NAVIGATE: Localized = Localized::new("←/→ pour naviguer", "←/→ to navigate");
const NOTE: Localized = Localized::new("tab ajoute une note", "tab to add a note");
const NOTE_DONE: Localized = Localized::new("tab ferme la note", "tab to close the note");
const ACCEPT_ONE: Localized = Localized::new(
    "a accepte la recommandation",
    "a to accept the recommendation",
);
const ACCEPT: Localized = Localized::new(
    "a accepte les {} recommandations",
    "a to accept the {} recommendations",
);
const CANCEL_KEY: Localized = Localized::new("Échap pour annuler", "Esc to cancel");
const REVIEW: Localized = Localized::new("Relis tes réponses", "Review your answers");
const NOT_ALL: Localized = Localized::new(
    "Certaines questions restent sans réponse",
    "Some questions are unanswered",
);
const NOT_ANSWERED: Localized = Localized::new("sans réponse", "not answered");
const READY: Localized = Localized::new(
    "Prêt à envoyer tes réponses ?",
    "Ready to submit your answers?",
);
const SUBMIT_ANSWERS: Localized = Localized::new("Envoyer les réponses", "Submit answers");
const CANCEL: Localized = Localized::new("Annuler", "Cancel");

/// `tests asks 2 questions`.
pub(crate) fn asks(lang: Lang, agent: &str, count: usize) -> String {
    match count {
        1 => ASKS_ONE.fill(lang, &[&agent]),
        count => ASKS.fill(lang, &[&agent, &count]),
    }
}

/// `tests asks to use Bash`.
pub(crate) fn asks_to_use(lang: Lang, agent: &str, tool: &str) -> String {
    ASKS_TO_USE.fill(lang, &[&agent, &tool])
}

/// How the announced questions open.
pub(crate) fn open_questions(lang: Lang) -> &'static str {
    OPEN_QUESTIONS.get(lang)
}

/// `Asked by tests (subagent) · while adding the zone cases · ctrl+o context`, without the
/// agent: the view puts it in its colour.
pub(crate) fn asked_by(lang: Lang) -> &'static str {
    ASKED_BY.get(lang)
}

pub(crate) fn subagent(lang: Lang) -> &'static str {
    SUBAGENT.get(lang)
}

pub(crate) fn the_session(lang: Lang) -> &'static str {
    THE_SESSION.get(lang)
}

pub(crate) fn while_doing(lang: Lang, task: &str) -> String {
    WHILE.fill(lang, &[&task])
}

pub(crate) fn context_key(lang: Lang) -> &'static str {
    CONTEXT_KEY.get(lang)
}

pub(crate) fn recommended(lang: Lang) -> &'static str {
    RECOMMENDED.get(lang)
}

/// Under a question with a recommendation: nobody answering takes it.
pub(crate) fn applied_alone(lang: Lang) -> &'static str {
    APPLIED_ALONE.get(lang)
}

pub(crate) fn type_something(lang: Lang) -> &'static str {
    TYPE_SOMETHING.get(lang)
}

/// The choice under the field that sends the questions back to talk them over first.
pub(crate) fn chat(lang: Lang) -> &'static str {
    CHAT.get(lang)
}

/// The last choice of a question where several options may be checked: on to the next tab, or
/// the send of a lone question.
pub(crate) fn next(lang: Lang, last: bool) -> &'static str {
    match last {
        true => SUBMIT.get(lang),
        false => NEXT.get(lang),
    }
}

pub(crate) fn submit(lang: Lang) -> &'static str {
    SUBMIT.get(lang)
}

/// The keys of the form: Claude Code's, then tmrw's.
pub(crate) fn form_keys(lang: Lang, tabs: bool, noting: bool, recommendations: usize) -> String {
    let mut keys = vec![SELECT.get(lang).to_owned()];
    if tabs {
        keys.push(NAVIGATE.get(lang).to_owned());
    }
    keys.push(
        match noting {
            true => NOTE_DONE,
            false => NOTE,
        }
        .get(lang)
        .to_owned(),
    );
    match recommendations {
        0 => {}
        1 => keys.push(ACCEPT_ONE.get(lang).to_owned()),
        count => keys.push(ACCEPT.fill(lang, &[&count])),
    }
    keys.push(CANCEL_KEY.get(lang).to_owned());
    keys.join(" · ")
}

/// The keys of the review.
pub(crate) fn review_keys(lang: Lang) -> String {
    [SELECT, NAVIGATE, CANCEL_KEY]
        .map(|key| key.get(lang))
        .join(" · ")
}

pub(crate) fn review(lang: Lang) -> &'static str {
    REVIEW.get(lang)
}

pub(crate) fn not_all(lang: Lang) -> &'static str {
    NOT_ALL.get(lang)
}

pub(crate) fn not_answered(lang: Lang) -> &'static str {
    NOT_ANSWERED.get(lang)
}

pub(crate) fn ready(lang: Lang) -> &'static str {
    READY.get(lang)
}

pub(crate) fn submit_answers(lang: Lang) -> &'static str {
    SUBMIT_ANSWERS.get(lang)
}

pub(crate) fn cancel(lang: Lang) -> &'static str {
    CANCEL.get(lang)
}

const PROGRESS: Localized = Localized::new("{} sur {}", "{} of {}");
const MANY: usize = 5;

/// Past this many questions the tabs give way to a bar of progress.
pub(crate) fn many(count: usize) -> bool {
    count >= MANY
}

const WALK_ACCEPT: Localized = Localized::new(
    "a · Accepter les {} recommandations restantes",
    "a · Accept the {} remaining recommendations",
);
const WALK_DONE: Localized = Localized::new(
    "{} réponses envoyées : le projet reprend.",
    "{} answers sent: the project goes on.",
);
const WALK_DONE_ONE: Localized = Localized::new(
    "1 réponse envoyée : le projet reprend.",
    "1 answer sent: the project goes on.",
);

/// The last row of a question of the walk: every recommendation left, taken at once.
pub(crate) fn walk_accept(lang: Lang, left: usize) -> String {
    WALK_ACCEPT.fill(lang, &[&left])
}

/// What is said when the questionnaire of a project went back.
pub(crate) fn walk_done(lang: Lang, count: usize) -> String {
    match count {
        1 => WALK_DONE_ONE.get(lang).to_owned(),
        count => WALK_DONE.fill(lang, &[&count]),
    }
}

/// `3 of 16`.
pub(crate) fn progress(lang: Lang, at: usize, total: usize) -> String {
    PROGRESS.fill(lang, &[&at, &total])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_english_words_are_claude_codes() {
        assert_eq!(type_something(Lang::En), "Type something.");
        assert_eq!(review(Lang::En), "Review your answers");
        assert_eq!(not_all(Lang::En), "Some questions are unanswered");
        assert_eq!(cancel(Lang::En), "Cancel");
        assert_eq!(submit_answers(Lang::En), "Submit answers");
        assert!(review_keys(Lang::En).ends_with("to navigate · Esc to cancel"));
    }

    #[test]
    fn the_french_words_fill_their_places() {
        assert_eq!(asks(Lang::Fr, "tests", 2), "tests pose 2 questions");
        assert_eq!(asks(Lang::En, "tests", 1), "tests asks 1 question");
        assert_eq!(
            form_keys(Lang::Fr, true, false, 2),
            "Entrée pour choisir · ←/→ pour naviguer · tab ajoute une note · a accepte les 2 \
             recommandations · Échap pour annuler"
        );
    }
}
