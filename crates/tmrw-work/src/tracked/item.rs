//! An item of the backlog, `.tmrw/backlog/<id>-<slug>.md`.

use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::Error;

use super::frontmatter::Frontmatter;
use super::layout::Layout;
use super::sheet::Sheet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Proposed,
    /// Being framed: its sheet is written, or waits for an answer. The pilot does not take it.
    Framing,
    /// Framed, to start as soon as an agent is free: the pilot takes it before a `todo` one.
    Ready,
    Todo,
    Doing,
    Test,
    Done,
    Blocked,
}

impl Status {
    pub const ALL: [Self; 8] = [
        Self::Proposed,
        Self::Framing,
        Self::Ready,
        Self::Todo,
        Self::Doing,
        Self::Test,
        Self::Done,
        Self::Blocked,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Proposed => "proposed",
            Self::Framing => "framing",
            Self::Ready => "ready",
            Self::Todo => "todo",
            Self::Doing => "doing",
            Self::Test => "test",
            Self::Done => "done",
            Self::Blocked => "blocked",
        }
    }

    /// Whether an item may go from this status to `to`. Framing is entered from an idea (or back
    /// from a later step) and left for `ready`, or back to an idea; the moves between the other
    /// statuses are free.
    pub fn can_become(self, to: Self) -> bool {
        use Status::*;
        match (self, to) {
            (from, to) if from == to => true,
            (Proposed, Ready) => false,
            (Framing, Doing | Test | Done) => false,
            (Doing | Test | Done, Framing | Ready) => false,
            _ => true,
        }
    }

    /// The step a `todo` file carries in `stage`, for a reader that knows only `todo` to read it so.
    fn stage(self) -> Option<&'static str> {
        matches!(self, Self::Framing | Self::Ready).then(|| self.as_str())
    }
}

impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Status {
    type Err = ();

    fn from_str(text: &str) -> Result<Self, ()> {
        Self::ALL
            .into_iter()
            .find(|status| status.as_str() == text)
            .ok_or(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Priority {
    Urgent,
    High,
    Normal,
    Low,
}

impl Priority {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Urgent => "urgent",
            Self::High => "high",
            Self::Normal => "normal",
            Self::Low => "low",
        }
    }
}

impl FromStr for Priority {
    type Err = ();

    fn from_str(text: &str) -> Result<Self, ()> {
        [Self::Urgent, Self::High, Self::Normal, Self::Low]
            .into_iter()
            .find(|priority| priority.as_str() == text)
            .ok_or(())
    }
}

/// An estimate in days, by half days: `3`, `0.5`, `1.5`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Estimate(u32);

impl Estimate {
    pub fn from_halves(halves: u32) -> Self {
        Self(halves)
    }

    pub fn days(self) -> f64 {
        f64::from(self.0) / 2.0
    }
}

impl fmt::Display for Estimate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0.is_multiple_of(2) {
            write!(f, "{}", self.0 / 2)
        } else {
            write!(f, "{}.5", self.0 / 2)
        }
    }
}

impl FromStr for Estimate {
    type Err = ();

    fn from_str(text: &str) -> Result<Self, ()> {
        let (days, half) = match text.split_once('.') {
            Some((days, "5")) => (days, 1),
            Some(_) => return Err(()),
            None => (text, 0),
        };
        let days: u32 = days.parse().map_err(|_| ())?;
        days.checked_mul(2)
            .map(|halves| Self(halves + half))
            .ok_or(())
    }
}

/// Whether `text` is a week of an iteration, `YYYY-Www`.
pub fn is_iteration(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 8
        && bytes[..4].iter().all(u8::is_ascii_digit)
        && bytes[4..6] == *b"-W"
        && bytes[6..].iter().all(u8::is_ascii_digit)
        && (1..=53).contains(&text[6..].parse::<u8>().unwrap_or(0))
}

/// The prefix of the keys of the custom fields.
pub const FIELD_PREFIX: &str = "field.";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "CriterionEntry")]
pub struct Criterion {
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proof: Option<String>,
}

