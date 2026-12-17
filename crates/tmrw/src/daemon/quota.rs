//! The managed quota (decision « Charge cognitive et usage intensif », Quota géré): past 85 % of
//! the 5 h or 7 d window of an account, the sessions on it wrap up (the core tells the model);
//! once a wrapped-up session is idle, it goes on on another account of its provider that has room,
//! else it waits in the « after the reopening » queue with the account and the hour its window
//! reopens. The pilot takes the same way: its next item starts on an account with room, or waits
//! for the reopening. The queue is kept in a file, so that a daemon started again takes it back.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use tmrw_core::SPENT_AT;
use tmrw_provider::{AccountRegistry, Method};

use super::jobs::{Card, JobState, Jobs, Kind};

/// The share of a window past which the sessions of the account wrap up.
pub(crate) const SOON: f64 = 0.85;
/// The provider whose subscription windows the daemon follows.
const PROVIDER: &str = tmrw_provider::ANTHROPIC;
/// How often the daemon looks at the windows and the queue.
const EVERY: Duration = Duration::from_secs(30);
/// What a session moved to another account is told.
pub(super) const MOVED: &str = "The usage window of the previous account was nearly full: the session goes on on another account. Go on from where the work stands.";

/// What a session is told when its window reopens.
pub(super) const REOPENED: &str = "The usage window reopened. Go on from where the work stands.";
/// When a full window whose reset the provider did not say is looked at again.
const UNKNOWN_RESET: u64 = 3600;

/// The name of the queue file, in the data folder of tmrw.
pub(crate) const FILE: &str = "quota-queue.json";

/// One account as its last quota says: how full its fullest window is, and when the windows past
/// the wrap-up reopen (Unix seconds).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Room {
    pub provider: String,
    pub name: String,
    pub default: bool,
    /// Dedicated to the Autopilot (`tmrw auth autopilot`): no share of it is kept for a person.
    pub autopilot: bool,
    pub fullest: f64,
    pub five_hour: f64,
    pub seven_day: f64,
    /// When the 7-day window resets, if it says.
    pub seven_day_reset: Option<u64>,
    pub reopens: Option<u64>,
}

impl Room {
    fn has_room(&self) -> bool {
        self.fullest < SOON
    }

    /// The 7-day window is past the mark without being spent, the 5 h one has room: the pilot
    /// slows down instead of waiting for the reset.
    fn slows(&self) -> bool {
        self.seven_day >= SOON && self.seven_day < SPENT_AT && self.five_hour < SOON
    }

    fn id(&self) -> String {
        format!("{}/{}", self.provider, self.name)
    }
}

/// The subscription accounts of the registry at `path`, each with its room at `now`: a window
/// whose reset has passed is empty again, whatever the last quota said.
pub(super) fn rooms(path: &Path, now: u64) -> Vec<Room> {
    let Ok(registry) = AccountRegistry::new(path).load() else {
        return Vec::new();
    };
    registry
        .accounts
        .iter()
        .filter(|account| account.method == Method::Oauth && !account.is_revoked())
        .map(|account| {
            let open = |window: Option<&tmrw_provider::Window>| {
                window
                    .filter(|window| window.reset.is_none_or(|reset| reset > now))
                    .cloned()
            };
            let five_hour = account
                .quota
                .as_ref()
                .and_then(|quota| open(quota.five_hour.as_ref()));
            let seven_day = account
                .quota
                .as_ref()
                .and_then(|quota| open(quota.seven_day.as_ref()));
            let windows: Vec<&tmrw_provider::Window> =
                five_hour.iter().chain(seven_day.iter()).collect();
            Room {
                provider: account.provider.clone(),
                name: account.name.clone(),
                default: registry.default.get(&account.provider) == Some(&account.name),
                autopilot: registry.is_autopilot(&account.provider, &account.name),
                fullest: windows
                    .iter()
                    .map(|window| window.utilization)
                    .fold(0.0, f64::max),
                five_hour: five_hour.as_ref().map_or(0.0, |window| window.utilization),
                seven_day: seven_day.as_ref().map_or(0.0, |window| window.utilization),
                seven_day_reset: seven_day.as_ref().and_then(|window| window.reset),
                reopens: windows
                    .iter()
                    .filter(|window| window.utilization >= SOON)
                    .filter_map(|window| window.reset)
                    .max(),
            }
        })
        .collect()
}

