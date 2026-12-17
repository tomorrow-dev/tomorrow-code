//! What a setting says to a person: a short title, one sentence and, where it helps, what an empty
//! field means and the unit of its number. The label and the description of the schema stay the
//! technical text; a setting with no entry here falls back to a readable one worked out from them.

use crate::schema::{Lang, Localized, Setting};

/// The longest sentence a setting says by default.
pub const PLAIN_MAX: usize = 120;

struct Plain {
    key: &'static str,
    title: Localized,
    plain: Localized,
    /// What an empty field means; `""` when the default value says it.
    placeholder: Localized,
    unit: Localized,
}

const fn entry(
    key: &'static str,
    title: Localized,
    plain: Localized,
    placeholder: Localized,
    unit: Localized,
) -> Plain {
    Plain {
        key,
        title,
        plain,
        placeholder,
        unit,
    }
}

const fn l(fr: &'static str, en: &'static str) -> Localized {
    Localized::new(fr, en)
}

const NONE: Localized = l("", "");

static PLAIN: &[Plain] = &[
    entry(
        "level",
        l("Jusqu'où je peux aller seul", "How far I can go on my own"),
        l(
            "Choisis ce que je fais sans te demander, projet par projet.",
            "Choose what I do without asking, project by project.",
        ),
        NONE,
        NONE,
    ),
    entry(
        "autonomy",
        l("Jusqu'où je peux aller seul", "How far I can go on my own"),
        l(
            "Choisis ce que je fais sans te demander, pour tous tes projets.",
            "Choose what I do without asking, for all your projects.",
        ),
        NONE,
        NONE,
    ),
    entry(
        "budget",
        l("Budget par session", "Budget per session"),
        l(
            "Je m'arrête quand une session atteint ce montant.",
            "I stop when a session reaches this amount.",
        ),
        l("Pas de limite", "No limit"),
        l("$", "$"),
    ),
    entry(
        "askTimeoutMinutes",
        l(
            "Attente avant de décider seul",
            "Wait before deciding alone",
        ),
        l(
            "Sans réponse de ta part, une question suit ma recommandation après ce délai.",
            "With no answer from you, a question follows my recommendation after this wait.",
        ),
        NONE,
        l("min", "min"),
    ),
    entry(
        "boundary",
        l(
            "Ce que je ne fais jamais sans toi",
            "What I never do without you",
        ),
        l(
            "Ces actions attendent toujours ton accord, même en autonomie complète.",
            "These actions always wait for your approval, even when hands-off.",
        ),
        NONE,
        NONE,
    ),
    entry(
        "account",
        l("Compte principal", "Main account"),
        l(
            "Le compte que j'utilise en premier.",
            "The account I use first.",
        ),
        l("Celui de ton offre", "The one of your plan"),
        NONE,
    ),
    entry(
        "eurPer100Usd",
        l("Euros pour 100 $", "Euros for $100"),
        l(
            "Le taux qui affiche en euros le coût d'un compte API.",
            "The rate that shows the cost of an API account in euros.",
        ),
        NONE,
        l("€", "€"),
    ),
    entry(
        "router.mode",
        l("Choix du modèle selon le coût", "Model choice by cost"),
        l(
            "Je compare le coût de chaque modèle pour choisir le plus adapté.",
            "I compare the cost of each model to pick the most suitable.",
        ),
        NONE,
        NONE,
    ),
    entry(
        "skillRouter.threshold",
        l("Seuil des skills proposées", "Threshold of proposed skills"),
        l(
            "Plus il est haut, moins je te propose de skills avant un tour.",
            "The higher it is, the fewer skills I propose before a turn.",
        ),
        NONE,
        NONE,
    ),
    entry(
        "local_model",
        l("Modèle local", "Local model"),
        l(
            "Le modèle que j'utilise sur ton ordinateur, sans réseau.",
            "The model I use on your computer, with no network.",
        ),
        NONE,
        NONE,
    ),
    entry(
        "default_permissions",
        l("Profil de permissions", "Permission profile"),
        l(
            "Le jeu de règles posé par défaut sur tes sessions.",
            "The set of rules laid by default on your sessions.",
        ),
        l("Aucun", "None"),
        NONE,
    ),
    entry(
        "autopilot.default",
        l("Enchaîner le travail seul", "Keep working on my own"),
        l(
            "Les nouveaux projets enchaînent les éléments de la liste sans attendre.",
            "New projects work through the to-do list without waiting.",
        ),
        NONE,
        NONE,
    ),
    entry(
        "autopilot.quotaBudget",
        l("Budget de quota (%)", "Quota budget (%)"),
        l(
            "Part de la fenêtre du compte par défaut au-delà de laquelle l'Autopilot se met en pause.",
            "Share of the default account's window past which the Autopilot pauses.",
        ),
        l("Aucun", "None"),
        NONE,
    ),
    entry(
        "autopilot.priority",
        l("Projet prioritaire", "Priority project"),
        l(
            "Son travail en Autopilot part avant celui des autres projets.",
            "Its Autopilot work starts before that of the other projects.",
        ),
        l("Non", "No"),
        NONE,
    ),
    entry(
        "autopilot.dayBudget",
        l("Budget du jour ($)", "Day budget ($)"),
        l(
            "Ce que l'Autopilot peut dépenser par jour ; prévient à 80 %, pause à 100 %.",
            "What the Autopilot may spend a day; warns at 80 %, pauses at 100 %.",
        ),
        l("Aucun", "None"),
        NONE,
    ),
    entry(
        "autopilot.hours",
        l("Plage horaire", "Hours"),
        l(
            "Heures où l'Autopilot lance du travail, par exemple 8-20 ; pause en dehors.",
            "Hours in which the Autopilot starts work, such as 8-20; paused outside.",
        ),
        l("Toute heure", "Any hour"),
        NONE,
    ),
    entry(
        "autopilot.offHoursBudget",
        l(
            "Budget de nuit et de week-end ($)",
            "Night and weekend budget ($)",
        ),
        l(
            "Ce que l'Autopilot peut dépenser pendant que tu dors ; bilan au matin.",
            "What the Autopilot may spend while you sleep; a report in the morning.",
        ),
        l("Aucun", "None"),
        NONE,
    ),
    entry(
        "fleet.external",
        l("Sessions des autres outils", "Sessions from other tools"),
        l(
            "Montre ici le travail lancé depuis Claude Code ou OpenCode.",
            "Show here the work started from Claude Code or OpenCode.",
        ),
        NONE,
        NONE,
    ),
    entry(
        "progress.interval",
        l("Fréquence des points d'étape", "How often I report"),
        l(
            "Le délai entre deux messages d'avancement quand tu es absent.",
            "The wait between two progress messages while you are away.",
        ),
        NONE,
        l("min", "min"),
    ),
    entry(
        "maxConcurrent",
        l("Tâches en parallèle", "Tasks at once"),
        l(
            "Combien d'éléments d'un objectif avancent en même temps.",
            "How many items of a goal move at the same time.",
        ),
        NONE,
        NONE,
    ),
    entry(
        "executorModel",
        l("Modèle des tâches", "Model for tasks"),
        l(
            "Le modèle qui réalise les éléments d'un objectif.",
            "The model that carries out the items of a goal.",
        ),
        l("Choisi pour toi", "Chosen for you"),
        NONE,
    ),
    entry(
        "strongModel",
        l("Modèle pour les décisions", "Model for decisions"),
        l(
            "Le modèle le plus fort, réservé aux choix qui comptent.",
            "The strongest model, kept for the choices that matter.",
        ),
        l("Choisi pour toi", "Chosen for you"),
        NONE,
    ),
    entry(
        "lightModel",
        l("Modèle des relectures", "Model for reviews"),
        l(
            "Le modèle plus rapide qui relit, planifie et montre le résultat.",
            "The faster model that reviews, plans and shows the result.",
        ),
        l("Choisi pour toi", "Chosen for you"),
        NONE,
    ),
    entry(
        "merge.dependencies",
        l("Nouvelle dépendance", "New dependency"),
        l(
            "Je te demande avant de fusionner un travail qui ajoute une dépendance, ou je fusionne seul.",
            "I ask you before merging work that adds a dependency, or I merge it alone.",
        ),
        NONE,
        NONE,
    ),
    entry(
        "guardProfile",
        l("Niveau de contrôle", "Level of checks"),
        l(
            "Rapide ou prudent : à quel point je vérifie avant de livrer.",
            "Fast or careful: how much I check before delivering.",
        ),
        NONE,
        NONE,
    ),
    entry(
        "delivery.heavyCommands",
        l("Commandes lourdes", "Heavy commands"),
        l(
            "Les commandes longues, lancées une à la fois pour ménager l'ordinateur.",
            "Long commands, run one at a time to spare the computer.",
        ),
        NONE,
        NONE,
    ),
    entry(
        "delivery.check",
        l("Vérification après publication", "Check after publishing"),
        l(
            "Ce que je lance pour m'assurer que tout fonctionne après une publication.",
            "What I run to make sure everything works after publishing.",
        ),
        l("Aucune", "None"),
        NONE,
    ),
    entry(
        "delivery.preview",
        l("Adresse d'aperçu", "Preview address"),
        l(
            "Où voir le résultat d'une tâche avant de la publier.",
            "Where to see the result of a task before publishing it.",
        ),
        l("Pas d'aperçu", "No preview"),
        NONE,
    ),
    entry(
        "tickets.source",
        l("Liste de tâches du projet", "Project to-do list"),
        l(
            "D'où je tire les éléments à faire : un fichier ou un service.",
            "Where I take the items to do from: a file or a service.",
        ),
        l("Aucune", "None"),
        NONE,
    ),
    entry(
        "subagents",
        l("Assistants en parallèle", "Assistants at once"),
        l(
            "Combien d'assistants une session peut lancer en même temps.",
            "How many assistants a session can start at the same time.",
        ),
        NONE,
        NONE,
    ),
    entry(
        "workers",
        l("Puissance utilisée", "Power used"),
        l(
            "Le nombre de tâches que l'ordinateur mène de front.",
            "The number of jobs the computer runs side by side.",
        ),
        NONE,
        NONE,
    ),
    entry(
        "memory_reserve_mb",
        l("Mémoire laissée libre", "Memory kept free"),
        l(
            "La mémoire que je ne touche pas, pour que l'ordinateur reste fluide.",
            "The memory I leave alone so the computer stays smooth.",
        ),
        NONE,
        l("Mo", "MB"),
    ),
    entry(
        "cleanupPeriodDays",
        l("Durée de conservation", "How long to keep"),
        l(
            "Les sessions inactives plus longtemps sont effacées de ton ordinateur.",
            "Sessions idle for longer are erased from your computer.",
        ),
        NONE,
        l("jours", "days"),
    ),
    entry(
        "disk_alert_mb",
        l("Alerte d'espace disque", "Disk space alert"),
        l(
            "Je te préviens quand il reste moins de place que cela.",
            "I warn you when less room than this is left.",
        ),
        NONE,
        l("Mo", "MB"),
    ),
    entry(
        "workspace",
        l("Dossier des projets", "Projects folder"),
        l(
            "Le dossier où je crée et je clone tes nouveaux projets.",
            "The folder where I create and clone your new projects.",
        ),
        l("Ton dossier personnel", "Your home folder"),
        NONE,
    ),
    entry(
        "fastMode",
        l("Mode rapide", "Fast mode"),
        l(
            "Des réponses plus rapides, au prix d'un coût plus élevé.",
            "Faster answers, at a higher cost.",
        ),
        NONE,
        NONE,
    ),
    entry(
        "messageThreads",
        l("Envois allégés", "Lighter requests"),
        l(
            "J'envoie seulement les nouveaux messages au lieu de toute la conversation.",
            "I send only the new messages instead of the whole conversation.",
        ),
        NONE,
        NONE,
    ),
    entry(
        "completeAnswers",
        l("Réponses complètes", "Complete answers"),
        l(
            "Je donne la réponse en entier plutôt qu'un résumé.",
            "I give the whole answer rather than a summary.",
        ),
        NONE,
        NONE,
    ),
    entry(
        "theme",
        l("Couleurs du terminal", "Terminal colours"),
        l(
            "Le thème de couleurs de tmrw dans un terminal.",
            "The colour theme of tmrw in a terminal.",
        ),
        l("Celui du terminal", "The terminal's own"),
        NONE,
    ),
    entry(
        "outputStyle",
        l("Style de réponse", "Answer style"),
        l(
            "Le ton et la forme de mes réponses.",
            "The tone and shape of my answers.",
        ),
        l("Standard", "Standard"),
        NONE,
    ),
    entry(
        "autoMode.accepted",
        l("Mode automatique accepté", "Automatic mode accepted"),
        l(
            "Tu as déjà accepté les conditions du mode automatique.",
            "You have already accepted the terms of the automatic mode.",
        ),
        NONE,
        NONE,
    ),
    entry(
        "autoDreamEnabled",
        l("Ranger ma mémoire", "Tidy my memory"),
        l(
            "Je consolide ce que j'ai retenu entre deux sessions.",
            "I consolidate what I have learned between two sessions.",
        ),
        NONE,
        NONE,
    ),
    entry(
        "autoUpdatesChannel",
        l("Type de mises à jour", "Kind of updates"),
        l(
            "Les versions les plus récentes, ou seulement les plus stables.",
            "The most recent versions, or only the most stable ones.",
        ),
        NONE,
        NONE,
    ),
    entry(
        "autoUpdates",
        l("Mises à jour automatiques", "Automatic updates"),
        l(
            "J'installe les nouvelles versions de tmrw toute seule.",
            "I install new versions of tmrw by myself.",
        ),
        NONE,
        NONE,
    ),
    entry(
        "discordPresence",
        l("Présence Discord", "Discord presence"),
        l(
            "Affiche sur Discord ce sur quoi tu travailles.",
            "Show on Discord what you are working on.",
        ),
        l("Désactivée", "Off"),
        NONE,
    ),
    entry(
        "editorMode",
        l("Mode de saisie", "Typing mode"),
        l(
            "Normal, ou les touches de vim pour écrire dans le terminal.",
            "Normal, or vim keys for typing in the terminal.",
        ),
        NONE,
        NONE,
    ),
    entry(
        "teammateMode",
        l("Affichage des assistants", "How assistants show"),
        l(
            "Comment les assistants s'affichent dans le terminal.",
            "How the assistants show in the terminal.",
        ),
        NONE,
        NONE,
    ),
    entry(
        "hideVimModeIndicator",
        l("Masquer l'indicateur vim", "Hide the vim indicator"),
        l(
            "Cache le mode vim affiché sous la zone de saisie.",
            "Hide the vim mode shown under the typing area.",
        ),
        NONE,
        NONE,
    ),
    entry(
        "alwaysThinkingEnabled",
        l("Réfléchir plus longtemps", "Think for longer"),
        l(
            "Je prends le temps de réfléchir avant de répondre.",
            "I take time to think before answering.",
        ),
        NONE,
        NONE,
    ),
    entry(
        "promptSuggestionEnabled",
        l("Suggérer la suite", "Suggest what comes next"),
        l(
            "Je te propose une idée de message à envoyer ensuite.",
            "I suggest an idea for the next message you could send.",
        ),
        NONE,
        NONE,
    ),
    entry(
        "spinnerTipsEnabled",
        l("Astuces pendant l'attente", "Tips while waiting"),
        l(
            "Je montre une astuce pendant que je travaille.",
            "I show a tip while I work.",
        ),
        NONE,
        NONE,
    ),
    entry(
        "tips",
        l("Astuce du jour", "Tip of the day"),
        l(
            "Une ligne par jour au plus pour découvrir ce que je sais faire.",
            "One line a day at most to find out what I can do.",
        ),
        NONE,
        NONE,
    ),
    entry(
        "prefersReducedMotion",
        l("Réduire les animations", "Reduce animations"),
        l("Moins de mouvement à l'écran.", "Less movement on screen."),
        NONE,
        NONE,
    ),
    entry(
        "showThinkingSummaries",
        l("Montrer ma réflexion", "Show my thinking"),
        l(
            "J'affiche un résumé de ma réflexion avant de répondre.",
            "I show a summary of my thinking before answering.",
        ),
        NONE,
        NONE,
    ),
    entry(
        "axScreenReader",
        l("Lecteur d'écran", "Screen reader"),
        l(
            "Une présentation plus simple pour les lecteurs d'écran.",
            "A simpler layout for screen readers.",
        ),
        NONE,
        NONE,
    ),
    entry(
        "voiceEnabled",
        l("Dictée vocale", "Voice dictation"),
        l(
            "Parle au lieu d'écrire, dans le terminal.",
            "Speak instead of typing, in the terminal.",
        ),
        NONE,
        NONE,
    ),
    entry(
        "syntaxHighlightingDisabled",
        l("Code sans couleurs", "Code without colours"),
        l(
            "Affiche le code en une seule couleur.",
            "Show code in a single colour.",
        ),
        NONE,
        NONE,
    ),
    entry(
        "scrollSpeed",
        l("Vitesse de défilement", "Scroll speed"),
        l(
            "Le nombre de lignes qu'un cran de molette fait défiler.",
            "How many lines one notch of the wheel scrolls.",
        ),
        NONE,
        l("lignes", "lines"),
    ),
    entry(
        "lang",
        l("Langue", "Language"),
        l(
            "Toute l'application, y compris ce que je t'écris.",
            "The whole app, including what I write to you.",
        ),
        NONE,
        NONE,
    ),
    entry(
        "channels.quietHours",
        l("Silence la nuit", "Quiet at night"),
        l(
            "Rien de 22 h à 8 h ; ce qui attend part au matin.",
            "Nothing from 10 pm to 8 am; what waits goes out in the morning.",
        ),
        NONE,
        NONE,
    ),
    entry(
        "notifications.push.question",
        l("Quand j'ai besoin de toi", "When I need you"),
        l(
            "Une question attend ta réponse.",
            "A question is waiting for your answer.",
        ),
        NONE,
        NONE,
    ),
    entry(
        "notifications.push.permission",
        l("Quand je demande ton accord", "When I ask your approval"),
        l(
            "Une action attend que tu l'autorises ou la refuses.",
            "An action is waiting for you to allow or refuse it.",
        ),
        NONE,
        NONE,
    ),
    entry(
        "notifications.push.progress",
        l("Points d'étape", "Progress updates"),
        l(
            "Ce qui est fait, en cours et à venir quand je travaille seul.",
            "What is done, under way and next while I work on my own.",
        ),
        NONE,
        NONE,
    ),
    entry(
        "notifications.push.failure",
        l("Quand quelque chose échoue", "When something fails"),
        l(
            "Une tâche s'arrête sur une erreur.",
            "A task stops on an error.",
        ),
        NONE,
        NONE,
    ),
    entry(
        "notifications.push.batch",
        l("Quand une série est finie", "When a batch is done"),
        l(
            "Une tâche a fini tout ce qu'elle devait faire.",
            "A task has finished everything it had to do.",
        ),
        NONE,
        NONE,
    ),
];

