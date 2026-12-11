//! The Journal page of the web: the history of the sessions by day (`GET /api/history`), and the
//! review of a period against the one before (`GET /api/bilan?period=`), read from the journal and
//! from the state of the page.

use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use tmrw_store::{Journal, ObservedTicket, SessionSpan};
use tmrw_web_types::{
    Bilan, BilanItem, BilanPeriod, BilanProject, Delivered, History, HistoryDay, HistoryItem,
    JournalHit, Session, SessionState, Stuck, StuckKind,
};

/// The most sessions read per project.
const PER_PROJECT: usize = 200;
/// The most transitions of tickets read for a review.
const TRANSITIONS: usize = 1000;
const DAY: i64 = 24 * 3600;
/// The sessions found in the conversations per page of a search.
const HITS: usize = 20;
/// The characters an extract keeps before the words found, and after.
const BEFORE: usize = 50;
const AFTER: usize = 150;
/// How long a review computed stays good while no session ends.
const REVIEW_KEPT: Duration = Duration::from_secs(30);

/// What the history keeps: the words searched, a state, a project.
#[derive(Default)]
pub(super) struct Filter {
    pub(super) q: String,
    pub(super) state: Option<SessionState>,
    pub(super) repo: Option<String>,
    /// `tmrw`, or the key of another tool (`claude-code`, `opencode`).
    pub(super) source: Option<String>,
    /// The sessions found in the conversations already shown, skipped.
    pub(super) hits_from: usize,
}

/// The reviews computed lately, by period and scope: the page asks again on each visit. A review
/// is kept `REVIEW_KEPT` at most, and until a session ends.
#[derive(Default)]
pub(super) struct Reviews(Mutex<Vec<Kept>>);

struct Kept {
    period: BilanPeriod,
    project: Option<String>,
    agent_time: bool,
    ends: Ends,
    at: Instant,
    bilan: Bilan,
}

/// What tells that a session ended: how many rows ended, and the last end.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Ends(usize, i64);

impl Ends {
    pub(super) fn of<'a>(rows: impl Iterator<Item = &'a Session>) -> Self {
        rows.filter_map(|row| row.ended_at)
            .fold(Self(0, 0), |Self(count, last), at| {
                Self(count + 1, last.max(at))
            })
    }
}

impl Reviews {
    /// The review of `period` over `project` kept since no session ended, else the one `compute`
    /// gives, kept.
    pub(super) fn get(
        &self,
        (period, project, agent_time): (BilanPeriod, Option<&str>, bool),
        ends: Ends,
        compute: impl FnOnce() -> Option<Bilan>,
    ) -> Option<Bilan> {
        let same = |kept: &Kept| {
            kept.period == period
                && kept.project.as_deref() == project
                && kept.agent_time == agent_time
        };
        {
            let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            kept.retain(|kept| kept.ends == ends && kept.at.elapsed() < REVIEW_KEPT);
            if let Some(kept) = kept.iter().find(|kept| same(kept)) {
                return Some(kept.bilan.clone());
            }
        }
        let bilan = compute()?;
        let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        kept.retain(|kept| !same(kept));
        kept.push(Kept {
            period,
            project: project.map(str::to_owned),
            agent_time,
            ends,
            at: Instant::now(),
            bilan: bilan.clone(),
        });
        Some(bilan)
    }
}

/// The journal of the daemon and the sessions of its page.
pub(super) struct JournalPage<'a> {
    journal: &'a Journal,
    projects: &'a [String],
    rows: &'a [Session],
    /// The sessions of other tools, read-only, listed beside those of the journal.
    external: Vec<HistoryItem>,
    /// The items of the tracked backlogs moved to done, by the pilot or by hand, which the tickets
    /// do not hold.
    pilot: Vec<Delivered>,
    /// The projects a review is narrowed to; every project when `None`.
    within: Option<Vec<String>>,
    /// Whether a review reads the time of the sessions: when each session of the period began and
    /// ended.
    agent_time: bool,
}

impl<'a> JournalPage<'a> {
    pub(super) fn new(journal: &'a Journal, projects: &'a [String], rows: &'a [Session]) -> Self {
        Self {
            journal,
            projects,
            rows,
            external: Vec::new(),
            pilot: Vec::new(),
            within: None,
            agent_time: true,
        }
    }

    /// The page whose review leaves the time of the agent at zero, for a count that must come fast.
    pub(super) fn without_agent_time(mut self) -> Self {
        self.agent_time = false;
        self
    }

