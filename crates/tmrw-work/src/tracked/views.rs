//! The saved views and the board settings of a project, `.tmrw/views/`. The folder is made by the
//! first write; the three built-in views (list, board, timeline) are never written.

use std::collections::BTreeMap;
use std::fs;

use serde::{Deserialize, Serialize};

use crate::Error;

use super::store::{TrackedStore, io, read, write_atomic};

/// The file of the board settings, which is not a view.
const BOARD: &str = "board";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ViewLayout {
    List,
    Board,
    Timeline,
    Graph,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ViewGroup {
    Status,
    Milestone,
    Lane,
    Priority,
    Label,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ViewSort {
    Rank,
    Priority,
    Due,
    Updated,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChartKind {
    Burnup,
    Velocity,
    Cycle,
    Count,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChartBy {
    Week,
    Status,
    Label,
}

/// A chart of a dashboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chart {
    pub kind: ChartKind,
    pub by: ChartBy,
}

/// A saved view: a layout over the same items, with a filter (`priority:urgent iteration:@this`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedView {
    pub name: String,
    pub layout: ViewLayout,
    #[serde(default)]
    pub filter: String,
    #[serde(default = "default_group")]
    pub group: ViewGroup,
    #[serde(default = "default_sort")]
    pub sort: ViewSort,
    #[serde(default)]
    pub chart: Option<Chart>,
}

fn default_group() -> ViewGroup {
    ViewGroup::Status
}

fn default_sort() -> ViewSort {
    ViewSort::Rank
}

impl SavedView {
    /// The name of its file, without the extension.
    pub fn slug(&self) -> String {
        let mut slug = String::new();
        for c in self.name.chars().flat_map(char::to_lowercase) {
            if c.is_ascii_alphanumeric() {
                slug.push(c);
            } else if !slug.is_empty() && !slug.ends_with('-') {
                slug.push('-');
            }
        }
        let slug = slug.trim_end_matches('-');
        let slug = &slug[..slug.len().min(40)];
        slug.trim_end_matches('-').to_owned()
    }
}

/// The settings of the board, all optional: nothing is needed for it to work.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoardSettings {
    /// The limit of items in progress, by column (`doing`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub wip: BTreeMap<String, u32>,
    /// What the swimlanes group by: `milestone`, `lane`, `priority` or `label`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lanes: Option<ViewGroup>,
}

/// The limit of items in progress of a project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WipLimit {
    pub limit: u32,
    /// Deduced from the parallel agents of the pilot, not set.
    pub inferred: bool,
}

impl TrackedStore {
    fn views_dir(&self) -> std::path::PathBuf {
        self.root().join(".tmrw/views")
    }

    /// The saved views, by name.
    pub fn views(&self) -> Result<Vec<SavedView>, Error> {
        let mut views = Vec::new();
        for path in json_files(&self.views_dir())? {
            if path.file_stem().is_some_and(|stem| stem == BOARD) {
                continue;
            }
            let view = serde_json::from_str(&read(&path)?)
                .map_err(|e| Error::Invalid(format!("{}: {e}", path.display())))?;
            views.push(view);
        }
        views.sort_by(|a: &SavedView, b| a.name.cmp(&b.name));
        Ok(views)
    }

    /// Writes a view; its slug.
    pub fn save_view(&self, view: &SavedView) -> Result<String, Error> {
        let slug = view.slug();
        if slug.is_empty() || slug == BOARD {
            return Err(Error::Invalid(format!(
                "`{}` is not a name for a view",
                view.name
            )));
        }
        let text = serde_json::to_string_pretty(view).expect("a view serializes");
        write_atomic(
            &self.views_dir().join(format!("{slug}.json")),
            &(text + "\n"),
        )?;
        Ok(slug)
    }

    pub fn remove_view(&self, slug: &str) -> Result<(), Error> {
        let path = self.views_dir().join(format!("{slug}.json"));
        if slug == BOARD || slug.contains('/') || !path.is_file() {
            return Err(Error::Invalid(format!("no view `{slug}`")));
        }
        fs::remove_file(&path).map_err(|e| io(&path, e))
    }

    /// The settings of the board; the defaults when the file does not exist.
    pub fn board(&self) -> Result<BoardSettings, Error> {
        let path = self.views_dir().join(format!("{BOARD}.json"));
        if !path.is_file() {
            return Ok(BoardSettings::default());
        }
        serde_json::from_str(&read(&path)?)
            .map_err(|e| Error::Invalid(format!("{}: {e}", path.display())))
    }

