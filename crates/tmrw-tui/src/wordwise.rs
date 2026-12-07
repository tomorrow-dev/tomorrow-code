//! Moves by word over a text, shared by the input and the vim mode: a word is a run of letters,
//! digits and `_`, or a run of punctuation; blanks separate them.

/// What a character is to a move by word, as in vim and readline.
#[derive(PartialEq, Eq)]
pub(crate) enum Class {
    Blank,
    Word,
    Punct,
}

pub(crate) fn class(c: char) -> Class {
    if c.is_whitespace() {
        Class::Blank
    } else if c.is_alphanumeric() || c == '_' {
        Class::Word
    } else {
        Class::Punct
    }
}

/// Where the next word starts: past the word or the punctuation under `at`, then the blanks.
pub(crate) fn word_forward(text: &[char], at: usize) -> usize {
    let mut i = at;
    if i >= text.len() {
        return at;
    }
    let first = class(text[i]);
    while i < text.len() && class(text[i]) == first && first != Class::Blank {
        i += 1;
    }
    while i < text.len() && class(text[i]) == Class::Blank {
        i += 1;
    }
    i.min(text.len())
}

/// Where the word before `at` starts, the blanks before it skipped.
pub(crate) fn word_back(text: &[char], at: usize) -> usize {
    let mut i = at;
    while i > 0 && class(text[i - 1]) == Class::Blank {
        i -= 1;
    }
    if i == 0 {
        return 0;
    }
    let kind = class(text[i - 1]);
    while i > 0 && class(text[i - 1]) == kind {
        i -= 1;
    }
    i
}

/// Where the word after `at` ends, the blanks before it skipped: Alt+F and Alt+D of readline.
pub(crate) fn word_end_after(text: &[char], at: usize) -> usize {
    let mut i = at.min(text.len());
    while i < text.len() && class(text[i]) == Class::Blank {
        i += 1;
    }
    if i == text.len() {
        return i;
    }
    let kind = class(text[i]);
    while i < text.len() && class(text[i]) == kind {
        i += 1;
    }
    i
}

/// Ctrl+W in a one-line text (a list's filter, the field of a question): drops the word before
/// its end, the blanks after it with it.
pub(crate) fn pop_word(text: &mut String) {
    let chars: Vec<char> = text.chars().collect();
    let keep = word_back(&chars, chars.len());
    *text = chars[..keep].iter().collect();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chars(text: &str) -> Vec<char> {
        text.chars().collect()
    }

    #[test]
    fn a_word_ends_at_a_blank_or_at_punctuation() {
        let text = chars("let x = foo.bar(é)");
        assert_eq!(word_back(&text, text.len()), 17);
        assert_eq!(word_back(&text, 11), 8);
        assert_eq!(word_back(&text, 8), 6);
        assert_eq!(word_forward(&text, 0), 4);
        assert_eq!(word_forward(&text, 8), 11);
        assert_eq!(word_end_after(&text, 3), 5);
        assert_eq!(word_end_after(&text, 11), 12);
        assert_eq!(word_end_after(&text, 18), 18);
    }

    #[test]
    fn pop_word_drops_the_last_word_and_its_blanks() {
        let mut text = "git commit  ".to_owned();
        pop_word(&mut text);
        assert_eq!(text, "git ");
        pop_word(&mut text);
        assert_eq!(text, "");
        pop_word(&mut text);
        assert_eq!(text, "");
    }
}
