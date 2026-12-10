//! The optional, tailored setup of a project: a read-only analysis of its repository (stack, tests,
//! CI, team rules, existing tickets, sensitive zones), at most five questions drawn from what was
//! found, and the answers kept in `.tmrw/setup.json` of the repository. Nothing here is required,
//! and nothing is written in the files of other tools.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use tmrw_web_types::{AutonomyChoice, SetupEvidence, SetupGit, SetupQuestion, SetupReport};

const MAX_QUESTIONS: usize = 5;
/// How much of a file is read to look for a word or count lines.
const READ_LIMIT: u64 = 256 * 1024;
const SAVED: &str = ".tmrw/setup.json";

/// A file or folder found in the repository: where, relative to its root.
type Place = String;

/// What the analysis found in a repository, read once.
#[derive(Debug, Default)]
struct Findings {
    stack: Vec<&'static str>,
    /// The command that runs the tests, and the file that told.
    tests: Option<(String, Place)>,
    /// A CI configuration, and whether it deploys by itself.
    ci: Option<Place>,
    deploys: Option<Place>,
    owners: Option<Place>,
    /// A rule about commit messages, and where it is written.
    commits: Option<Place>,
    /// Zones whose change deserves a look: migrations, infrastructure, production configuration.
    sensitive: Vec<Place>,
    /// A file that already holds tickets, and how many lines look like one.
    tickets: Option<(Place, usize)>,
}

impl Findings {
    fn read(root: &Path) -> Self {
        let mut found = Self::default();
        found.stack_and_tests(root);
        found.ci_and_deploy(root);
        found.owners = first_file(
            root,
            &["CODEOWNERS", ".github/CODEOWNERS", "docs/CODEOWNERS"],
        );
        found.commits = commit_rule(root);
        found.sensitive = [
            "migrations",
            "prisma/migrations",
            "supabase/migrations",
            "db/migrate",
            "infra",
            "terraform",
            "deploy",
            "k8s",
            ".env.production",
        ]
        .iter()
        .filter(|path| root.join(path).exists())
        .map(|path| (*path).to_owned())
        .collect();
        found.tickets = tickets(root);
        found
    }

    fn stack_and_tests(&mut self, root: &Path) {
        let has = |name: &str| root.join(name).is_file();
        if has("Cargo.toml") {
            self.stack.push("rust");
            self.tests
                .get_or_insert_with(|| ("cargo test".to_owned(), "Cargo.toml".to_owned()));
        }
        if let Some(manifest) = read_text(&root.join("package.json")) {
            self.stack.push("node");
            if manifest.contains("\"test\"") {
                let runner = if has("pnpm-lock.yaml") {
                    "pnpm test"
                } else if has("yarn.lock") {
                    "yarn test"
                } else {
                    "npm test"
                };
                self.tests
                    .get_or_insert_with(|| (runner.to_owned(), "package.json".to_owned()));
            }
        }
        if has("pyproject.toml") || has("requirements.txt") {
            self.stack.push("python");
            if root.join("tests").is_dir() {
                self.tests
                    .get_or_insert_with(|| ("pytest".to_owned(), "tests".to_owned()));
            }
        }
        if has("go.mod") {
            self.stack.push("go");
            self.tests
                .get_or_insert_with(|| ("go test ./...".to_owned(), "go.mod".to_owned()));
        }
        if has("Gemfile") {
            self.stack.push("ruby");
        }
        if has("pom.xml") || has("build.gradle") || has("build.gradle.kts") {
            self.stack.push("java");
        }
    }

