//! Reading a manifest by section: which added line names a dependency, and which lock change
//! brings external code.

/// What a manifest file is written in, from its name.
enum Kind {
    Toml,
    Json,
    Other,
}

/// A manifest at its post-change state, with the section each line sits in.
pub(super) struct Manifest {
    kind: Kind,
    sections: Vec<Option<String>>,
}

const JSON_SECTIONS: [&str; 4] = [
    "dependencies",
    "devDependencies",
    "peerDependencies",
    "optionalDependencies",
];

impl Manifest {
    pub(super) fn read(path: &str, text: &str) -> Self {
        let kind = if path.ends_with("package.json") {
            Kind::Json
        } else if path.ends_with("Cargo.toml") || path.ends_with("pyproject.toml") {
            Kind::Toml
        } else {
            Kind::Other
        };
        let mut sections = Vec::new();
        let mut stack: Vec<String> = Vec::new();
        let mut header: Option<String> = None;
        for line in text.lines() {
            let trimmed = line.trim();
            match kind {
                Kind::Toml => {
                    if trimmed.starts_with('[') {
                        header = Some(trimmed.trim_matches(['[', ']']).trim().to_owned());
                    }
                    sections.push(header.clone());
                }
                Kind::Json => {
                    sections.push(stack.last().cloned());
                    if trimmed.ends_with('{') && trimmed.starts_with('"') {
                        let key = trimmed.trim_start_matches('"').split('"').next();
                        stack.push(key.unwrap_or_default().to_owned());
                    } else if trimmed.ends_with('{') {
                        stack.push(String::new());
                    } else {
                        for _ in trimmed.chars().take_while(|c| *c == '}') {
                            stack.pop();
                        }
                    }
                }
                Kind::Other => sections.push(None),
            }
        }
        Self { kind, sections }
    }

    /// `name version` when line `line` (from 1), whose text is `text`, sits in a dependency section.
    pub(super) fn dependency_at(&self, line: usize, text: &str) -> Option<String> {
        let in_section = match self.kind {
            Kind::Other => true,
            Kind::Toml => self
                .sections
                .get(line.checked_sub(1)?)?
                .as_deref()
                .is_some_and(|section| section.ends_with("dependencies")),
            Kind::Json => self
                .sections
                .get(line.checked_sub(1)?)?
                .as_deref()
                .is_some_and(|section| JSON_SECTIONS.contains(&section)),
        };
        if in_section {
            dependency(text)
        } else {
            None
        }
    }
}

/// The lines a `git diff -U0` adds, with their number in the new file.
pub(super) fn added_lines(diff: &str) -> Vec<(usize, &str)> {
    let mut lines = Vec::new();
    let mut next = 0;
    for line in diff.lines() {
        if let Some(header) = line.strip_prefix("@@ ") {
            next = header
                .split(" +")
                .nth(1)
                .and_then(|plus| plus.split([',', ' ']).next())
                .and_then(|n| n.parse().ok())
                .unwrap_or(0);
        } else if let Some(text) = line.strip_prefix('+') {
            if !line.starts_with("+++") {
                lines.push((next, text));
                next += 1;
            }
        }
    }
    lines
}

/// Whether the lines added to a lock file bring code from outside the project: for `Cargo.lock`,
/// a registry or git source, or a checksum; any change to another lock does.
pub(super) fn locks_external(lock_path: &str, added: &[&str]) -> bool {
    if !lock_path.ends_with("Cargo.lock") {
        return true;
    }
    added.iter().any(|line| {
        line.starts_with("source = \"registry+")
            || line.starts_with("source = \"git+")
            || line.starts_with("checksum = ")
    })
}

/// `name version` from a line a manifest adds (`"name": "^1.2"`, `name = "1.2"`,
/// `name = { version = "1.2" … }`); `None` for any other line.
fn dependency(line: &str) -> Option<String> {
    let (name, rest) = line.split_once([':', '='])?;
    let name = name.trim().trim_matches('"');
    if name.is_empty() || name.contains(' ') || name == "version" || name == "name" {
        return None;
    }
    let rest = rest.trim().trim_end_matches(',');
    let version = match rest.strip_prefix('{') {
        Some(table) => table.split_once("version")?.1.split('"').nth(1)?,
        None => rest.strip_prefix('"')?.split('"').next()?,
    };
    let version = version.trim_start_matches(['^', '~', '=']);
    version
        .starts_with(|c: char| c.is_ascii_digit())
        .then(|| format!("{name} {version}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(path: &str, text: &str, line: usize) -> Option<String> {
        Manifest::read(path, text).dependency_at(line, text.lines().nth(line - 1).unwrap())
    }

    #[test]
    fn package_keys_are_no_dependency() {
        let text = "[package]\nedition = \"2021\"\nrust-version = \"1.80\"\n";
        assert_eq!(at("Cargo.toml", text, 2), None);
        assert_eq!(at("Cargo.toml", text, 3), None);
    }

    #[test]
    fn dependency_sections_count() {
        let text = "[target.'cfg(unix)'.dependencies]\nserde = \"1\"\n[workspace.dependencies]\nlibc = \"0.2\"\n";
        assert_eq!(at("Cargo.toml", text, 2).as_deref(), Some("serde 1"));
        assert_eq!(at("Cargo.toml", text, 4).as_deref(), Some("libc 0.2"));
    }

    #[test]
    fn package_json_reads_only_dependency_objects() {
        let text = "{\n  \"version\": \"1.0.0\",\n  \"scripts\": {\n    \"a\": \"1\"\n  },\n  \"devDependencies\": {\n    \"react\": \"^18\"\n  }\n}\n";
        assert_eq!(at("package.json", text, 2), None);
        assert_eq!(at("package.json", text, 4), None);
        assert_eq!(at("package.json", text, 7).as_deref(), Some("react 18"));
    }

    #[test]
    fn added_lines_follow_each_hunk() {
        let diff =
            "diff --git a/x b/x\n--- a/x\n+++ b/x\n@@ -1,0 +2,2 @@\n+a\n+b\n@@ -5 +9 @@\n-c\n+d\n";
        assert_eq!(added_lines(diff), vec![(2, "a"), (3, "b"), (9, "d")]);
    }

    #[test]
    fn a_cargo_lock_needs_an_external_package() {
        assert!(!locks_external(
            "Cargo.lock",
            &["name = \"mdtoc\"", "version = \"0.1.0\""]
        ));
        assert!(locks_external(
            "Cargo.lock",
            &["source = \"registry+https://x\""]
        ));
        assert!(locks_external("Cargo.lock", &["checksum = \"ab\""]));
        assert!(locks_external("yarn.lock", &[]));
    }
}