/// A criterion as written: an object, or its bare text.
#[derive(Deserialize)]
#[serde(untagged)]
enum CriterionEntry {
    Text(String),
    Full {
        text: String,
        #[serde(default)]
        proof: Option<String>,
    },
}

impl From<CriterionEntry> for Criterion {
    fn from(entry: CriterionEntry) -> Self {
        match entry {
            CriterionEntry::Text(text) => Self { text, proof: None },
            CriterionEntry::Full { text, proof } => Self { text, proof },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LinkKind {
    Pr,
    Issue,
    Preview,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Link {
    pub kind: LinkKind,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub id: String,
    pub title: String,
    pub status: Status,
    pub milestone: Option<String>,
    pub rank: String,
    /// The ids of the items that must be done before this one.
    pub after: Vec<String>,
    pub criteria: Vec<Criterion>,
    pub links: Vec<Link>,
    pub body: String,
    /// A sub-item: the id of its parent item (one level only, `check` reports a deeper one).
    pub parent: Option<String>,
    pub priority: Option<Priority>,
    pub estimate: Option<Estimate>,
    pub labels: Vec<String>,
    /// The week, `YYYY-Www`.
    pub iteration: Option<String>,
    pub lane: Option<String>,
    /// The custom fields, `field.<name>` in the file.
    pub fields: BTreeMap<String, String>,
    /// What the framing wrote: goal, criteria apart, decisions, sub-tasks, budget.
    pub sheet: Sheet,
    /// The file as it was read: the keys tmrw does not know are written back.
    pub layout: Layout,
}

impl Item {
    /// Framed well enough for the pilot to take it: a goal, criteria and a command that proves
    /// it done. A ticket filed from a conversation without them stays to frame.
    pub fn is_framed(&self) -> bool {
        self.sheet.goal.is_some() && !self.criteria.is_empty() && self.sheet.verify.is_some()
    }

    /// The item a file holds.
    pub fn parse(text: &str) -> Result<Self, Error> {
        let (front, body) = Frontmatter::split(text)?;
        let need = |key: &str| {
            front
                .scalar(key)
                .map(str::to_owned)
                .ok_or_else(|| Error::Invalid(format!("no `{key}`")))
        };
        for key in ["after", "criteria", "links", "labels"]
            .into_iter()
            .chain(Sheet::LISTS)
        {
            if front.scalar(key).is_some() {
                return Err(Error::Invalid(format!(
                    "`{key}` is a list: one `  - ` line per entry, not `{key}: [..]`"
                )));
            }
        }
        let status = need("status")?;
        let status: Status = status
            .parse()
            .map_err(|()| Error::Invalid(format!("invalid status `{status}`")))?;
        // `todo` with a `stage` is a step a reader that knows only `todo` reads as `todo`.
        let status = match (status, front.scalar("stage")) {
            (Status::Todo, Some("framing")) => Status::Framing,
            (Status::Todo, Some("ready")) => Status::Ready,
            (Status::Todo, Some(stage)) => {
                return Err(Error::Invalid(format!("invalid stage `{stage}`")));
            }
            (status, _) => status,
        };
        let priority = front
            .scalar("priority")
            .map(|text| {
                text.parse()
                    .map_err(|()| Error::Invalid(format!("invalid priority `{text}`")))
            })
            .transpose()?;
        let estimate = front
            .scalar("estimate")
            .map(|text| {
                text.parse()
                    .map_err(|()| Error::Invalid(format!("invalid estimate `{text}`")))
            })
            .transpose()?;
        let iteration = front
            .scalar("iteration")
            .map(|text| {
                if is_iteration(text) {
                    Ok(text.to_owned())
                } else {
                    Err(Error::Invalid(format!("invalid iteration `{text}`")))
                }
            })
            .transpose()?;
        let fields = front
            .keys()
            .filter_map(|key| {
                let name = key.strip_prefix(FIELD_PREFIX)?;
                Some((name.to_owned(), front.scalar(key)?.to_owned()))
            })
            .collect();
        Ok(Self {
            priority,
            estimate,
            iteration,
            fields,
            parent: front.scalar("parent").map(str::to_owned),
            labels: front
                .list("labels")
                .iter()
                .map(|label| id_entry(label))
                .collect::<Result<_, _>>()?,
            lane: front.scalar("lane").map(str::to_owned),
            id: need("id")?,
            title: need("title")?,
            status,
            milestone: front.scalar("milestone").map(str::to_owned),
            rank: need("rank")?,
            after: front
                .list("after")
                .iter()
                .map(|id| id_entry(id))
                .collect::<Result<_, _>>()?,
            criteria: json_list(&front, "criteria")?,
            links: json_list(&front, "links")?,
            sheet: Sheet::read(&front)?,
            body: body.to_owned(),
            layout: Layout::of(front, String::new()),
        })
    }

    pub fn render(&self) -> String {
        let mut front = self.layout.front().clone();
        front.set("id", &self.id);
        front.set("title", &self.title);
        match self.status.stage() {
            Some(stage) => {
                front.set("status", Status::Todo.as_str());
                front.set("stage", stage);
            }
            None => {
                front.set("status", self.status.as_str());
                front.remove("stage");
            }
        }
        front.set_opt("milestone", self.milestone.as_deref());
        front.set("rank", &self.rank);
        front.set_list("after", self.after.iter().map(|id| id_text(id)).collect());
        front.set_list("criteria", json_items(&self.criteria));
        front.set_list("links", json_items(&self.links));
        front.set_opt("parent", self.parent.as_deref());
        front.set_opt("priority", self.priority.map(Priority::as_str));
        front.set_opt("estimate", self.estimate.map(|e| e.to_string()).as_deref());
        front.set_list_opt("labels", self.labels.iter().map(|l| id_text(l)).collect());
        front.set_opt("iteration", self.iteration.as_deref());
        front.set_opt("lane", self.lane.as_deref());
        self.sheet.write(&mut front);
        let stale: Vec<String> = front
            .keys()
            .filter(|key| {
                key.strip_prefix(FIELD_PREFIX)
                    .is_some_and(|name| !self.fields.contains_key(name))
            })
            .map(str::to_owned)
            .collect();
        for key in stale {
            front.remove(&key);
        }
        for (name, value) in &self.fields {
            front.set(&format!("{FIELD_PREFIX}{name}"), value);
        }
        front.render(&self.body)
    }

    /// The file name: the id, then the slug of the title.
    pub fn file_name(&self) -> String {
        let mut slug = String::new();
        for c in self.title.chars().flat_map(char::to_lowercase) {
            if c.is_ascii_alphanumeric() {
                slug.push(c);
            } else if !slug.is_empty() && !slug.ends_with('-') {
                slug.push('-');
            }
        }
        let slug = slug.trim_end_matches('-');
        let slug = &slug[..slug.len().min(40)];
        let slug = slug.trim_end_matches('-');
        if slug.is_empty() {
            format!("{}.md", self.id)
        } else {
            format!("{}-{slug}.md", self.id)
        }
    }
}

/// An id of the `after` list: plain, or a JSON string.
fn id_entry(line: &str) -> Result<String, Error> {
    if line.starts_with('"') {
        serde_json::from_str(line).map_err(|e| Error::Invalid(format!("bad `after` entry: {e}")))
    } else {
        Ok(line.to_owned())
    }
}

fn id_text(id: &str) -> String {
    if !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        id.to_owned()
    } else {
        serde_json::to_string(id).expect("a string serializes")
    }
}

pub(super) fn json_list<T: for<'de> Deserialize<'de>>(
    front: &Frontmatter,
    key: &str,
) -> Result<Vec<T>, Error> {
    front
        .list(key)
        .iter()
        .map(|line| {
            serde_json::from_str(line)
                .map_err(|e| Error::Invalid(format!("bad `{key}` entry: {e}")))
        })
        .collect()
}

pub(super) fn json_items<T: Serialize>(items: &[T]) -> Vec<String> {
    items
        .iter()
        .map(|item| serde_json::to_string(item).expect("an entry serializes"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_written_on_one_line_is_refused_not_read_as_empty() {
        let text = "---\nid: bbb2\ntitle: B\nstatus: todo\nrank: b\nafter: [aaa1]\n---\n";
        let error = Item::parse(text).unwrap_err().to_string();
        assert!(error.contains("`after` is a list"), "{error}");
    }

    #[test]
    fn round_trips() {
        let item = Item {
            id: "k7m2".into(),
            title: "Add the \"login\" page".into(),
            status: Status::Doing,
            milestone: Some("m1".into()),
            rank: "n".into(),
            after: vec!["a1b2".into(), "c3d4".into()],
            criteria: vec![
                Criterion {
                    text: "it shows".into(),
                    proof: Some("shot.png".into()),
                },
                Criterion {
                    text: "it hides".into(),
                    proof: None,
                },
            ],
            links: vec![Link {
                kind: LinkKind::Pr,
                url: "https://x/1".into(),
            }],
            body: "Free *text*\n".into(),
            parent: Some("p1".into()),
            priority: Some(Priority::Urgent),
            estimate: Some(Estimate::from_halves(3)),
            labels: vec!["front end".into(), "api".into()],
            iteration: Some("2026-W50".into()),
            lane: Some("web".into()),
            fields: BTreeMap::from([("client".into(), "Acme".into())]),
            sheet: full_sheet(),
            layout: Layout::default(),
        };
        assert_eq!(Item::parse(&item.render()).unwrap(), item);
        assert_eq!(item.file_name(), "k7m2-add-the-login-page.md");
    }

    #[test]
    fn an_old_file_is_written_back_to_the_byte_and_unknown_keys_survive() {
        let old = "---\nid: k7m2\ntitle: \"Hello world\"\nstatus: todo\nmilestone: m1\nrank: n\nafter:\n  - a1b2\n---\nBody\n";
        assert_eq!(Item::parse(old).unwrap().render(), old);
        let odd =
            "---\nid: k7m2\nmystery: 42\ntitle: T\nstatus: todo\nrank: n\nowner: \"x y\"\n---\n";
        let mut item = Item::parse(odd).unwrap();
        assert_eq!(item.render(), odd);
        item.status = Status::Doing;
        item.priority = Some(Priority::High);
        let text = item.render();
        assert!(
            text.contains("mystery: 42\n") && text.contains("owner: \"x y\"\n"),
            "{text}"
        );
        assert!(text.starts_with("---\nid: k7m2\nmystery: 42\ntitle: T\nstatus: doing\n"));
        item.priority = None;
        assert_eq!(item.render().replace("doing", "todo"), odd);
    }

    #[test]
    fn estimates_are_half_days_and_bad_fields_are_refused() {
        assert_eq!("0.5".parse(), Ok(Estimate::from_halves(1)));
        assert_eq!("3".parse::<Estimate>().unwrap().to_string(), "3");
        assert_eq!("1.5".parse::<Estimate>().unwrap().days(), 1.5);
        assert!("1.3".parse::<Estimate>().is_err());
        for bad in ["priority: soon", "estimate: lots", "iteration: 2026-50"] {
            let text = format!("---\nid: a\ntitle: t\nstatus: todo\nrank: n\n{bad}\n---\n");
            assert!(Item::parse(&text).is_err(), "{bad}");
        }
    }

    fn full_sheet() -> Sheet {
        use super::super::sheet::{Decision, SkillUse, Subtask};
        Sheet {
            goal: Some("Sign in with a \"magic\" link".into()),
            out_of_scope: vec!["passwords".into(), "SSO, for now".into()],
            assumptions: vec!["mail is sent".into()],
            verify: Some("cargo test -p auth".into()),
            subtasks: vec![
                Subtask {
                    title: "Send the mail".into(),
                    after: vec![],
                },
                Subtask {
                    title: "Check the link".into(),
                    after: vec!["Send the mail".into()],
                },
            ],
            decisions: vec![Decision {
                question: "How long is a link valid?".into(),
                options: vec!["15 min".into(), "1 h".into()],
                recommended: Some("15 min".into()),
                reversible: true,
                why: Some("safer".into()),
                answer: Some("1 h".into()),
                due_at: None,
                asked_by: None,
            }],
            review: Some(false),
            review_reason: Some("small".into()),
            budget_tokens: Some(40000),
            skills_used: vec![SkillUse {
                name: "verify".into(),
                tokens: Some(1200),
            }],
            framed_subtasks: Some(1),
            framed_goal: Some("goal".into()),
            planned_goal: Some("goal".into()),
            decided_dependencies: vec!["axe-core 4".into()],
        }
    }

    #[test]
    fn framing_and_ready_are_todo_with_a_stage_for_an_old_reader() {
        let old = "---\nid: a\ntitle: t\nstatus: todo\nrank: n\n---\n";
        let mut item = Item::parse(old).unwrap();
        assert_eq!(item.status, Status::Todo);
        assert_eq!(item.sheet, Sheet::default());
        for status in [Status::Framing, Status::Ready] {
            item.status = status;
            let text = item.render();
            assert!(
                text.contains(&format!("status: todo\nrank: n\nstage: {status}\n")),
                "{text}"
            );
            assert_eq!(Item::parse(&text).unwrap().status, status);
        }
        // Written straight, the new statuses read too; a stage is ignored past `todo`.
        let direct = old.replace("todo", "ready");
        assert_eq!(Item::parse(&direct).unwrap().status, Status::Ready);
        let moved = old
            .replace("todo", "doing")
            .replace("rank: n\n", "rank: n\nstage: framing\n");
        let mut item = Item::parse(&moved).unwrap();
        assert_eq!(item.status, Status::Doing);
        item.status = Status::Todo;
        assert_eq!(item.render(), old);
        assert!(Item::parse(&old.replace("rank: n\n", "rank: n\nstage: soon\n")).is_err());
    }

    #[test]
    fn a_sheet_survives_a_rewrite_and_criteria_may_be_bare_text() {
        let text = "---\nid: a\ntitle: t\nstatus: todo\nrank: n\ncriteria:\n  - \"it works\"\ngoal: \"Do it\"\nsubtasks:\n  - {\"title\":\"One\"}\nreview: true\n---\n";
        let mut item = Item::parse(text).unwrap();
        assert_eq!(item.criteria[0].text, "it works");
        assert_eq!(item.sheet.goal.as_deref(), Some("Do it"));
        assert_eq!(item.sheet.review, Some(true));
        item.title = "u".into();
        let again = Item::parse(&item.render()).unwrap();
        assert_eq!(again.sheet, item.sheet);
        assert!(Item::parse(&text.replace("review: true\n", "decisions: [x]\n")).is_err());
    }

    #[test]
    fn transitions_go_through_framing_then_ready() {
        use Status::*;
        assert!(Proposed.can_become(Framing) && Framing.can_become(Ready));
        assert!(Ready.can_become(Doing) && Framing.can_become(Proposed));
        assert!(Doing.can_become(Proposed) && Todo.can_become(Ready));
        assert!(!Proposed.can_become(Ready));
        assert!(!Framing.can_become(Doing) && !Framing.can_become(Done));
        assert!(!Done.can_become(Ready) && !Doing.can_become(Framing));
        assert!(Todo.can_become(Doing) && Done.can_become(Todo));
    }

    #[test]
    fn rejects_an_unknown_status() {
        let text = "---\nid: a\ntitle: t\nstatus: nope\nrank: n\n---\n";
        assert!(
            Item::parse(text)
                .unwrap_err()
                .to_string()
                .contains("invalid status")
        );
    }
}
