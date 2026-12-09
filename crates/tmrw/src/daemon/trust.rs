//! The trust a project earns (decision D4a): a new project asks before each merge; after ten
//! deliveries a person merged in a row, the inbox offers to merge by itself, and accepting writes
//! `projects.<path>.merge: auto` in the user file. The count lives in the journal: a delivery a
//! person sent back (« Renvoyer ») or one that was cancelled starts it again, and so does an offer
//! left aside, which comes back ten deliveries later.

use std::path::{Path, PathBuf};

use serde_json::json;
use tmrw_config::{Schema, SettingsStore};
use tmrw_core::{InboxEntry, InboxKind, InboxState, SessionId};
use tmrw_store::Journal;

use super::review;

/// The deliveries merged in a row before the offer, and between a refusal and the next offer.
pub(super) const EVERY: usize = 10;
const ACCEPT: &str = "Accepter";
const DECLINE: &str = "Pas maintenant";
/// The answer that sends a delivery back to its session: it breaks the row.
pub(super) const RESEND: &str = "Renvoyer";
const AUTO: &str = "auto";

/// Whether the project at `root` merges its green deliveries by itself: `merge: auto` (what
/// accepting the offer writes), or the level « Autopilote », which stands for it.
pub(super) fn merges_alone(store: &SettingsStore, root: &Path) -> bool {
    store.project_merge(root).ok().flatten().as_deref() == Some(AUTO)
        || store.project_level(root).ok().flatten().as_deref()
            == Some(tmrw_config::Level::Autopilot.as_str())
}

pub(super) struct Trust {
    journal: PathBuf,
    user_dir: PathBuf,
}

impl Trust {
    pub(super) fn new(journal: PathBuf, user_dir: PathBuf) -> Self {
        Self { journal, user_dir }
    }

    fn store(&self, root: &Path) -> SettingsStore {
        SettingsStore::open(Schema::builtin(), root, &self.user_dir)
    }

    fn granted(&self, root: &Path) -> bool {
        merges_alone(&self.store(root), root)
    }

    /// Why a delivery of `root` waits for a person: the project did not earn the right to merge
    /// by itself yet. `None` once it did.
    pub(super) fn holds(&self, root: &Path) -> Option<&'static str> {
        (!self.granted(root)).then_some(review::HOLD_TRUST)
    }

    /// Projects that already have deliveries keep merging as they did: written once, the first
    /// time the daemon runs with this rule.
    pub(super) fn keep_existing(&self, roots: &[PathBuf]) {
        let marker = self.journal.with_file_name("merge-trust");
        if marker.exists() {
            return;
        }
        for root in roots {
            let store = self.store(root);
            if store.project_merge(root).ok().flatten().is_none() {
                let _ = store.set_project_merge(root, AUTO);
            }
        }
        let _ = std::fs::write(marker, "");
    }

    /// Files the offer to merge by itself in `root` when ten deliveries were merged in a row.
    pub(super) fn offer(&self, root: &Path) {
        if self.granted(root) {
            return;
        }
        let project = root.to_string_lossy().into_owned();
        let Ok(journal) = Journal::open(&self.journal) else {
            return;
        };
        let Ok(entries) = journal.deliveries_of(&project, 100) else {
            return;
        };
        let (merged, open) = row(&entries);
        if open || merged < EVERY {
            return;
        }
        let name = root.file_name().map_or_else(
            || project.clone(),
            |name| name.to_string_lossy().into_owned(),
        );
        let now = now_ms();
        let _ = journal.record_inbox(&InboxEntry {
            id: crate::session::uuid(),
            session: SessionId(String::new()),
            project,
            kind: InboxKind::Trust,
            question: json!({
                "name": name,
                "text": format!("{merged} livraisons de suite ont été fusionnées sans retouche."),
                "options": [ACCEPT, DECLINE],
            }),
            recommendation: Some(json!(ACCEPT)),
            reversible: true,
            due_at: None,
            state: InboxState::Pending,
            answer: None,
            settled_by: None,
            created_at: now,
            updated_at: now,
        });
    }

    /// Takes the answers to the offers: accepting writes the setting of the project.
    pub(super) fn settle(&self) {
        let Ok(journal) = Journal::open(&self.journal) else {
            return;
        };
        for entry in journal
            .inbox_settled_of(InboxKind::Trust, 50)
            .unwrap_or_default()
        {
            let accepted = entry
                .answer
                .as_ref()
                .and_then(|answer| answer["choice"].as_str())
                .is_none_or(|choice| choice == ACCEPT);
            let root = Path::new(&entry.project);
            if accepted && self.store(root).set_project_merge(root, AUTO).is_err() {
                continue;
            }
            let _ = journal.record_inbox(&InboxEntry {
                state: InboxState::Applied,
                updated_at: now_ms(),
                ..entry
            });
        }
    }

    /// A delivery of `root` was merged then reverted: the row starts again.
    pub(super) fn cancelled(&self, root: &Path, session: &str) {
        let now = now_ms();
        let _ = Journal::open(&self.journal).and_then(|journal| {
            journal.record_inbox(&InboxEntry {
                id: crate::session::uuid(),
                session: SessionId(session.to_owned()),
                project: root.to_string_lossy().into_owned(),
                kind: InboxKind::Merge,
                question: json!({ "notice": "delivery reverted" }),
                recommendation: None,
                reversible: true,
                due_at: None,
                state: InboxState::Cancelled,
                answer: None,
                settled_by: None,
                created_at: now,
                updated_at: now,
            })
        });
    }
}