    /// The page whose review counts only the projects at `folders`.
    pub(super) fn within(mut self, folders: Vec<String>) -> Self {
        self.within = Some(folders);
        self
    }

    /// Whether the review counts the project at `folder`.
    fn counts(&self, folder: &str) -> bool {
        self.within
            .as_ref()
            .is_none_or(|folders| folders.iter().any(|f| f == folder))
    }

    /// The page with the items of the tracked backlogs moved to done, `delivered`.
    pub(super) fn with_deliveries(mut self, delivered: Vec<Delivered>) -> Self {
        self.pilot = delivered;
        self
    }

    /// The page with the sessions of other tools of `sessions`.
    pub(super) fn with_external(mut self, sessions: Vec<crate::external::ExternalSession>) -> Self {
        self.external = sessions
            .into_iter()
            .map(|session| HistoryItem {
                id: session.key(),
                title: session.title,
                state: SessionState::Done,
                result: session.last_prompt,
                project: session.project.unwrap_or(session.cwd),
                cost_cents: 0,
                estimate_cents: None,
                secs: 0,
                at: session.updated_ms / 1000,
                source: Some(session.tool.label().to_owned()),
            })
            .collect();
        self
    }

    /// The sessions of the projects that ended in the journal, newest first.
    fn items(&self) -> Vec<HistoryItem> {
        let mut items = Vec::new();
        for project in self.projects.iter().filter(|p| self.counts(p)) {
            let Ok(sessions) = self.journal.recent_sessions(project, PER_PROJECT) else {
                continue;
            };
            for summary in sessions {
                let ids = [summary.id.clone()];
                let cost = self
                    .journal
                    .sessions_cost(&ids)
                    .map_or(0, |cost| cost.cost_micro_usd / 10_000);
                let first = self
                    .journal
                    .prompt_times(&summary.id)
                    .ok()
                    .and_then(|times| times.first().copied())
                    .unwrap_or(summary.last_message_ms);
                let state = self
                    .rows
                    .iter()
                    .find(|row| row.id == summary.id)
                    .map_or(SessionState::Done, |row| row.state);
                let estimate = self.estimate_cents(&summary.id);
                items.push(HistoryItem {
                    title: summary.title(),
                    id: summary.id,
                    state,
                    result: summary.pr.map(|pr| format!("PR #{pr}")).unwrap_or_default(),
                    project: project.clone(),
                    cost_cents: cost,
                    estimate_cents: estimate,
                    secs: u32::try_from((summary.last_message_ms - first).max(0) / 1000)
                        .unwrap_or(u32::MAX),
                    at: summary.last_message_ms / 1000,
                    source: None,
                });
            }
        }
        items.sort_by_key(|item| std::cmp::Reverse(item.at));
        items
    }

    /// The estimate journaled before the launch of the plan of `session`, the last one, in cents.
    fn estimate_cents(&self, session: &str) -> Option<u64> {
        let decisions = self.journal.route_decisions(session).ok()?;
        let total = decisions
            .iter()
            .rev()
            .find(|(_, decision)| decision.calculation["estimate"] == true)?
            .1
            .calculation["total_usd"]
            .as_f64()?;
        Some((total * 100.0).round().max(0.0) as u64)
    }

    /// The sessions that match `filter`, by day, the newest first.
    pub(super) fn history(&self, filter: &Filter) -> History {
        let needle = filter.q.to_lowercase();
        let mut days: BTreeMap<i64, Vec<HistoryItem>> = BTreeMap::new();
        let mut items = self.items();
        let hits = self.hits(filter, &items);
        items.extend(self.external.iter().cloned());
        items.sort_by_key(|item| std::cmp::Reverse(item.at));
        for item in items {
            let source = match &item.source {
                None => "tmrw",
                Some(_) => item.id.split(':').next().unwrap_or_default(),
            };
            let kept = filter.state.is_none_or(|state| item.state == state)
                && filter
                    .source
                    .as_deref()
                    .is_none_or(|wanted| wanted == source)
                && filter
                    .repo
                    .as_ref()
                    .is_none_or(|repo| item.project == *repo)
                && (needle.is_empty()
                    || format!("{} {}", item.title, item.result)
                        .to_lowercase()
                        .contains(&needle));
            if kept {
                days.entry(midnight(item.at)).or_default().push(item);
            }
        }
        History {
            hits,
            days: days
                .into_iter()
                .rev()
                .map(|(day, items)| HistoryDay { day, items })
                .collect(),
        }
    }

