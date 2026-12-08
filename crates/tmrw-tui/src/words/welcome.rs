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
    "entrée reprend · ↑↓ choisit · /resume toutes",
    "enter resume · ↑↓ choose · /resume all",
);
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
