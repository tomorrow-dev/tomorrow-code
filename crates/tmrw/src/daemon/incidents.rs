//! The journal of the incidents of the daemon (stabilization 0.2.0, parcours 31): a crash, a step
//! session that died, a loop, a step that failed again and again, a person who unblocked the
//! autopilot by hand. Each one is a row of the journal and, the first time, a notice in « À toi »
//! (which the channels and the webhooks forward); `tmrw doctor` tells how long the daemon has gone
//! without one, the counter of « three days of autopilot without incident ».

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::json;
use tmrw_config::Lang;
use tmrw_core::{InboxEntry, InboxKind, InboxState, SessionId};
use tmrw_store::{DaemonIncident, Journal, TaskNode};
use tmrw_work::Status;

/// The same incident on the same subject again within this window is the one already told: no
/// new row, no new alert, however long the loop goes on.
const SAME_WITHIN_MS: i64 = 24 * 3600 * 1000;
/// How often the answers of the person are looked at.
const SWEEP: Duration = Duration::from_secs(60);
/// The answers read at most per sweep.
const SWEEP_PAGE: usize = 200;
/// The time without incident the stabilization asks for.
const TARGET: &str = "3 j";

/// What went wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IncidentKind {
    /// The daemon stopped without a clean end, or panicked.
    Crash,
    /// A step session died without a clean end.
    DeadSession,
    /// The same error again on the same step.
    Loop,
    /// A step failed after all its attempts.
    RepeatedFailure,
    /// The person unblocked the autopilot by hand.
    Manual,
}

impl IncidentKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Crash => "crash",
            Self::DeadSession => "dead_session",
            Self::Loop => "loop",
            Self::RepeatedFailure => "repeated_failure",
            Self::Manual => "manual",
        }
    }

    /// The kind as the person reads it.
    fn label(kind: &str) -> &str {
        match kind {
            "crash" => "plantage",
            "dead_session" => "session morte",
            "loop" => "boucle",
            "repeated_failure" => "échec répété",
            "manual" => "intervention manuelle",
            other => other,
        }
    }
}

/// The incidents of the daemon whose journal is at `journal`. Each call reads and writes the
/// journal: nothing is held in memory, so any part of the daemon records through its own value.
#[derive(Debug, Clone)]
pub struct Incidents {
    journal: PathBuf,
}

impl Incidents {
    pub fn at(journal: impl Into<PathBuf>) -> Self {
        Self {
            journal: journal.into(),
        }
    }

    /// The incidents of the daemon of this user.
    pub(crate) fn of_user() -> Option<Self> {
        tmrw_config::Dirs::from_env()
            .ok()
            .map(|dirs| Self::at(dirs.journal()))
    }

    /// Records an incident of `kind` on `subject` of the project `project`, and alerts the person;
    /// whether it was new. The same one within [`SAME_WITHIN_MS`] is neither recorded nor told.
    pub fn record(&self, kind: IncidentKind, project: &str, subject: &str, message: &str) -> bool {
        let Ok(journal) = Journal::open(&self.journal) else {
            return false;
        };
        let at = now_ms();
        if journal
            .daemon_incident_since(kind.as_str(), project, subject, at - SAME_WITHIN_MS)
            .unwrap_or(true)
        {
            return false;
        }
        let incident = DaemonIncident {
            kind: kind.as_str().to_owned(),
            project: project.to_owned(),
            subject: subject.to_owned(),
            message: message.to_owned(),
            at,
        };
        if journal.record_daemon_incident(&incident).is_err() {
            return false;
        }
        Self::alert(&journal, &incident);
        true
    }

    /// An incident of the step `node` of the project at `root`.
    pub(crate) fn of_node(&self, kind: IncidentKind, root: &Path, node: &TaskNode, message: &str) {
        let title = super::autonomy::node_subject(&node.title);
        let subject = match node.ticket.as_deref().and_then(super::pilot::tracked_item) {
            Some((_, item)) => format!("{item} « {title} », nœud {}", node.id.0),
            None => format!("nœud {} « {title} »", node.id.0),
        };
        self.record(kind, &root.to_string_lossy(), &subject, message);
    }

    /// The person sets the item `id` of the backlog of `root` to `to`, before it is written: an
    /// item they take out of `blocked` is unblocked by hand.
    pub(crate) fn status_forced(&self, root: &Path, id: &str, to: Status) {
        let Some(item) = tmrw_work::TrackedStore::open(root)
            .items()
            .ok()
            .and_then(|items| items.into_iter().find(|item| item.id == id))
        else {
            return;
        };
        if item.status == Status::Blocked && to != Status::Blocked {
            self.record(
                IncidentKind::Manual,
                &root.to_string_lossy(),
                &format!("{id} « {} »", item.title),
                &format!("l'élément bloqué est passé à la main à « {to} »"),
            );
        }
    }

