//! An item of the backlog, `.tmrw/backlog/<id>-<slug>.md`.

use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::Error;

use super::frontmatter::Frontmatter;
use super::layout::Layout;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Proposed,
    Todo,
    Doing,
    Test,
    Done,
    Blocked,
}

impl Status {
    pub const ALL: [Self; 6] = [
        Self::Proposed,
        Self::Todo,
        Self::Doing,
        Self::Test,
        Self::Done,
        Self::Blocked,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Proposed => "proposed",
            Self::Todo => "todo",
            Self::Doing => "doing",
            Self::Test => "test",
            Self::Done => "done",
            Self::Blocked => "blocked",
        }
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
pub struct Criterion {
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proof: Option<String>,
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
    /// The file as it was read: the keys tmrw does not know are written back.
    pub layout: Layout,
}

impl Item {
    /// The item a file holds.
    pub fn parse(text: &str) -> Result<Self, Error> {
        let (front, body) = Frontmatter::split(text)?;
        let need = |key: &str| {
            front
                .scalar(key)
                .map(str::to_owned)
                .ok_or_else(|| Error::Invalid(format!("no `{key}`")))
        };
        for key in ["after", "criteria", "links", "labels"] {
            if front.scalar(key).is_some() {
                return Err(Error::Invalid(format!(
                    "`{key}` is a list: one `  - ` line per entry, not `{key}: [..]`"
                )));
            }
        }
        let status = need("status")?;
        let status = status
            .parse()
            .map_err(|()| Error::Invalid(format!("invalid status `{status}`")))?;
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
            body: body.to_owned(),
            layout: Layout::of(front, String::new()),
        })
    }

    pub fn render(&self) -> String {
        let mut front = self.layout.front().clone();
        front.set("id", &self.id);
        front.set("title", &self.title);
        front.set("status", self.status.as_str());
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

fn json_list<T: for<'de> Deserialize<'de>>(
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

fn json_items<T: Serialize>(items: &[T]) -> Vec<String> {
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
