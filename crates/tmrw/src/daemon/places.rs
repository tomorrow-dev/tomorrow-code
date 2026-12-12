//! The worktrees made ahead for the PR nodes that wait for room, with the branch of each. They
//! are kept in a file beside the journal: a daemon that restarts finds them again instead of
//! leaking their places of the pool and failing to make them twice. A place whose node no longer
//! waits (cancelled, done, parked) goes back to the pool.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use tmrw_store::NodeId;
use tmrw_worktree::{WorktreeSettings, Worktrees, repository};

/// The worktree and the branch made for a node.
pub(super) type Place = (String, String);

pub(super) struct Places {
    held: BTreeMap<NodeId, Place>,
    file: PathBuf,
}

impl Places {
    /// The places kept in `file`; none when it is missing or unreadable.
    pub(super) fn open(file: PathBuf) -> Self {
        let held = std::fs::read(&file)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<BTreeMap<i64, Place>>(&bytes).ok())
            .unwrap_or_default()
            .into_iter()
            .map(|(id, place)| (NodeId(id), place))
            .collect();
        Self { held, file }
    }

    pub(super) fn contains(&self, node: NodeId) -> bool {
        self.held.contains_key(&node)
    }

    pub(super) fn get(&self, node: NodeId) -> Option<&Place> {
        self.held.get(&node)
    }

    pub(super) fn insert(&mut self, node: NodeId, place: Place) {
        self.held.insert(node, place);
        self.save();
    }

    pub(super) fn remove(&mut self, node: NodeId) -> Option<Place> {
        let place = self.held.remove(&node);
        if place.is_some() {
            self.save();
        }
        place
    }

    /// The paths of the places held.
    pub(super) fn paths(&self) -> impl Iterator<Item = &String> {
        self.held.values().map(|(path, _)| path)
    }

    /// Points the places whose worktree left the project at its new place.
    pub(super) fn relocate(&mut self) {
        let mut changed = false;
        for (path, _) in self.held.values_mut() {
            if let Some(new) = tmrw_worktree::relocated(Path::new(path.as_str()))
                .filter(|new| new.exists())
            {
                *path = new.to_string_lossy().into_owned();
                changed = true;
            }
        }
        if changed {
            self.save();
        }
    }

    /// Takes the places of the nodes that are not in `waiting`.
    pub(super) fn take_unwanted(&mut self, waiting: &BTreeSet<NodeId>) -> Vec<(NodeId, Place)> {
        let gone: Vec<NodeId> = self
            .held
            .keys()
            .filter(|node| !waiting.contains(node))
            .copied()
            .collect();
        let taken = gone
            .into_iter()
            .filter_map(|node| Some((node, self.held.remove(&node)?)))
            .collect::<Vec<_>>();
        if !taken.is_empty() {
            self.save();
        }
        taken
    }

    fn save(&self) {
        let held: BTreeMap<i64, &Place> = self.held.iter().map(|(id, p)| (id.0, p)).collect();
        if let Ok(bytes) = serde_json::to_vec(&held) {
            let _ = std::fs::write(&self.file, bytes);
        }
    }
}

/// Gives the worktree of `place` back, of the repository holding `root`: to the pool when it is
/// one of its places, else removed with its branch.
pub(super) async fn release(root: &Path, owner: &str, place: &Place) {
    let Some((repository, _)) = repository(root).await else {
        return;
    };
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let service = Worktrees::new(
        tmrw_hooks::Hooks::default(),
        WorktreeSettings::load(&repository, home.as_deref()),
    );
    let (path, branch) = place;
    if let Err(error) = service
        .remove(owner, &repository, Path::new(path), Some(branch))
        .await
    {
        tracing::warn!("cannot release the worktree {path}: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tmrw_worktree::Request;

    fn git(dir: &Path, args: &[&str]) {
        let status = std::process::Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .status()
            .unwrap();
        assert!(status.success(), "git {args:?}");
    }

    #[test]
    fn the_places_survive_a_restart_and_the_unwanted_ones_are_taken() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("places.json");
        let mut places = Places::open(file.clone());
        places.insert(NodeId(3), ("/w/a".into(), "a".into()));
        places.insert(NodeId(4), ("/w/b".into(), "b".into()));

        let mut restarted = Places::open(file.clone());
        assert_eq!(restarted.get(NodeId(3)), Some(&("/w/a".into(), "a".into())));
        assert!(restarted.contains(NodeId(4)));

        let waiting = BTreeSet::from([NodeId(4)]);
        assert_eq!(
            restarted.take_unwanted(&waiting),
            [(NodeId(3), ("/w/a".into(), "a".into()))]
        );
        assert!(!Places::open(file).contains(NodeId(3)), "kept as taken");
    }

    #[tokio::test]
    async fn a_place_made_ahead_goes_when_its_node_is_cancelled() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("repo");
        std::fs::create_dir_all(&root).unwrap();
        git(&root, &["init", "-q", "-b", "main"]);
        git(&root, &["config", "user.email", "t@example.com"]);
        git(&root, &["config", "user.name", "t"]);
        std::fs::write(root.join("a.txt"), "a").unwrap();
        git(&root, &["add", "."]);
        git(&root, &["commit", "-q", "-m", "init"]);
        let service = Worktrees::new(
            tmrw_hooks::Hooks::default(),
            WorktreeSettings::load(&root, None),
        );
        let made = service
            .create(Request {
                owner: "k7m2",
                session: "k7m2",
                launch: &root,
                name: "k7m2",
                branch: "k7m2",
                what: "worktree",
                pooled: true,
            })
            .await
            .unwrap();
        assert!(made.path.is_dir());

        let mut places = Places::open(dir.path().join("places.json"));
        places.insert(
            NodeId(9),
            (made.path.display().to_string(), "k7m2".to_owned()),
        );
        for (_, place) in places.take_unwanted(&BTreeSet::new()) {
            release(&root, "k7m2", &place).await;
        }
        assert!(!places.contains(NodeId(9)));
        let slots = service.slots(&root).await;
        assert!(
            slots.iter().all(|slot| !slot.taken),
            "no place of the pool stays taken"
        );
        assert!(
            !made.path.join("a.txt").exists() || slots.iter().any(|slot| slot.path == made.path),
            "removed, or back in the pool"
        );
    }
}
