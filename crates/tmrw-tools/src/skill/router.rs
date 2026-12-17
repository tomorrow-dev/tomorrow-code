//! The local router of skills (ADR 0025): before a turn, a BM25 score between the message and
//! the name and description of each skill proposes up to three of them, without a model and
//! without I/O. The uses of the project reach it by parameter.

use std::collections::{HashMap, HashSet};

use super::SkillDef;

const K1: f64 = 1.2;
const B: f64 = 0.75;
/// What a conditional skill, made available by a file touched, adds to its score.
const PATHS_BONUS: f64 = 1.5;
/// The weight of `ln(1 + uses)` of the project over seven days.
const USES_WEIGHT: f64 = 0.3;
const SUMMARY_CHARS: usize = 120;

/// The score from which a skill is proposed, calibrated on `tests/skill_router_bench.rs`.
pub const DEFAULT_ROUTE_THRESHOLD: f64 = 6.5;

/// The most skills one turn proposes.
pub const MAX_ROUTED: usize = 3;

const STOP_WORDS: [&str; 46] = [
    "the", "and", "for", "with", "that", "this", "from", "you", "are", "not", "use", "when", "can",
    "but", "your", "its", "was", "has", "have", "into", "than", "then", "also", "any", "all", "le",
    "la", "les", "un", "une", "des", "du", "de", "et", "ou", "en", "au", "aux", "ce", "ces",
    "pour", "par", "sur", "dans", "que", "est",
];

/// What a turn asks of the router.
pub struct RouteRequest<'a> {
    /// The message of the person.
    pub text: &'a str,
    /// The terms of the phase of the step, added to the request.
    pub phase_terms: &'a [&'a str],
    /// The uses of each skill in the project over seven days.
    pub uses: &'a HashMap<String, u32>,
    /// The skills never proposed: those already loaded or proposed, and that of the phase.
    pub skip: &'a HashSet<String>,
    /// The score from which a skill is proposed.
    pub threshold: f64,
}

/// A skill the router proposes.
#[derive(Debug, Clone, PartialEq)]
pub struct RoutedSkill {
    name: String,
    summary: String,
    score: f64,
}

impl RoutedSkill {
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The first sentence of its description, cut at 120 characters.
    pub fn summary(&self) -> &str {
        &self.summary
    }

    pub fn score(&self) -> f64 {
        self.score
    }
}

fn tokens(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| word.chars().count() >= 2 && !STOP_WORDS.contains(word))
        .map(|word| match word.strip_suffix('s') {
            Some(stem) if stem.chars().count() >= 3 && !stem.ends_with('s') => stem.to_owned(),
            _ => word.to_owned(),
        })
        .collect()
}

fn summary_of(description: &str) -> String {
    let first = description.split(". ").next().unwrap_or(description).trim();
    first.chars().take(SUMMARY_CHARS).collect()
}

struct Document {
    terms: HashMap<String, u32>,
    len: f64,
}

struct Bm25Index {
    documents: Vec<Document>,
    df: HashMap<String, usize>,
    average: f64,
}

impl Bm25Index {
    fn new(texts: Vec<Vec<String>>) -> Self {
        let mut df = HashMap::<String, usize>::new();
        let documents = texts
            .into_iter()
            .map(|words| {
                let len = words.len() as f64;
                let mut terms = HashMap::<String, u32>::new();
                for word in words {
                    *terms.entry(word).or_default() += 1;
                }
                for term in terms.keys() {
                    *df.entry(term.clone()).or_default() += 1;
                }
                Document { terms, len }
            })
            .collect::<Vec<_>>();
        let average = documents.iter().map(|d| d.len).sum::<f64>() / documents.len().max(1) as f64;
        Self {
            documents,
            df,
            average: average.max(1.0),
        }
    }

    fn score(&self, document: usize, query: &[String]) -> f64 {
        let doc = &self.documents[document];
        let n = self.documents.len() as f64;
        query
            .iter()
            .filter_map(|term| {
                let tf = f64::from(*doc.terms.get(term)?);
                let df = *self.df.get(term)? as f64;
                let idf = (1.0 + (n - df + 0.5) / (df + 0.5)).ln();
                Some(idf * tf * (K1 + 1.0) / (tf + K1 * (1.0 - B + B * doc.len / self.average)))
            })
            .sum()
    }
}

/// Up to three of `defs`, the best scores at or above the threshold.
pub(super) fn route(defs: &[SkillDef], request: &RouteRequest<'_>) -> Vec<RoutedSkill> {
    let mut routed = candidates(defs, request, usize::MAX);
    routed.retain(|skill| skill.score >= request.threshold);
    routed.truncate(MAX_ROUTED);
    routed
}