    fn ci_and_deploy(&mut self, root: &Path) {
        let mut files: Vec<PathBuf> = std::fs::read_dir(root.join(".github/workflows"))
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                path.extension()
                    .is_some_and(|ext| ext == "yml" || ext == "yaml")
            })
            .collect();
        files.sort();
        files.push(root.join(".gitlab-ci.yml"));
        for file in files {
            let Some(text) = read_text(&file) else {
                continue;
            };
            let place = relative(root, &file);
            self.ci.get_or_insert_with(|| place.clone());
            if text.to_lowercase().contains("deploy") {
                self.deploys.get_or_insert(place);
            }
        }
    }

    /// The questions these findings lead to, five at most, the autonomy first.
    fn questions(&self) -> Vec<SetupQuestion> {
        let mut questions = vec![SetupQuestion {
            id: "autonomy".to_owned(),
            evidence: self.deploys.as_ref().map_or_else(
                || self.ci.iter().map(|place| seen("ci", "", place)).collect(),
                |place| vec![seen("deploy", "", place)],
            ),
            options: vec![
                "validate_deliveries".to_owned(),
                "validate_all".to_owned(),
                "autopilot".to_owned(),
            ],
        }];
        if let Some((place, count)) = &self.tickets {
            questions.push(SetupQuestion {
                id: "tracker".to_owned(),
                evidence: vec![seen("tickets", &count.to_string(), place)],
                options: vec!["import".to_owned(), "keep".to_owned()],
            });
        }
        if !self.sensitive.is_empty() || self.owners.is_some() {
            let mut evidence: Vec<_> = self
                .owners
                .iter()
                .map(|place| seen("owners", "", place))
                .collect();
            evidence.extend(self.sensitive.iter().map(|zone| seen("zone", zone, zone)));
            questions.push(SetupQuestion {
                id: "protect".to_owned(),
                evidence,
                options: vec!["protect".to_owned(), "free".to_owned()],
            });
        }
        if let Some((command, place)) = &self.tests {
            questions.push(SetupQuestion {
                id: "checks".to_owned(),
                evidence: vec![seen("tests", command, place)],
                options: vec!["require".to_owned(), "free".to_owned()],
            });
        }
        if let Some(place) = &self.commits {
            questions.push(SetupQuestion {
                id: "commits".to_owned(),
                evidence: vec![seen("commits", "", place)],
                options: vec!["follow".to_owned(), "free".to_owned()],
            });
        }
        questions.truncate(MAX_QUESTIONS);
        questions
    }
}

fn seen(kind: &str, value: &str, place: &str) -> SetupEvidence {
    SetupEvidence {
        kind: kind.to_owned(),
        value: value.to_owned(),
        place: place.to_owned(),
    }
}

fn read_text(path: &Path) -> Option<String> {
    use std::io::Read;
    let mut text = String::new();
    std::fs::File::open(path)
        .ok()?
        .take(READ_LIMIT)
        .read_to_string(&mut text)
        .ok()?;
    Some(text)
}

fn relative(root: &Path, path: &Path) -> Place {
    path.strip_prefix(root)
        .unwrap_or(path)
        .display()
        .to_string()
}

fn first_file(root: &Path, names: &[&str]) -> Option<Place> {
    names
        .iter()
        .find(|name| root.join(name).is_file())
        .map(|name| (*name).to_owned())
}

/// Where a rule about commit messages is written, if one is.
fn commit_rule(root: &Path) -> Option<Place> {
    if let Some(place) = first_file(
        root,
        &[
            "commitlint.config.js",
            "commitlint.config.cjs",
            "commitlint.config.ts",
            ".commitlintrc",
            ".commitlintrc.json",
            ".commitlintrc.yml",
        ],
    ) {
        return Some(place);
    }
    [
        "CONTRIBUTING.md",
        ".github/CONTRIBUTING.md",
        "docs/CONTRIBUTING.md",
    ]
    .iter()
    .find(|name| {
        read_text(&root.join(name)).is_some_and(|text| {
            let text = text.to_lowercase();
            text.contains("conventional commit") || text.contains("commit message")
        })
    })
    .map(|name| (*name).to_owned())
}

/// A file that holds tickets (`backlog.md`, `TODO.md`, `ROADMAP.md`) and its lines that look like one.
fn tickets(root: &Path) -> Option<(Place, usize)> {
    let names = [
        "backlog.md",
        "BACKLOG.md",
        "docs/backlog.md",
        "ROADMAP.md",
        "roadmap.md",
        "docs/roadmap.md",
        "TODO.md",
        "todo.md",
    ];
    names.iter().find_map(|name| {
        let text = read_text(&root.join(name))?;
        let count = text
            .lines()
            .map(str::trim_start)
            .filter(|line| line.starts_with("- ") || line.starts_with("* "))
            .count();
        // A bare title (« # Backlog ») is the stub tmrw itself makes, not a backlog to take over.
        (count > 0).then(|| ((*name).to_owned(), count))
    })
}

