//! The screen of `/autonomy`: the same story as the web screen, in text. The state of the work in
//! one sentence, where each item stands, why nothing moves and the settings in force with where
//! they come from. `p` pauses or resumes, the arrows scroll, Esc closes. At 60 columns a setting
//! takes two lines, its value and then its source.

use tmrw_config::Lang;

/// What the engine of the project does now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineState {
    Running,
    Ready,
    /// A question or an irreversible action waits for the person.
    Waiting,
    Blocked,
    Paused,
    Quota,
    Empty,
}

/// One reason the work does not move, or waits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cause {
    Paused,
    Question,
    Irreversible,
    /// An item failed twice in a row: its title.
    Failures(String),
    Quota,
    /// The project has two sources of items: which.
    Sources(String),
    /// The level asks for every change and nobody can answer in the background.
    Headless,
    /// Older settings win over the level: how many.
    Conflict(usize),
    /// Deliveries wait for the approval of the person: how many.
    Review(usize),
    NoRemote,
    IdentityMissing,
}

impl Cause {
    /// Whether it blocks the work, rather than makes it wait.
    fn blocks(&self) -> bool {
        matches!(
            self,
            Self::Question
                | Self::Irreversible
                | Self::Failures(_)
                | Self::Sources(_)
                | Self::Headless
                | Self::Conflict(_)
        )
    }
}

/// Where a setting in force comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Project,
    Level,
    Account,
    Default,
    /// An older setting that wins over the level chosen.
    Legacy,
}

/// A setting in force: `key` is `permissions`, `merge`, `guard` or `concurrency`, `value` its raw
/// value (`cautious`, `held`, `safe`, `3`), `chosen` what the level asks when an older setting wins.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingRow {
    pub key: String,
    pub value: String,
    pub source: Source,
    pub chosen: Option<String>,
}

/// What the host gives the `/autonomy` screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutonomyDialog {
    pub project: String,
    pub state: EngineState,
    pub working: usize,
    pub queued: usize,
    pub next: Option<String>,
    /// The items at each of the six steps: to do, questions, in progress, checking, to approve,
    /// delivered.
    pub stages: [usize; 6],
    pub causes: Vec<Cause>,
    pub settings: Vec<SettingRow>,
}

/// How a line of the screen is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tone {
    Title,
    Plain,
    Dim,
    Ok,
    Warn,
    Bad,
}

#[derive(Debug)]
pub(crate) struct AutonomyPanel {
    dialog: AutonomyDialog,
    scroll: usize,
}

impl AutonomyPanel {
    pub fn new(dialog: AutonomyDialog) -> Self {
        Self { dialog, scroll: 0 }
    }

    pub fn paused(&self) -> bool {
        self.dialog.state == EngineState::Paused
    }

    pub fn refresh(&mut self, dialog: AutonomyDialog) {
        self.dialog = dialog;
    }

    pub fn up(&mut self) {
        self.scroll = self.scroll.saturating_sub(1);
    }

    pub fn down(&mut self) {
        self.scroll += 1;
    }

    /// Keeps the scroll where the last line still shows: `rows` lines in a screen `height` high.
    pub fn keep_in(&mut self, rows: usize, height: usize) {
        self.scroll = self.scroll.min(rows.saturating_sub(height));
    }

    pub fn scroll(&self) -> usize {
        self.scroll
    }

