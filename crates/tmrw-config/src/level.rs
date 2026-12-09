//! The three levels of autonomy of a project, as one choice, and what each sets behind it: the
//! permissions of its sessions, the guard profile, and whether a merge waits for the person.

/// How much a project lets the agents do alone. `projects.<absolute path>.level` of the user file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    /// « Je valide tout »: prudent sessions, merges asked.
    ValidateAll,
    /// « Je valide les livraisons » (the default for a new project): sessions edit, merges asked.
    ValidateDeliveries,
    /// « Autopilote »: sessions and merges go on their own once the proofs are green.
    Autopilot,
}

impl Level {
    pub const ALL: [Level; 3] = [Self::ValidateAll, Self::ValidateDeliveries, Self::Autopilot];

    /// The level of a project that is set up now: « Je valide les livraisons ».
    pub const DEFAULT: Level = Self::ValidateDeliveries;

    /// The spelling of the files.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ValidateAll => "validate_all",
            Self::ValidateDeliveries => "validate_deliveries",
            Self::Autopilot => "autopilot",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|level| level.as_str() == text)
    }

    /// The `autonomy` of the sessions: `cautious`, `balanced` or `autonomous`.
    pub fn permission(self) -> &'static str {
        match self {
            Self::ValidateAll => "cautious",
            Self::ValidateDeliveries => "balanced",
            Self::Autopilot => "autonomous",
        }
    }

    /// The `guardProfile`: `safe` adds the cold review, `fast` merges once the proofs are green.
    pub fn guard(self) -> &'static str {
        match self {
            Self::Autopilot => "fast",
            _ => "safe",
        }
    }

    /// Whether each merge waits for the person (the project does not merge by itself, `merge`), else
    /// green deliveries merge on their own.
    pub fn holds_merge(self) -> bool {
        self != Self::Autopilot
    }

    /// The level that best says what the older settings do: a merge held and prudent sessions
    /// is « Je valide tout », a merge held or the cold review is « Je valide les livraisons »,
    /// the rest is « Autopilote ».
    pub fn derive(permission: &str, guard: &str, merge_held: bool) -> Self {
        match (merge_held, permission, guard) {
            (true, "cautious", _) => Self::ValidateAll,
            (true, _, _) | (false, _, "safe") => Self::ValidateDeliveries,
            _ => Self::Autopilot,
        }
    }

    /// The level in force: the one chosen when the older settings still say what it sets, else
    /// the one they say.
    pub fn in_force(chosen: Option<Self>, permission: &str, guard: &str, merge_held: bool) -> Self {
        match chosen {
            Some(level)
                if level.permission() == permission
                    && level.guard() == guard
                    && level.holds_merge() == merge_held =>
            {
                level
            }
            _ => Self::derive(permission, guard, merge_held),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_level_spells_back_to_itself() {
        for level in Level::ALL {
            assert_eq!(Level::parse(level.as_str()), Some(level));
        }
        assert_eq!(Level::parse("reckless"), None);
    }

    #[test]
    fn the_older_settings_of_a_level_derive_that_level() {
        for level in Level::ALL {
            assert_eq!(
                Level::derive(level.permission(), level.guard(), level.holds_merge()),
                level
            );
        }
    }

    #[test]
    fn a_project_untouched_since_before_the_levels_is_an_autopilot() {
        assert_eq!(Level::derive("cautious", "fast", false), Level::Autopilot);
    }

    #[test]
    fn an_older_setting_changed_by_hand_wins_over_the_level_chosen() {
        let chosen = Some(Level::Autopilot);
        assert_eq!(
            Level::in_force(chosen, "autonomous", "fast", false),
            Level::Autopilot
        );
        assert_eq!(
            Level::in_force(chosen, "autonomous", "fast", true),
            Level::ValidateDeliveries
        );
    }
}
