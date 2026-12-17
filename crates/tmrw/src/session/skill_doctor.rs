//! `/skill-doctor`: what each skill is used for and what it costs, as Claude Code 2.1.330 reports
//! it, from the journal of tmrw and the `skillUsage` of `~/.claude.json`, which it never writes.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tmrw_mcp::Roster;
use tmrw_store::{Journal, SkillInvocation};
use tmrw_tools::{DEFAULT_ROUTE_THRESHOLD, SkillDef, Skills, Visibility};

use super::skill_measure::RouterMeasure;

const DAY_MS: i64 = 24 * 60 * 60 * 1000;

/// Where `/skill-doctor` reads the uses.
#[derive(Debug, Clone)]
pub struct SkillDoctor {
    journal: PathBuf,
    /// `~/.claude.json`: Claude Code's own count of the uses.
    claude_json: Option<PathBuf>,
    /// The working directory of the session: the uses of this project.
    cwd: String,
    /// The score from which the router proposes a skill.
    threshold: f64,
    /// What [`SkillDoctor::uses`] last read, and when: reading the journal takes a scan.
    uses: Arc<Mutex<Option<(Instant, Uses)>>>,
}

/// The uses of each skill: the count, the tokens of the last seven days, the last use.
pub(super) type Uses = HashMap<String, (u32, u32, Option<i64>)>;

/// How long the uses read from the journal stay fresh.
const USES_FRESH: Duration = Duration::from_secs(60);

/// What the report says of one skill.
#[derive(Default)]
struct Usage {
    session: u64,
    project: u64,
    tokens_7d: u64,
    last_ms: Option<i64>,
}

/// One row of the report: a skill of the session.
pub(super) struct Loaded<'a> {
    pub def: &'a SkillDef,
    pub visibility: Visibility,
    /// What its line costs in the listing of the `Skill` tool.
    pub tokens: usize,
    pub source: &'static str,
}

impl SkillDoctor {
    pub fn new(journal: PathBuf, claude_json: Option<PathBuf>, cwd: String) -> Self {
        Self {
            journal,
            claude_json,
            cwd,
            threshold: DEFAULT_ROUTE_THRESHOLD,
            uses: Arc::default(),
        }
    }

    /// Reports the router at `threshold`, the one the session proposes from.
    pub fn with_threshold(mut self, threshold: f64) -> Self {
        self.threshold = threshold;
        self
    }

    /// The report for the session `session`, whose skills are `loaded`.
    pub(super) fn report(
        &self,
        session: &str,
        loaded: &[Loaded<'_>],
        skills: &Skills,
        mcp: &Roster,
    ) -> String {
        let now = now_ms();
        let since = now - 7 * DAY_MS;
        let journal = Journal::open(&self.journal).ok();
        let invocations = journal
            .as_ref()
            .and_then(|journal| journal.skill_invocations(since).ok())
            .unwrap_or_default();
        let usage = self.used(session, &invocations);
        let context = loaded.iter().map(|row| row.tokens).sum::<usize>();
        let mut out = vec![
            format!(
                "Skills loaded this session: {} · ~{context} tokens of context",
                loaded.len()
            ),
            String::new(),
        ];
        let width = loaded
            .iter()
            .map(|row| row.def.name().chars().count())
            .max()
            .unwrap_or(4)
            .max(4);
        out.push(format!(
            "  {:<width$}  {:<8}  {:>7}  {:>8}  {:>9}  last used",
            "name", "source", "context", "7d", "uses"
        ));
        for row in loaded {
            let used = usage.get(row.def.name());
            let shown = match row.visibility {
                Visibility::On => String::new(),
                visibility => format!(" ({})", visibility.name()),
            };
            out.push(format!(
                "  {:<width$}  {:<8}  {:>7}  {:>8}  {:>9}  {}{shown}",
                row.def.name(),
                row.source,
                format!("~{}", row.tokens),
                used.map_or("0".to_owned(), |used| used.tokens_7d.to_string()),
                used.map_or("0".to_owned(), |used| format!(
                    "{} ({})",
                    used.project, used.session
                )),
                used.and_then(|used| used.last_ms)
                    .map_or("never".to_owned(), |at| ago(now, at)),
            ));
        }
        let unused = |source: &str| {
            loaded
                .iter()
                .filter(|row| row.source == source && !usage.contains_key(row.def.name()))
                .map(|row| row.def.name().to_owned())
                .collect::<Vec<_>>()
        };
        let mut idle = Vec::new();
        for (label, names) in [
            ("project", unused("project")),
            ("plugins", unused("plugin")),
        ] {
            if !names.is_empty() {
                idle.push(format!("  {label}: {}", names.join(", ")));
            }
        }
        let prompts = mcp
            .prompt_commands()
            .into_iter()
            .filter(|prompt| !usage.contains_key(&prompt.name))
            .map(|prompt| prompt.name)
            .collect::<Vec<_>>();
        if !prompts.is_empty() {
            idle.push(format!("  MCP: {}", prompts.join(", ")));
        }
        if !idle.is_empty() {
            out.push(String::new());
            out.push("Unused skills:".to_owned());
            out.extend(idle);
        }
        if let Some(journal) = &journal {
            let routes = journal.skill_routes(since).unwrap_or_default();
            out.push(String::new());
            out.extend(RouterMeasure::new(&routes, &invocations, since, self.threshold).render());
        }
        let servers = mcp
            .servers()
            .into_iter()
            .filter(|server| {
                journal.as_ref().is_some_and(|journal| {
                    journal
                        .tool_calls_since(&format!("mcp__{}__", tool_prefix(&server.name)), since)
                        .is_ok_and(|calls| calls == 0)
                })
            })
            .map(|server| server.name)
            .collect::<Vec<_>>();
        if !servers.is_empty() {
            out.push(String::new());
            out.push(format!(
                "MCP servers unused in 7 days: {}",
                servers.join(", ")
            ));
        }
        let mut plugins: BTreeMap<String, bool> = BTreeMap::new();
        for def in skills.iter().filter(|def| def.is_plugin()) {
            if let Some((plugin, _)) = def.name().split_once(':') {
                *plugins.entry(plugin.to_owned()).or_default() |= usage.contains_key(def.name());
            }
        }
        let plugins = plugins
            .into_iter()
            .filter(|(_, used)| !used)
            .map(|(plugin, _)| plugin)
            .collect::<Vec<_>>();
        if !plugins.is_empty() {
            out.push(format!(
                "Plugins whose skills are unused: {}",
                plugins.join(", ")
            ));
        }
        out.push(String::new());
        out.push(
            "uses: in this project (in this session). 7d tokens count from each invocation to the \
             end of its turn, the skill's own text apart; context is its line in the Skill tool's \
             listing."
                .to_owned(),
        );
        if journal.is_none() {
            out.push(
                "The session journal could not be read: uses come from ~/.claude.json only."
                    .to_owned(),
            );
        }
        out.join("\n")
    }

    /// What each skill was used for: the journal of tmrw and the count of Claude Code together.
    fn used(&self, session: &str, invocations: &[SkillInvocation]) -> HashMap<String, Usage> {
        let mut usage = self.usage(session, invocations);
        for (name, (count, last)) in self.claude_usage() {
            let entry = usage.entry(name).or_default();
            entry.project += count;
            entry.last_ms = entry.last_ms.max(last);
        }
        usage
    }

    /// The uses of each skill in this project over the last seven days, for the menu of the web:
    /// the count, the tokens of the invocations and the last use in milliseconds.
    ///
    /// The last reading is given at once; a stale one is read again in the background, so that
    /// the scan of the journal never holds the session.
    pub(super) fn uses(&self) -> Uses {
        let mut held = self
            .uses
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let stale = held
            .as_ref()
            .is_none_or(|(at, _)| at.elapsed() >= USES_FRESH);
        if stale {
            // Marked fresh now, so that one reader at a time refreshes it.
            let kept = held.take().map(|(_, uses)| uses).unwrap_or_default();
            *held = Some((Instant::now(), kept));
            let (this, cell) = (self.clone(), self.uses.clone());
            std::thread::spawn(move || {
                let read = this.read_uses();
                *cell
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) =
                    Some((Instant::now(), read));
            });
        }
        held.as_ref()
            .map(|(_, uses)| uses.clone())
            .unwrap_or_default()
    }

