//! The words of the footer and of the line over the input: what the agent does, the keys of the
//! moment, the hints, the other sessions that wait.

use tmrw_config::{Lang, Localized};

const INTERRUPT: Localized = Localized::new("échap pour interrompre", "esc to interrupt");
const THOUGHT: Localized = Localized::new("réfléchi", "thought for");
const QUEUED_KEYS: Localized = Localized::new(
    "↑ pour modifier les messages en file, entrée pour les envoyer maintenant",
    "Press up to edit queued messages, Enter to send them now",
);
const PREPARING: Localized = Localized::new(
    "Un message se prépare : attends-le",
    "A message is being prepared: wait for it",
);
const SERVICE_OFFER: Localized = Localized::new(
    "Le démon tourne sans service : un redémarrage l'arrête. i + entrée l'installe · n + entrée refuse",
    "The daemon runs without the service: a reboot stops it. i + enter installs it · n + enter declines",
);
const PROJECT_OFFER: Localized = Localized::new(
    "Tu es dans ~. Ouvrir {} ? (entrée)",
    "You are in ~. Open {}? (enter)",
);
const TIP_OF_DAY: Localized = Localized::new(
    "Astuce : {} · x + entrée : plus d'astuces",
    "Tip: {} · x + enter: no more tips",
);
const TIPS_OFF: Localized = Localized::new(
    "Plus d'astuces. Réglages > Astuce du jour les remet.",
    "No more tips. Settings > Tip of the day brings them back.",
);
const SERVICE_INSTALLING: Localized = Localized::new(
    "Installation du service : 'tmrw daemon status' dit quand il tourne",
    "Installing the service: 'tmrw daemon status' tells when it runs",
);
const SERVICE_DECLINED: Localized = Localized::new(
    "Service non installé ; 'tmrw daemon install' le fait plus tard",
    "Not installed; 'tmrw daemon install' does it later",
);
const COPIED: Localized = Localized::new("Copié dans le presse-papiers", "Copied to clipboard");
const SWITCH_OFFER: Localized = Localized::new("{} : passer sur {}", "{}: switch to {}");
const RESUMES: Localized = Localized::new("reprise à {}", "resumes at {}");
const STANDING: Localized = Localized::new(
    "{} · 5h reste {}% · 7j reste {}%",
    "{} · 5h {}% left · 7d {}% left",
);
const WORKING: Localized = Localized::new("en cours", "working");
const WORKING_FOR: Localized = Localized::new("en cours {} min", "working {} min");
const ATTENDS: Localized = Localized::new("attend ta réponse", "waiting for you");
const IDLE: Localized = Localized::new("prêt", "ready");
const CAREFUL: Localized = Localized::new("Prudent", "Careful");
const BALANCED: Localized = Localized::new("Équilibré", "Balanced");
const HANDS_OFF: Localized = Localized::new("Autonome", "Hands-off");
const PLAN_PROFILE: Localized = Localized::new("Plan", "Plan");
const LEFT_OF_QUOTA: Localized = Localized::new("{} % restants", "{}% left");
const WORK_LEFT: Localized = Localized::new("≈ {} de travail", "≈ {} of work");
const KEYS_WIDE: Localized = Localized::new("Ctrl+A agents · ? aide", "Ctrl+A agents · ? help");
const KEYS_NARROW: Localized = Localized::new("? aide", "? help");
const TRANSCRIPT_KEYS: Localized =
    Localized::new("? touches · ctrl+o ferme", "? keys · ctrl+o closes");
const TRANSCRIPT_HELP: Localized = Localized::new(
    "↑ ↓ ou j k : élément précédent, suivant\n[ ] : tour précédent, suivant\nN n : échec précédent, suivant\nentrée : replie le tour, ouvre la preuve ou zoome\ne : édite le fichier de l'élément\ny : copie l'élément\np : épingle l'élément\nr : relance le prompt du tour\no : sortie complète de l'appel\nd : revue des changements du tour\n? : cette liste\nq, échap ou ctrl+o : ferme",
    "↑ ↓ or j k: previous, next item\n[ ]: previous, next turn\nN n: previous, next failure\nenter: folds the turn, opens the proof or zooms\ne: edits the file of the item\ny: copies the item\np: pins the item\nr: reruns the prompt of the turn\no: full output of the call\nd: reviews the changes of the turn\n?: this list\nq, esc or ctrl+o: closes",
);
const QUIT_ARMED: Localized = Localized::new(
    "Appuie encore sur Ctrl-C pour quitter",
    "Press Ctrl-C again to exit",
);
const LEAVE_WITH_WORK: Localized = Localized::new(
    "Ça travaille encore · Entrée : continuer en arrière-plan · s : arrêter · Échap : rester",
    "Still working · Enter: go on in the background · s: stop · Esc: stay",
);
const TURN_RUNNING: Localized = Localized::new(
    "Un tour est en cours : attends-le ou appuie sur Échap",
    "A turn is running: wait for it or press Esc",
);
const FILES_BUSY: Localized = Localized::new(
    "Les fichiers sont en cours de lecture : attends pour /undo ou /diff",
    "The files are being read: wait for /undo or /diff",
);
const SHELL_RUNNING: Localized = Localized::new(
    "Une commande ! tourne : attends-la ou appuie sur Échap",
    "A ! command is running: wait for it or press Esc",
);

