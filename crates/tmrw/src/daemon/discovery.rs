//! The tip of the day (decision « Découverte des fonctions propres à tmrw », 2026-12-09): one
//! line a day at most on what tmrw does beyond Claude Code, never before the third session, off
//! with the `tips` setting. The terminal and the web ask the same file of the data directory, so
//! a tip shown on one is never shown again on the other.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tmrw_config::{Lang, Localized, Schema, Scope, SettingsStore};

const FILE: &str = "tips.json";
/// The sessions the person runs before the first tip.
const SESSIONS_BEFORE: usize = 3;
/// What happened once and opens a tip: a session went on in the background.
pub(crate) const BACKGROUND: &str = "background";

/// Where a tip shows: the start of a session in the terminal, or a page of the web.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place {
    Terminal,
    Home,
    Work,
    Sessions,
}

impl Place {
    pub(crate) fn named(name: &str) -> Option<Self> {
        match name {
            "home" => Some(Self::Home),
            "work" => Some(Self::Work),
            "sessions" => Some(Self::Sessions),
            _ => None,
        }
    }
}

/// A tip: its id, the places it shows at, what must have happened first, and its words in the
/// terminal (the web holds its own).
struct Tip {
    id: &'static str,
    places: &'static [Place],
    after: Option<&'static str>,
    terminal: Localized,
}

const WEB_ONLY: Localized = Localized::new("", "");

/// The tips, the first ones first.
const TIPS: &[Tip] = &[
    Tip {
        id: "palette",
        places: &[Place::Terminal, Place::Home],
        after: None,
        terminal: Localized::new(
            "Ctrl-K ouvre tout depuis la saisie : commandes, sessions, modèles",
            "Ctrl-K opens everything from the input: commands, sessions, models",
        ),
    },
    Tip {
        id: "resume",
        places: &[Place::Terminal, Place::Sessions],
        after: None,
        terminal: Localized::new(
            "`tmrw` dans un dossier rouvre ta dernière session, là où tu l'avais laissée",
            "`tmrw` in a folder reopens your last session where you left it",
        ),
    },
    Tip {
        id: "work_panel",
        places: &[Place::Work],
        after: None,
        terminal: WEB_ONLY,
    },
    Tip {
        id: "decided",
        places: &[Place::Home],
        after: None,
        terminal: WEB_ONLY,
    },
    Tip {
        id: "background",
        places: &[Place::Terminal],
        after: None,
        terminal: Localized::new(
            "Quitte pendant que ça travaille : Entrée laisse la session continuer en arrière-plan",
            "Leave while it works: Enter lets the session go on in the background",
        ),
    },
    Tip {
        id: "phone",
        places: &[Place::Terminal, Place::Home, Place::Sessions],
        after: Some(BACKGROUND),
        terminal: Localized::new(
            "Ta session continue sans toi : `tmrw web pair` l'ouvre sur ton téléphone",
            "Your session goes on without you: `tmrw web pair` opens it on your phone",
        ),
    },
    Tip {
        id: "search",
        places: &[Place::Sessions],
        after: None,
        terminal: WEB_ONLY,
    },
    Tip {
        id: "autonomous",
        places: &[Place::Work],
        after: None,
        terminal: WEB_ONLY,
    },
    Tip {
        id: "compat",
        places: &[Place::Terminal, Place::Home],
        after: None,
        terminal: Localized::new(
            "tmrw lit ton CLAUDE.md, tes hooks, tes MCP et tes skills tels quels, sans rien changer chez Claude Code",
            "tmrw reads your CLAUDE.md, hooks, MCP servers and skills as they are and changes nothing in Claude Code",
        ),
    },
    Tip {
        id: "web",
        places: &[Place::Terminal],
        after: None,
        terminal: Localized::new(
            "`tmrw web` ouvre tes sessions, Travail et tes décisions dans le navigateur",
            "`tmrw web` opens your sessions, Work and your decisions in the browser",
        ),
    },
    Tip {
        id: "rewind",
        places: &[Place::Terminal],
        after: None,
        terminal: Localized::new(
            "/rewind ramène le code et la conversation à un tour précédent",
            "/rewind takes the code and the conversation back to an earlier turn",
        ),
    },
];

/// What the file keeps.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Shown {
    /// The tips already shown, on any surface.
    #[serde(default)]
    seen: Vec<String>,
    /// The day of the last tip, `YYYY-MM-DD` in local time.
    #[serde(default)]
    day: Option<String>,
    /// The tip of that day while it is not closed.
    #[serde(default)]
    today: Option<String>,
    /// What happened once and opens a tip.
    #[serde(default)]
    facts: Vec<String>,
}