/// What `.tmrw/setup.json` keeps.
#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
struct Saved {
    answers: BTreeMap<String, String>,
    /// The zones to protect, when the person said so.
    #[serde(default)]
    protected: Vec<String>,
    /// The commands to run before a delivery, when the person said so.
    #[serde(default)]
    checks: Vec<String>,
}

/// The commands the person asked to run before every delivery of the project at `root`
/// (`.tmrw/setup.json`); none when the setup was not done or no test was required.
pub(crate) fn required_checks(root: &Path) -> Vec<String> {
    read_text(&root.join(SAVED))
        .and_then(|text| serde_json::from_str::<Saved>(&text).ok())
        .map(|saved| saved.checks)
        .unwrap_or_default()
}

/// The setup of the project at `root`.
pub struct Setup<'a> {
    root: &'a Path,
}

impl<'a> Setup<'a> {
    pub fn new(root: &'a Path) -> Self {
        Self { root }
    }

    /// Reads the repository, writes nothing.
    pub fn report(&self, git: SetupGit) -> SetupReport {
        let found = Findings::read(self.root);
        SetupReport {
            project: self.root.display().to_string(),
            stack: found.stack.iter().map(|s| (*s).to_owned()).collect(),
            questions: found.questions(),
            git,
            done: self.root.join(SAVED).is_file(),
        }
    }

    /// Records `answers` in `.tmrw/setup.json` and applies the ones that act: the level of
    /// autonomy, and the take-over of the tickets file (read into `.tmrw/backlog`, the file itself
    /// left as it is).
    ///
    /// # Errors
    /// A message for the person.
    pub fn apply(&self, answers: &BTreeMap<String, String>) -> Result<(), String> {
        let found = Findings::read(self.root);
        let asked = found.questions();
        let known = |id: &str, option: &str| {
            asked
                .iter()
                .any(|q| q.id == id && q.options.iter().any(|o| o == option))
        };
        let answers: BTreeMap<String, String> = answers
            .iter()
            .filter(|(id, option)| known(id, option))
            .map(|(id, option)| (id.clone(), option.clone()))
            .collect();
        let saved = Saved {
            protected: if answers.get("protect").is_some_and(|o| o == "protect") {
                found.sensitive.clone()
            } else {
                Vec::new()
            },
            checks: match (&found.tests, answers.get("checks")) {
                (Some((command, _)), Some(option)) if option == "require" => vec![command.clone()],
                _ => Vec::new(),
            },
            answers,
        };
        if let Some(level) = saved.answers.get("autonomy") {
            let level = match level.as_str() {
                "validate_all" => AutonomyChoice::ValidateAll,
                "autopilot" => AutonomyChoice::Autopilot,
                _ => AutonomyChoice::ValidateDeliveries,
            };
            let dirs = tmrw_config::Dirs::from_env().map_err(|e| e.to_string())?;
            crate::daemon::level::choose(
                dirs.config(),
                dirs.data(),
                self.root,
                crate::daemon::level::from_wire(level),
            )?;
        }
        if saved.answers.get("tracker").is_some_and(|o| o == "import")
            && let Some(mut file) = crate::daemon::backlog_of(self.root)
        {
            let snapshot = file.read().map_err(|e| e.to_string())?;
            tmrw_work::TrackedStore::open(self.root)
                .import(&snapshot)
                .map_err(|e| e.to_string())?;
        }
        let path = self.root.join(SAVED);
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        let text = serde_json::to_string_pretty(&saved).map_err(|e| e.to_string())?;
        std::fs::write(&path, text + "\n").map_err(|e| format!("{}: {e}", path.display()))
    }
}