/// The key that stops the turn, on the line of what the agent does.
pub(crate) fn interrupt(lang: Lang) -> &'static str {
    INTERRUPT.get(lang)
}

/// Before how long the turn thought: `thought for 1s`.
pub(crate) fn thought(lang: Lang) -> &'static str {
    THOUGHT.get(lang)
}

/// While prompts wait in the queue of the turn that runs: how to take them back or send them.
pub(crate) fn queued_keys(lang: Lang) -> &'static str {
    QUEUED_KEYS.get(lang)
}

/// A command or a prompt with mentions is still prepared: another one waits for it.
pub(crate) fn preparing(lang: Lang) -> &'static str {
    PREPARING.get(lang)
}

/// The mouse selection went to the clipboard.
pub(crate) fn copied(lang: Lang) -> &'static str {
    COPIED.get(lang)
}

/// `resumes at 17:40`: the queue « after the reopening » takes the work back then.
pub(crate) fn resumes(lang: Lang, clock: &str) -> String {
    RESUMES.fill(lang, &[&clock])
}

/// `meta+s → pro`: the account with room the session may go on with, offered.
pub(crate) fn switch_offer(lang: Lang, key: &str, account: &str) -> String {
    SWITCH_OFFER.fill(lang, &[&key, &account])
}

/// `perso · 5h 38% left · 7d 71% left`: the account of the session and what its windows leave.
pub(crate) fn standing(lang: Lang, account: &str, five_hour: u8, seven_day: u8) -> String {
    STANDING.fill(lang, &[&account, &five_hour, &seven_day])
}

/// The keys of Ctrl+O, while it is open.
pub(crate) fn transcript_keys(lang: Lang) -> &'static str {
    TRANSCRIPT_KEYS.get(lang)
}

/// Every key of Ctrl+O, one per line.
pub(crate) fn transcript_help(lang: Lang) -> &'static str {
    TRANSCRIPT_HELP.get(lang)
}

/// A first Ctrl+C: a second one quits.
pub(crate) fn quit_armed(lang: Lang) -> &'static str {
    QUIT_ARMED.get(lang)
}

/// Leaving while something works.
pub(crate) fn leave_with_work(lang: Lang) -> &'static str {
    LEAVE_WITH_WORK.get(lang)
}

/// A command asked for while a turn runs.
pub(crate) fn turn_running(lang: Lang) -> &'static str {
    TURN_RUNNING.get(lang)
}

/// `/undo` or `/diff` while the snapshots of the files are read.
pub(crate) fn files_busy(lang: Lang) -> &'static str {
    FILES_BUSY.get(lang)
}

/// A command asked for while a `!` command runs.
pub(crate) fn shell_running(lang: Lang) -> &'static str {
    SHELL_RUNNING.get(lang)
}

/// The offer of the service, over the input, with its keys.
pub(crate) fn service_offer(lang: Lang) -> &'static str {
    SERVICE_OFFER.get(lang)
}

/// The project a launch from the home folder offers, over the input.
pub(crate) fn project_offer(lang: Lang, shown: &str) -> String {
    PROJECT_OFFER.fill(lang, &[&shown])
}

/// The tip of the day, under the input, with the key that turns tips off.
pub(crate) fn tip_of_day(lang: Lang, tip: &str) -> String {
    TIP_OF_DAY.fill(lang, &[&tip])
}

/// Tips were turned off.
pub(crate) fn tips_off(lang: Lang) -> &'static str {
    TIPS_OFF.get(lang)
}