/// The deliveries merged in a row, most recent entry first, since the last offer or the last
/// delivery that broke the row; and whether an offer is still open (asked, or answered and not
/// yet taken).
fn row(entries: &[InboxEntry]) -> (usize, bool) {
    let mut merged = 0;
    for entry in entries {
        match (entry.kind, entry.state) {
            (InboxKind::Trust, state) => {
                return (
                    merged,
                    matches!(state, InboxState::Pending | InboxState::Settled),
                );
            }
            (_, InboxState::Pending) => {}
            (_, InboxState::Cancelled) => break,
            (_, _) => {
                let sent_back = entry
                    .answer
                    .as_ref()
                    .is_some_and(|answer| answer["choice"].as_str() == Some(RESEND));
                if sent_back {
                    break;
                }
                merged += 1;
            }
        }
    }
    (merged, false)
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(kind: InboxKind, state: InboxState, choice: Option<&str>) -> InboxEntry {
        InboxEntry {
            id: crate::session::uuid(),
            session: SessionId(String::new()),
            project: "/p".into(),
            kind,
            question: json!({}),
            recommendation: None,
            reversible: true,
            due_at: None,
            state,
            answer: choice.map(|choice| json!({ "choice": choice })),
            settled_by: None,
            created_at: 0,
            updated_at: 0,
        }
    }

    fn merged() -> InboxEntry {
        entry(InboxKind::Merge, InboxState::Applied, None)
    }

    #[test]
    fn the_row_counts_the_merged_deliveries_since_the_last_break() {
        let mut entries = vec![merged(), merged(), merged()];
        entries.push(entry(InboxKind::Merge, InboxState::Settled, Some(RESEND)));
        entries.push(merged());
        assert_eq!(row(&entries), (3, false));
        let mut entries = vec![
            merged(),
            entry(InboxKind::Merge, InboxState::Cancelled, None),
        ];
        entries.push(merged());
        assert_eq!(row(&entries), (1, false));
    }

    #[test]
    fn an_offer_left_aside_starts_the_count_again_and_an_open_one_is_not_repeated() {
        let declined = entry(InboxKind::Trust, InboxState::Applied, Some(DECLINE));
        let entries = vec![merged(), merged(), declined, merged()];
        assert_eq!(row(&entries), (2, false));
        let open = entry(InboxKind::Trust, InboxState::Pending, None);
        assert_eq!(row(&[merged(), open]), (1, true));
    }

    #[test]
    fn ten_deliveries_in_a_row_offer_to_merge_alone_and_accepting_writes_the_project() {
        let dir = tempfile::tempdir().unwrap();
        let journal = dir.path().join("journal.db");
        let user = dir.path().join("config");
        std::fs::create_dir_all(&user).unwrap();
        let root = dir.path().join("p");
        std::fs::create_dir_all(&root).unwrap();
        let trust = Trust::new(journal.clone(), user.clone());
        assert_eq!(trust.holds(&root), Some(review::HOLD_TRUST));
        let project = root.to_string_lossy().into_owned();
        let db = Journal::open(&journal).unwrap();
        for _ in 0..EVERY {
            let mut delivery = merged();
            delivery.project = project.clone();
            db.record_inbox(&delivery).unwrap();
        }
        trust.offer(&root);
        trust.offer(&root);
        let offers = db
            .inbox_pending(0, 10)
            .unwrap()
            .entries
            .into_iter()
            .filter(|entry| entry.kind == InboxKind::Trust)
            .collect::<Vec<_>>();
        assert_eq!(offers.len(), 1);
        let mut answered = offers[0].clone();
        answered.state = InboxState::Settled;
        answered.answer = Some(json!({ "choice": ACCEPT }));
        db.record_inbox(&answered).unwrap();
        trust.settle();
        assert_eq!(trust.holds(&root), None);
        assert!(
            db.inbox_settled_of(InboxKind::Trust, 10)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn projects_with_deliveries_keep_merging_by_themselves_once() {
        let dir = tempfile::tempdir().unwrap();
        let user = dir.path().join("config");
        std::fs::create_dir_all(&user).unwrap();
        let old = dir.path().join("old");
        let new = dir.path().join("new");
        let trust = Trust::new(dir.path().join("journal.db"), user);
        trust.keep_existing(std::slice::from_ref(&old));
        assert_eq!(trust.holds(&old), None);
        assert_eq!(trust.holds(&new), Some(review::HOLD_TRUST));
        trust.keep_existing(std::slice::from_ref(&new));
        assert_eq!(trust.holds(&new), Some(review::HOLD_TRUST));
    }
}