/// How full the window of the person is: the fullest of the default accounts a person uses,
/// those dedicated to the Autopilot left out (the pilot keeps no share of them for anyone).
pub(super) fn person_fullest(rooms: &[Room]) -> f64 {
    rooms
        .iter()
        .filter(|room| room.default && !room.autopilot)
        .map(|room| room.fullest)
        .fold(0.0, f64::max)
}

/// What waits for the reopening of a window: a session, or the pilot (no session).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Waiting {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// `provider/name` of the full account.
    pub account: String,
    /// When its window reopens (Unix seconds).
    pub reopens: u64,
}

/// What the file keeps.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct Kept {
    /// The sessions seen working on a full account: they wrap up, and move once idle.
    #[serde(default)]
    winding: BTreeSet<String>,
    #[serde(default)]
    queue: Vec<Waiting>,
}

/// A session as the steward sees it.
#[derive(Debug, Clone)]
pub(super) struct Seen {
    pub id: String,
    /// The account named by `--account`, the default one without.
    pub account: Option<String>,
    pub state: JobState,
    /// A screen is attached to it: the person is offered the switch there (Meta+S), the
    /// steward does not move it.
    pub watched: bool,
}

impl Seen {
    /// The background sessions of `cards`, `watched` those a screen is attached to.
    pub(super) fn of(cards: &[Card], watched: &BTreeSet<String>) -> Vec<Self> {
        cards
            .iter()
            .filter(|card| card.kind == Kind::Background)
            .map(|card| Self {
                id: card.id.clone(),
                account: account_flag(&card.args),
                state: card.state,
                watched: watched.contains(&card.id),
            })
            .collect()
    }
}

/// The value of `--account` in the options of a worker.
pub(super) fn account_flag(args: &[String]) -> Option<String> {
    let mut last = None;
    let mut options = args.iter();
    while let Some(arg) = options.next() {
        if let Some(value) = arg.strip_prefix("--account=") {
            last = Some(value.to_owned());
        } else if arg == "--account" {
            last = options.next().cloned();
        }
    }
    last
}

/// What the daemon does for the windows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Step {
    /// The session goes on on the account `to` (its name).
    Move { session: String, to: String },
    /// The session waits for the reopening of its window.
    Hold { session: String, reopens: u64 },
    /// The window of the session reopened: it goes on (`--resume` if its worker is gone).
    Resume { session: String },
}

/// The queue « after the reopening » and the sessions that wind up, kept in a file.
pub(crate) struct Steward {
    file: PathBuf,
    kept: Mutex<Kept>,
}

impl Steward {
    /// The steward of the queue kept at `file`.
    pub(crate) fn open(file: PathBuf) -> Self {
        let kept = std::fs::read_to_string(&file)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        Self {
            file,
            kept: Mutex::new(kept),
        }
    }

    fn save(&self, kept: &Kept) {
        if let Ok(text) = serde_json::to_string_pretty(kept) {
            let temporary = self.file.with_extension("json.tmp");
            if std::fs::write(&temporary, text).is_ok() {
                let _ = std::fs::rename(&temporary, &self.file);
            }
        }
    }

    /// What waits, the first to reopen first.
    pub(crate) fn queue(&self) -> Vec<Waiting> {
        let mut queue = self
            .kept
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .queue
            .clone();
        queue.sort_by_key(|waiting| waiting.reopens);
        queue
    }

    /// Looks at the sessions against the windows of the accounts at `now`: a session seen working
    /// on a full account winds up; once idle, it moves to the least full account of its provider
    /// that has room, else it waits for the reopening of its window.
    pub(super) fn look(&self, sessions: &[Seen], rooms: &[Room], now: u64) -> Vec<Step> {
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        let before = kept.clone();
        let mut steps = Vec::new();
        let (due, waiting): (Vec<Waiting>, Vec<Waiting>) = std::mem::take(&mut kept.queue)
            .into_iter()
            .partition(|waiting| waiting.reopens <= now);
        kept.queue = waiting;
        steps.extend(
            due.into_iter()
                .filter_map(|waiting| waiting.session)
                .map(|session| Step::Resume { session }),
        );
        for session in sessions {
            let room = rooms.iter().find(|room| match &session.account {
                Some(name) => room.name == *name,
                None => room.provider == PROVIDER && room.default,
            });
            let Some(room) = room.filter(|room| !room.has_room()) else {
                kept.winding.remove(&session.id);
                continue;
            };
            match session.state {
                JobState::Starting | JobState::Working => {
                    kept.winding.insert(session.id.clone());
                }
                // Watched: the attached screen offers the switch; moved once nobody watches.
                JobState::Idle if session.watched => {}
                JobState::Idle if kept.winding.remove(&session.id) => {
                    match other(rooms, &room.provider) {
                        Some(to) => steps.push(Step::Move {
                            session: session.id.clone(),
                            to: to.name.clone(),
                        }),
                        None => {
                            let reopens = room.reopens.unwrap_or(now + UNKNOWN_RESET);
                            kept.queue.push(Waiting {
                                session: Some(session.id.clone()),
                                account: room.id(),
                                reopens,
                            });
                            steps.push(Step::Hold {
                                session: session.id.clone(),
                                reopens,
                            });
                        }
                    }
                }
                _ => {}
            }
        }
        if *kept != before {
            self.save(&kept);
        }
        steps
    }