    /// The notice of `incident` in « À toi ».
    fn alert(journal: &Journal, incident: &DaemonIncident) {
        let label = IncidentKind::label(&incident.kind);
        let text = match incident.subject.as_str() {
            "" => format!("Incident ({label}) : {}", incident.message),
            subject => format!("Incident ({label}) — {subject} : {}", incident.message),
        };
        let _ = journal.record_inbox(&InboxEntry {
            id: crate::session::uuid(),
            session: SessionId(String::new()),
            project: incident.project.clone(),
            kind: InboxKind::Notice,
            question: json!({
                "notice": text,
                "incident": incident.kind,
                "subject": incident.subject,
            }),
            recommendation: None,
            reversible: true,
            due_at: None,
            state: InboxState::Pending,
            answer: None,
            settled_by: None,
            created_at: incident.at,
            updated_at: incident.at,
        });
    }

    /// Beside the journal while a daemon runs: found at a start, the daemon before it crashed.
    fn marker(&self) -> PathBuf {
        self.journal.with_file_name("daemon.running")
    }

    /// When the incidents began to be kept, in ms.
    fn since_file(&self) -> PathBuf {
        self.journal.with_file_name("incidents.since")
    }

    /// The last row of the decisions the sweep of the answers read.
    fn seen_file(&self) -> PathBuf {
        self.journal.with_file_name("incidents.seen")
    }

    /// The daemon `pid` starts, holding its lock: a marker left by the one before is its crash,
    /// recorded; returns what is said of it.
    pub fn opened(&self, pid: u32) -> Option<String> {
        let crashed = std::fs::read_to_string(self.marker()).ok().map(|before| {
            let before = before.trim();
            let message = format!(
                "le daemon (pid {before}) s'est arrêté sans fin propre : plantage ou arrêt forcé, vu au redémarrage"
            );
            self.record(IncidentKind::Crash, "", &format!("pid {before}"), &message);
            message
        });
        if let Some(dir) = self.journal.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(self.marker(), pid.to_string());
        if !self.since_file().exists() {
            let _ = std::fs::write(self.since_file(), now_ms().to_string());
        }
        if !self.seen_file().exists() {
            self.sweep();
        }
        crashed
    }

    /// The daemon ends cleanly.
    pub fn closed(&self) {
        let _ = std::fs::remove_file(self.marker());
    }