/// The tips of the person, kept in the data directory.
#[derive(Debug, Clone)]
pub struct Discovery {
    file: PathBuf,
    journal: PathBuf,
    config: PathBuf,
}

impl Discovery {
    pub fn new(data: &Path, config: &Path) -> Self {
        Self {
            file: data.join(FILE),
            journal: data.join("journal.db"),
            config: config.to_owned(),
        }
    }

    fn store(&self) -> SettingsStore {
        SettingsStore::open(Schema::builtin(), Path::new("/"), &self.config)
    }

    fn on(&self) -> bool {
        self.store()
            .get("tips", None)
            .ok()
            .and_then(|effective| effective.value()?.as_bool())
            .unwrap_or(true)
    }

    fn sessions(&self) -> usize {
        tmrw_store::Journal::open(&self.journal)
            .and_then(|journal| journal.sessions_older_than(i64::MAX))
            .unwrap_or(0)
    }

    fn read(&self) -> Shown {
        fs::read_to_string(&self.file)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    fn write(&self, shown: &Shown) {
        // A file that cannot be written shows a tip once more, nothing worse.
        if let Some(dir) = self.file.parent() {
            let _ = fs::create_dir_all(dir);
        }
        if let Ok(text) = serde_json::to_string(shown) {
            let _ = fs::write(&self.file, text);
        }
    }

    /// The tip of the day at `place`, kept as shown; `None` when tips are off, before the third
    /// session, or when the tip of today shows elsewhere or was closed.
    pub(crate) fn tip(&self, place: Place) -> Option<&'static str> {
        if !self.on() || self.sessions() < SESSIONS_BEFORE {
            return None;
        }
        self.pick(place, &today())
    }

    fn pick(&self, place: Place, day: &str) -> Option<&'static str> {
        let mut shown = self.read();
        if shown.day.as_deref() == Some(day) {
            let today = shown.today.as_deref()?;
            return TIPS
                .iter()
                .find(|tip| tip.id == today && tip.places.contains(&place))
                .map(|tip| tip.id);
        }
        let tip = TIPS.iter().find(|tip| {
            tip.places.contains(&place)
                && !shown.seen.iter().any(|seen| seen == tip.id)
                && tip
                    .after
                    .is_none_or(|fact| shown.facts.iter().any(|known| known == fact))
        })?;
        shown.seen.push(tip.id.to_owned());
        shown.day = Some(day.to_owned());
        shown.today = Some(tip.id.to_owned());
        self.write(&shown);
        Some(tip.id)
    }

    /// The tip of today is closed: it does not come back.
    pub(crate) fn close(&self) {
        let mut shown = self.read();
        if shown.today.take().is_some() {
            self.write(&shown);
        }
    }

    /// `fact` happened: the tips that wait for it can show.
    pub(crate) fn note(&self, fact: &str) {
        let mut shown = self.read();
        if !shown.facts.iter().any(|known| known == fact) {
            shown.facts.push(fact.to_owned());
            self.write(&shown);
        }
    }
}

fn today() -> String {
    jiff::Timestamp::now()
        .to_zoned_datetime(jiff::tz::TimeZone::system())
        .date()
        .to_string()
}

impl tmrw_tui::Discovery for Discovery {
    fn tip(&self, lang: Lang) -> Option<String> {
        let id = Discovery::tip(self, Place::Terminal)?;
        // The terminal shows it once, at the start of the session.
        self.close();
        TIPS.iter()
            .find(|tip| tip.id == id)
            .map(|tip| tip.terminal.get(lang).to_owned())
    }

    fn turn_off(&self) -> Result<(), String> {
        self.store()
            .set("tips", "false", &Scope::User)
            .map_err(|error| error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_tip_a_day_never_twice_and_the_phone_after_the_background() {
        let dir = tempfile::tempdir().unwrap();
        let tips = Discovery::new(dir.path(), dir.path());
        assert_eq!(tips.pick(Place::Terminal, "2026-12-11"), Some("palette"));
        assert_eq!(tips.pick(Place::Home, "2026-12-11"), Some("palette"));
        assert_eq!(tips.pick(Place::Work, "2026-12-11"), None);
        tips.close();
        assert_eq!(tips.pick(Place::Home, "2026-12-11"), None);
        assert_eq!(tips.pick(Place::Home, "2026-12-12"), Some("decided"));
        assert_eq!(tips.pick(Place::Terminal, "2026-12-13"), Some("resume"));
        assert_eq!(tips.pick(Place::Terminal, "2026-12-14"), Some("background"));
        assert_eq!(tips.pick(Place::Terminal, "2026-12-15"), Some("compat"));
        tips.note(BACKGROUND);
        assert_eq!(tips.pick(Place::Sessions, "2026-12-16"), Some("phone"));
    }
}