    /// The lines of the screen at `width` columns.
    pub fn lines(&self, lang: Lang, width: usize) -> Vec<(Tone, String)> {
        let d = &self.dialog;
        let w = Words(lang);
        let blank = || (Tone::Plain, String::new());
        let (tone, sentence) = w.sentence(d);
        let mut out = vec![
            (Tone::Title, w.title(&d.project)),
            blank(),
            (tone, sentence),
            (Tone::Dim, w.lead(d)),
            blank(),
            (Tone::Title, w.why().to_owned()),
        ];
        if d.causes.is_empty() {
            out.push((Tone::Ok, format!("  {}", w.nothing_blocks())));
        }
        for cause in &d.causes {
            let tone = if cause.blocks() {
                Tone::Bad
            } else {
                Tone::Warn
            };
            out.push((tone, format!("  {}", w.cause(cause))));
        }
        out.push(blank());

        out.push((Tone::Title, w.pipeline().to_owned()));
        let wide = width >= 80;
        let steps = w.stages();
        if wide {
            let line = steps
                .iter()
                .zip(d.stages)
                .map(|(step, n)| format!("{step} {n}"))
                .collect::<Vec<_>>()
                .join(" · ");
            out.push((Tone::Plain, format!("  {line}")));
        } else {
            for (step, n) in steps.iter().zip(d.stages) {
                out.push((Tone::Plain, format!("  {step}: {n}")));
            }
        }
        out.push(blank());

        out.push((Tone::Title, w.settings().to_owned()));
        for row in &d.settings {
            let tone = if row.chosen.is_some() {
                Tone::Warn
            } else {
                Tone::Plain
            };
            let mark = if row.chosen.is_some() { '!' } else { '✓' };
            let label = w.key(&row.key);
            let value = w.value(&row.key, &row.value);
            let source = w.source(
                row.source,
                row.chosen
                    .as_deref()
                    .map(|chosen| w.value(&row.key, chosen)),
            );
            if wide {
                out.push((tone, format!("  {mark} {label:<12} {value} · {source}")));
            } else {
                out.push((tone, format!("  {mark} {label}: {value}")));
                out.push((Tone::Dim, format!("      {source}")));
            }
        }
        out.push(blank());
        out.push((Tone::Dim, w.keys(self.paused())));
        out
    }
}

/// The words of the screen in one language.
struct Words(Lang);

impl Words {
    fn pick(&self, fr: &str, en: &str) -> String {
        match self.0 {
            Lang::Fr => fr.to_owned(),
            Lang::En => en.to_owned(),
        }
    }

    fn title(&self, project: &str) -> String {
        self.pick(
            &format!("Autopilot · {project}"),
            &format!("Autopilot · {project}"),
        )
    }

    fn sentence(&self, d: &AutonomyDialog) -> (Tone, String) {
        let (n, q) = (d.working, d.queued);
        match d.state {
            EngineState::Running => (
                Tone::Ok,
                self.pick(
                    &format!("Je travaille : {n} assistant(s) au travail."),
                    &format!("Working: {n} assistant(s) at work."),
                ),
            ),
            EngineState::Ready => (
                Tone::Ok,
                self.pick(
                    &format!("Prêt : {q} élément(s) en attente."),
                    &format!("Ready: {q} item(s) waiting."),
                ),
            ),
            EngineState::Waiting => (
                Tone::Warn,
                self.pick("En pause : j'ai besoin de toi.", "Paused: I need you."),
            ),
            EngineState::Blocked => (Tone::Bad, self.pick("Rien n'avance.", "Nothing is moving.")),
            EngineState::Paused => (
                Tone::Warn,
                self.pick(
                    "En pause : tu as arrêté le travail.",
                    "Paused: you stopped the work.",
                ),
            ),
            EngineState::Quota => (
                Tone::Warn,
                self.pick(
                    "En pause jusqu'à la réinitialisation du quota, reprise automatique.",
                    "Paused until the quota resets, resuming by itself.",
                ),
            ),
            EngineState::Empty => (
                Tone::Dim,
                self.pick("Rien à faire pour l'instant.", "Nothing to do for now."),
            ),
        }
    }

    fn lead(&self, d: &AutonomyDialog) -> String {
        match (&d.state, &d.next) {
            (EngineState::Running | EngineState::Ready, Some(next)) => {
                self.pick(&format!("Prochain : {next}"), &format!("Next: {next}"))
            }
            (EngineState::Blocked, _) => self.pick(
                "Ton travail est en sécurité. Le premier point ci-dessous suffit à relancer.",
                "Your work is safe. The first point below is enough to restart.",
            ),
            (EngineState::Paused, _) => self.pick(
                "Les assistants finissent leur action en cours. Rien n'est perdu.",
                "The assistants finish their current action. Nothing is lost.",
            ),
            (EngineState::Empty, _) => self.pick(
                "Dis-moi ce que tu veux construire, ou ajoute des éléments dans Travail.",
                "Tell me what you want to build, or add items in Work.",
            ),
            _ => String::new(),
        }
    }

