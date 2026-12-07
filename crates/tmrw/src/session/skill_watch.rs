//! Skills read again as they change on disk: a watcher on the `skills` and `commands` folders of
//! the roots reloads them in the session, and the session tells its client which ones came or
//! went ([`Event::SkillsChanged`]). The model hears of the new ones in a reminder, as after
//! `/reload-skills`.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use notify::{RecursiveMode, Watcher as _};
use tmrw_core::{Event, SessionId};
use tmrw_tools::{Reloaded, Skills};
use tokio::sync::mpsc;

use super::commands::SkillSource;
use super::switcher::Switcher;

/// How long the changes settle before the skills are read again: an editor writes a file in
/// several steps, a copy writes a folder file by file.
const SETTLE: Duration = Duration::from_millis(300);

/// Reads the skills again into the session: what changed, `None` when nothing is read.
type Reread = Arc<dyn Fn() -> Option<Reloaded> + Send + Sync>;

/// The folders of the skills of a session, and how it reads them again.
pub(super) struct SkillWatch {
    folders: Vec<PathBuf>,
    reread: Reread,
    /// The id of the session now: `/clear` and `/resume` change it.
    session: Arc<dyn Fn() -> String + Send + Sync>,
}

impl SkillWatch {
    /// The skills of `source` read into `skills`, told in the session `switcher` is in.
    pub(super) fn new(source: SkillSource, skills: Skills, switcher: Switcher) -> Self {
        Self {
            folders: source.roots().watched(),
            reread: Arc::new(move || source.reread(&skills)),
            session: Arc::new(move || switcher.session_id()),
        }
    }

    /// `events` with a [`Event::SkillsChanged`] each time the skills on disk change, until the
    /// session ends. Without a watcher, `events` as they are.
    pub(super) fn wrap(self, mut events: mpsc::Receiver<Event>) -> mpsc::Receiver<Event> {
        let folders = self.folders.clone();
        let (changed, mut changes) = mpsc::unbounded_channel::<()>();
        let watched = folders.clone();
        let Ok(mut watcher) =
            notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
                let relevant = event.is_ok_and(|event| {
                    event
                        .paths
                        .iter()
                        .any(|path| watched.iter().any(|folder| path.starts_with(folder)))
                });
                if relevant {
                    let _ = changed.send(());
                }
            })
        else {
            return events;
        };
        let mut armed = Vec::<PathBuf>::new();
        arm(&mut watcher, &folders, &mut armed);
        let (sender, receiver) = mpsc::channel(1024);
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    event = events.recv() => match event {
                        Some(event) => if sender.send(event).await.is_err() {
                            return;
                        },
                        None => return,
                    },
                    Some(()) = changes.recv() => {
                        tokio::time::sleep(SETTLE).await;
                        while changes.try_recv().is_ok() {}
                        arm(&mut watcher, &folders, &mut armed);
                        if let Some(event) = self.reread().await
                            && sender.send(event).await.is_err()
                        {
                            return;
                        }
                    }
                }
            }
        });
        receiver
    }

    /// Reads the skills again, off the runtime: the event that tells what changed, if anything.
    async fn reread(&self) -> Option<Event> {
        let reread = Arc::clone(&self.reread);
        let reloaded = tokio::task::spawn_blocking(move || reread())
            .await
            .ok()
            .flatten()?;
        if reloaded.added().is_empty() && reloaded.removed().is_empty() {
            return None;
        }
        Some(Event::SkillsChanged {
            session_id: SessionId((self.session)()),
            added: reloaded.added().to_vec(),
            removed: reloaded.removed().to_vec(),
        })
    }
}

/// Watches each of `folders` that exists and is not watched yet, and the parent of each one that
/// does not exist yet, which tells when it is made.
fn arm(watcher: &mut notify::RecommendedWatcher, folders: &[PathBuf], armed: &mut Vec<PathBuf>) {
    for folder in folders {
        if armed.contains(folder) {
            continue;
        }
        if folder.is_dir() {
            if watcher.watch(folder, RecursiveMode::Recursive).is_ok() {
                armed.push(folder.clone());
            }
        } else if let Some(parent) = folder.parent().filter(|parent| parent.is_dir())
            && !armed.iter().any(|done| done == parent)
            && watcher.watch(parent, RecursiveMode::NonRecursive).is_ok()
        {
            armed.push(parent.to_path_buf());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tmrw_tools::ExtensionRoots;

    fn skill(dir: &std::path::Path, name: &str) {
        let folder = dir.join(name);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(
            folder.join("SKILL.md"),
            format!("---\nname: {name}\ndescription: Does {name}\n---\nBody.\n"),
        )
        .unwrap();
    }

    /// The watch of the skills of the project `cwd`, without a user's folder.
    fn watch(cwd: &std::path::Path) -> SkillWatch {
        let roots = ExtensionRoots::new(cwd, &[]);
        let skills = Skills::load(&roots);
        SkillWatch {
            folders: roots.watched(),
            reread: Arc::new(move || skills.reload(Skills::load(&roots))),
            session: Arc::new(|| "s1".to_owned()),
        }
    }

    async fn next_change(events: &mut mpsc::Receiver<Event>) -> (Vec<String>, Vec<String>) {
        let wait = tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                if let Some(Event::SkillsChanged { added, removed, .. }) = events.recv().await {
                    return (added, removed);
                }
            }
        });
        wait.await.expect("the change is told")
    }

    #[tokio::test]
    async fn a_skill_written_then_removed_is_told_and_other_events_pass() {
        let cwd = tempfile::tempdir().unwrap();
        skill(&cwd.path().join(".claude/skills"), "first");
        let (sender, events) = mpsc::channel(16);
        let mut events = watch(cwd.path()).wrap(events);

        sender
            .send(Event::HookWarning {
                session_id: SessionId("s1".into()),
                message: "m".into(),
            })
            .await
            .unwrap();
        assert!(matches!(
            events.recv().await,
            Some(Event::HookWarning { .. })
        ));

        skill(&cwd.path().join(".claude/skills"), "review");
        assert_eq!(
            next_change(&mut events).await,
            (vec!["review".to_owned()], vec![])
        );

        std::fs::remove_dir_all(cwd.path().join(".claude/skills/review")).unwrap();
        assert_eq!(
            next_change(&mut events).await,
            (vec![], vec!["review".to_owned()])
        );
    }

    #[tokio::test]
    async fn a_skills_folder_made_after_the_start_is_watched() {
        let cwd = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(cwd.path().join(".tmrw")).unwrap();
        let (_sender, events) = mpsc::channel(16);
        let mut events = watch(cwd.path()).wrap(events);

        skill(&cwd.path().join(".tmrw/skills"), "late");
        assert_eq!(
            next_change(&mut events).await,
            (vec!["late".to_owned()], vec![])
        );
    }
}