impl Setting {
    fn plain_entry(&self) -> Option<&'static Plain> {
        PLAIN.iter().find(|entry| entry.key == self.key())
    }

    /// A short title without a key name, a unit in parentheses or code.
    pub fn title(&self, lang: Lang) -> String {
        match self.plain_entry() {
            Some(entry) if !entry.title.get(lang).is_empty() => entry.title.get(lang).to_owned(),
            _ => tidy(self.label(lang)),
        }
    }

    /// One sentence of at most [`PLAIN_MAX`] characters, with no code in it.
    pub fn plain(&self, lang: Lang) -> String {
        match self.plain_entry() {
            Some(entry) if !entry.plain.get(lang).is_empty() => entry.plain.get(lang).to_owned(),
            _ => first_sentence(self.description(lang)),
        }
    }

    /// What an empty field means, or the default value; `None` when neither says anything.
    pub fn placeholder(&self, lang: Lang) -> Option<String> {
        if let Some(entry) = self
            .plain_entry()
            .filter(|entry| !entry.placeholder.get(lang).is_empty())
        {
            return Some(entry.placeholder.get(lang).to_owned());
        }
        if matches!(
            self.kind(),
            crate::schema::Kind::Choice { .. } | crate::schema::Kind::Bool { .. }
        ) {
            return None;
        }
        match self.default_value()? {
            serde_json::Value::String(text) if text == crate::schema::AUTO => {
                Some(lang.pick("Automatique", "Automatic").to_owned())
            }
            serde_json::Value::String(text) => Some(text),
            serde_json::Value::Number(number) => Some(number.to_string()),
            _ => None,
        }
    }

    /// The unit of the value (`min`, `Mo`, `$`).
    pub fn unit(&self, lang: Lang) -> Option<&'static str> {
        self.plain_entry()
            .map(|entry| entry.unit.get(lang))
            .filter(|unit| !unit.is_empty())
    }

    /// Whether a person-written entry says this setting.
    pub fn is_plain(&self) -> bool {
        self.plain_entry().is_some()
    }
}

