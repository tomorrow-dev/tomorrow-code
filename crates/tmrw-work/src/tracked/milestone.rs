//! A milestone of the roadmap, `.tmrw/roadmap/<id>.md`.

use std::str::FromStr;

use crate::Error;

use super::frontmatter::Frontmatter;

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
}

impl Milestone {
    pub fn parse(text: &str) -> Result<Self, Error> {
        let (front, _) = Frontmatter::split(text)?;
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
        Ok(Self {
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
        let mut front = Frontmatter::default();
        front.set("id", &self.id);
        front.set("title", &self.title);
        front.set("horizon", self.horizon.as_str());
        if let Some(days) = self.appetite {
            front.set("appetite", &days.to_string());
        }
        if let Some(due) = &self.due {
            front.set("due", due);
        }
        if let Some(pilot) = self.pilot {
            front.set("pilot", pilot.as_str());
        }
        front.render("")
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
}
