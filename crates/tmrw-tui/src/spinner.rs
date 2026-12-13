//! The sign of the wait and what goes with it: the verbs that stand for a wait nothing explains
//! (`spinnerVerbs` of Claude Code, decision L11-6), the tips under it (`spinnerTipsEnabled`,
//! `spinnerTipsOverride`), and the motion the person can turn off (`prefersReducedMotion`,
//! `CLAUDE_CODE_ACCESSIBILITY`).

use std::time::{Duration, Instant};

use serde_json::Value;
use tmrw_config::Lang;

use crate::words;

/// The edges of a framed panel: none for a screen reader (`CLAUDE_CODE_ACCESSIBILITY`), which
/// reads a border as noise, all of them otherwise.
pub(crate) fn panel_edges() -> ratatui::widgets::Borders {
    let flat = std::env::var("CLAUDE_CODE_ACCESSIBILITY").is_ok_and(|value| {
        matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "1" | "true" | "yes" | "on"
        )
    });
    match flat {
        true => ratatui::widgets::Borders::NONE,
        false => ratatui::widgets::Borders::ALL,
    }
}

/// Claude Code's verbs, for a wait the session cannot explain.
const VERBS: &[&str] = &[
    "Accomplishing",
    "Actioning",
    "Actualizing",
    "Baking",
    "Brewing",
    "Calculating",
    "Cerebrating",
    "Churning",
    "Clauding",
    "Coalescing",
    "Cogitating",
    "Computing",
    "Conjuring",
    "Considering",
    "Cooking",
    "Crafting",
    "Creating",
    "Crunching",
    "Deliberating",
    "Determining",
    "Doing",
    "Effecting",
    "Finagling",
    "Forging",
    "Forming",
    "Generating",
    "Hatching",
    "Herding",
    "Honking",
    "Hustling",
    "Ideating",
    "Inferring",
    "Manifesting",
    "Marinating",
    "Moseying",
    "Mulling",
    "Mustering",
    "Musing",
    "Noodling",
    "Percolating",
    "Pondering",
    "Processing",
    "Puttering",
    "Reticulating",
    "Ruminating",
    "Schlepping",
    "Shucking",
    "Simmering",
    "Smooshing",
    "Spinning",
    "Stewing",
    "Synthesizing",
    "Thinking",
    "Transmuting",
    "Vibing",
    "Working",
];

/// The same playful wait in French, for a screen in French.
const VERBS_FR: &[&str] = &[
    "Bidouillage",
    "Bricolage",
    "Brassage",
    "Cogitation",
    "Concoction",
    "Cuisson",
    "Décorticage",
    "Délibération",
    "Distillation",
    "Échafaudage",
    "Élucubration",
    "Fermentation",
    "Fignolage",
    "Forgeage",
    "Gambergeage",
    "Infusion",
    "Macération",
    "Maturation",
    "Méditation",
    "Mijotage",
    "Mitonnage",
    "Moulinage",
    "Ourdissage",
    "Pétrissage",
    "Peaufinage",
    "Percolation",
    "Pianotage",
    "Raffinage",
    "Remue-méninges",
    "Rêvasserie",
    "Rumination",
    "Ruminage",
    "Sculptage",
    "Tambouillage",
    "Tergiversation",
    "Tissage",
    "Torréfaction",
    "Touillage",
    "Tricotage",
    "Turbinage",
];

/// What tmrw has that a person coming from Claude Code may not know.
const TIPS: &[&str] = &[
    "Ctrl+K on an empty input opens the palette: commands, skills, sessions, models",
    "/btw asks a side question while the turn goes on",
    "Ctrl+O shows the whole transcript; o in it shows a call's full output",
    "/focus keeps only your prompts, the summaries and the responses",
    "Ctrl+\\ opens the side panel: files changed, plan, team, context",
    "Ctrl+Q keeps your message for the end of the turn instead of steering it",
    "/usage shows each window of your plan and when it resets",
    "/theme changes the colours, /vim turns vim mode on",
    "/statusline sets up your own status line",
    "↓ on the last line of the input reaches the team and the tasks",
    "/recap tells the session in one line",
    "/tasks lists what runs in the background",
];