    /// The account the pilot starts its next item on, or why it does not start at the pace it
    /// has: see [`PilotAccount`].
    pub(super) fn pick(&self, rooms: &[Room], now: u64) -> PilotAccount {
        let Some(default) = rooms
            .iter()
            .find(|room| room.provider == PROVIDER && room.default)
        else {
            return PilotAccount::Default;
        };
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        let free_pilot = |kept: &mut Kept| {
            let before = kept.queue.len();
            kept.queue.retain(|waiting| waiting.session.is_some());
            if kept.queue.len() != before {
                self.save(kept);
            }
        };
        if default.has_room() {
            // The window reopened: the pilot goes on.
            free_pilot(&mut kept);
            return PilotAccount::Default;
        }
        if let Some(to) = other(rooms, PROVIDER) {
            return PilotAccount::Other(to.name.clone());
        }
        if default.slows() {
            free_pilot(&mut kept);
            return PilotAccount::Slow {
                used: default.seven_day,
                reset: default.seven_day_reset.unwrap_or(now + UNKNOWN_RESET),
            };
        }
        let reopens = default.reopens.unwrap_or(now + UNKNOWN_RESET);
        if !kept.queue.iter().any(|waiting| waiting.session.is_none()) {
            kept.queue.push(Waiting {
                session: None,
                account: default.id(),
                reopens,
            });
            self.save(&kept);
        }
        PilotAccount::Wait(reopens)
    }
}

/// Where the pilot starts its next item.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum PilotAccount {
    /// The default account, which has room.
    Default,
    /// Another account of the provider with room.
    Other(String),
    /// The 7-day window of the default account is past the mark, not spent: one step at a time,
    /// its use (0..1) and the reset (Unix seconds).
    Slow { used: f64, reset: u64 },
    /// No room: the hour the window reopens, the pilot waiting in the queue until then.
    Wait(u64),
}

/// The least full account of `provider` that has room.
fn other<'a>(rooms: &'a [Room], provider: &str) -> Option<&'a Room> {
    rooms
        .iter()
        .filter(|room| room.provider == provider && room.has_room())
        .min_by(|a, b| a.fullest.total_cmp(&b.fullest))
}

/// The account a session on `account` (its `--account`, the default one without) runs on, what
/// its windows leave at `now`, and when the queue resumes the session or its account.
pub(crate) fn standing(
    registry: &Path,
    queue: &Path,
    account: Option<&str>,
    session: Option<&str>,
    now: u64,
) -> Option<tmrw_web_types::AccountStanding> {
    let loaded = AccountRegistry::new(registry).load().ok()?;
    let found = match account {
        Some(name) => loaded.get(PROVIDER, name),
        None => loaded.default_of(PROVIDER),
    }
    .filter(|found| found.method == Method::Oauth)?;
    let left = |window: Option<&tmrw_provider::Window>| match window {
        Some(window) if window.reset.is_none_or(|reset| reset > now) => {
            (100.0 - window.utilization * 100.0)
                .round()
                .clamp(0.0, 100.0) as u8
        }
        _ => 100,
    };
    let quota = found.quota.as_ref();
    let id = format!("{PROVIDER}/{}", found.name);
    let resumes_at = Steward::open(queue.to_path_buf())
        .queue()
        .into_iter()
        .find(|waiting| {
            waiting.account == id || (session.is_some() && waiting.session.as_deref() == session)
        })
        .and_then(|waiting| i64::try_from(waiting.reopens).ok());
    Some(tmrw_web_types::AccountStanding {
        account: found.name.clone(),
        five_hour_left: left(quota.and_then(|quota| quota.five_hour.as_ref())),
        seven_day_left: left(quota.and_then(|quota| quota.seven_day.as_ref())),
        resumes_at,
    })
}

