//! The tests the guard runs when no plugin brings proofs: only those of what the change touched,
//! never the whole workspace. A changed file belongs to the nearest package that holds it: a
//! Cargo package is tested by `cargo test -p <name>`, a Node package with a `test` script by
//! `npm --prefix <dir> test`. A file in no package, or in a package with no tests, selects nothing.

use std::collections::BTreeSet;
use std::path::Path;

/// The test commands of the packages `files` (paths relative to `root`) belong to.
pub(super) fn commands(root: &Path, files: &[String]) -> Vec<String> {
    let mut crates = BTreeSet::new();
    let mut nodes = BTreeSet::new();
    for file in files {
        let mut dir = Path::new(file).parent();
        while let Some(rel) = dir {
            let here = root.join(rel);
            if let Some(name) = cargo_package(&here) {
                crates.insert(name);
                break;
            }
            if has_test_script(&here) {
                nodes.insert(rel.display().to_string());
                break;
            }
            dir = rel.parent();
        }
    }
    let mut commands = Vec::new();
    if !crates.is_empty() {
        let names: Vec<String> = crates.iter().map(|name| format!("-p {name}")).collect();
        commands.push(format!("cargo test {}", names.join(" ")));
    }
    for dir in nodes {
        let dir = if dir.is_empty() { ".".to_owned() } else { dir };
        commands.push(format!(
            "npm --prefix '{}' test",
            dir.replace('\'', "'\\''")
        ));
    }
    commands
}

fn cargo_package(dir: &Path) -> Option<String> {
    let manifest: toml::Table = std::fs::read_to_string(dir.join("Cargo.toml"))
        .ok()?
        .parse()
        .ok()?;
    manifest
        .get("package")?
        .get("name")?
        .as_str()
        .map(str::to_owned)
}

fn has_test_script(dir: &Path) -> bool {
    std::fs::read(dir.join("package.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .is_some_and(|package| package["scripts"]["test"].is_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(root: &Path, path: &str, text: &str) {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn a_change_selects_the_tests_of_the_packages_it_touches_only() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path();
        write(
            root,
            "Cargo.toml",
            "[workspace]\nmembers = [\"crates/a\", \"crates/b\"]\n",
        );
        write(root, "crates/a/Cargo.toml", "[package]\nname = \"alpha\"\n");
        write(root, "crates/b/Cargo.toml", "[package]\nname = \"beta\"\n");
        write(
            root,
            "web/package.json",
            "{\"scripts\": {\"test\": \"vitest\"}}",
        );
        write(root, "docs/package.json", "{\"scripts\": {}}");
        let files = |names: &[&str]| names.iter().map(|n| (*n).to_owned()).collect::<Vec<_>>();
        assert_eq!(
            commands(
                root,
                &files(&["crates/a/src/lib.rs", "crates/a/tests/x.rs"])
            ),
            ["cargo test -p alpha"]
        );
        assert_eq!(
            commands(
                root,
                &files(&["crates/b/src/m.rs", "crates/a/src/lib.rs", "web/src/x.ts"])
            ),
            ["cargo test -p alpha -p beta", "npm --prefix 'web' test"]
        );
        assert!(commands(root, &files(&["README.md", "docs/page.md", "Cargo.lock"])).is_empty());
    }
}