/// What the answer to the offer of the service did.
pub(crate) fn service_answered(lang: Lang, install: bool) -> &'static str {
    match install {
        true => SERVICE_INSTALLING.get(lang),
        false => SERVICE_DECLINED.get(lang),
    }
}

/// `working 4 min`: the turn runs, for `minutes` once it passed the first one.
pub(crate) fn working(lang: Lang, minutes: u64) -> String {
    match minutes {
        0 => WORKING.get(lang).to_owned(),
        _ => WORKING_FOR.fill(lang, &[&minutes]),
    }
}

/// `waiting for you`: a decision or a session waits for the person.
pub(crate) fn waiting_for_you(lang: Lang) -> &'static str {
    ATTENDS.get(lang)
}

/// Nothing runs, nothing waits.
pub(crate) fn ready(lang: Lang) -> &'static str {
    IDLE.get(lang)
}

/// How careful the session is, in the three words of the autonomy levels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Profile {
    Careful,
    Balanced,
    HandsOff,
    Plan,
}

impl Profile {
    /// Plan while the session plans, else from the autonomy level of the project, else from the
    /// permission mode of the session.
    pub(crate) fn of(level: Option<&str>, mode: &str) -> Self {
        match (level, mode) {
            (_, "plan") => Self::Plan,
            (Some("cautious"), _) => Self::Careful,
            (Some("balanced"), _) => Self::Balanced,
            (Some("autonomous"), _) => Self::HandsOff,
            (_, "acceptEdits") => Self::Balanced,
            (_, "auto" | "dontAsk" | "bypassPermissions") => Self::HandsOff,
            _ => Self::Careful,
        }
    }

    pub(crate) fn label(self, lang: Lang) -> &'static str {
        match self {
            Self::Careful => CAREFUL,
            Self::Balanced => BALANCED,
            Self::HandsOff => HANDS_OFF,
            Self::Plan => PLAN_PROFILE,
        }
        .get(lang)
    }
}

/// `68% left`: what the tightest window of the account leaves.
pub(crate) fn quota_left(lang: Lang, percent: u8) -> String {
    LEFT_OF_QUOTA.fill(lang, &[&percent])
}

/// `≈ 1 h 40 of work`: how long the work goes on at its pace before the limit of a window.
pub(crate) fn work_left(lang: Lang, secs: u64) -> String {
    let minutes = secs / 60;
    let (day, hours) = (minutes / 1_440, minutes % 1_440 / 60);
    let span = match (day, hours, minutes % 60) {
        (0, 0, rest) => format!("{rest} min"),
        (0, hours, rest) => format!("{hours} h {rest:02}"),
        (day, hours, _) => match lang {
            Lang::Fr => format!("{day} j {hours} h"),
            Lang::En => format!("{day} d {hours} h"),
        },
    };
    WORK_LEFT.fill(lang, &[&span])
}

/// The two keys that matter, at the right of the footer; one on a narrow terminal.
pub(crate) fn keys(lang: Lang, narrow: bool) -> &'static str {
    match narrow {
        true => KEYS_NARROW.get(lang),
        false => KEYS_WIDE.get(lang),
    }
}

const STATUS_TITLE: Localized = Localized::new("Statut", "Status");
const STATUS_OK: Localized = Localized::new("Tout va bien", "Everything is running well");
const STATUS_USED_UP: Localized = Localized::new(
    "Ton quota est épuisé jusqu'à {}.",
    "Your usage is used up until {}.",
);
const STATUS_ROWS: [Localized; 6] = [
    Localized::new("Claude", "Claude"),
    Localized::new("Usage", "Usage"),
    Localized::new("Autonomie", "Autonomy"),
    Localized::new("Modèle", "Model"),
    Localized::new("Contexte", "Context"),
    Localized::new("Dossier", "Folder"),
];
const STATUS_SIGNED_IN: Localized = Localized::new("connecté : {}", "signed in as {}");
const STATUS_LEFT_UNTIL: Localized =
    Localized::new("{} % restants jusqu'à {}", "{}% left until {}");
const STATUS_MORE: Localized = Localized::new(
    "/status verbose montre le reste",
    "/status verbose shows the rest",
);

/// The words of `/status`: the title, then `STATUS_ROWS` by index (account, usage, autonomy,
/// model, context, folder).
pub(crate) fn status_title(lang: Lang) -> &'static str {
    STATUS_TITLE.get(lang)
}