    /// Changes the settings of the board; a `wip` of 0 removes the limit.
    pub fn set_board(
        &self,
        wip: Option<u32>,
        lanes: Option<Option<ViewGroup>>,
    ) -> Result<(), Error> {
        let mut board = self.board()?;
        match wip {
            Some(0) => {
                board.wip.remove("doing");
            }
            Some(limit) => {
                board.wip.insert("doing".to_owned(), limit);
            }
            None => {}
        }
        if let Some(lanes) = lanes {
            board.lanes = lanes;
        }
        let text = serde_json::to_string_pretty(&board).expect("settings serialize");
        write_atomic(
            &self.views_dir().join(format!("{BOARD}.json")),
            &(text + "\n"),
        )
    }

    /// The limit of items in progress: the one set, else the parallel agents of the pilot (one at
    /// least).
    pub fn wip_limit(&self, parallel: usize) -> Result<WipLimit, Error> {
        Ok(match self.board()?.wip.get("doing") {
            Some(limit) => WipLimit {
                limit: *limit,
                inferred: false,
            },
            None => WipLimit {
                limit: u32::try_from(parallel.max(1)).unwrap_or(u32::MAX),
                inferred: true,
            },
        })
    }

    /// How many items the pilot may still start: the limit less the items in progress (`doing`; a
    /// `blocked` one, or one of `asked` that waits on a question of the person, takes no place),
    /// and less `in_flight` when it is more.
    pub fn wip_room(
        &self,
        parallel: usize,
        in_flight: usize,
        asked: &[&str],
    ) -> Result<usize, Error> {
        let limit = self.wip_limit(parallel)?.limit as usize;
        let taken = self
            .items()?
            .iter()
            .filter(|item| {
                item.status == super::Status::Doing && !asked.contains(&item.id.as_str())
            })
            .count();
        Ok(limit.saturating_sub(taken.max(in_flight)))
    }
}

fn json_files(dir: &std::path::Path) -> Result<Vec<std::path::PathBuf>, Error> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(io(dir, e)),
    };
    let mut files = Vec::new();
    for entry in entries {
        let path = entry.map_err(|e| io(dir, e))?.path();
        if path.extension().is_some_and(|ext| ext == "json") {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(name: &str) -> SavedView {
        SavedView {
            name: name.to_owned(),
            layout: ViewLayout::Board,
            filter: "priority:urgent iteration:@this".to_owned(),
            group: ViewGroup::Lane,
            sort: ViewSort::Priority,
            chart: Some(Chart {
                kind: ChartKind::Burnup,
                by: ChartBy::Week,
            }),
        }
    }

    #[test]
    fn a_saved_view_is_read_again_and_the_folder_is_made_by_the_first_one() {
        let dir = tempfile::tempdir().unwrap();
        let store = TrackedStore::open(dir.path());
        assert!(store.views().unwrap().is_empty());
        assert!(!dir.path().join(".tmrw/views").exists());
        let urgent = view("Urgent de la semaine");
        assert_eq!(store.save_view(&urgent).unwrap(), "urgent-de-la-semaine");
        let again = TrackedStore::open(dir.path());
        assert_eq!(again.views().unwrap(), [urgent]);
        again.remove_view("urgent-de-la-semaine").unwrap();
        assert!(again.views().unwrap().is_empty());
        assert!(again.remove_view("nope").is_err());
        assert!(again.save_view(&view("Board")).is_err());
    }

    #[test]
    fn a_view_with_only_a_name_and_a_layout_reads_with_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let views = dir.path().join(".tmrw/views");
        fs::create_dir_all(&views).unwrap();
        fs::write(views.join("x.json"), r#"{"name":"X","layout":"list"}"#).unwrap();
        let read = TrackedStore::open(dir.path()).views().unwrap();
        assert_eq!(read[0].group, ViewGroup::Status);
        assert_eq!(read[0].sort, ViewSort::Rank);
        assert_eq!(read[0].chart, None);
    }

    #[test]
    fn the_limit_is_deduced_from_the_agents_until_one_is_set() {
        let dir = tempfile::tempdir().unwrap();
        let store = TrackedStore::open(dir.path());
        assert_eq!(
            store.wip_limit(0).unwrap(),
            WipLimit {
                limit: 1,
                inferred: true
            }
        );
        assert_eq!(store.wip_limit(3).unwrap().limit, 3);
        store
            .set_board(Some(2), Some(Some(ViewGroup::Milestone)))
            .unwrap();
        let limit = store.wip_limit(3).unwrap();
        assert_eq!((limit.limit, limit.inferred), (2, false));
        assert_eq!(store.board().unwrap().lanes, Some(ViewGroup::Milestone));
        assert!(store.views().unwrap().is_empty());
        store.set_board(Some(0), Some(None)).unwrap();
        assert_eq!(store.board().unwrap(), BoardSettings::default());
    }
}
