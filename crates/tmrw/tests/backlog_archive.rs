//! `docs/backlog.md` is an archive, read-only since 2026-12-09 (P17): the backlog of this
//! repository is `.tmrw/backlog`. This fails when the archive changes, loses its banner, or when
//! code or an instruction writes in it.

use std::path::{Path, PathBuf};

const BANNER: &str = "> **Archive en lecture seule";
/// FNV-1a of the archive below its banner. Changing the archive on purpose changes this too.
const BODY_HASH: u64 = 17_262_704_902_340_471_533;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn files(dir: &Path, extension: &str, found: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            files(&path, extension, found);
        } else if path.extension().is_some_and(|found| found == extension) {
            found.push(path);
        }
    }
}

fn fnv(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

#[test]
fn the_archive_keeps_its_banner_and_its_text() {
    let text = std::fs::read_to_string(root().join("docs/backlog.md")).unwrap();
    let (head, body) = text.split_once("\n\n").unwrap();
    let (banner, kept) = body.split_once("\n\n").unwrap();
    assert_eq!(head, "# Backlog");
    assert!(
        banner.starts_with(BANNER),
        "the banner of the archive is gone"
    );
    assert_eq!(
        fnv(kept),
        BODY_HASH,
        "docs/backlog.md changed: it is an archive, the backlog is .tmrw/backlog"
    );
}

#[test]
fn no_code_writes_in_the_archive() {
    let mut sources = Vec::new();
    files(&root().join("crates"), "rs", &mut sources);
    let writes = [
        "fs::write",
        "File::create",
        "OpenOptions",
        "fs::rename",
        "write_all",
        ".store(",
    ];
    let mut found = Vec::new();
    for path in sources {
        let relative = path.strip_prefix(root()).unwrap().to_owned();
        let in_tests = relative
            .components()
            .any(|part| part.as_os_str() == "tests" || part.as_os_str() == "tests.rs");
        if in_tests || relative.ends_with("backlog_archive.rs") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        let code = text.split("#[cfg(test)]").next().unwrap_or_default();
        let lines: Vec<&str> = code.lines().collect();
        for (at, line) in lines.iter().enumerate() {
            if !(line.contains("docs/backlog.md") || line.contains("BacklogFile::DEFAULT")) {
                continue;
            }
            let near = lines[at..lines.len().min(at + 5)].join("\n");
            if writes.iter().any(|write| near.contains(write)) {
                found.push(format!("{}:{}", relative.display(), at + 1));
            }
        }
    }
    assert!(
        found.is_empty(),
        "code writes in docs/backlog.md: {found:?}"
    );
}

#[test]
fn no_instruction_tells_an_agent_to_write_in_the_archive() {
    let mut texts = vec![root().join("CLAUDE.md")];
    files(&root().join("crates"), "md", &mut texts);
    files(&root().join("bench"), "sh", &mut texts);
    files(&root().join("release"), "sh", &mut texts);
    let verbs = [
        "coche",
        "cocher",
        "écri",
        "met à jour",
        "mets à jour",
        "update",
        "tick",
        "check off",
        "edit",
        "append",
        "write",
        "ajoute",
        "add ",
    ];
    let allowed = [
        "archive",
        "read-only",
        "lecture seule",
        "never",
        "ignored",
        "ignore",
    ];
    let mut found = Vec::new();
    for path in texts {
        if path.to_string_lossy().contains("/tests/") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        for (at, line) in text.lines().enumerate() {
            let line = line.to_lowercase();
            if line.contains("docs/backlog.md")
                && verbs.iter().any(|verb| line.contains(verb))
                && !allowed.iter().any(|word| line.contains(word))
            {
                found.push(format!("{}:{}", path.display(), at + 1));
            }
        }
    }
    assert!(
        found.is_empty(),
        "an instruction writes in docs/backlog.md: {found:?}"
    );
}
