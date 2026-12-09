//! The frontmatter of a tracked file: the YAML subset tmrw writes, `key: value` lines and lists of
//! one-line JSON objects (`  - {"text": "…"}`). A value is plain when it is made of letters,
//! digits, `_` and `-`, a JSON string otherwise. The Markdown body after it is kept as it is.

use std::fmt::Write as _;

use crate::Error;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Entry {
    Scalar(String),
    List(Vec<String>),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Frontmatter {
    entries: Vec<(String, Entry)>,
}

impl Frontmatter {
    /// The frontmatter and the body of `text`.
    pub fn split(text: &str) -> Result<(Self, &str), Error> {
        let invalid = |why: &str| Error::Invalid(why.to_owned());
        let rest = text
            .strip_prefix("---\n")
            .ok_or_else(|| invalid("no frontmatter"))?;
        let mut offset = 0;
        let mut front = Self::default();
        for line in rest.split_inclusive('\n') {
            offset += line.len();
            let line = line.trim_end();
            if line == "---" {
                return Ok((front, &rest[offset..]));
            }
            front.read_line(line)?;
        }
        Err(invalid("frontmatter is not closed"))
    }

    fn read_line(&mut self, line: &str) -> Result<(), Error> {
        let invalid = |why: String| Error::Invalid(why);
        if line.trim().is_empty() {
            return Ok(());
        }
        if let Some(item) = line.trim_start().strip_prefix("- ") {
            return match self.entries.last_mut() {
                Some((_, Entry::List(items))) => {
                    items.push(item.trim().to_owned());
                    Ok(())
                }
                _ => Err(invalid(format!("list item outside a list: {line}"))),
            };
        }
        let (key, value) = line
            .split_once(':')
            .ok_or_else(|| invalid(format!("not a `key: value` line: {line}")))?;
        let value = value.trim();
        let entry = if value.is_empty() {
            Entry::List(Vec::new())
        } else if value.starts_with('"') {
            let text = serde_json::from_str(value)
                .map_err(|e| invalid(format!("bad string for `{key}`: {e}")))?;
            Entry::Scalar(text)
        } else {
            Entry::Scalar(value.to_owned())
        };
        self.entries.push((key.trim().to_owned(), entry));
        Ok(())
    }

    pub fn scalar(&self, key: &str) -> Option<&str> {
        self.entries.iter().find_map(|(k, e)| match e {
            Entry::Scalar(value) if k == key => Some(value.as_str()),
            _ => None,
        })
    }

    pub fn list(&self, key: &str) -> &[String] {
        self.entries
            .iter()
            .find_map(|(k, e)| match e {
                Entry::List(items) if k == key => Some(items.as_slice()),
                _ => None,
            })
            .unwrap_or(&[])
    }

    pub fn set(&mut self, key: &str, value: &str) {
        self.put(key, Entry::Scalar(value.to_owned()));
    }

    pub fn set_list(&mut self, key: &str, items: Vec<String>) {
        self.put(key, Entry::List(items));
    }

    /// Sets `key` to `value`, or drops it when `value` is `None`.
    pub fn set_opt(&mut self, key: &str, value: Option<&str>) {
        match value {
            Some(value) => self.set(key, value),
            None => self.remove(key),
        }
    }

    /// Sets the list `key`, or drops it when `items` is empty (the key keeps its place when set).
    pub fn set_list_opt(&mut self, key: &str, items: Vec<String>) {
        if items.is_empty() {
            self.remove(key);
        } else {
            self.set_list(key, items);
        }
    }

    pub fn remove(&mut self, key: &str) {
        self.entries.retain(|(k, _)| k != key);
    }

    /// The keys, in file order.
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.entries.iter().map(|(key, _)| key.as_str())
    }

    fn put(&mut self, key: &str, entry: Entry) {
        match self.entries.iter_mut().find(|(k, _)| k == key) {
            Some((_, slot)) => *slot = entry,
            None => self.entries.push((key.to_owned(), entry)),
        }
    }

    /// The file: the frontmatter between its `---` lines, then `body`.
    pub fn render(&self, body: &str) -> String {
        let mut out = String::from("---\n");
        for (key, entry) in &self.entries {
            match entry {
                Entry::Scalar(value) => {
                    let _ = writeln!(out, "{key}: {}", scalar_text(value));
                }
                Entry::List(items) if items.is_empty() => {}
                Entry::List(items) => {
                    let _ = writeln!(out, "{key}:");
                    for item in items {
                        let _ = writeln!(out, "  - {item}");
                    }
                }
            }
        }
        out.push_str("---\n");
        out.push_str(body);
        out
    }
}

fn scalar_text(value: &str) -> String {
    let plain = !value.is_empty()
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if plain {
        value.to_owned()
    } else {
        serde_json::to_string(value).expect("a string serializes")
    }
}

#[cfg(test)]
mod tests {
    use super::Frontmatter;

    #[test]
    fn round_trips_and_keeps_the_body() {
        let mut front = Frontmatter::default();
        front.set("id", "k7m2");
        front.set("title", "Fix: \"login\" — now");
        front.set_list("links", vec![r#"{"kind":"pr","url":"u"}"#.into()]);
        let text = front.render("# Body\n\n---\nmore\n");
        let (read, body) = Frontmatter::split(&text).unwrap();
        assert_eq!(read, front);
        assert_eq!(body, "# Body\n\n---\nmore\n");
        assert_eq!(read.scalar("title"), Some("Fix: \"login\" — now"));
    }

    #[test]
    fn refuses_text_without_frontmatter() {
        assert!(Frontmatter::split("# nothing\n").is_err());
        assert!(Frontmatter::split("---\nid: a\n").is_err());
    }
}