/// The same tips in French, for a screen in French.
const TIPS_FR: &[&str] = &[
    "Ctrl+K sur une saisie vide ouvre la palette : commandes, skills, sessions, modèles",
    "/btw pose une question à part pendant que le tour continue",
    "Ctrl+O montre toute la transcription ; o y montre la sortie complète d'un appel",
    "/focus ne garde que vos prompts, les résumés et les réponses",
    "Ctrl+\\ ouvre le panneau latéral : fichiers modifiés, plan, équipe, contexte",
    "Ctrl+Q garde votre message pour la fin du tour au lieu de le diriger",
    "/usage montre chaque fenêtre de votre forfait et sa réinitialisation",
    "/theme change les couleurs, /vim active le mode vim",
    "/statusline configure votre propre ligne d'état",
    "↓ sur la dernière ligne de la saisie atteint l'équipe et les tâches",
    "/recap résume la session en une ligne",
    "/tasks liste ce qui tourne en arrière-plan",
];

/// The spinner of the screen: its verbs, its tips, and whether it moves.
#[derive(Debug, Clone)]
pub struct Spinner {
    verbs: Vec<String>,
    /// The verbs on a screen in French: the person's own verbs are added or replace them too.
    verbs_fr: Vec<String>,
    tips: Vec<String>,
    /// The tips of tmrw in French; empty once the person chose their own or turned tips off.
    tips_fr: Vec<String>,
    /// `prefersReducedMotion` or `CLAUDE_CODE_ACCESSIBILITY`: the sign stays still.
    still: bool,
    /// `CLAUDE_CODE_ACCESSIBILITY`: plain words for a screen reader, no signs that turn.
    flat: bool,
}

impl Default for Spinner {
    fn default() -> Self {
        Self {
            verbs: VERBS.iter().map(|verb| (*verb).to_owned()).collect(),
            verbs_fr: VERBS_FR.iter().map(|verb| (*verb).to_owned()).collect(),
            tips: TIPS.iter().map(|tip| (*tip).to_owned()).collect(),
            tips_fr: TIPS_FR.iter().map(|tip| (*tip).to_owned()).collect(),
            still: false,
            flat: false,
        }
    }
}

impl Spinner {
    /// `spinnerVerbs`: `{ "mode": "append" | "replace", "verbs": [...] }`.
    #[must_use]
    pub fn with_verbs(mut self, setting: Option<&Value>) -> Self {
        let Some(setting) = setting else {
            return self;
        };
        let verbs: Vec<String> = setting
            .get("verbs")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::trim)
            .filter(|verb| !verb.is_empty())
            .map(str::to_owned)
            .collect();
        if verbs.is_empty() {
            return self;
        }
        if setting.get("mode").and_then(Value::as_str) == Some("replace") {
            self.verbs_fr.clone_from(&verbs);
            self.verbs = verbs;
        } else {
            self.verbs_fr.extend(verbs.iter().cloned());
            self.verbs.extend(verbs);
        }
        self
    }

    /// `spinnerTipsEnabled` (`enabled`) and `spinnerTipsOverride`:
    /// `{ "tips": [...], "excludeDefault": true }`.
    #[must_use]
    pub fn with_tips(mut self, enabled: bool, setting: Option<&Value>) -> Self {
        if !enabled {
            self.tips.clear();
            self.tips_fr.clear();
            return self;
        }
        let Some(setting) = setting else {
            return self;
        };
        let tips = setting
            .get("tips")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter(|tip| !tip.trim().is_empty())
            .map(str::to_owned);
        if setting.get("excludeDefault").and_then(Value::as_bool) == Some(true) {
            self.tips.clear();
            self.tips_fr.clear();
        }
        let tips: Vec<String> = tips.collect();
        self.tips.extend(tips.iter().cloned());
        if !self.tips_fr.is_empty() {
            self.tips_fr.extend(tips);
        }
        self
    }

    /// `prefersReducedMotion` (`still`) and `CLAUDE_CODE_ACCESSIBILITY` (`flat`).
    #[must_use]
    pub fn with_motion(mut self, still: bool, flat: bool) -> Self {
        self.still = still || flat;
        self.flat = flat;
        self
    }

    /// No sign turns, nothing blinks.
    pub(crate) fn still(&self) -> bool {
        self.still
    }

    /// Plain words for a screen reader.
    pub(crate) fn flat(&self) -> bool {
        self.flat
    }

    /// The sign of the wait at `frame`.
    pub(crate) fn sign(&self, frame: usize) -> &'static str {
        const TURNING: [&str; 4] = ["◐", "◓", "◑", "◒"];
        match (self.flat, self.still) {
            (true, _) => "*",
            (false, true) => "◒",
            (false, false) => TURNING[frame % TURNING.len()],
        }
    }

    /// The verb of step `step` of turn `turn`: each call of the model and each tool draws
    /// another, never the one of the step before.
    pub(crate) fn verb(&self, turn: usize, step: usize, english: bool) -> Option<&str> {
        let verbs = if english { &self.verbs } else { &self.verbs_fr };
        let len = verbs.len().max(1);
        // A stride prime with the length walks every verb before it comes back to one.
        let stride = (len / 2 + 1..=len)
            .find(|stride| gcd(*stride, len) == 1)
            .unwrap_or(1);
        let at = turn
            .wrapping_mul(2_654_435_761)
            .wrapping_add(step.wrapping_mul(stride))
            % len;
        verbs.get(at).map(String::as_str)
    }

    /// The tip of turn `turn`, if tips are on.
    pub(crate) fn tip(&self, turn: usize, english: bool) -> Option<&str> {
        let tips = if english || self.tips_fr.is_empty() {
            &self.tips
        } else {
            &self.tips_fr
        };
        (!tips.is_empty()).then(|| tips[turn % tips.len()].as_str())
    }
}