pub(crate) fn status_ok(lang: Lang) -> &'static str {
    STATUS_OK.get(lang)
}

pub(crate) fn status_used_up(lang: Lang, until: &str) -> String {
    STATUS_USED_UP.fill(lang, &[&until])
}

pub(crate) fn status_row(lang: Lang, row: usize) -> &'static str {
    STATUS_ROWS[row].get(lang)
}

pub(crate) fn status_signed_in(lang: Lang, account: &str) -> String {
    STATUS_SIGNED_IN.fill(lang, &[&account])
}

pub(crate) fn status_left_until(lang: Lang, percent: u8, until: &str) -> String {
    STATUS_LEFT_UNTIL.fill(lang, &[&percent, &until])
}

pub(crate) fn status_more(lang: Lang) -> &'static str {
    STATUS_MORE.get(lang)
}

const HELP_TITLE: Localized = Localized::new("Raccourcis", "Shortcuts");
const HELP_ROWS: [(Localized, &str); 8] = [
    (Localized::new("Envoyer", "Send"), "Enter"),
    (
        Localized::new("Retour à la ligne", "New line"),
        "Shift+Enter",
    ),
    (Localized::new("Agents", "Agents"), "Ctrl+A"),
    (
        Localized::new("Répondre aux questions", "Answer questions"),
        "Ctrl+Q",
    ),
    (
        Localized::new("Arrêter ce que je fais", "Stop what I'm doing"),
        "Esc",
    ),
    (
        Localized::new("Changer l'autonomie", "Change autonomy"),
        "Shift+Tab",
    ),
    (Localized::new("Commandes", "Commands"), "/"),
    (Localized::new("Cette aide", "This help"), "?"),
];
const HELP_NOTE: Localized = Localized::new(
    "Tout ça se fait aussi en me le demandant.",
    "Everything here is also possible by asking me.",
);
const HELP_NOTE_SHORT: Localized = Localized::new("Ou demande-moi.", "Or just ask me.");
const HELP_CLOSE: Localized = Localized::new("Échap pour fermer", "Esc to close");

/// The title of the help of `?`.
pub(crate) fn help_title(lang: Lang) -> &'static str {
    HELP_TITLE.get(lang)
}

/// The eight shortcuts, as `(what it does, the key)`, in the order of the two columns.
pub(crate) fn help_rows(lang: Lang) -> Vec<(&'static str, &'static str)> {
    HELP_ROWS
        .iter()
        .map(|(label, key)| (label.get(lang), *key))
        .collect()
}

/// The reminder that asking does it too, shorter on a narrow terminal.
pub(crate) fn help_note(lang: Lang, narrow: bool) -> &'static str {
    match narrow {
        true => HELP_NOTE_SHORT.get(lang),
        false => HELP_NOTE.get(lang),
    }
}

pub(crate) fn help_close(lang: Lang) -> &'static str {
    HELP_CLOSE.get(lang)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_english_words_are_claude_codes() {
        assert_eq!(quit_armed(Lang::En), "Press Ctrl-C again to exit");
        assert_eq!(interrupt(Lang::En), "esc to interrupt");
    }

    #[test]
    fn the_footer_says_the_state_the_profile_and_what_is_left_in_both_languages() {
        assert_eq!(working(Lang::En, 4), "working 4 min");
        assert_eq!(working(Lang::Fr, 0), "en cours");
        assert_eq!(waiting_for_you(Lang::Fr), "attend ta réponse");
        assert_eq!(quota_left(Lang::En, 68), "68% left");
        assert_eq!(quota_left(Lang::Fr, 68), "68 % restants");
        assert_eq!(keys(Lang::En, false), "Ctrl+A agents · ? help");
        assert_eq!(keys(Lang::Fr, true), "? aide");
        assert_eq!(
            Profile::of(Some("balanced"), "default").label(Lang::Fr),
            "Équilibré"
        );
        assert_eq!(Profile::of(None, "bypassPermissions"), Profile::HandsOff);
        assert_eq!(Profile::of(None, "default"), Profile::Careful);
    }

    #[test]
    fn the_help_has_eight_shortcuts_and_no_internal_word() {
        for lang in [Lang::En, Lang::Fr] {
            let rows = help_rows(lang);
            assert_eq!(rows.len(), 8);
            for (label, _) in rows {
                for banned in ["pilot", "pilote", "session", "token", "jeton"] {
                    assert!(!label.to_lowercase().contains(banned), "{label}");
                }
            }
        }
    }
}
