//! The words of the skills that change on disk while the session runs.

use tmrw_config::{Lang, Localized};

const ADDED: Localized = Localized::new("Skill ajouté : {}", "Skill added: {}");
const REMOVED: Localized = Localized::new("Skill retiré : {}", "Skill removed: {}");

/// `Skill added: review, deploy`, then `Skill removed: …`, one line for each that is not empty.
pub(crate) fn changed(lang: Lang, added: &[String], removed: &[String]) -> Vec<String> {
    [(added, ADDED), (removed, REMOVED)]
        .into_iter()
        .filter(|(names, _)| !names.is_empty())
        .map(|(names, words)| words.fill(lang, &[&names.join(", ")]))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_side_says_its_names_in_the_language_of_the_screen() {
        let names = |list: &[&str]| {
            list.iter()
                .map(|name| (*name).to_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            changed(Lang::Fr, &names(&["review", "deploy"]), &[]),
            ["Skill ajouté : review, deploy"]
        );
        assert_eq!(
            changed(Lang::En, &names(&["a"]), &names(&["b"])),
            ["Skill added: a", "Skill removed: b"]
        );
        assert!(changed(Lang::En, &[], &[]).is_empty());
    }
}