/// When the queue « after the reopening » takes back each of `cards`, by its id: the wait of
/// the session itself, else that of its account (its `--account`, `default` without).
pub(crate) fn resumes(
    queue: &[Waiting],
    default: Option<&str>,
    cards: &[Card],
) -> std::collections::BTreeMap<String, i64> {
    cards
        .iter()
        .filter_map(|card| {
            let account = account_flag(&card.args)
                .or_else(|| default.map(str::to_owned))
                .map(|name| format!("{PROVIDER}/{name}"));
            let waiting = queue
                .iter()
                .find(|waiting| waiting.session.as_deref() == Some(card.id.as_str()))
                .or_else(|| {
                    queue.iter().find(|waiting| {
                        waiting.session.is_none() && Some(&waiting.account) == account.as_ref()
                    })
                })?;
            Some((card.id.clone(), i64::try_from(waiting.reopens).ok()?))
        })
        .collect()
}

/// The queue « after the reopening » and the default account, as `resumes` takes them.
pub(crate) fn waits(registry: &Path, queue: &Path) -> (Vec<Waiting>, Option<String>) {
    let default = AccountRegistry::new(registry)
        .load()
        .ok()
        .and_then(|loaded| loaded.default_of(PROVIDER).map(|found| found.name.clone()));
    (Steward::open(queue.to_path_buf()).queue(), default)
}

/// The account with room a session the person watches may go on with, offered while its own
/// (`account`, the default one without) is past [`SOON`]: the steward moves only the sessions of
/// the daemon nobody watches.
fn offer(rooms: &[Room], account: Option<&str>) -> Option<String> {
    let own = rooms.iter().find(|room| match account {
        Some(name) => room.provider == PROVIDER && room.name == name,
        None => room.provider == PROVIDER && room.default,
    })?;
    if own.has_room() {
        return None;
    }
    other(rooms, &own.provider).map(|room| room.name.clone())
}

/// The standing of the account of a session in the footer of the TUI, read again every few
/// seconds rather than at each frame.
pub(crate) struct Footing {
    account: Option<String>,
    session: Option<String>,
    last: Mutex<Option<(std::time::Instant, Option<tmrw_tui::Standing>)>>,
}

impl std::fmt::Debug for Footing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Footing")
    }
}

impl Footing {
    pub(crate) fn new(account: Option<String>, session: Option<String>) -> Self {
        Self {
            account,
            session,
            last: Mutex::new(None),
        }
    }
}

impl tmrw_tui::Accounting for Footing {
    fn standing(&self) -> Option<tmrw_tui::Standing> {
        let mut last = self.last.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((at, standing)) = last.as_ref()
            && at.elapsed() < Duration::from_secs(10)
        {
            return standing.clone();
        }
        let standing = tmrw_config::Dirs::from_env().ok().and_then(|dirs| {
            standing(
                &dirs.accounts_registry(),
                &dirs.data().join(FILE),
                self.account.as_deref(),
                self.session.as_deref(),
                now(),
            )
        });
        let offer = tmrw_config::Dirs::from_env().ok().and_then(|dirs| {
            offer(
                &rooms(&dirs.accounts_registry(), now()),
                self.account.as_deref(),
            )
        });
        let standing = standing.map(|standing| tmrw_tui::Standing {
            account: standing.account,
            five_hour_left: standing.five_hour_left,
            seven_day_left: standing.seven_day_left,
            resumes_at: standing.resumes_at.and_then(|at| u64::try_from(at).ok()),
            switch_to: offer,
        });
        *last = Some((std::time::Instant::now(), standing.clone()));
        standing
    }
}

/// Looks at the sessions of `jobs` every [`EVERY`] and applies the steps.
pub(super) async fn run(steward: Arc<Steward>, jobs: Arc<Jobs>, registry: PathBuf) {
    let exe = std::env::current_exe().unwrap_or_default();
    loop {
        let rooms = rooms(&registry, now());
        let sessions = Seen::of(&jobs.list(), &jobs.watched());
        for step in steward.look(&sessions, &rooms, now()) {
            match step {
                Step::Move { session, to } => {
                    if jobs
                        .relaunch_with(&session, exe.clone(), "account", &to)
                        .await
                        .is_ok()
                    {
                        let _ = jobs.reply(&session, MOVED).await;
                    }
                }
                Step::Hold { session, reopens } => {
                    tracing::info!("{session} waits for the reopening at {reopens}");
                }
                Step::Resume { session } => {
                    let exited = jobs
                        .list()
                        .iter()
                        .any(|card| card.id == session && card.state == JobState::Exited);
                    if exited && jobs.respawn(&session, exe.clone()).await.is_err() {
                        continue;
                    }
                    let _ = jobs.reply(&session, REOPENED).await;
                }
            }
        }
        tokio::time::sleep(EVERY).await;
    }
}

