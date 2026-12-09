//! The permission mode at the left of the footer, in Claude Code's words: `⏵⏵ accept edits on`;
//! the default mode shows nothing.

use std::time::Duration;

use tmrw_config::{Lang, Localized};
use tmrw_core::AutoUnavailable;

const UNAVAILABLE: Localized = Localized::new("auto indisponible : ", "auto unavailable: ");
const FAST_MODE: Localized = Localized::new("le mode rapide est actif", "fast mode is on");
const NO_CLASSIFIER: Localized = Localized::new(
    "aucun classifieur (judge.backend)",
    "no classifier (judge.backend)",
);
const CLASSIFIER_OFF: Localized = Localized::new(
    "le classifieur est coupé (judge.mode)",
    "the classifier is off (judge.mode)",
);

/// How long the footer says why Shift+Tab passed the auto mode by.
pub(crate) const SKIPPED_FOR: Duration = Duration::from_secs(4);

pub(crate) const CONSENT_TITLE: Localized =
    Localized::new("Passer en mode auto ?", "Turn on auto mode?");
pub(crate) const CONSENT: Localized = Localized::new(
    "Un classifieur décide des appels qu'aucune règle ne tranche. Une évasion du sandbox reste à \
     vous. Les refus sont dans /permissions > Recently blocked.",
    "A classifier decides the calls no rule settles. A sandbox escape stays yours to approve. \
     What it refuses is in /permissions > Recently blocked.",
);
pub(crate) const ACCEPT: Localized = Localized::new("Accepter", "Accept");
pub(crate) const REFUSE: Localized = Localized::new("Refuser", "Decline");

/// `auto unavailable: fast mode is on`, what the footer says when Shift+Tab passes auto by.
pub(crate) fn unavailable(why: AutoUnavailable, lang: Lang) -> String {
    let reason = match why {
        AutoUnavailable::FastMode => FAST_MODE,
        AutoUnavailable::NoClassifier => NO_CLASSIFIER,
        AutoUnavailable::ClassifierOff => CLASSIFIER_OFF,
    };
    format!("{}{}", UNAVAILABLE.get(lang), reason.get(lang))
}
