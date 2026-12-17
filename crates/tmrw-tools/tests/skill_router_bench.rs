//! The bench of the local router of skills: precision and recall on labelled prompts, and the
//! latency of a route over 200 skills.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::Instant;

use serde_json::Value;
use tmrw_tools::{DEFAULT_ROUTE_THRESHOLD, Form, RouteRequest, SkillDef, Skills};

fn fixture(name: &str) -> Vec<Value> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/skill_router")
        .join(name);
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

fn skills_of(entries: &[Value]) -> Skills {
    Skills::from_defs(
        entries
            .iter()
            .map(|entry| {
                let (name, description) = (
                    entry["name"].as_str().unwrap(),
                    entry["description"].as_str().unwrap(),
                );
                SkillDef::parse(
                    &format!("---\nname: {name}\ndescription: {description}\n---\nbody"),
                    name,
                    PathBuf::from(format!("{name}/SKILL.md")),
                    Form::Skill,
                )
            })
            .collect(),
    )
}

/// (precision, recall) over every prompt at `threshold`.
fn measure(threshold: f64) -> (f64, f64) {
    let skills = skills_of(&fixture("skills.json"));
    let (uses, skip) = (HashMap::new(), HashSet::new());
    let (mut proposed, mut hit, mut expected_total) = (0.0, 0.0, 0.0);
    for case in fixture("prompts.json") {
        let expected = case["expected"]
            .as_array()
            .unwrap()
            .iter()
            .map(|name| name.as_str().unwrap().to_owned())
            .collect::<HashSet<_>>();
        let routed = skills.route(&RouteRequest {
            text: case["prompt"].as_str().unwrap(),
            phase_terms: &[],
            uses: &uses,
            skip: &skip,
            threshold,
        });
        proposed += routed.len() as f64;
        hit += routed
            .iter()
            .filter(|r| expected.contains(r.name()))
            .count() as f64;
        expected_total += expected.len() as f64;
    }
    (hit / proposed.max(1.0), hit / expected_total.max(1.0))
}

#[test]
fn the_router_is_precise_and_finds_what_it_should() {
    let (precision, recall) = measure(DEFAULT_ROUTE_THRESHOLD);
    eprintln!("threshold {DEFAULT_ROUTE_THRESHOLD}: precision {precision:.2}, recall {recall:.2}");
    assert!(precision >= 0.6, "precision {precision}");
    assert!(recall >= 0.6, "recall {recall}");
}

#[test]
#[ignore = "prints the F1 of each threshold, to calibrate the default"]
fn sweep() {
    let mut threshold = 0.5;
    while threshold <= 14.0 {
        let (p, r) = measure(threshold);
        eprintln!(
            "{threshold:.1}: p {p:.2} r {r:.2} f1 {:.3}",
            2.0 * p * r / (p + r).max(1e-9)
        );
        threshold += 0.5;
    }
}

#[test]
fn a_route_over_two_hundred_skills_takes_under_twenty_milliseconds() {
    let entries = (0..200)
        .map(|n| {
            serde_json::json!({
                "name": format!("skill-{n}"),
                "description": format!(
                    "Handle topic{n} and widget{} work with careful steps, checks and notes. Use when \
                     the person mentions subject{n}, gadget{} or tool{n}, on phrases like do the \
                     thing {n}, and when reviewing the output of the pipeline stage {n}.",
                    n % 17, n % 11
                ),
            })
        })
        .collect::<Vec<_>>();
    let skills = skills_of(&entries);
    let (uses, skip) = (HashMap::new(), HashSet::new());
    let request = RouteRequest {
        text: "please review the pipeline stage 42 and the gadget 3 notes with careful checks",
        phase_terms: &["verify", "test", "proof", "check"],
        uses: &uses,
        skip: &skip,
        threshold: DEFAULT_ROUTE_THRESHOLD,
    };
    skills.route(&request);
    let start = Instant::now();
    for _ in 0..10 {
        skills.route(&request);
    }
    let each = start.elapsed() / 10;
    assert!(each.as_millis() < 20, "{each:?} per route");
}