/// How old the last word on the windows of an account may grow, while work waits for them, before
/// the daemon asks the provider instead of believing it.
pub(super) const STALE: Duration = Duration::from_secs(15 * 60);
/// The model of the request that only reads the windows: the cheapest one.
const PROBE_MODEL: &str = "claude-haiku-5-5";

/// The windows of an account are only read off the responses to its requests: a pilot that waits
/// for them sends none, and would wait on a frozen word for ever. The probe asks the provider
/// where they stand, by a request of one token, when the last word is older than [`STALE`].
pub(super) struct Probe {
    registry: AccountRegistry,
    /// When the last probe left: a failed one is not sent again before [`STALE`] either.
    sent: Option<std::time::Instant>,
}

impl Probe {
    pub(super) fn new(registry: AccountRegistry) -> Self {
        Self {
            registry,
            sent: None,
        }
    }

    /// The default subscription account of the provider whose quota is older than [`STALE`] at
    /// `now_ms`, unless a probe left less than [`STALE`] ago.
    fn due(&self, now_ms: u64) -> Option<tmrw_provider::Account> {
        if self.sent.is_some_and(|sent| sent.elapsed() < STALE) {
            return None;
        }
        let registry = self.registry.load().ok()?;
        let account = registry.default_of(PROVIDER)?;
        let seen = account.quota.as_ref().map_or(0, |quota| quota.updated_at);
        (account.method == Method::Oauth && now_ms.saturating_sub(seen) >= STALE.as_millis() as u64)
            .then(|| account.clone())
    }

    /// Sends the probe in the background when it is due; the provider stores what the response
    /// says of the windows.
    pub(super) fn refresh(&mut self, now_ms: u64) {
        let Some(account) = self.due(now_ms) else {
            return;
        };
        self.sent = Some(std::time::Instant::now());
        let registry = self.registry.clone();
        tokio::spawn(async move {
            use futures::StreamExt;
            use tmrw_provider::{
                AccountPlan, AnthropicConfig, AnthropicProvider, ContentBlock, Message, Provider,
                Request, Role,
            };
            let name = account.name.clone();
            let provider = AnthropicProvider::with_config(AnthropicConfig {
                accounts: AccountPlan::new(vec![account], registry),
                ..AnthropicConfig::default()
            });
            let request = Request {
                model: PROBE_MODEL.to_owned(),
                messages: vec![
                    Message {
                        role: Role::User,
                        content: vec![ContentBlock::text("ok".to_owned())],
                    }
                    .into(),
                ]
                .into(),
                max_tokens: 1,
                ..Request::default()
            };
            let mut stream = provider.stream(request);
            while let Some(event) = stream.next().await {
                if let Err(error) = event {
                    tracing::info!(account = %name, "quota probe: {}", error.message);
                    break;
                }
            }
        });
    }
}

