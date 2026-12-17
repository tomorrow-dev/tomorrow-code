//! The backlog and the roadmap of a project in tmrw mode, as files under `.tmrw/`. Each write is
//! a temporary file renamed over the target, and touches the one file of the element it changes.
//! A change of an item reads and writes it under the lock of the backlog, so two processes that
//! change the same item never lose each other's change.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use fs4::{FileExt, TryLockError};

use crate::Error;

use super::frontmatter::Frontmatter;
use super::item::{Criterion, Item, Status};
use super::milestone::{Milestone, PilotMode};
use super::rank::between;

const ID_ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyz234567";

/// How long a change of an item waits for another to end.
const LOCK_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Default)]
pub struct NewItem {
    pub title: String,
    pub status: Option<Status>,
    pub milestone: Option<String>,
    pub after: Vec<String>,
    pub criteria: Vec<Criterion>,
    pub body: String,
    /// The item it is a sub-item of.
    pub parent: Option<String>,
}

#[derive(Debug, Clone, Copy)]
pub enum Placement<'a> {
    Before(&'a str),
    After(&'a str),
}

#[derive(Debug, Clone)]
pub struct TrackedStore {
    root: PathBuf,
    id: String,
}

impl TrackedStore {
    pub fn open(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        Self {
            id: format!("tracked:{}", root.display()),
            root,
        }
    }

    pub(super) fn root(&self) -> &Path {
        &self.root
    }

    /// What identifies the source in the journal.
    pub(super) fn source_id(&self) -> &str {
        &self.id
    }

    /// Whether the project keeps a tracked backlog.
    pub fn exists(&self) -> bool {
        self.backlog_dir().is_dir()
    }

    /// The file of the item `id`.
    pub fn path_of(&self, id: &str) -> Result<PathBuf, Error> {
        self.find(id).map(|(path, _)| path)
    }

    /// What names the item `id` in a branch, a worktree and a pull request: its file name
    /// without the extension (`k7m2-add-the-login-page`).
    pub fn handle_of(&self, id: &str) -> Result<String, Error> {
        let path = self.path_of(id)?;
        Ok(path
            .file_stem()
            .expect("a file has a name")
            .to_string_lossy()
            .into_owned())
    }

    /// Changes the item `id` with `change`; a new title moves its file to the name that follows.
    pub fn update_item(&self, id: &str, change: impl FnOnce(&mut Item)) -> Result<Item, Error> {
        let _lock = self.lock()?;
        let (path, mut item) = self.find(id)?;
        change(&mut item);
        let target = self.backlog_dir().join(item.file_name());
        write_atomic(&target, &item.render())?;
        if target != path {
            fs::remove_file(&path).map_err(|e| io(&path, e))?;
        }
        Ok(item)
    }

    /// The lock of the backlog, held until the returned file is closed: a lock on its folder,
    /// which leaves no file in the project.
    fn lock(&self) -> Result<fs::File, Error> {
        let dir = self.backlog_dir();
        let file = fs::File::open(&dir).map_err(|e| io(&dir, e))?;
        let deadline = Instant::now() + LOCK_TIMEOUT;
        loop {
            match FileExt::try_lock(&file) {
                Ok(()) => return Ok(file),
                Err(TryLockError::WouldBlock) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(error) => return Err(io(&dir, error.into())),
            }
        }
    }

    pub(super) fn backlog_dir(&self) -> PathBuf {
        self.root.join(".tmrw/backlog")
    }

    pub(super) fn roadmap_dir(&self) -> PathBuf {
        self.root.join(".tmrw/roadmap")
    }

    /// The items, by rank.
    pub fn items(&self) -> Result<Vec<Item>, Error> {
        let mut items = self
            .item_files()?
            .into_iter()
            .map(|(_, item)| item)
            .collect::<Vec<_>>();
        items.sort_by(|a, b| (&a.rank, &a.id).cmp(&(&b.rank, &b.id)));
        Ok(items)
    }

    /// The progress of the items of `milestone` (by id), of every item when `None`.
    pub fn progress(&self, milestone: Option<&str>) -> Result<super::Progress, Error> {
        let tickets: Vec<_> = self
            .items()?
            .iter()
            .filter(|item| milestone.is_none_or(|m| item.milestone.as_deref() == Some(m)))
            .map(super::TicketProgress::proven)
            .collect();
        Ok(super::Progress::of(&tickets))
    }

    /// The milestones, by horizon.
    pub fn milestones(&self) -> Result<Vec<Milestone>, Error> {
        let mut milestones = Vec::new();
        for path in markdown_files(&self.roadmap_dir())? {
            milestones.push(Milestone::parse(&read(&path)?).map_err(|e| in_file(&path, e))?);
        }
        milestones.sort_by(|a, b| (a.horizon, &a.id).cmp(&(b.horizon, &b.id)));
        Ok(milestones)
    }

    /// A new item, ranked after the others (`proposed` unless `new` says otherwise).
    pub fn create_item(&self, new: NewItem) -> Result<Item, Error> {
        let items = self.items()?;
        let item = Item {
            id: self.fresh_id(&items),
            title: new.title,
            status: new.status.unwrap_or(Status::Proposed),
            milestone: new.milestone,
            rank: between(items.last().map(|item| item.rank.as_str()), None),
            after: new.after,
            criteria: new.criteria,
            links: Vec::new(),
            body: new.body,
            parent: new.parent,
            priority: None,
            estimate: None,
            labels: Vec::new(),
            iteration: None,
            lane: None,
            fields: Default::default(),
            sheet: Default::default(),
            layout: Default::default(),
        };
        write_atomic(&self.backlog_dir().join(item.file_name()), &item.render())?;
        Ok(item)
    }

    /// Writes a milestone under `.tmrw/roadmap/`.
    pub fn create_milestone(&self, milestone: &Milestone) -> Result<(), Error> {
        let path = self.roadmap_dir().join(format!("{}.md", milestone.id));
        write_atomic(&path, &milestone.render())
    }

    /// Sets how the pilot works on the items of the milestone titled `title` (or of id `title`);
    /// false when the project has no such milestone.
    pub fn set_milestone_pilot(&self, title: &str, pilot: PilotMode) -> Result<bool, Error> {
        for path in markdown_files(&self.roadmap_dir())? {
            let text = read(&path)?;
            let milestone = Milestone::parse(&text).map_err(|e| in_file(&path, e))?;
            if milestone.title != title && milestone.id != title {
                continue;
            }
            let (mut front, body) = Frontmatter::split(&text).map_err(|e| in_file(&path, e))?;
            front.set("pilot", pilot.as_str());
            write_atomic(&path, &front.render(body))?;
            return Ok(true);
        }
        Ok(false)
    }

    /// Moves the item `id` to `status`; a move `Status::can_become` forbids is refused.
    pub fn set_status(&self, id: &str, status: Status) -> Result<Item, Error> {
        let (path, mut item) = self.find(id)?;
        if !item.status.can_become(status) {
            return Err(Error::Invalid(format!(
                "`{id}` cannot go from {} to {status}",
                item.status
            )));
        }
        if status == Status::Ready && !item.is_framed() {
            return Err(Error::Invalid(format!(
                "`{id}` is not framed: it needs a goal, criteria and a verify command before ready"
            )));
        }
        item.status = status;
        write_atomic(&path, &item.render())?;
        Ok(item)
    }

    /// Passes the gate (spec 5 § 3) of every item in framing at `now` (seconds since the epoch),
    /// recommendations of reversible decisions applying after `silence` seconds: a sheet the gate
    /// changed is written, an item that passes becomes `ready`. The ids of the items now ready.
    pub fn pass_gates(&self, now: u64, silence: u64) -> Result<Vec<String>, Error> {
        let mut ready = Vec::new();
        for item in self.items()? {
            if item.status == Status::Ready && !item.is_framed() {
                self.update_item(&item.id, |item| item.status = Status::Framing)?;
                continue;
            }
            if item.status != Status::Framing {
                continue;
            }
            let mut sheet = item.sheet.clone();
            let gate = sheet.gate(now, silence);
            if gate == super::Gate::Unframed || !item.is_framed() {
                continue;
            }
            let passed = gate == super::Gate::Pass;
            if sheet != item.sheet || passed {
                self.update_item(&item.id, |item| {
                    item.sheet = sheet;
                    if passed {
                        item.status = Status::Ready;
                    }
                })?;
            }
            if passed {
                ready.push(item.id);
            }
        }
        Ok(ready)
    }

    /// Moves `id` next to another item: only the file of `id` is rewritten.
    pub fn move_item(&self, id: &str, placement: Placement<'_>) -> Result<Item, Error> {
        let (path, mut item) = self.find(id)?;
        let others = self
            .items()?
            .into_iter()
            .filter(|other| other.id != id)
            .collect::<Vec<_>>();
        let (target, after) = match placement {
            Placement::Before(target) => (target, false),
            Placement::After(target) => (target, true),
        };
        let at = others
            .iter()
            .position(|other| other.id == target)
            .ok_or_else(|| Error::UnknownTicket(target.to_owned()))?;
        let rank_at = |i: usize| others.get(i).map(|other| other.rank.as_str());
        item.rank = if after {
            between(rank_at(at), rank_at(at + 1))
        } else {
            between(at.checked_sub(1).and_then(rank_at), rank_at(at))
        };
        write_atomic(&path, &item.render())?;
        Ok(item)
    }

    /// Puts the item `id` aside under `.tmrw/trash/`, where `restore_item` finds it again.
    pub fn remove_item(&self, id: &str) -> Result<Item, Error> {
        let (path, item) = self.find(id)?;
        let to = self.root.join(".tmrw/trash");
        fs::create_dir_all(&to).map_err(|e| io(&to, e))?;
        let target = to.join(path.file_name().expect("a file has a name"));
        fs::rename(&path, &target).map_err(|e| io(&path, e))?;
        Ok(item)
    }

    /// Brings the item `id` back from `.tmrw/trash/` to the backlog, at its rank.
    pub fn restore_item(&self, id: &str) -> Result<Item, Error> {
        let trash = self.root.join(".tmrw/trash");
        for path in markdown_files(&trash)? {
            let item = Item::parse(&read(&path)?).map_err(|e| in_file(&path, e))?;
            if item.id != id {
                continue;
            }
            let target = self
                .backlog_dir()
                .join(path.file_name().expect("a file has a name"));
            fs::create_dir_all(self.backlog_dir()).map_err(|e| io(&target, e))?;
            fs::rename(&path, &target).map_err(|e| io(&path, e))?;
            return Ok(item);
        }
        Err(Error::UnknownTicket(id.to_owned()))
    }

    /// Moves the done items of a milestone under `.tmrw/archive/<milestone>/`; their ids.
    pub fn archive_milestone(&self, id: &str) -> Result<Vec<String>, Error> {
        let to = self.root.join(".tmrw/archive").join(id);
        let mut moved = Vec::new();
        for (path, item) in self.item_files()? {
            if item.milestone.as_deref() != Some(id) || item.status != Status::Done {
                continue;
            }
            fs::create_dir_all(&to).map_err(|e| io(&to, e))?;
            let target = to.join(path.file_name().expect("a file has a name"));
            fs::rename(&path, &target).map_err(|e| io(&path, e))?;
            moved.push(item.id);
        }
        Ok(moved)
    }

    fn item_files(&self) -> Result<Vec<(PathBuf, Item)>, Error> {
        markdown_files(&self.backlog_dir())?
            .into_iter()
            .map(|path| {
                let item = Item::parse(&read(&path)?).map_err(|e| in_file(&path, e))?;
                Ok((path, item))
            })
            .collect()
    }

    pub(super) fn find(&self, id: &str) -> Result<(PathBuf, Item), Error> {
        self.item_files()?
            .into_iter()
            .find(|(_, item)| item.id == id)
            .ok_or_else(|| Error::UnknownTicket(id.to_owned()))
    }

    fn fresh_id(&self, items: &[Item]) -> String {
        loop {
            let mut bytes = [0u8; 4];
            getrandom::fill(&mut bytes).expect("the system provides randomness");
            let id: String = bytes
                .iter()
                .map(|b| char::from(ID_ALPHABET[usize::from(*b) % ID_ALPHABET.len()]))
                .collect();
            if items.iter().all(|item| item.id != id) {
                return id;
            }
        }
    }
}

/// The `.md` files of `dir`, by name; none when it does not exist.
pub(super) fn markdown_files(dir: &Path) -> Result<Vec<PathBuf>, Error> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(io(dir, e)),
    };
    let mut files = Vec::new();
    for entry in entries {
        let path = entry.map_err(|e| io(dir, e))?.path();
        if path.extension().is_some_and(|ext| ext == "md") {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

pub(super) fn read(path: &Path) -> Result<String, Error> {
    fs::read_to_string(path).map_err(|e| io(path, e))
}

pub(super) fn write_atomic(path: &Path, text: &str) -> Result<(), Error> {
    let dir = path.parent().expect("a file has a folder");
    fs::create_dir_all(dir).map_err(|e| io(dir, e))?;
    let name = path
        .file_name()
        .expect("a file has a name")
        .to_string_lossy();
    // Its own temporary file: two writers of the same file never write into one another's.
    let mut tag = [0u8; 4];
    getrandom::fill(&mut tag).expect("the system provides randomness");
    let tag = u32::from_ne_bytes(tag);
    let temporary = dir.join(format!(".{name}.{}.{tag:08x}.tmp", std::process::id()));
    fs::write(&temporary, text).map_err(|e| io(&temporary, e))?;
    fs::rename(&temporary, path).map_err(|e| io(path, e))
}

pub(super) fn io(path: &Path, source: std::io::Error) -> Error {
    Error::Io {
        path: path.display().to_string(),
        source,
    }
}

fn in_file(path: &Path, error: Error) -> Error {
    Error::Invalid(format!("{}: {error}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn new(title: &str) -> NewItem {
        NewItem {
            title: title.into(),
            ..NewItem::default()
        }
    }

    #[test]
    fn a_hand_edited_ready_item_without_a_frame_goes_back_to_framing() {
        let dir = tempfile::tempdir().unwrap();
        let store = TrackedStore::open(dir.path());
        let a = store.create_item(new("Bare")).unwrap();
        store
            .update_item(&a.id, |item| item.status = Status::Ready)
            .unwrap();
        let ready = store.pass_gates(0, 0).unwrap();
        assert!(ready.is_empty());
        assert_eq!(store.find(&a.id).unwrap().1.status, Status::Framing);
    }

    #[test]
    fn creates_orders_and_moves_one_file() {
        let dir = tempfile::tempdir().unwrap();
        let store = TrackedStore::open(dir.path());
        let a = store.create_item(new("First")).unwrap();
        let b = store.create_item(new("Second")).unwrap();
        let c = store.create_item(new("Third")).unwrap();
        let ids = |s: &TrackedStore| {
            s.items()
                .unwrap()
                .into_iter()
                .map(|i| i.id)
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(&store), [a.id.clone(), b.id.clone(), c.id.clone()]);

        let before = |item: &Item| fs::read(store.backlog_dir().join(item.file_name())).unwrap();
        let (a_bytes, b_bytes) = (before(&a), before(&b));
        store.move_item(&c.id, Placement::Before(&a.id)).unwrap();
        assert_eq!(ids(&store), [c.id.clone(), a.id.clone(), b.id.clone()]);
        store.move_item(&c.id, Placement::After(&a.id)).unwrap();
        assert_eq!(ids(&store), [a.id.clone(), c.id.clone(), b.id.clone()]);
        assert_eq!(before(&a), a_bytes);
        assert_eq!(before(&b), b_bytes);
    }

    #[test]
    fn a_removed_item_waits_in_the_trash_and_comes_back_at_its_rank() {
        let dir = tempfile::tempdir().unwrap();
        let store = TrackedStore::open(dir.path());
        let a = store.create_item(new("First")).unwrap();
        let b = store.create_item(new("Second")).unwrap();
        let c = store.create_item(new("Third")).unwrap();
        store.remove_item(&b.id).unwrap();
        assert_eq!(store.items().unwrap().len(), 2);
        assert!(store.remove_item(&b.id).is_err());
        store.restore_item(&b.id).unwrap();
        let ids = store
            .items()
            .unwrap()
            .into_iter()
            .map(|i| i.id)
            .collect::<Vec<_>>();
        assert_eq!(ids, [a.id, b.id, c.id]);
        assert!(store.restore_item("nope").is_err());
    }

    #[test]
    fn sets_a_status_and_keeps_the_body() {
        let dir = tempfile::tempdir().unwrap();
        let store = TrackedStore::open(dir.path());
        let item = store
            .create_item(NewItem {
                body: "Some *text*\n".into(),
                ..new("Item")
            })
            .unwrap();
        assert_eq!(item.status, Status::Proposed);
        store.set_status(&item.id, Status::Test).unwrap();
        let read = store.items().unwrap().remove(0);
        assert_eq!(
            (read.status, read.body.as_str()),
            (Status::Test, "Some *text*\n")
        );
        assert!(matches!(
            store.set_status("zzzz", Status::Done),
            Err(Error::UnknownTicket(_))
        ));
    }

    #[test]
    fn the_handle_of_an_item_starts_with_its_id() {
        let dir = tempfile::tempdir().unwrap();
        let store = TrackedStore::open(dir.path());
        let item = store.create_item(new("Add the login page")).unwrap();
        assert_eq!(
            store.handle_of(&item.id).unwrap(),
            format!("{}-add-the-login-page", item.id)
        );
        assert!(store.handle_of("zzzz").is_err());
    }

    #[test]
    fn sets_the_pilot_of_a_milestone_and_keeps_its_notes() {
        let dir = tempfile::tempdir().unwrap();
        let store = TrackedStore::open(dir.path());
        let path = dir.path().join(".tmrw/roadmap/m1.md");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(
            &path,
            "---\nid: m1\ntitle: Launch\nhorizon: now\n---\nNotes\n",
        )
        .unwrap();
        assert!(
            store
                .set_milestone_pilot("Launch", PilotMode::Night)
                .unwrap()
        );
        assert!(!store.set_milestone_pilot("Other", PilotMode::Auto).unwrap());
        let milestone = store.milestones().unwrap().remove(0);
        assert_eq!(milestone.pilot, Some(PilotMode::Night));
        assert!(fs::read_to_string(&path).unwrap().ends_with("---\nNotes\n"));
    }

    #[test]
    fn archives_the_done_items_of_a_milestone() {
        let dir = tempfile::tempdir().unwrap();
        let store = TrackedStore::open(dir.path());
        let milestone = |title| NewItem {
            milestone: Some("m1".into()),
            ..new(title)
        };
        let done = store.create_item(milestone("Done one")).unwrap();
        let open = store.create_item(milestone("Open one")).unwrap();
        store.set_status(&done.id, Status::Done).unwrap();
        assert_eq!(
            store.archive_milestone("m1").unwrap(),
            std::slice::from_ref(&done.id)
        );
        assert_eq!(store.items().unwrap()[0].id, open.id);
        assert!(
            dir.path()
                .join(".tmrw/archive/m1")
                .join(done.file_name())
                .is_file()
        );
    }
}
