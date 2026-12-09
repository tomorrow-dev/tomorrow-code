//! A milestone of the roadmap, `.tmrw/roadmap/<id>.md`.

use std::str::FromStr;

use crate::Error;

use super::frontmatter::Frontmatter;
use super::layout::Layout;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Horizon {
    Now,
    Next,
    Later,
}

impl Horizon {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Now => "now",
            Self::Next => "next",
            Self::Later => "later",
        }
    }
}

impl FromStr for Horizon {
    type Err = ();

    fn from_str(text: &str) -> Result<Self, ()> {
        [Self::Now, Self::Next, Self::Later]
            .into_iter()
            .find(|horizon| horizon.as_str() == text)
            .ok_or(())
    }
}

/// How the pilot works on the items of a milestone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PilotMode {
    Auto,
    Manual,
    Night,
}

impl PilotMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Manual => "manual",
            Self::Night => "night",
        }
    }
}

impl FromStr for PilotMode {
    type Err = ();

    fn from_str(text: &str) -> Result<Self, ()> {
        [Self::Auto, Self::Manual, Self::Night]
            .into_iter()
            .find(|mode| mode.as_str() == text)
            .ok_or(())
    }
}

/// How a milestone is going, written by the pilot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Health {
    Green,
    Amber,
    Red,
}

impl Health {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Green => "green",
            Self::Amber => "amber",
            Self::Red => "red",
        }
    }
}

impl FromStr for Health {
    type Err = ();

    fn from_str(text: &str) -> Result<Self, ()> {
        [Self::Green, Self::Amber, Self::Red]
            .into_iter()
            .find(|health| health.as_str() == text)
            .ok_or(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Milestone {
    pub id: String,
    pub title: String,
    pub horizon: Horizon,
    /// The appetite, in days.
    pub appetite: Option<u32>,
    /// The due date, `YYYY-MM-DD`.
    pub due: Option<String>,
    /// The pilot's mode for its items; the project's default when unset.
    pub pilot: Option<PilotMode>,
    /// The goal it serves (an id of the daemon's goals).
    pub goal: Option<String>,
    /// The start date, `YYYY-MM-DD`.
    pub start: Option<String>,
    /// The milestones that must end before this one starts.
    pub after: Vec<String>,
    /// Written by the pilot only.
    pub health: Option<Health>,
    pub health_note: Option<String>,
    /// The file as it was read: unknown keys and the notes below them are written back.
    pub layout: Layout,
}

impl Milestone {
    /// A milestone with nothing but what the file needs.
    pub fn new(id: String, title: String, horizon: Horizon) -> Self {
        Self {
            id,
            title,
            horizon,
            appetite: None,
            due: None,
            pilot: None,
            goal: None,
            start: None,
            after: Vec::new(),
            health: None,
            health_note: None,
            layout: Layout::default(),
        }
    }
}

impl Milestone {
    pub fn parse(text: &str) -> Result<Self, Error> {
        let (front, body) = Frontmatter::split(text)?;
        let need = |key: &str| {
            front
                .scalar(key)
                .map(str::to_owned)
                .ok_or_else(|| Error::Invalid(format!("no `{key}`")))
        };
        let horizon = need("horizon")?;
        let appetite = front
            .scalar("appetite")
            .map(|days| {
                days.parse()
                    .map_err(|_| Error::Invalid(format!("invalid appetite `{days}`")))
            })
            .transpose()?;
        let pilot = front
            .scalar("pilot")
            .map(|mode| {
                mode.parse()
                    .map_err(|()| Error::Invalid(format!("invalid pilot `{mode}`")))
            })
            .transpose()?;
        if front.scalar("after").is_some() {
            return Err(Error::Invalid(
                "`after` is a list: one `  - ` line per entry, not `after: [..]`".to_owned(),
            ));
        }
        let health = front
            .scalar("health")
            .map(|health| {
                health
                    .parse()
                    .map_err(|()| Error::Invalid(format!("invalid health `{health}`")))
            })
            .transpose()?;
        Ok(Self {
            goal: front.scalar("goal").map(str::to_owned),
            start: front.scalar("start").map(str::to_owned),
            after: front.list("after").iter().map(|id| entry(id)).collect(),
            health,
            health_note: front.scalar("health_note").map(str::to_owned),
            layout: Layout::of(front.clone(), body.to_owned()),
            id: need("id")?,
            title: need("title")?,
            horizon: horizon
                .parse()
                .map_err(|()| Error::Invalid(format!("invalid horizon `{horizon}`")))?,
            appetite,
            due: front.scalar("due").map(str::to_owned),
            pilot,
        })
    }
}

impl Milestone {
    pub fn render(&self) -> String {
        let mut front = self.layout.front().clone();
        front.set("id", &self.id);
        front.set("title", &self.title);
        front.set("horizon", self.horizon.as_str());
        front.set_opt("appetite", self.appetite.map(|d| d.to_string()).as_deref());
        front.set_opt("due", self.due.as_deref());
        front.set_opt("pilot", self.pilot.map(PilotMode::as_str));
        front.set_opt("goal", self.goal.as_deref());
        front.set_opt("start", self.start.as_deref());
        front.set_list_opt("after", self.after.iter().map(|id| text(id)).collect());
        front.set_opt("health", self.health.map(Health::as_str));
        front.set_opt("health_note", self.health_note.as_deref());
        front.render(self.layout.body())
    }
}

/// An id of the `after` list: plain, or a JSON string.
fn entry(line: &str) -> String {
    if line.starts_with('"') {
        serde_json::from_str(line).unwrap_or_else(|_| line.to_owned())
    } else {
        line.to_owned()
    }
}

fn text(id: &str) -> String {
    let plain = !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if plain {
        id.to_owned()
    } else {
        serde_json::to_string(id).expect("a string serializes")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_milestone() {
        let text = "---\nid: m1\ntitle: \"Launch\"\nhorizon: next\nappetite: 12\ndue: \"2027-01-31\"\npilot: night\n---\nNotes\n";
        let milestone = Milestone::parse(text).unwrap();
        assert_eq!(milestone.horizon, Horizon::Next);
        assert_eq!(milestone.appetite, Some(12));
        assert_eq!(milestone.due.as_deref(), Some("2027-01-31"));
        assert_eq!(milestone.pilot, Some(PilotMode::Night));
        assert_eq!(Milestone::parse(&milestone.render()).unwrap(), milestone);
        assert!(Milestone::parse("---\nid: m\ntitle: t\nhorizon: now\npilot: x\n---\n").is_err());
    }

    #[test]
    fn the_new_fields_are_optional_and_the_rest_of_the_file_survives() {
        let old = "---\nid: m1\ntitle: Launch\nhorizon: next\nappetite: 12\n---\nNotes\n";
        assert_eq!(Milestone::parse(old).unwrap().render(), old);
        let text = "---\nid: m1\ntitle: L\nhorizon: now\nowner: bob\nstart: \"2027-01-05\"\ngoal: g1\nafter:\n  - m0\nhealth: amber\nhealth_note: \"Late. Cut scope.\"\n---\nNotes\n";
        let mut milestone = Milestone::parse(text).unwrap();
        assert_eq!(milestone.after, ["m0"]);
        assert_eq!(milestone.health, Some(Health::Amber));
        assert_eq!(milestone.start.as_deref(), Some("2027-01-05"));
        milestone.health = Some(Health::Red);
        let written = milestone.render();
        assert!(written.contains("owner: bob\n") && written.contains("health: red\n"));
        assert!(written.ends_with("---\nNotes\n"));
    }
}