/// Unix seconds.
pub(super) fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_resumes_with_its_own_wait_else_that_of_its_account() {
        let card = |id: &str, args: &[&str]| Card {
            id: id.into(),
            name: String::new(),
            cwd: PathBuf::new(),
            pid: None,
            kind: Kind::Background,
            state: JobState::Exited,
            waiting_for: None,
            crashes: 0,
            started: 0,
            updated: 0,
            args: args.iter().map(|arg| (*arg).to_owned()).collect(),
            pilot: false,
            stopped: false,
            cause: None,
        };
        let queue = [
            Waiting {
                session: Some("own".into()),
                account: format!("{PROVIDER}/work"),
                reopens: 100,
            },
            Waiting {
                session: None,
                account: format!("{PROVIDER}/perso"),
                reopens: 200,
            },
        ];
        let cards = [
            card("own", &[]),
            card("flagged", &["--account=perso"]),
            card("default", &[]),
            card("other", &["--account", "work"]),
        ];
        let resumes = resumes(&queue, Some("perso"), &cards);
        assert_eq!(resumes.get("own"), Some(&100));
        assert_eq!(resumes.get("flagged"), Some(&200));
        assert_eq!(resumes.get("default"), Some(&200));
        assert_eq!(resumes.get("other"), None, "its account does not wait");
    }

    fn room(name: &str, default: bool, fullest: f64, reopens: u64) -> Room {
        Room {
            provider: PROVIDER.to_owned(),
            name: name.to_owned(),
            default,
            autopilot: false,
            fullest,
            five_hour: fullest,
            seven_day: 0.0,
            seven_day_reset: None,
            reopens: (fullest >= SOON).then_some(reopens),
        }
    }

    fn week(name: &str, seven_day: f64, five_hour: f64) -> Room {
        Room {
            fullest: seven_day.max(five_hour),
            five_hour,
            seven_day,
            seven_day_reset: Some(9_000),
            reopens: Some(if five_hour >= SOON { 100 } else { 9_000 }),
            ..room(name, true, 0.0, 0)
        }
    }

    #[test]
    fn past_the_mark_of_the_week_the_pilot_slows_down_then_waits_at_the_end() {
        let dir = tempfile::tempdir().unwrap();
        let steward = steward(dir.path());
        assert_eq!(
            steward.pick(&[week("perso", 0.88, 0.1)], 0),
            PilotAccount::Slow {
                used: 0.88,
                reset: 9_000
            }
        );
        assert!(
            steward.queue().is_empty(),
            "the pilot does not wait in the queue"
        );
        assert_eq!(
            steward.pick(&[week("perso", 0.96, 0.1)], 0),
            PilotAccount::Wait(9_000)
        );
        assert_eq!(
            steward.pick(&[week("perso", 0.5, 0.9)], 0),
            PilotAccount::Wait(100)
        );
    }

    #[test]
    fn a_watched_session_past_the_mark_is_offered_the_account_with_room() {
        let rooms = [
            room("perso", true, 0.9, 100),
            room("pro", false, 0.2, 0),
            room("spare", false, 0.5, 0),
        ];
        assert_eq!(offer(&rooms, None).as_deref(), Some("pro"));
        assert_eq!(offer(&rooms, Some("pro")), None, "its own has room");
        let full = [room("perso", true, 0.9, 100), room("pro", false, 0.95, 100)];
        assert_eq!(offer(&full, None), None, "no account has room");
    }

    fn seen(id: &str, account: Option<&str>, state: JobState) -> Seen {
        Seen {
            id: id.to_owned(),
            account: account.map(str::to_owned),
            state,
            watched: false,
        }
    }

    #[test]
    fn a_session_a_screen_watches_is_not_moved_until_nobody_watches_it() {
        let dir = tempfile::tempdir().unwrap();
        let steward = steward(dir.path());
        let rooms = [room("perso", true, 0.9, 100), room("pro", false, 0.2, 0)];
        steward.look(&[seen("s1", None, JobState::Working)], &rooms, 1_000);
        let watched = Seen {
            watched: true,
            ..seen("s1", None, JobState::Idle)
        };
        assert_eq!(
            steward.look(&[watched], &rooms, 1_010),
            [],
            "offered, not moved"
        );
        assert_eq!(
            steward.look(&[seen("s1", None, JobState::Idle)], &rooms, 1_020),
            [Step::Move {
                session: "s1".into(),
                to: "pro".into()
            }],
            "moved once the screen detached"
        );
    }

    fn steward(dir: &Path) -> Steward {
        Steward::open(dir.join(FILE))
    }

    #[test]
    fn a_session_that_wrapped_up_on_a_full_account_moves_to_the_one_with_room() {
        let dir = tempfile::tempdir().unwrap();
        let steward = steward(dir.path());
        let rooms = [
            room("perso", true, 0.86, 2_000),
            room("pro", false, 0.40, 0),
            room("team", false, 0.60, 0),
        ];
        let working = [seen("s1", None, JobState::Working)];
        assert_eq!(steward.look(&working, &rooms, 1_000), []);
        let idle = [seen("s1", None, JobState::Idle)];
        assert_eq!(
            steward.look(&idle, &rooms, 1_010),
            [Step::Move {
                session: "s1".into(),
                to: "pro".into()
            }]
        );
        assert_eq!(steward.look(&idle, &rooms, 1_020), [], "moved once");
        assert_eq!(steward.queue(), []);
    }

    #[test]
    fn an_idle_session_that_was_not_working_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let rooms = [room("perso", true, 0.90, 2_000), room("pro", false, 0.1, 0)];
        let idle = [seen("s1", Some("perso"), JobState::Idle)];
        assert_eq!(steward(dir.path()).look(&idle, &rooms, 1_000), []);
    }

    #[test]
    fn without_room_anywhere_the_session_and_the_pilot_wait_for_the_reopening() {
        let dir = tempfile::tempdir().unwrap();
        let steward = steward(dir.path());
        let rooms = [
            room("perso", true, 0.95, 7_200),
            room("pro", false, 0.88, 3_600),
        ];
        steward.look(&[seen("s1", Some("pro"), JobState::Working)], &rooms, 0);
        assert_eq!(
            steward.look(&[seen("s1", Some("pro"), JobState::Idle)], &rooms, 60),
            [Step::Hold {
                session: "s1".into(),
                reopens: 3_600
            }]
        );
        assert_eq!(steward.pick(&rooms, 0), PilotAccount::Wait(7_200));
        assert_eq!(
            steward.pick(&rooms, 0),
            PilotAccount::Wait(7_200),
            "queued once"
        );
        assert_eq!(
            steward.queue(),
            [
                Waiting {
                    session: Some("s1".into()),
                    account: "anthropic/pro".into(),
                    reopens: 3_600
                },
                Waiting {
                    session: None,
                    account: "anthropic/perso".into(),
                    reopens: 7_200
                },
            ]
        );
        let full = [room("perso", true, 0.90, 7_200), room("pro", false, 0.2, 0)];
        assert_eq!(steward.pick(&full, 0), PilotAccount::Other("pro".into()));
        let fresh = [room("perso", true, 0.2, 0)];
        assert_eq!(steward.pick(&fresh, 0), PilotAccount::Default);
    }

    #[test]
    fn a_word_on_the_windows_older_than_a_quarter_of_an_hour_is_asked_again() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("accounts.json");
        std::fs::write(
            &path,
            r#"{"version":1,"default":{"anthropic":"perso"},"accounts":[{"provider":"anthropic","name":"perso","method":"oauth","source":"tmrw","path":"x","quota":{"updated_at":1000000,"status":"allowed_warning","seven_day":{"utilization":0.77,"reset":90000,"status":"allowed_warning"}}}]}"#,
        )
        .unwrap();
        let mut probe = Probe::new(AccountRegistry::new(&path));
        let stale = 1_000_000 + STALE.as_millis() as u64;
        assert!(probe.due(stale - 1).is_none(), "still fresh");
        assert_eq!(
            probe.due(stale).map(|account| account.name),
            Some("perso".into())
        );
        // Sent: a probe that brings nothing back is not sent again within the quarter.
        probe.sent = Some(std::time::Instant::now());
        assert!(probe.due(stale * 2).is_none());
    }

    #[test]
    fn at_the_reopening_the_queue_resumes_by_itself_even_after_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let full = [room("perso", true, 0.92, 3_600)];
        {
            let steward = steward(dir.path());
            steward.look(&[seen("s1", None, JobState::Working)], &full, 0);
            steward.look(&[seen("s1", None, JobState::Idle)], &full, 10);
            assert_eq!(steward.pick(&full, 10), PilotAccount::Wait(3_600));
        }
        // The daemon starts again: the queue is read back from its file.
        let steward = steward(dir.path());
        assert_eq!(steward.queue().len(), 2);
        let exited = [seen("s1", None, JobState::Exited)];
        assert_eq!(steward.look(&exited, &full, 3_599), [], "not yet");
        assert_eq!(
            steward.look(&exited, &full, 3_600),
            [Step::Resume {
                session: "s1".into()
            }]
        );
        assert_eq!(steward.look(&exited, &full, 3_700), [], "resumed once");
        let reopened = [room("perso", true, 0.0, 0)];
        assert_eq!(steward.pick(&reopened, 3_600), PilotAccount::Default);
        assert_eq!(steward.queue(), [], "the pilot goes on");
    }

    #[test]
    fn a_window_past_its_reset_has_room_again() {
        let dir = tempfile::tempdir().unwrap();
        let registry = dir.path().join("accounts.json");
        std::fs::write(
            &registry,
            r#"{"version":1,"default":{"anthropic":"perso"},"accounts":[{"provider":"anthropic","name":"perso","method":"oauth","source":"tmrw","path":"x","quota":{"updated_at":0,"status":"allowed","five_hour":{"utilization":0.9,"reset":3600}}}]}"#,
        )
        .unwrap();
        let before = rooms(&registry, 3_000);
        assert_eq!(before.len(), 1, "the registry reads");
        assert_eq!(before[0].reopens, Some(3_600));
        assert!(!before[0].has_room());
        assert!(rooms(&registry, 3_600)[0].has_room());
    }

    /// The person's decision (jalc): an account nobody uses by hand is declared dedicated to the
    /// Autopilot; past half its window, the off hours do not pause the pilot for it.
    #[test]
    fn an_account_dedicated_to_the_autopilot_keeps_no_share_for_the_person() {
        let dir = tempfile::tempdir().unwrap();
        let registry = dir.path().join("accounts.json");
        let write = |autopilot: &str| {
            std::fs::write(
                &registry,
                format!(
                    r#"{{"version":1,"default":{{"anthropic":"bot"}},{autopilot}"accounts":[{{"provider":"anthropic","name":"bot","method":"oauth","source":"tmrw","path":"x","quota":{{"updated_at":0,"status":"allowed","seven_day":{{"utilization":0.59,"reset":90000}}}}}}]}}"#
                ),
            )
            .unwrap();
        };
        write("");
        let shared = rooms(&registry, 0);
        assert!(!shared[0].autopilot);
        assert!(super::super::off_hours::OffHours::person_needs(
            person_fullest(&shared)
        ));
        write(r#""autopilot":{"anthropic":["bot"]},"#);
        let dedicated = rooms(&registry, 0);
        assert!(dedicated[0].autopilot);
        assert!(!super::super::off_hours::OffHours::person_needs(
            person_fullest(&dedicated)
        ));
    }

    #[test]
    fn the_standing_says_what_is_left_and_when_the_queue_resumes() {
        let dir = tempfile::tempdir().unwrap();
        let registry = dir.path().join("accounts.json");
        std::fs::write(
            &registry,
            r#"{"version":1,"default":{"anthropic":"perso"},"accounts":[{"provider":"anthropic","name":"perso","method":"oauth","source":"tmrw","path":"x","quota":{"updated_at":0,"status":"allowed","five_hour":{"utilization":0.88,"reset":3600},"seven_day":{"utilization":0.3,"reset":90000}}}]}"#,
        )
        .unwrap();
        let queue = dir.path().join(FILE);
        let open = standing(&registry, &queue, None, None, 0).unwrap();
        assert_eq!(
            (
                open.account.as_str(),
                open.five_hour_left,
                open.seven_day_left
            ),
            ("perso", 12, 70)
        );
        assert_eq!(open.resumes_at, None);
        let steward = Steward::open(queue.clone());
        let full = rooms(&registry, 0);
        assert_eq!(steward.pick(&full, 0), PilotAccount::Wait(3_600));
        let held = standing(&registry, &queue, Some("perso"), None, 0).unwrap();
        assert_eq!(held.resumes_at, Some(3_600));
    }

    #[test]
    fn the_account_of_a_session_is_its_last_account_option() {
        let args = |list: &[&str]| list.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>();
        assert_eq!(account_flag(&args(&["--model", "x"])), None);
        assert_eq!(
            account_flag(&args(&["--account", "a", "--account=b"])),
            Some("b".into())
        );
    }

    #[test]
    fn a_revoked_account_is_never_offered() {
        let dir = tempfile::tempdir().unwrap();
        let registry = dir.path().join("accounts.json");
        let token = dir.path().join("auth.json");
        std::fs::write(
            &token,
            r#"{"anthropic":{"type":"oauth","access":"a","refresh":"r","expires":4102444800000}}"#,
        )
        .unwrap();
        let account = |name: &str, revoked: &str| {
            format!(
                r#"{{"provider":"anthropic","name":"{name}","method":"oauth","source":"fork","path":{path:?}{revoked}}}"#,
                path = token.to_str().unwrap()
            )
        };
        let revoked = account(
            "sam",
            r#","revoked":{"at":1,"expires":4102444800000}"#,
        );
        let full = account(
            "perso",
            r#","quota":{"updated_at":0,"status":"rejected","five_hour":{"utilization":1.0,"reset":9000}}"#,
        );
        std::fs::write(
            &registry,
            format!(
                r#"{{"version":1,"default":{{"anthropic":"perso"}},"accounts":[{full},{revoked}]}}"#
            ),
        )
        .unwrap();
        let rooms = rooms(&registry, 100);
        assert_eq!(rooms.len(), 1, "the revoked account has no room to offer");
        let dir = tempfile::tempdir().unwrap();
        let steward = steward(dir.path());
        assert!(!matches!(
            steward.pick(&rooms, 100),
            PilotAccount::Other(_)
        ));
    }
}