    /// The sessions whose prompts or replies hold the words of `filter`, past two characters, with
    /// an extract around them; `items` gives them their titles.
    fn hits(&self, filter: &Filter, items: &[HistoryItem]) -> Vec<JournalHit> {
        let term = filter.q.trim();
        if term.chars().count() <= 2 || filter.source.as_deref().is_some_and(|s| s != "tmrw") {
            return Vec::new();
        }
        let cwds: Vec<String> = self
            .projects
            .iter()
            .filter(|project| filter.repo.as_ref().is_none_or(|repo| *project == repo))
            .cloned()
            .collect();
        let titles: BTreeMap<&str, &str> = items
            .iter()
            .map(|item| (item.id.as_str(), item.title.as_str()))
            .collect();
        let found = self
            .journal
            .search_messages(&cwds, term, filter.hits_from, HITS)
            .unwrap_or_default();
        found
            .into_iter()
            .map(|hit| JournalHit {
                kind: if hit.reply { "reply" } else { "prompt" }.to_owned(),
                title: titles
                    .get(hit.session_id.as_str())
                    .map(|title| (*title).to_owned())
                    .unwrap_or_default(),
                session: hit.session_id,
                turn: hit.turn,
                at: hit.at_ms / 1000,
                text: excerpt(&hit.text, term),
            })
            .collect()
    }

    /// The review of `period` up to `now` (the day since midnight, the week since Monday), compared
    /// with the period of the same length before it.
    pub(super) fn bilan(&self, period: BilanPeriod, now: i64) -> Bilan {
        let from = match period {
            BilanPeriod::Day => midnight(now),
            BilanPeriod::Week => monday(now),
            BilanPeriod::Month => now - 30 * DAY,
        };
        let before = from - (now - from);
        // What « delivered » counts, here only (the home reads it from the review): the items of the
        // tracked backlogs moved to done, and the tickets of the other sources that became
        // delivered. A line of a backlog file that is also an item counts once, as the item.
        let delivered: Vec<ObservedTicket> = self
            .delivered(before)
            .into_iter()
            .filter(|row| !self.pilot.iter().any(|item| item.title == row.ticket.title))
            .filter(|row| {
                self.within.as_ref().is_none_or(|folders| {
                    folders
                        .iter()
                        .any(|folder| row.ticket.source.contains(folder.as_str()))
                })
            })
            .collect();
        let pilot: Vec<&Delivered> = self
            .pilot
            .iter()
            .filter(|item| self.counts(&item.project))
            .collect();
        let rows: Vec<&Session> = self
            .rows
            .iter()
            .filter(|row| self.counts(&row.project))
            .collect();
        let shipped_in = |start: i64, end: i64| {
            (delivered
                .iter()
                .filter(|row| (start * 1000..end * 1000).contains(&row.observed_at))
                .count()
                + pilot
                    .iter()
                    .filter(|item| (start..end).contains(&item.at))
                    .count()) as u32
        };
        let spans = if self.agent_time {
            self.spans(before)
        } else {
            Vec::new()
        };
        // The time of each session inside the period only: one that began weeks ago and ended in
        // it counts its part, never its whole span.
        let agent_secs = |start: i64, end: i64| {
            spans
                .iter()
                .map(|span| {
                    let (begun, at) = (span.first_ms / 1000, span.last_ms / 1000);
                    u64::try_from((at.min(end) - begun.max(start)).max(0)).unwrap_or(0)
                })
                .sum()
        };
        let failed: Vec<&Session> = rows
            .iter()
            .copied()
            .filter(|row| row.state == SessionState::Failed)
            .filter(|row| row.ended_at.unwrap_or(row.started_at) >= from)
            .collect();
        let projects = self
            .projects
            .iter()
            .filter(|project| self.counts(project))
            .map(|project| BilanProject {
                project: project.clone(),
                ok: (delivered
                    .iter()
                    .filter(|row| row.observed_at >= from * 1000)
                    .filter(|row| row.ticket.source.contains(project.as_str()))
                    .count()
                    + pilot
                        .iter()
                        .filter(|item| item.at >= from && item.project == *project)
                        .count()) as u32,
                bad: failed.iter().filter(|row| row.project == *project).count() as u32,
                open: rows
                    .iter()
                    .filter(|row| row.project == *project)
                    .filter(|row| {
                        matches!(row.state, SessionState::Working | SessionState::Waiting)
                    })
                    .count() as u32,
                note: String::new(),
            })
            .collect();
        let stuck_of = |kind, row: &Session| {
            let (project, item) = row
                .ticket
                .as_deref()
                .and_then(super::pilot::tracked_item)
                .map(|(root, id)| (root.to_owned(), id.to_owned()))
                .unzip();
            Stuck {
                kind,
                title: row.title.clone(),
                detail: row.status.clone(),
                item,
                project,
            }
        };
        let stuck = failed
            .iter()
            .map(|row| stuck_of(StuckKind::Failed, row))
            .chain(
                rows.iter()
                    .filter(|row| row.state == SessionState::Waiting)
                    .map(|row| stuck_of(StuckKind::Waiting, row)),
            )
            .collect();
        let mut shipped: Vec<BilanItem> = delivered
            .iter()
            .filter(|row| row.observed_at >= from * 1000)
            .map(|row| BilanItem {
                title: row.ticket.title.clone(),
                detail: row.ticket.reference.clone(),
                at: row.observed_at / 1000,
                item: None,
                project: None,
            })
            .chain(
                pilot
                    .iter()
                    .filter(|item| item.at >= from)
                    .map(|item| BilanItem {
                        title: item.title.clone(),
                        detail: item.id.clone(),
                        at: item.at,
                        item: Some(item.id.clone()),
                        project: Some(item.project.clone()),
                    }),
            )
            .collect();
        shipped.sort_by_key(|item| std::cmp::Reverse(item.at));
        Bilan {
            period,
            from,
            to: now,
            shipped: shipped_in(from, now + 1),
            shipped_prev: shipped_in(before, from),
            agent_secs: agent_secs(from, now + 1),
            agent_secs_prev: agent_secs(before, from),
            human_secs: 0,
            human_secs_prev: 0,
            capacity_pct: 0,
            capacity_pct_prev: 0,
            fixed: 0,
            failures: failed.len() as u32,
            projects,
            delivered: shipped,
            stuck,
            drift: None,
        }
    }

