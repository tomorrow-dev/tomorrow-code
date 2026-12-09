//! An item of the backlog, `.tmrw/backlog/<id>-<slug>.md`.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::Error;

use super::frontmatter::Frontmatter;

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
        for key in ["after", "criteria", "links"] {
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
        Ok(Self {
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
        })
    }

    pub fn render(&self) -> String {
        let mut front = Frontmatter::default();
        front.set("id", &self.id);
        front.set("title", &self.title);
        front.set("status", self.status.as_str());
        if let Some(milestone) = &self.milestone {
            front.set("milestone", milestone);
        }
        front.set("rank", &self.rank);
        front.set_list("after", self.after.iter().map(|id| id_text(id)).collect());
        front.set_list("criteria", json_items(&self.criteria));
        front.set_list("links", json_items(&self.links));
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
        };
        assert_eq!(Item::parse(&item.render()).unwrap(), item);
        assert_eq!(item.file_name(), "k7m2-add-the-login-page.md");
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