/// What git lacks in the project at `root`.
pub fn git_state(root: &Path) -> SetupGit {
    use crate::projects::ready;
    let runner = crate::projects::System;
    SetupGit {
        identity_missing: ready::identity_missing(&runner, root),
        has_origin: ready::has_origin(root),
        can_publish: std::process::Command::new("gh")
            .arg("--version")
            .output()
            .is_ok_and(|out| out.status.success()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(root: &Path, name: &str, text: &str) {
        let path = root.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn git() -> SetupGit {
        SetupGit {
            identity_missing: false,
            has_origin: true,
            can_publish: false,
        }
    }

    #[test]
    fn the_analysis_reads_the_repository_and_asks_five_questions_at_most_without_writing() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write(
            root,
            "package.json",
            "{\"scripts\": {\"test\": \"vitest\"}}",
        );
        write(root, "pnpm-lock.yaml", "");
        write(root, "backlog.md", "# Backlog\n- pay\n- sign in\n");
        write(root, "ROADMAP.md", "- later\n");
        write(root, ".github/workflows/ship.yml", "jobs:\n  deploy:\n");
        write(root, "CODEOWNERS", "* @team\n");
        write(root, "CONTRIBUTING.md", "Use Conventional Commits.\n");
        write(root, "migrations/1.sql", "");
        let before = std::fs::read_dir(root).unwrap().count();
        let report = Setup::new(root).report(git());
        assert_eq!(report.stack, ["node"]);
        let ids: Vec<_> = report.questions.iter().map(|q| q.id.as_str()).collect();
        assert_eq!(ids, ["autonomy", "tracker", "protect", "checks", "commits"]);
        let autonomy = &report.questions[0];
        assert_eq!(autonomy.evidence[0].kind, "deploy");
        assert_eq!(autonomy.evidence[0].place, ".github/workflows/ship.yml");
        assert_eq!(autonomy.options[0], "validate_deliveries");
        let tracker = &report.questions[1];
        assert_eq!(
            (
                tracker.evidence[0].value.as_str(),
                tracker.evidence[0].place.as_str()
            ),
            ("2", "backlog.md")
        );
        assert_eq!(report.questions[3].evidence[0].value, "pnpm test");
        assert!(!report.done);
        assert_eq!(std::fs::read_dir(root).unwrap().count(), before);
        assert!(!root.join(".tmrw").exists(), "the analysis writes nothing");
    }

    #[test]
    fn a_bare_repository_is_asked_the_autonomy_alone() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "README.md", "# x\n");
        let report = Setup::new(dir.path()).report(git());
        assert_eq!(report.questions.len(), 1);
        assert!(report.questions[0].evidence.is_empty());
    }

    #[test]
    fn the_answers_are_kept_in_the_repository_and_an_unknown_one_is_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write(root, "go.mod", "module x\n");
        write(root, "migrations/1.sql", "");
        let answers = BTreeMap::from([
            ("protect".to_owned(), "protect".to_owned()),
            ("checks".to_owned(), "require".to_owned()),
            ("tracker".to_owned(), "import".to_owned()),
        ]);
        Setup::new(root).apply(&answers).unwrap();
        let saved: Saved =
            serde_json::from_str(&std::fs::read_to_string(root.join(SAVED)).unwrap()).unwrap();
        assert_eq!(saved.protected, ["migrations"]);
        assert_eq!(saved.checks, ["go test ./..."]);
        assert!(
            !saved.answers.contains_key("tracker"),
            "no tickets file was found"
        );
        assert!(Setup::new(root).report(git()).done);
    }

    #[test]
    fn the_required_checks_are_read_back_and_none_without_setup() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        assert!(required_checks(root).is_empty());
        write(root, "go.mod", "module x\n");
        let answers = BTreeMap::from([("checks".to_owned(), "require".to_owned())]);
        Setup::new(root).apply(&answers).unwrap();
        assert_eq!(required_checks(root), ["go test ./..."]);
    }

    #[test]
    fn keeping_the_tickets_tool_imports_nothing_and_leaves_the_file_alone() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write(root, "backlog.md", "# Backlog\n- pay\n");
        let answers = BTreeMap::from([("tracker".to_owned(), "keep".to_owned())]);
        Setup::new(root).apply(&answers).unwrap();
        assert!(!root.join(".tmrw/backlog").exists());
        assert_eq!(
            std::fs::read_to_string(root.join("backlog.md")).unwrap(),
            "# Backlog\n- pay\n"
        );
    }
}