    fn read_uses(&self) -> Uses {
        let invocations = Journal::open(&self.journal)
            .ok()
            .and_then(|journal| journal.skill_invocations(now_ms() - 7 * DAY_MS).ok())
            .unwrap_or_default();
        let clamp = |n: u64| u32::try_from(n).unwrap_or(u32::MAX);
        self.used("", &invocations)
            .into_iter()
            .map(|(name, used)| {
                (
                    name,
                    (clamp(used.project), clamp(used.tokens_7d), used.last_ms),
                )
            })
            .collect()
    }

    fn usage(&self, session: &str, invocations: &[SkillInvocation]) -> HashMap<String, Usage> {
        let mut usage: HashMap<String, Usage> = HashMap::new();
        for invocation in invocations {
            let entry = usage.entry(invocation.skill.clone()).or_default();
            if invocation.cwd == self.cwd {
                entry.project += 1;
            }
            if invocation.session_id == session {
                entry.session += 1;
            }
            entry.tokens_7d += invocation.tokens;
            entry.last_ms = entry.last_ms.max(Some(invocation.at_ms));
        }
        usage
    }

    /// `skillUsage` of `~/.claude.json`: the uses Claude Code counted, and the last one.
    fn claude_usage(&self) -> Vec<(String, (u64, Option<i64>))> {
        let Some(text) = self
            .claude_json
            .as_deref()
            .and_then(|file| std::fs::read_to_string(file).ok())
        else {
            return Vec::new();
        };
        let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) else {
            return Vec::new();
        };
        json.get("skillUsage")
            .and_then(serde_json::Value::as_object)
            .into_iter()
            .flatten()
            .map(|(name, entry)| {
                let count = entry
                    .get("usageCount")
                    .and_then(serde_json::Value::as_u64)
                    .unwrap_or(0);
                let last = entry.get("lastUsedAt").and_then(serde_json::Value::as_i64);
                (name.clone(), (count, last))
            })
            .collect()
    }
}

/// `~/.claude.json`, or the one in `$CLAUDE_CONFIG_DIR` when it is set.
pub fn claude_json(home: Option<&Path>, configured: Option<&Path>) -> Option<PathBuf> {
    configured
        .map(|dir| dir.join(".claude.json"))
        .or_else(|| home.map(|home| home.join(".claude.json")))
}

/// The name of a server as its tools carry it.
fn tool_prefix(server: &str) -> String {
    server
        .chars()
        .map(
            |ch| match ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
                true => ch,
                false => '_',
            },
        )
        .collect()
}

fn ago(now: i64, at: i64) -> String {
    match (now - at) / DAY_MS {
        0 => "today".to_owned(),
        1 => "yesterday".to_owned(),
        days => format!("{days}d ago"),
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| {
            i64::try_from(since.as_millis()).unwrap_or(i64::MAX)
        })
}
