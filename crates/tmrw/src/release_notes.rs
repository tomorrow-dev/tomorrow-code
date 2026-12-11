//! What is new after an update (decision « Nouveautés après une mise à jour », 2026-12-08): the
//! short « Nouveautés » / « What's new » sections of `CHANGELOG.md`, compiled into the binary, so
//! they read offline. [`Changelog`] extracts them, [`SeenNotes`] remembers the lines the person was
//! told about, and [`ReleaseNotes`] puts the two together for the screen and the CLI.

use std::collections::BTreeSet;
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

/// The lines of news the person has been told, by their content: each nightly stands for a new
/// version, and the work in progress would come back with each one if the version were the key. A
/// marker in the data directory, one hash per line.
#[derive(Debug, Clone)]
pub struct SeenNotes {
    marker: PathBuf,
    /// The marker of the versions before the hashes: the version whose news was told.
    version: PathBuf,
}

impl SeenNotes {
    pub fn new(data_dir: &Path) -> Self {
        Self {
            marker: data_dir.join("seen-notes"),
            version: data_dir.join("last-seen-version"),
        }
    }

    /// The hashes of the lines seen; those of the versions up to the one an older marker names,
    /// read in `changelog` as `current` runs; `None` before the first launch.
    fn read(&self, changelog: &Changelog, current: Version) -> Option<BTreeSet<String>> {
        if let Ok(text) = fs::read_to_string(&self.marker) {
            return Some(text.lines().map(str::to_owned).collect());
        }
        let seen = Version::parse(fs::read_to_string(&self.version).ok()?.trim())?;
        Some(
            [Lang::Fr, Lang::En]
                .into_iter()
                .flat_map(|lang| changelog.all(current, lang))
                .filter(|(version, _)| *version <= seen)
                .flat_map(|(_, lines)| lines)
                .map(|line| line_hash(&line))
                .collect(),
        )
    }

    /// # Errors
    /// The marker cannot be written.
    fn write(&self, hashes: &BTreeSet<String>) -> std::io::Result<()> {
        if let Some(dir) = self.marker.parent() {
            fs::create_dir_all(dir)?;
        }
        let text: String = hashes.iter().map(|hash| format!("{hash}\n")).collect();
        fs::write(&self.marker, text)
    }
}

/// The key of a line of news: FNV-1a of its text, 64 bits in hexadecimal, the same in every build.
fn line_hash(line: &str) -> String {
    let hash = line.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{hash:016x}")
}

/// The news of the running version, for the screen and `tmrw release-notes`.
#[derive(Debug)]
pub struct ReleaseNotes {
    changelog: Changelog,
    current: Version,
    seen: SeenNotes,
}

impl ReleaseNotes {
    /// The notes compiled into the binary, `current` being the version it runs.
    pub fn embedded(current: &str, data_dir: &Path) -> Option<Self> {
        Some(Self::new(
            Changelog::embedded(),
            Version::parse(current)?,
            SeenNotes::new(data_dir),
        ))
    }

    pub fn new(changelog: Changelog, current: Version, seen: SeenNotes) -> Self {
        Self {
            changelog,
            current,
            seen,
        }
    }

    /// The block « New in X.Y.Z » with the lines not seen yet, the newest first, five at most;
    /// `None` on the first launch, or when nothing is new for the person.
    pub fn unseen(&self, lang: Lang) -> Option<String> {
        let seen = self.seen.read(&self.changelog, self.current)?;
        let lines: Vec<String> = self
            .changelog
            .all(self.current, lang)
            .into_iter()
            .flat_map(|(_, lines)| lines)
            .filter(|line| !seen.contains(&line_hash(line)))
            .take(CUMULATIVE_LINES)
            .collect();
        if lines.is_empty() {
            return None;
        }
        let title = match lang {
            Lang::Fr => "Nouveau dans",
            Lang::En => "New in",
        };
        Some(format!("{title} {}\n{}", self.current, bullets(&lines)))
    }

    /// Notes that every line of news, in both languages, has been shown or had nothing to show.
    pub fn mark_seen(&self) {
        let hashes = [Lang::Fr, Lang::En]
            .into_iter()
            .flat_map(|lang| self.changelog.all(self.current, lang))
            .flat_map(|(_, lines)| lines)
            .map(|line| line_hash(&line))
            .collect();
        // A marker that cannot be written only shows the same news once more.
        let _ = self.seen.write(&hashes);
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
    fn the_news_shows_once_by_its_lines_whatever_the_nightly() {
        let dir = tempfile::tempdir().unwrap();
        let at = |current: &str| {
            ReleaseNotes::new(
                Changelog::parse(SAMPLE),
                version(current),
                SeenNotes::new(dir.path()),
            )
        };
        assert_eq!(at("0.1.2").unseen(Lang::En), None, "first launch");
        at("0.1.2").mark_seen();
        assert_eq!(at("0.1.2").unseen(Lang::En), None, "already seen");
        let text = at("0.1.3").unseen(Lang::En).unwrap();
        assert_eq!(text, "New in 0.1.3\n- New one\n- New two");
        at("0.1.3").mark_seen();
        assert_eq!(
            at("0.1.4").unseen(Lang::Fr),
            None,
            "the next nightly, same lines"
        );
    }

    #[test]
    fn a_marker_of_a_version_counts_its_lines_and_the_older_ones_as_seen() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("last-seen-version"), "0.1.0").unwrap();
        let notes = ReleaseNotes::new(
            Changelog::parse(SAMPLE),
            version("0.1.2"),
            SeenNotes::new(dir.path()),
        );
        let text = notes.unseen(Lang::En).unwrap();
        assert!(text.starts_with("New in 0.1.2\n- Two a"), "{text}");
        let text = notes.unseen(Lang::Fr).unwrap();
        assert_eq!(
            text,
            "Nouveau dans 0.1.2\n- Deux a\n- Deux b\n- Deux c\n- Un a\n- Un b"
        );
        fs::write(dir.path().join("last-seen-version"), "0.1.1").unwrap();
        assert!(notes.unseen(Lang::Fr).unwrap().ends_with("- Deux c"));
    }
}