/// The label without a unit in parentheses: `Budget de session ($)` is `Budget de session`.
fn tidy(label: &str) -> String {
    let cut = label.find(" (").unwrap_or(label.len());
    label[..cut].replace('`', "")
}

/// The first sentence of `text` with the code marks gone, cut at [`PLAIN_MAX`] characters.
fn first_sentence(text: &str) -> String {
    let clean = text.replace('`', "");
    let end = clean
        .char_indices()
        .find(|(at, c)| {
            *c == '.'
                && clean[*at + 1..]
                    .chars()
                    .next()
                    .is_none_or(char::is_whitespace)
        })
        .map_or(clean.len(), |(at, _)| at + 1);
    let sentence = clean[..end].trim();
    if sentence.chars().count() <= PLAIN_MAX {
        return sentence.to_owned();
    }
    let kept: String = sentence.chars().take(PLAIN_MAX - 1).collect();
    format!("{}…", kept.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::{Kind, Schema};

    #[test]
    fn every_setting_a_person_edits_says_itself_in_plain_words_in_both_languages() {
        let mut missing = Vec::new();
        for setting in Schema::builtin().iter() {
            if matches!(setting.kind(), Kind::Table | Kind::Object | Kind::Section) {
                continue;
            }
            for lang in [Lang::Fr, Lang::En] {
                let title = setting.title(lang);
                let plain = setting.plain(lang);
                for text in [&title, &plain] {
                    assert!(
                        !text.contains('`') && !text.contains('_') && !text.contains("--"),
                        "{} reads like code: {text}",
                        setting.key()
                    );
                }
                assert!(
                    !title.is_empty() && title.chars().count() <= 40,
                    "{}",
                    setting.key()
                );
                assert!(
                    plain.chars().count() <= PLAIN_MAX,
                    "{} is too long: {plain}",
                    setting.key()
                );
            }
            if !setting.is_plain() {
                missing.push(setting.key());
            }
        }
        assert!(missing.is_empty(), "no plain entry: {missing:?}");
    }
}