/// The `limit` best skills of `defs` whose score is above zero, the threshold ignored.
pub(super) fn candidates(
    defs: &[SkillDef],
    request: &RouteRequest<'_>,
    limit: usize,
) -> Vec<RoutedSkill> {
    let mut seen = HashSet::new();
    let query = tokens(request.text)
        .into_iter()
        .chain(request.phase_terms.iter().flat_map(|term| tokens(term)))
        .filter(|term| seen.insert(term.clone()))
        .collect::<Vec<_>>();
    if query.is_empty() {
        return Vec::new();
    }
    let index = Bm25Index::new(
        defs.iter()
            .map(|def| tokens(&format!("{} {}", def.name(), def.description())))
            .collect(),
    );
    let mut routed = defs
        .iter()
        .enumerate()
        .filter(|(_, def)| !request.skip.contains(def.name()))
        .filter_map(|(at, def)| {
            let text = index.score(at, &query);
            if text <= 0.0 {
                return None;
            }
            let paths = if def.is_conditional() {
                PATHS_BONUS
            } else {
                0.0
            };
            let uses = request.uses.get(def.name()).copied().unwrap_or(0);
            let score = text + paths + USES_WEIGHT * f64::from(uses).ln_1p();
            Some(RoutedSkill {
                name: def.name().to_owned(),
                summary: summary_of(def.description()),
                score,
            })
        })
        .collect::<Vec<_>>();
    routed.sort_by(|a, b| {
        b.score
            .total_cmp(&a.score)
            .then_with(|| a.name.cmp(&b.name))
    });
    routed.truncate(limit);
    routed
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::skill::Form;

    fn def(name: &str, description: &str, paths: &str) -> SkillDef {
        let header = if paths.is_empty() {
            String::new()
        } else {
            format!("paths: {paths}\n")
        };
        SkillDef::parse(
            &format!("---\nname: {name}\ndescription: {description}\n{header}---\nbody"),
            name,
            PathBuf::from(format!("{name}/SKILL.md")),
            Form::Skill,
        )
    }

    fn defs() -> Vec<SkillDef> {
        vec![
            def(
                "debug",
                "Find the root cause of a crash or a failing test, then fix it. Not for style.",
                "",
            ),
            def(
                "testing",
                "Write tests first, red then green, with cargo test or vitest.",
                "",
            ),
            def(
                "commit",
                "Commit small conventional commits and explain why.",
                "",
            ),
            def("rust-api", "Public API guidelines of a crate.", "**/*.rs"),
        ]
    }

    fn request<'a>(
        text: &'a str,
        uses: &'a HashMap<String, u32>,
        skip: &'a HashSet<String>,
    ) -> RouteRequest<'a> {
        RouteRequest {
            text,
            phase_terms: &[],
            uses,
            skip,
            threshold: 1.0,
        }
    }

    #[test]
    fn the_best_match_comes_first() {
        let (uses, skip) = (HashMap::new(), HashSet::new());
        let routed = route(
            &defs(),
            &request("the test is failing with a crash", &uses, &skip),
        );
        assert_eq!(routed[0].name(), "debug");
        assert_eq!(
            routed[0].summary(),
            "Find the root cause of a crash or a failing test, then fix it"
        );
    }

    #[test]
    fn nothing_under_the_threshold_and_at_most_three() {
        let (uses, skip) = (HashMap::new(), HashSet::new());
        assert!(route(&defs(), &request("zzz qqq", &uses, &skip)).is_empty());
        let mut all = request(
            "crash test commit failing tests explain public api",
            &uses,
            &skip,
        );
        all.threshold = 0.1;
        assert_eq!(route(&defs(), &all).len(), 3);
    }

    #[test]
    fn the_candidates_ignore_the_threshold_and_keep_the_best_few() {
        let (uses, skip) = (HashMap::new(), HashSet::new());
        let mut asked = request(
            "crash test commit failing tests explain public api",
            &uses,
            &skip,
        );
        asked.threshold = 1000.0;
        assert!(route(&defs(), &asked).is_empty());
        let found = candidates(&defs(), &asked, 2);
        assert_eq!(found.len(), 2);
        assert!(found[0].score() >= found[1].score() && found[1].score() > 0.0);
    }

    #[test]
    fn a_skipped_skill_is_not_proposed() {
        let uses = HashMap::new();
        let skip = HashSet::from(["debug".to_owned()]);
        let routed = route(&defs(), &request("failing test crash", &uses, &skip));
        assert!(routed.iter().all(|r| r.name() != "debug"));
    }

    #[test]
    fn a_conditional_skill_gets_the_paths_bonus() {
        let (uses, skip) = (HashMap::new(), HashSet::new());
        let plain = vec![def("rust-api", "Public API guidelines of a crate.", "")];
        let conditional = defs().split_off(3);
        let mut query = request("api guidelines", &uses, &skip);
        query.threshold = 0.0;
        let (a, b) = (route(&plain, &query), route(&conditional, &query));
        assert!((b[0].score() - a[0].score() - PATHS_BONUS).abs() < 1e-9);
    }

    #[test]
    fn the_uses_of_the_project_raise_the_score() {
        let skip = HashSet::new();
        let (none, used) = (HashMap::new(), HashMap::from([("commit".to_owned(), 9)]));
        let (a, b) = (
            route(&defs(), &request("commit", &none, &skip)),
            route(&defs(), &request("commit", &used, &skip)),
        );
        assert!(b[0].score() > a[0].score());
    }
}
