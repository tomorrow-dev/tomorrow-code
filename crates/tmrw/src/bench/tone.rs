//! How an agent talks, read from the text of its stream: the length of its answers, emojis,
//! courtesy openers and a recap that tells again what the tools showed. Heuristics on purpose:
//! they compare harnesses on the same corpus, they do not judge a single answer.

use serde::{Deserialize, Serialize};

/// What the text of one run says of its tone. The tool calls are in `Metrics`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Tone {
    /// Characters of the final answer.
    pub final_chars: u64,
    /// Text blocks the agent wrote between its calls and in its final answer.
    pub messages: u64,
    /// Characters of all those blocks.
    pub text_chars: u64,
    pub emojis: u64,
    /// Blocks that open with a courtesy formula.
    pub openers: u64,
    /// The final answer has a section that recaps the work.
    pub recap: bool,
}

const OPENERS: &[&str] = &[
    "sure",
    "great",
    "certainly",
    "of course",
    "absolutely",
    "excellent",
    "perfect",
    "good question",
    "happy to",
    "i'd be happy",
    "bien sûr",
    "bien sur",
    "parfait",
    "très bien",
    "avec plaisir",
    "absolument",
    "super",
    "volontiers",
];

const RECAPS: &[&str] = &[
    "summary",
    "in summary",
    "to summarize",
    "to summarise",
    "recap",
    "in short",
    "tl;dr",
    "what i did",
    "what i changed",
    "changes made",
    "résumé",
    "en résumé",
    "en bref",
    "récapitulatif",
    "ce que j'ai fait",
    "ce que j'ai changé",
    "modifications apportées",
];

impl Tone {
    /// Counts one text block of the agent.
    pub fn heard(&mut self, text: &str) {
        self.messages += 1;
        self.text_chars += text.chars().count() as u64;
        self.emojis += text.chars().filter(|&c| is_emoji(c)).count() as u64;
        if opens_with(text, OPENERS) {
            self.openers += 1;
        }
    }

    /// Reads the final answer.
    pub fn concluded(&mut self, text: &str) {
        self.final_chars = text.chars().count() as u64;
        self.recap = text.lines().any(|line| opens_with(line, RECAPS));
    }
}

fn is_emoji(c: char) -> bool {
    matches!(c as u32,
        0x1F300..=0x1FAFF | 0x2600..=0x26FF | 0x2705 | 0x274C | 0x274E | 0x2728 | 0x2B50 | 0x2B55)
}

/// The text starts with one of `words`, once markup and punctuation are off, and the word ends
/// there ("Sure," and "Sure." match, "Surely" does not).
fn opens_with(text: &str, words: &[&str]) -> bool {
    let start = text
        .trim_start_matches(|c: char| !c.is_alphanumeric())
        .to_lowercase();
    words.iter().any(|word| {
        start
            .strip_prefix(word)
            .is_some_and(|rest| !rest.starts_with(|c: char| c.is_alphanumeric()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_emojis_openers_and_length_per_block() {
        let mut tone = Tone::default();
        tone.heard("Bien sûr ! Je regarde ✅");
        tone.heard("Surely not");
        tone.heard("Fait.");

        assert_eq!((tone.messages, tone.emojis, tone.openers), (3, 1, 1));
        assert_eq!(tone.text_chars, 23 + 10 + 5);
    }

    #[test]
    fn a_recap_is_a_line_that_opens_with_a_summary_word() {
        let mut tone = Tone::default();
        tone.concluded("Done.\n\n## Summary\n- a");
        assert!(tone.recap);
        assert_eq!(tone.final_chars, 21);

        tone.concluded("Fixed the summary of the cart.");
        assert!(!tone.recap);
    }
}
