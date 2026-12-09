//! The words of the welcome: the panel of the first launch, the last sessions to take up again and
//! the keys under them.

use tmrw_config::{Lang, Localized};

const TITLE: Localized = Localized::new("Bienvenue dans tmrw", "Welcome to tmrw");
const PANEL_KEYS: Localized = Localized::new(
    "Entrée accepte · c ajuste dans /config · Échap ferme",
    "Enter accepts · c adjusts in /config · Esc closes",
);
const ONBOARDING_KEYS: Localized = Localized::new(
    "Entrée importe et connecte · Espace coche · ↑↓ choisit · c ajuste · Échap passe",
    "Enter imports and logs in · Space checks · ↑↓ choose · c adjusts · Esc skips",
);
const IMPORT: Localized = Localized::new("À importer", "To import");
const LOGIN: Localized = Localized::new(
    "Se connecter avec l'abonnement Claude",
    "Log in with your Claude subscription",
);
const NOTES: [Localized; 2] = [
    Localized::new(
        "Les valeurs « auto » sont recalculées à chaque démarrage.",
        "The `auto` values are worked out again at each start.",
    ),
    Localized::new(
        "Une valeur posée à la main l'emporte. `tmrw doctor` redonne ce profil.",
        "A value set by hand wins. `tmrw doctor` shows this profile again.",
    ),
];
const RESUME: Localized = Localized::new("Reprendre", "Resume");
const RESUME_KEYS: Localized = Localized::new(
    "entrée reprend · ↑↓ choisit · échap nouvelle · /resume toutes",
    "enter resume · ↑↓ choose · esc new · /resume all",
);
const BACK: Localized = Localized::new("Content de te revoir", "Welcome back");
const WAITING: Localized = Localized::new("Ça t'attend", "Waiting for you");
const QUESTIONS: Localized = Localized::new("{} questions", "{} questions");
const QUESTION: Localized = Localized::new("{} question", "{} question");
const MOST_URGENT: Localized = Localized::new("La plus urgente : {}", "Most urgent: {}");
const ANSWER: Localized = Localized::new(
    "Enter  Répondre   ou écris une demande ci-dessous",
    "Enter  Answer   or type a request below",
);
const REMINDER: Localized = Localized::new(
    "/ commandes · ? raccourcis · Ctrl+A agents",
    "/ commands · ? shortcuts · Ctrl+A agents",
);
const REMINDER_SHORT: Localized = Localized::new("/ · ? · Ctrl+A", "/ · ? · Ctrl+A");
const PLACEHOLDER: Localized = Localized::new("Dis-moi quoi faire…", "Tell me what to do…");
const PLACEHOLDER_NEXT: Localized =
    Localized::new("Dis-moi quoi faire ensuite…", "Tell me what to do next…");

/// The greeting of the start screen.
pub(crate) fn back(lang: Lang) -> &'static str {
    BACK.get(lang)
}

/// The heading of what waits for the person.
pub(crate) fn waiting(lang: Lang) -> &'static str {
    WAITING.get(lang)
}

/// `16 questions`: how many decisions wait.
pub(crate) fn questions(lang: Lang, count: usize) -> String {
    match count {
        1 => QUESTION.fill(lang, &[&count]),
        _ => QUESTIONS.fill(lang, &[&count]),
    }
}

/// `Most urgent: install "qrcode"?`.
pub(crate) fn most_urgent(lang: Lang, ask: &str) -> String {
    MOST_URGENT.fill(lang, &[&ask])
}

/// The one key of the start screen, and the other way to go on.
pub(crate) fn answer(lang: Lang) -> &'static str {
    ANSWER.get(lang)
}

/// The last line of the start screen, shorter on a narrow terminal.
pub(crate) fn reminder(lang: Lang, narrow: bool) -> &'static str {
    match narrow {
        true => REMINDER_SHORT.get(lang),
        false => REMINDER.get(lang),
    }
}

/// What the empty input says, at the start and after.
pub(crate) fn placeholder(lang: Lang, started: bool) -> &'static str {
    match started {
        true => PLACEHOLDER_NEXT.get(lang),
        false => PLACEHOLDER.get(lang),
    }
}

/// The title of the panel of the first launch.
pub(crate) fn title(lang: Lang) -> &'static str {
    TITLE.get(lang)
}

/// The keys of the panel of the first launch.
pub(crate) fn panel_keys(lang: Lang) -> &'static str {
    PANEL_KEYS.get(lang)
}

/// The keys of the panel of the first launch when it offers imports or the login.
pub(crate) fn onboarding_keys(lang: Lang) -> &'static str {
    ONBOARDING_KEYS.get(lang)
}

/// The heading of what the other tools have to import.
pub(crate) fn import(lang: Lang) -> &'static str {
    IMPORT.get(lang)
}

/// The row of the login, when no account is found.
pub(crate) fn login(lang: Lang) -> &'static str {
    LOGIN.get(lang)
}

/// What the panel of the first launch says under the profile.
pub(crate) fn notes(lang: Lang) -> impl Iterator<Item = &'static str> {
    NOTES.iter().map(move |note| note.get(lang))
}

/// The title of the last sessions under the welcome.
pub(crate) fn resume(lang: Lang) -> &'static str {
    RESUME.get(lang)
}

/// The keys of the last sessions under the welcome.
pub(crate) fn resume_keys(lang: Lang) -> &'static str {
    RESUME_KEYS.get(lang)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_title_says_welcome() {
        assert_eq!(title(Lang::En), "Welcome to tmrw");
    }
}
