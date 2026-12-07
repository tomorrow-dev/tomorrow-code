//! Skills read again as they change on disk: a watcher on the `skills` and `commands` folders of
//! the roots reloads them in the session, and the session tells its client which ones came or
//! went ([`Event::SkillsChanged`]). The model hears of the new ones in a reminder, as after
//! `/reload-skills`.

use std::path::PathBuf;
use std::time::Duration;

use notify::{RecursiveMode, Watcher as _};
use tmrw_core::{Event, SessionId};
use tmrw_tools::Skills;
use tokio::sync::mpsc;

use super::commands::SkillSource;
use super::switcher::Switcher;

/// How long the changes settle before the skills are read again: an editor writes a file in
/// several steps, a copy writes a folder file by file.
const SETTLE: Duration = Duration::from_millis(300);

/// The skills of a session and where they are read from.
pub(super) struct SkillWatch {
    source: SkillSource,
    skills: Skills,
    switcher: Switcher,
}

impl SkillWatch {
    pub(super) fn new(source: SkillSource, skills: Skills, switcher: Switcher) -> Self {
        Self {
            source,
            skills,
            switcher,
        }
    }

    /// `events` with a [`Event::SkillsChanged`] each time the skills on disk change, until the
    /// session ends. Without a watcher, `events` as they are.
    pub(super) fn wrap(self, mut events: mpsc::Receiver<Event>) -> mpsc::Receiver<Event> {
        let folders = self.source.roots().watched();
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
        let (source, skills) = (self.source.clone(), self.skills.clone());
        let reloaded = tokio::task::spawn_blocking(move || source.reread(&skills))
            .await
            .ok()
            .flatten()?;
        if reloaded.added().is_empty() && reloaded.removed().is_empty() {
            return None;
        }
        Some(Event::SkillsChanged {
            session_id: SessionId(self.switcher.session_id()),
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