    /// When the sessions of the projects counted ran, those still running at `since` (seconds) or
    /// after.
    fn spans(&self, since: i64) -> Vec<SessionSpan> {
        self.projects
            .iter()
            .filter(|project| self.counts(project))
            .filter_map(|project| self.journal.session_spans(project, since * 1000).ok())
            .flatten()
            .collect()
    }

    /// The tickets that became delivered since `since` (seconds), oldest first, once each: a
    /// ticket first seen already delivered (a backlog read for the first time, a copy of it in a
    /// worktree) was not delivered then.
    fn delivered(&self, since: i64) -> Vec<ObservedTicket> {
        let mut seen = std::collections::BTreeSet::new();
        let mut found = Vec::new();
        let mut after = 0;
        while let Ok(page) = self
            .journal
            .ticket_transitions(since * 1000, after, TRANSITIONS)
        {
            let Some(end) = page.last().map(|row| row.seq) else {
                break;
            };
            after = end;
            found.extend(page.into_iter().filter(|row| {
                row.ticket.state == "delivered"
                    && row
                        .previous_state
                        .as_deref()
                        .is_some_and(|before| before != "delivered")
                    && seen.insert((row.ticket.reference.clone(), row.ticket.title.clone()))
            }));
            if found.len() >= TRANSITIONS {
                break;
            }
        }
        found
    }
}

/// The part of `text` around the first place it holds `term` (case ignored), on one line.
fn excerpt(text: &str, term: &str) -> String {
    let needle: Vec<char> = term.chars().flat_map(char::to_lowercase).collect();
    let (mut folded, mut origin) = (Vec::new(), Vec::new());
    for (at, c) in text.char_indices() {
        for lower in c.to_lowercase() {
            folded.push(lower);
            origin.push(at);
        }
    }
    let found = folded
        .windows(needle.len().max(1))
        .position(|window| window == needle.as_slice())
        .map_or(0, |at| origin[at]);
    let start = text[..found]
        .char_indices()
        .rev()
        .nth(BEFORE - 1)
        .map_or(0, |(at, _)| at);
    let end = text[found..]
        .char_indices()
        .nth(AFTER)
        .map_or(text.len(), |(at, _)| found + at);
    let line = text[start..end]
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    format!(
        "{}{line}{}",
        if start > 0 { "…" } else { "" },
        if end < text.len() { "…" } else { "" }
    )
}

