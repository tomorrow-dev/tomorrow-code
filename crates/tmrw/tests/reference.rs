//! The reference in `docs/reference/` is what `tmrw docs reference` renders from the code: a
//! command, a setting or a hook event that changes fails here until the pages are written again.

#[test]
fn the_committed_reference_matches_the_code() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/reference");
    let stale: Vec<&str> = tmrw::reference::pages()
        .iter()
        .filter(|(name, page)| std::fs::read_to_string(dir.join(name)).ok().as_ref() != Some(page))
        .map(|(name, _)| *name)
        .collect();
    assert!(
        stale.is_empty(),
        "docs/reference/{{{}}} differ from the code: run `tmrw docs reference` and commit",
        stale.join(",")
    );
}

#[test]
fn the_committed_pages_of_the_skill_match_the_code() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(tmrw::reference::skill::DIR);
    let stale: Vec<&str> = tmrw::reference::skill::SkillReference::pages()
        .iter()
        .filter(|(name, page)| std::fs::read_to_string(dir.join(name)).ok().as_ref() != Some(page))
        .map(|(name, _)| *name)
        .collect();
    assert!(
        stale.is_empty(),
        "{}/{{{}}} differ from the code: run `tmrw docs reference` and commit",
        tmrw::reference::skill::DIR,
        stale.join(",")
    );
}

#[test]
fn every_field_of_the_tomorrow_spec_is_named_in_the_skill() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let spec =
        std::fs::read_to_string(root.join("docs/internal/specs/3-tomorrow-fields.md")).unwrap();
    let reference = std::fs::read_to_string(
        root.join("crates/tmrw-tools/src/skill/bundled/tmrw/references/tomorrow-fields.md"),
    )
    .unwrap();
    let fields: std::collections::BTreeSet<&str> = spec
        .lines()
        .filter_map(|line| line.strip_prefix("- **`"))
        .filter_map(|rest| rest.split_once('`').map(|(name, _)| name))
        .collect();
    assert!(!fields.is_empty());
    let missing: Vec<&&str> = fields
        .iter()
        .filter(|name| !reference.contains(*name))
        .collect();
    assert!(missing.is_empty(), "tomorrow-fields.md lacks {missing:?}");
}