    fn why(&self) -> &'static str {
        match self.0 {
            Lang::Fr => "Pourquoi ça ne bouge pas ?",
            Lang::En => "Why isn't it moving?",
        }
    }

    fn nothing_blocks(&self) -> String {
        self.pick("Rien ne bloque.", "Nothing is blocking.")
    }

    fn cause(&self, cause: &Cause) -> String {
        match cause {
            Cause::Paused => self.pick("Tu as mis le travail en pause.", "You paused the work."),
            Cause::Question => {
                self.pick("Une question t'attend.", "A question is waiting for you.")
            }
            Cause::Irreversible => self.pick(
                "Une action définitive attend ta décision.",
                "An action that can't be undone waits for your decision.",
            ),
            Cause::Failures(title) => self.pick(
                &format!("« {title} » a échoué deux fois de suite."),
                &format!("“{title}” failed twice in a row."),
            ),
            Cause::Quota => self.pick(
                "Le quota est épuisé : reprise automatique à la réinitialisation.",
                "The quota is spent: it resumes by itself at the reset.",
            ),
            Cause::Sources(why) => self.pick(
                &format!("Le projet a deux sources d'éléments : {why}"),
                &format!("The project has two sources of items: {why}"),
            ),
            Cause::Headless => self.pick(
                "L'assistant ne peut pas écrire : permission refusée.",
                "The assistant can't write: permission denied.",
            ),
            Cause::Conflict(n) => self.pick(
                &format!("Un ancien réglage l'emporte sur ton niveau : {n} à corriger."),
                &format!("An older setting wins over your level: {n} to fix."),
            ),
            Cause::Review(n) => self.pick(
                &format!("Livraisons en attente de ton accord : {n}."),
                &format!("Deliveries waiting for your approval: {n}."),
            ),
            Cause::NoRemote => self.pick(
                "Pas de dépôt GitHub : les livraisons se fusionnent ici.",
                "No GitHub repository: deliveries are merged here.",
            ),
            Cause::IdentityMissing => self.pick(
                "Ton nom et ton e-mail manquent pour signer les livraisons.",
                "Your name and email are missing to sign deliveries.",
            ),
        }
    }

    fn pipeline(&self) -> &'static str {
        match self.0 {
            Lang::Fr => "Où en est chaque élément",
            Lang::En => "Where each item stands",
        }
    }

    fn stages(&self) -> [&'static str; 6] {
        match self.0 {
            Lang::Fr => [
                "À faire",
                "Questions",
                "En préparation",
                "Vérification",
                "À valider",
                "Livré",
            ],
            Lang::En => [
                "To do",
                "Questions",
                "In progress",
                "Checking",
                "To approve",
                "Delivered",
            ],
        }
    }

    fn settings(&self) -> &'static str {
        match self.0 {
            Lang::Fr => "Réglages en vigueur",
            Lang::En => "Settings in force",
        }
    }

    fn key(&self, key: &str) -> String {
        match (self.0, key) {
            (Lang::Fr, "permissions") => "Permissions".to_owned(),
            (Lang::Fr, "merge") => "Fusion".to_owned(),
            (Lang::Fr, "guard") => "Contrôle".to_owned(),
            (Lang::Fr, "concurrency") => "Concurrence".to_owned(),
            (Lang::En, "permissions") => "Permissions".to_owned(),
            (Lang::En, "merge") => "Merging".to_owned(),
            (Lang::En, "guard") => "Checks".to_owned(),
            (Lang::En, "concurrency") => "Concurrency".to_owned(),
            (_, other) => other.to_owned(),
        }
    }

    fn value(&self, key: &str, value: &str) -> String {
        if key == "concurrency" {
            return self.pick(
                &format!("{value} élément(s) à la fois"),
                &format!("{value} item(s) at a time"),
            );
        }
        let (fr, en) = match value {
            "cautious" => (
                "Je demande avant chaque modification",
                "I ask before every change",
            ),
            "balanced" => (
                "Je modifie seul, je demande pour le reste",
                "I edit on my own, I ask for the rest",
            ),
            "autonomous" => (
                "Je travaille seul dans le dossier de travail",
                "I work on my own in the working folder",
            ),
            "held" => (
                "J'attends ton accord pour chaque livraison",
                "I wait for your approval on each delivery",
            ),
            "auto" => (
                "Je fusionne seul quand tout est vert",
                "I merge on my own when everything is green",
            ),
            "safe" => (
                "Une relecture à froid avant la fusion",
                "A cold review before merging",
            ),
            "fast" => (
                "Fusion dès que les preuves sont vertes",
                "Merge as soon as the proofs are green",
            ),
            other => (other, other),
        };
        self.pick(fr, en)
    }

    fn source(&self, source: Source, chosen: Option<String>) -> String {
        let base = match source {
            Source::Project => self.pick("Vient de ce projet", "Comes from this project"),
            Source::Level => self.pick("Vient du niveau", "Comes from the level"),
            Source::Account => self.pick("Vient de ton compte", "Comes from your account"),
            Source::Default => self.pick("Réglage par défaut", "Default setting"),
            Source::Legacy => self.pick("Ancien réglage : il l'emporte", "Older setting: it wins"),
        };
        match chosen {
            Some(value) => format!(
                "{base} · {}",
                self.pick(
                    &format!("Ton niveau demande : {value}"),
                    &format!("Your level asks for: {value}"),
                )
            ),
            None => base,
        }
    }

    fn keys(&self, paused: bool) -> String {
        match (self.0, paused) {
            (Lang::Fr, false) => "[p] Mettre en pause · ↑↓ défiler · Échap fermer".to_owned(),
            (Lang::Fr, true) => "[p] Reprendre · ↑↓ défiler · Échap fermer".to_owned(),
            (Lang::En, false) => "[p] Pause · ↑↓ scroll · Esc close".to_owned(),
            (Lang::En, true) => "[p] Resume · ↑↓ scroll · Esc close".to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dialog() -> AutonomyDialog {
        AutonomyDialog {
            project: "demo".into(),
            state: EngineState::Blocked,
            working: 0,
            queued: 2,
            next: Some("Écran de connexion".into()),
            stages: [2, 0, 1, 0, 1, 3],
            causes: vec![Cause::Failures("Paiement".into()), Cause::NoRemote],
            settings: vec![
                SettingRow {
                    key: "guard".into(),
                    value: "safe".into(),
                    source: Source::Legacy,
                    chosen: Some("fast".into()),
                },
                SettingRow {
                    key: "concurrency".into(),
                    value: "3".into(),
                    source: Source::Default,
                    chosen: None,
                },
            ],
        }
    }

    #[test]
    fn the_screen_says_the_state_the_causes_and_the_source_of_each_setting() {
        let panel = AutonomyPanel::new(dialog());
        let text: Vec<String> = panel
            .lines(Lang::Fr, 100)
            .into_iter()
            .map(|(_, line)| line)
            .collect();
        assert!(text.contains(&"Rien n'avance.".to_owned()));
        assert!(text.iter().any(|l| l.contains("« Paiement » a échoué")));
        assert!(text.iter().any(|l| l.contains("À faire 2 · Questions 0")));
        assert!(
            text.iter()
                .any(|l| l.contains("Ancien réglage : il l'emporte · Ton niveau demande"))
        );
    }

    #[test]
    fn at_60_columns_a_setting_takes_two_lines() {
        let panel = AutonomyPanel::new(dialog());
        let lines = panel.lines(Lang::En, 60);
        let at = lines
            .iter()
            .position(|(_, line)| line.starts_with("  ! Checks"))
            .unwrap();
        assert!(lines[at + 1].1.trim_start().starts_with("Older setting"));
    }
}