/// The local midnight of the day of `at` (seconds).
fn midnight(at: i64) -> i64 {
    jiff::Timestamp::from_second(at)
        .ok()
        .and_then(|stamp| {
            stamp
                .to_zoned_datetime(jiff::tz::TimeZone::system())
                .start_of_day()
                .ok()
        })
        .map_or(at - at.rem_euclid(DAY), |day| day.timestamp().as_second())
}

/// The local midnight of the Monday of the week of `at` (seconds).
fn monday(at: i64) -> i64 {
    jiff::Timestamp::from_second(at)
        .ok()
        .and_then(|stamp| {
            let day = stamp.to_zoned_datetime(jiff::tz::TimeZone::system());
            let back = i64::from(day.weekday().to_monday_zero_offset());
            day.start_of_day()
                .ok()?
                .checked_sub(jiff::Span::new().days(back))
                .ok()
        })
        .map_or(at - 7 * DAY, |day| day.timestamp().as_second())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sessions_of_other_tools_are_listed_with_their_label_and_filtered_by_source() {
        let dir = tempfile::tempdir().unwrap();
        let journal = Journal::open(dir.path().join("journal.db")).unwrap();
        let projects = ["/p".to_owned()];
        let external = crate::external::ExternalSession {
            tool: crate::external::Tool::ClaudeCode,
            id: "cc-1".to_owned(),
            title: "Login fix".to_owned(),
            cwd: "/p/api".to_owned(),
            project: Some("/p".to_owned()),
            updated_ms: jiff::Timestamp::now().as_millisecond(),
            messages: 3,
            last_prompt: "fix the login".to_owned(),
        };
        let page = JournalPage::new(&journal, &projects, &[]).with_external(vec![external]);

        let all = page.history(&Filter::default());
        let item = &all.days[0].items[0];
        assert_eq!(item.id, "claude-code:cc-1");
        assert_eq!(item.source.as_deref(), Some("Claude Code"));
        assert_eq!(item.project, "/p");
        let only = |source: &str| {
            page.history(&Filter {
                source: Some(source.to_owned()),
                ..Filter::default()
            })
            .days
            .len()
        };
        assert_eq!(only("claude-code"), 1);
        assert_eq!(only("opencode"), 0);
        assert_eq!(only("tmrw"), 0);
    }

    #[test]
    fn the_history_lists_a_project_session_and_the_review_counts_its_failure() {
        let dir = tempfile::tempdir().unwrap();
        let journal = Journal::open(dir.path().join("journal.db")).unwrap();
        journal.open_session("s1", "/p").unwrap();
        journal
            .append(
                "s1",
                &tmrw_provider::SharedMessage::new(&tmrw_provider::Message {
                    role: tmrw_provider::Role::User,
                    content: vec![tmrw_provider::ContentBlock::text("Répare le banc")],
                }),
            )
            .unwrap();
        let projects = ["/p".to_owned()];
        let mut failed = Session {
            id: "s2".to_owned(),
            title: "Banc".to_owned(),
            project: "/p".to_owned(),
            branch: "main".to_owned(),
            state: SessionState::Failed,
            status: "2 tests rouges".to_owned(),
            account: String::new(),
            started_at: 0,
            ended_at: None,
            objective: None,
            ticket: None,
            segments: Vec::new(),
            host: None,
            progress: None,
            resumes_at: None,
            running: Vec::new(),
            doing: None,
        };
        let now = jiff::Timestamp::now().as_second();
        failed.ended_at = Some(now - 60);
        let rows = [failed];
        let page = JournalPage::new(&journal, &projects, &rows);

        let history = page.history(&Filter::default());
        assert_eq!(history.days.len(), 1);
        assert_eq!(history.days[0].items[0].title, "Répare le banc");
        assert_eq!(history.days[0].items[0].state, SessionState::Done);
        let none = page.history(&Filter {
            q: "absent".to_owned(),
            ..Filter::default()
        });
        assert!(none.days.is_empty());

        let bilan = page.bilan(BilanPeriod::Week, now);
        assert_eq!(bilan.failures, 1);
        assert_eq!(bilan.projects[0].bad, 1);
        assert_eq!(bilan.stuck[0].kind, StuckKind::Failed);
    }
}