    /// A panic of the daemon is a crash, recorded before the panic goes on.
    pub(crate) fn watch_panics(&self) {
        let incidents = self.clone();
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let what = info
                .payload()
                .downcast_ref::<&str>()
                .map(|text| (*text).to_owned())
                .or_else(|| info.payload().downcast_ref::<String>().cloned())
                .unwrap_or_default();
            let place = info
                .location()
                .map(|place| format!(" ({}:{})", place.file(), place.line()))
                .unwrap_or_default();
            incidents.record(
                IncidentKind::Crash,
                "",
                &format!("pid {}", std::process::id()),
                &format!("panique dans le daemon : {what}{place}"),
            );
            previous(info);
        }));
    }

    /// Sweeps the answers of the person, each [`SWEEP`], until the task is aborted.
    pub(crate) async fn watch(self) {
        let mut tick = tokio::time::interval(SWEEP);
        loop {
            tick.tick().await;
            let incidents = self.clone();
            let _ = tokio::task::spawn_blocking(move || incidents.sweep()).await;
        }
    }

    /// Records the answers the person gave since the last sweep that unblock the autopilot: a
    /// question a step asked, an escalation. The first sweep only notes where the decisions stand.
    pub fn sweep(&self) {
        let Ok(journal) = Journal::open(&self.journal) else {
            return;
        };
        let Some(seen) = std::fs::read_to_string(self.seen_file())
            .ok()
            .and_then(|text| text.trim().parse::<u64>().ok())
        else {
            if let Ok(stamp) = journal.pilot_stamp() {
                let _ = std::fs::write(self.seen_file(), stamp[0].to_string());
            }
            return;
        };
        let Ok(answers) = journal.inbox_settled_by_person_after(seen, SWEEP_PAGE) else {
            return;
        };
        let Some(last) = answers.last().map(|(seq, _)| *seq) else {
            return;
        };
        for (_, entry) in answers {
            let node = entry.question["node"].as_i64();
            let unblocks = match entry.kind {
                InboxKind::Question => node.is_some(),
                InboxKind::Escalation => true,
                _ => false,
            };
            if !unblocks {
                continue;
            }
            let subject = entry.question["subject"]
                .as_str()
                .map(|subject| format!("« {subject} »"))
                .or_else(|| node.map(|node| format!("nœud {node}")))
                .unwrap_or_else(|| entry.session.0.clone());
            let asked = entry.question["text"]
                .as_str()
                .or_else(|| entry.question["questions"][0]["question"].as_str())
                .unwrap_or(entry.kind.as_str());
            self.record(
                IncidentKind::Manual,
                &entry.project,
                &subject,
                &format!("la personne a répondu à la main : {asked}"),
            );
        }
        let _ = std::fs::write(self.seen_file(), last.to_string());
    }

    /// What `tmrw doctor` says: how many incidents, the last one, and how long since.
    pub fn lines(&self, lang: Lang) -> Vec<String> {
        let now = now_ms();
        let since = std::fs::read_to_string(self.since_file())
            .ok()
            .and_then(|text| text.trim().parse::<i64>().ok());
        let (count, last) = match self.journal.exists() {
            true => Journal::open(&self.journal)
                .map(|journal| {
                    (
                        journal.daemon_incident_count().unwrap_or(0),
                        journal
                            .daemon_incidents(1)
                            .ok()
                            .and_then(|mut last| last.pop()),
                    )
                })
                .unwrap_or((0, None)),
            false => (0, None),
        };
        let ago =
            |at: i64| super::format_uptime(u64::try_from((now - at).max(0) / 1000).unwrap_or(0));
        let Some(last) = last else {
            return vec![match since {
                Some(since) => lang.pick(
                    format!(
                        "aucun incident depuis {} (début du suivi), objectif {TARGET}",
                        ago(since)
                    ),
                    format!(
                        "no incident for {} (since tracking began), target 3d",
                        ago(since)
                    ),
                ),
                None => lang
                    .pick("aucun incident enregistré", "no incident recorded")
                    .to_owned(),
            }];
        };
        let what = match last.subject.as_str() {
            "" => last.message.clone(),
            subject => format!("{subject} : {}", last.message),
        };
        vec![
            lang.pick(
                format!("{count} incident(s), objectif {TARGET} sans incident"),
                format!("{count} incident(s), target 3d without one"),
            ),
            lang.pick(
                format!(
                    "dernier, il y a {} : {} — {what}",
                    ago(last.at),
                    IncidentKind::label(&last.kind)
                ),
                format!("last, {} ago: {} — {what}", ago(last.at), last.kind),
            ),
            lang.pick(
                format!("sans incident depuis {}", ago(last.at)),
                format!("without incident for {}", ago(last.at)),
            ),
        ]
    }
}

fn now_ms() -> i64 {
    jiff::Timestamp::now().as_millisecond()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_marker_left_by_the_daemon_before_is_one_crash_and_a_clean_end_none() {
        let dir = tempfile::tempdir().unwrap();
        let incidents = Incidents::at(dir.path().join("journal.db"));
        assert_eq!(incidents.opened(1), None);
        incidents.closed();
        assert_eq!(incidents.opened(2), None);
        assert!(
            incidents
                .opened(3)
                .is_some_and(|said| said.contains("pid 2"))
        );
        let journal = Journal::open(dir.path().join("journal.db")).unwrap();
        assert_eq!(journal.daemon_incident_count().unwrap(), 1);
    }

    #[test]
    fn an_item_taken_out_of_blocked_by_the_person_is_a_manual_intervention() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("p");
        let store = tmrw_work::TrackedStore::open(&root);
        let item = store
            .create_item(tmrw_work::NewItem {
                title: "Fusion".into(),
                status: Some(Status::Todo),
                ..tmrw_work::NewItem::default()
            })
            .unwrap();
        let incidents = Incidents::at(dir.path().join("journal.db"));
        incidents.status_forced(&root, &item.id, Status::Done);
        store.set_status(&item.id, Status::Blocked).unwrap();
        incidents.status_forced(&root, &item.id, Status::Todo);
        let journal = Journal::open(dir.path().join("journal.db")).unwrap();
        let read = journal.daemon_incidents(10).unwrap();
        assert_eq!(read.len(), 1);
        assert_eq!(read[0].kind, "manual");
    }
}