fn gcd(a: usize, b: usize) -> usize {
    match b {
        0 => a,
        _ => gcd(b, a % b),
    }
}

/// What the turn that runs did so far, for the line over the input: its steps, the tokens it
/// received and the time it spent thinking.
#[derive(Debug, Default, Clone)]
pub(crate) struct Pulse {
    step: usize,
    /// The output tokens the messages of the turn reported once complete.
    counted: u64,
    /// The characters of the message being received: an estimate until its usage comes.
    streamed: usize,
    thought: Duration,
    thinking_since: Option<Instant>,
}

impl Pulse {
    /// About four characters to a token, until the usage of the message says.
    const CHARS_PER_TOKEN: usize = 4;

    /// A turn begins: nothing counted yet.
    pub(crate) fn begin(&mut self) {
        *self = Self::default();
    }

    /// A piece of the message arrived, a thought when `thinking`.
    pub(crate) fn stream(&mut self, text: &str, thinking: bool, now: Instant) {
        self.streamed += text.chars().count();
        match (thinking, self.thinking_since) {
            (true, None) => self.thinking_since = Some(now),
            (false, Some(_)) => self.settle(now),
            _ => {}
        }
    }

    /// The message is complete: its usage replaces the estimate, and a step ends.
    pub(crate) fn message(&mut self, output_tokens: u64, now: Instant) {
        self.settle(now);
        self.counted += match output_tokens {
            0 => self.estimate(),
            tokens => tokens,
        };
        self.streamed = 0;
        self.step += 1;
    }

    /// A tool is called: a step ends.
    pub(crate) fn tool(&mut self, now: Instant) {
        self.settle(now);
        self.step += 1;
    }

    fn settle(&mut self, now: Instant) {
        if let Some(since) = self.thinking_since.take() {
            self.thought += now.saturating_duration_since(since);
        }
    }

    fn estimate(&self) -> u64 {
        (self.streamed / Self::CHARS_PER_TOKEN) as u64
    }

    /// The step the turn is at, counted from 0.
    pub(crate) fn step(&self) -> usize {
        self.step
    }

    /// The tokens received so far in the turn.
    pub(crate) fn tokens(&self) -> u64 {
        self.counted + self.estimate()
    }

