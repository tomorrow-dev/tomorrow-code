//! What is new after an update (decision « Nouveautés après une mise à jour », 2026-12-08): the
//! short « Nouveautés » / « What's new » sections of `CHANGELOG.md`, compiled into the binary, so
//! they read offline. [`Changelog`] extracts them, [`SeenVersion`] remembers the last version the
//! person was told about, and [`ReleaseNotes`] puts the two together for the screen and the CLI.

use std::fs;
use std::path::{Path, PathBuf};

use tmrw_config::Lang;

const EMBEDDED: &str = include_str!("../../../CHANGELOG.md");
/// The most lines the notes of several versions put together take.
const CUMULATIVE_LINES: usize = 5;
const HEADING_FR: &str = "#### Nouveautés";
const HEADING_EN: &str = "#### What's new";

/// A version `X.Y.Z`, as the changelog and the binary name it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(u32, u32, u32);

impl Version {
    /// The leading `X.Y.Z` of `text`: `0.1.1-dev+abc` is `0.1.1`.
    pub fn parse(text: &str) -> Option<Self> {
        let end = text
            .find(|c: char| !(c.is_ascii_digit() || c == '.'))
            .unwrap_or(text.len());
        let mut parts = text[..end].split('.').map(|part| part.parse::<u32>().ok());
        let version = Self(parts.next()??, parts.next()??, parts.next()??);
        parts.next().is_none().then_some(version)
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

/// One entry of the changelog: a released version, or the one in progress (`None`).
#[derive(Debug)]
struct Entry {
    version: Option<Version>,
    fr: Vec<String>,
    en: Vec<String>,
}

impl Entry {
    fn notes(&self, lang: Lang) -> &[String] {
        match lang {
            Lang::Fr => &self.fr,
            Lang::En => &self.en,
        }
    }
}

/// The « Nouveautés » of each version of a changelog, newest first as the file lists them.
#[derive(Debug)]
pub struct Changelog {
    entries: Vec<Entry>,
}

impl Changelog {
    /// The changelog compiled into the binary.
    pub fn embedded() -> Self {
        Self::parse(EMBEDDED)
    }

    pub fn parse(text: &str) -> Self {
        let mut entries: Vec<Entry> = Vec::new();
        let mut section: Option<Lang> = None;
        for line in text.lines() {
            if let Some(title) = line.strip_prefix("## ") {
                let word = title.split_whitespace().next().unwrap_or_default();
                let version = Version::parse(word);
                if version.is_some() || word == "Unreleased" {
                    entries.push(Entry {
                        version,
                        fr: Vec::new(),
                        en: Vec::new(),
                    });
                }
                section = None;
            } else if line.starts_with('#') {
                section = match line.trim_end() {
                    HEADING_FR => Some(Lang::Fr),
                    HEADING_EN => Some(Lang::En),
                    _ => None,
                };
            } else if let (Some(lang), Some(entry), Some(note)) =
                (section, entries.last_mut(), line.trim().strip_prefix("- "))
            {
                match lang {
                    Lang::Fr => entry.fr.push(note.to_owned()),
                    Lang::En => entry.en.push(note.to_owned()),
                }
            }
        }
        Self { entries }
    }

    /// The version an entry stands for when `current` runs: the work in progress is the version
    /// after the last released one, which `current` is while it is a build of `main`.
    fn stands_for(&self, entry: &Entry, current: Version) -> Option<Version> {
        let newest = self.entries.iter().filter_map(|entry| entry.version).max();
        match entry.version {
            Some(version) => Some(version),
            None if newest.is_none_or(|newest| current > newest) => Some(current),
            None => None,
        }
    }

    /// The notes of `version`, in the language `lang`.
    pub fn of(&self, version: Version, lang: Lang) -> Vec<String> {
        self.entries
            .iter()
            .find(|entry| self.stands_for(entry, version) == Some(version))
            .map(|entry| entry.notes(lang).to_vec())
            .unwrap_or_default()
    }

    /// The notes of the versions after `seen` up to `current`, the newest first, five lines at
    /// most.
    pub fn since(&self, seen: Version, current: Version, lang: Lang) -> Vec<String> {
        self.entries
            .iter()
            .filter(|entry| {
                self.stands_for(entry, current)
                    .is_some_and(|version| version > seen && version <= current)
            })
            .flat_map(|entry| entry.notes(lang).iter().cloned())
            .take(CUMULATIVE_LINES)
            .collect()
    }

    /// Every version that has notes, newest first, each under its number.
    pub fn all(&self, current: Version, lang: Lang) -> Vec<(Version, Vec<String>)> {
        self.entries
            .iter()
            .filter(|entry| !entry.notes(lang).is_empty())
            .filter_map(|entry| {
                let version = self.stands_for(entry, current)?;
                Some((version, entry.notes(lang).to_vec()))
            })
            .collect()
    }
}

/// The last version whose news the person has been told, a marker in the data directory.
#[derive(Debug, Clone)]
pub struct SeenVersion {
    marker: PathBuf,
}

impl SeenVersion {
    pub fn new(data_dir: &Path) -> Self {
        Self {
            marker: data_dir.join("last-seen-version"),
        }
    }

    /// `None` before the first launch.
    pub fn read(&self) -> Option<Version> {
        Version::parse(fs::read_to_string(&self.marker).ok()?.trim())
    }

    /// # Errors
    /// The marker cannot be written.
    pub fn write(&self, version: Version) -> std::io::Result<()> {
        if let Some(dir) = self.marker.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::write(&self.marker, version.to_string())
    }
}

/// The news of the running version, for the screen and `tmrw release-notes`.
#[derive(Debug)]
pub struct ReleaseNotes {
    changelog: Changelog,
    current: Version,
    seen: SeenVersion,
}

impl ReleaseNotes {
    /// The notes compiled into the binary, `current` being the version it runs.
    pub fn embedded(current: &str, data_dir: &Path) -> Option<Self> {
        Some(Self::new(
            Changelog::embedded(),
            Version::parse(current)?,
            SeenVersion::new(data_dir),
        ))
    }

    pub fn new(changelog: Changelog, current: Version, seen: SeenVersion) -> Self {
        Self {
            changelog,
            current,
            seen,
        }
    }

    /// The block « New in X.Y.Z » with what changed since the last version seen; `None` on the
    /// first launch, or when nothing is new for the person.
    pub fn unseen(&self, lang: Lang) -> Option<String> {
        let seen = self.seen.read().filter(|seen| *seen < self.current)?;
        let lines = self.changelog.since(seen, self.current, lang);
        if lines.is_empty() {
            return None;
        }
        let title = match lang {
            Lang::Fr => "Nouveau dans",
            Lang::En => "New in",
        };
        Some(format!("{title} {}\n{}", self.current, bullets(&lines)))
    }

    /// Notes that the news of this version has been shown, or that there was none to show.
    pub fn mark_seen(&self) {
        // A marker that cannot be written only shows the same news once more.
        let _ = self.seen.write(self.current);
    }

    /// The version that runs.
    pub fn current(&self) -> Version {
        self.current
    }

    /// Every version with notes in `lang`, newest first.
    pub fn versions(&self, lang: Lang) -> Vec<(Version, Vec<String>)> {
        self.changelog.all(self.current, lang)
    }

    /// The whole text: every version with notes, newest first.
    pub fn full(&self, lang: Lang) -> String {
        let all = self.changelog.all(self.current, lang);
        if all.is_empty() {
            return match lang {
                Lang::Fr => "Pas de nouveautés notées.".to_owned(),
                Lang::En => "No release notes yet.".to_owned(),
            };
        }
        all.iter()
            .map(|(version, lines)| format!("{version}\n{}", bullets(lines)))
            .collect::<Vec<_>>()
            .join("\n\n")
    }
}

fn bullets(lines: &[String]) -> String {
    lines
        .iter()
        .map(|line| format!("- {line}"))
        .collect::<Vec<_>>()
        .join("\n")
}

impl tmrw_tui::ReleaseNotes for ReleaseNotes {
    fn unseen(&self, lang: Lang) -> Option<String> {
        ReleaseNotes::unseen(self, lang)
    }

    fn mark_seen(&self) {
        ReleaseNotes::mark_seen(self);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\
# Changelog

## Unreleased

#### Nouveautés

- Neuf un
- Neuf deux

#### What's new

- New one
- New two

## 0.1.2 (2026-12-09)

### Features

- feat: something

#### Nouveautés

- Deux a
- Deux b
- Deux c

#### What's new

- Two a
- Two b
- Two c

## 0.1.1 (2026-12-08)

#### Nouveautés

- Un a
- Un b
- Un c

#### What's new

- One a
";

    fn version(text: &str) -> Version {
        Version::parse(text).unwrap()
    }

    #[test]
    fn a_version_is_its_leading_numbers() {
        assert_eq!(version("0.1.1-dev+abc.dirty"), Version(0, 1, 1));
        assert_eq!(Version::parse("0.1"), None);
        assert_eq!(Version::parse("1.2.3.4"), None);
        assert!(version("0.10.0") > version("0.9.9"));
    }

    #[test]
    fn the_notes_of_a_version_come_in_the_language() {
        let changelog = Changelog::parse(SAMPLE);
        assert_eq!(
            changelog.of(version("0.1.1"), Lang::En),
            ["One a".to_owned()]
        );
        assert_eq!(changelog.of(version("0.1.1"), Lang::Fr).len(), 3);
        assert!(changelog.of(version("0.1.0"), Lang::En).is_empty());
    }

    #[test]
    fn the_work_in_progress_stands_for_the_version_after_the_last_release() {
        let changelog = Changelog::parse(SAMPLE);
        assert_eq!(
            changelog.of(version("0.1.3"), Lang::En),
            ["New one".to_owned(), "New two".to_owned()]
        );
        // 0.1.2 is released: the work in progress is not part of it.
        assert_eq!(changelog.of(version("0.1.2"), Lang::En).len(), 3);
    }

    #[test]
    fn the_cumulative_notes_are_newest_first_and_cut_at_five() {
        let changelog = Changelog::parse(SAMPLE);
        let lines = changelog.since(version("0.1.0"), version("0.1.2"), Lang::Fr);
        assert_eq!(lines, ["Deux a", "Deux b", "Deux c", "Un a", "Un b"]);
        let lines = changelog.since(version("0.1.1"), version("0.1.3"), Lang::En);
        assert_eq!(lines, ["New one", "New two", "Two a", "Two b", "Two c"]);
        assert!(
            changelog
                .since(version("0.1.2"), version("0.1.2"), Lang::En)
                .is_empty()
        );
    }

    #[test]
    fn the_embedded_changelog_has_notes_in_both_languages() {
        let ahead = Version(999, 0, 0);
        let changelog = Changelog::embedded();
        let fr = changelog.all(ahead, Lang::Fr);
        let en = changelog.all(ahead, Lang::En);
        assert!(!fr.is_empty());
        assert_eq!(
            fr.iter().map(|(v, l)| (*v, l.len())).collect::<Vec<_>>(),
            en.iter().map(|(v, l)| (*v, l.len())).collect::<Vec<_>>()
        );
    }

    #[test]
    fn the_news_shows_once_after_an_update() {
        let dir = tempfile::tempdir().unwrap();
        let seen = SeenVersion::new(dir.path());
        let notes = ReleaseNotes::new(Changelog::parse(SAMPLE), version("0.1.2"), seen.clone());
        assert_eq!(notes.unseen(Lang::En), None, "first launch");
        notes.mark_seen();
        assert_eq!(seen.read(), Some(version("0.1.2")));
        assert_eq!(notes.unseen(Lang::En), None, "already seen");
        seen.write(version("0.1.0")).unwrap();
        let text = notes.unseen(Lang::En).unwrap();
        assert!(text.starts_with("New in 0.1.2\n- Two a"), "{text}");
        let text = notes.unseen(Lang::Fr).unwrap();
        assert!(text.starts_with("Nouveau dans 0.1.2\n- Deux a"), "{text}");
    }
}