    /// How long the turn thought so far.
    pub(crate) fn thought(&self, now: Instant) -> Duration {
        self.thought
            + self
                .thinking_since
                .map_or(Duration::ZERO, |since| now.saturating_duration_since(since))
    }

    /// `22s · ↓ 2.1k tokens · thought for 1s`: only what is not zero.
    pub(crate) fn tally(&self, lang: Lang, elapsed: Duration, now: Instant) -> Vec<String> {
        let mut parts = Vec::new();
        if elapsed.as_secs() > 0 {
            parts.push(crate::narration::precise(elapsed));
        }
        let tokens = self.tokens();
        if tokens > 0 {
            parts.push(format!("↓ {} tokens", compact(tokens)));
        }
        let thought = self.thought(now);
        if thought.as_secs() > 0 {
            parts.push(format!(
                "{} {}",
                words::footer::thought(lang),
                crate::narration::precise(thought)
            ));
        }
        parts
    }
}

/// `950`, `2.1k`, `12k`, `1.2M`.
pub(crate) fn compact(count: u64) -> String {
    let short = |value: f64, unit: &str| {
        let text = match value < 10.0 {
            true => format!("{value:.1}"),
            false => format!("{value:.0}"),
        };
        format!("{}{unit}", text.trim_end_matches(".0"))
    };
    match count {
        0..1_000 => count.to_string(),
        1_000..1_000_000 => short(count as f64 / 1_000.0, "k"),
        _ => short(count as f64 / 1_000_000.0, "M"),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn verbs_and_tips_follow_the_settings_of_claude_code() {
        let spinner = Spinner::default()
            .with_verbs(Some(&json!({ "mode": "replace", "verbs": ["Shipping"] })))
            .with_tips(
                true,
                Some(&json!({ "tips": ["Mine"], "excludeDefault": true })),
            );
        assert_eq!(spinner.verb(7, 2, false), Some("Shipping"));
        assert_eq!(spinner.tip(3, true), Some("Mine"));
        assert_eq!(Spinner::default().with_tips(false, None).tip(0, true), None);
        assert!(VERBS_FR.contains(&Spinner::default().verb(0, 0, false).unwrap_or_default()));
        assert!(VERBS.contains(&Spinner::default().verb(0, 0, true).unwrap_or_default()));
    }

    #[test]
    fn the_verb_changes_at_each_step() {
        let spinner = Spinner::default();
        for english in [true, false] {
            for step in 0..60 {
                assert_ne!(
                    spinner.verb(3, step, english),
                    spinner.verb(3, step + 1, english)
                );
            }
        }
        assert_eq!(spinner.verb(3, 5, true), spinner.verb(3, 5, true));
    }

    #[test]
    fn the_tally_says_only_what_is_not_zero() {
        let now = Instant::now();
        let mut pulse = Pulse::default();
        assert!(pulse.tally(Lang::En, Duration::ZERO, now).is_empty());
        pulse.stream(&"x".repeat(400), false, now);
        assert_eq!(
            pulse.tally(Lang::En, Duration::from_secs(22), now),
            ["22s", "↓ 100 tokens"]
        );
        pulse.message(2_100, now);
        assert_eq!(pulse.tokens(), 2_100);
        assert_eq!(pulse.step(), 1);
        pulse.stream("hmm", true, now);
        pulse.tool(now + Duration::from_secs(1));
        assert_eq!(pulse.step(), 2);
        assert_eq!(
            pulse.tally(Lang::En, Duration::from_secs(22), now),
            ["22s", "↓ 2.1k tokens", "thought for 1s"]
        );
        assert_eq!(
            pulse.tally(Lang::Fr, Duration::ZERO, now),
            ["↓ 2.1k tokens", "réfléchi 1s"]
        );
        assert_eq!(compact(950), "950");
        assert_eq!(compact(12_400), "12k");
        assert_eq!(compact(1_000), "1k");
    }

    #[test]
    fn reduced_motion_keeps_the_sign_still() {
        let spinner = Spinner::default().with_motion(true, false);
        assert_eq!(spinner.sign(0), spinner.sign(1));
        assert_eq!(Spinner::default().with_motion(false, true).sign(2), "*");
    }
}
