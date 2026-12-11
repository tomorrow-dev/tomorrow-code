//! The roadmap proposed when a project is opened for the first time, drawn from the repository:
//! the open boxes of the README and of the TODO files, the `TODO` and `FIXME` comments of the
//! code, the open issues. Everything is written as `proposed` items, which the pilot does not
//! take: the person accepts them (to do) or drops them. When the repository says nothing, the
//! only question is the goal, and its answer becomes the first item.

use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

use ignore::WalkBuilder;

use crate::Error;

use super::item::{Criterion, Status};
use super::milestone::{Horizon, Milestone};
use super::store::{NewItem, TrackedStore};

/// Items kept per milestone, so that a long TODO does not drown the backlog.
const PER_MILESTONE: usize = 12;
/// The largest source file read for its comments, in bytes.
const LARGEST_FILE: u64 = 256 * 1024;
const NOTES: [&str; 5] = ["README.md", "TODO.md", "TODO", "ROADMAP.md", "docs/TODO.md"];

/// A milestone with the titles of its items.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proposed {
    pub id: String,
    pub title: String,
    pub horizon: Horizon,
    pub items: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Proposal {
    pub milestones: Vec<Proposed>,
    /// The titles of the items outside any milestone.
    pub loose: Vec<String>,
}

/// What a proposal wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Written {
    pub milestones: usize,
    pub items: usize,
}

impl Proposal {
    /// The question to ask when the repository gave nothing.
    pub const QUESTION: &'static str =
        "Le dépôt ne dit rien de la suite : que veux-tu livrer en premier ?";

    /// The proposal the repository at `root` gives; `issues` are the titles of its open issues.
    pub fn scan(root: &Path, issues: Vec<String>) -> Self {
        let mut proposal = Self::default();
        proposal.push("start", "Démarrage", Horizon::Now, open_boxes(root));
        proposal.push("debt", "Dette à résorber", Horizon::Next, comments(root));
        proposal.push("issues", "Issues ouvertes", Horizon::Next, issues);
        proposal
    }

    /// The proposal for a goal told by the person: one item, in no milestone.
    pub fn goal(goal: &str) -> Self {
        Self {
            loose: vec![goal_title(goal)]
                .into_iter()
                .filter(|title| !title.is_empty())
                .collect(),
            ..Self::default()
        }
    }

    /// The skeleton of a new project, and its first element.
    pub fn skeleton() -> Self {
        let mut proposal = Self::default();
        proposal.push(
            "skeleton",
            "Squelette",
            Horizon::Now,
            vec![
                "Poser le squelette du projet : dossiers, build, tests".to_owned(),
                "Écrire le README : but et lancement".to_owned(),
                "Premier élément : la plus petite version qui tourne de bout en bout".to_owned(),
            ],
        );
        proposal
    }

    /// Whether the repository gave nothing to propose.
    pub fn is_empty(&self) -> bool {
        self.milestones.is_empty() && self.loose.is_empty()
    }

    fn push(&mut self, id: &str, title: &str, horizon: Horizon, items: Vec<String>) {
        let mut kept: Vec<String> = Vec::new();
        for item in items {
            if !item.is_empty() && !kept.contains(&item) {
                kept.push(item);
            }
        }
        kept.truncate(PER_MILESTONE);
        if !kept.is_empty() {
            self.milestones.push(Proposed {
                id: id.to_owned(),
                title: title.to_owned(),
                horizon,
                items: kept,
            });
        }
    }
}

impl TrackedStore {
    /// Writes `proposal` as milestones and `proposed` items; a project that already has a
    /// backlog or a roadmap is left as it is.
    pub fn propose(&self, proposal: &Proposal) -> Result<Written, Error> {
        if !self.items()?.is_empty() || !self.milestones()?.is_empty() {
            return Err(Error::Invalid(
                "the project already has a backlog or a roadmap: nothing proposed".to_owned(),
            ));
        }
        self.append(proposal)
    }

    /// Adds the accepted-later items of `proposal` to what the project has, as `proposed`
    /// items; a milestone that exists is filled, not made again.
    pub fn append(&self, proposal: &Proposal) -> Result<Written, Error> {
        let known: Vec<String> = self.milestones()?.into_iter().map(|m| m.id).collect();
        let mut written = Written {
            milestones: 0,
            items: 0,
        };
        for title in &proposal.loose {
            self.create_item(NewItem {
                title: title.clone(),
                status: Some(Status::Proposed),
                ..NewItem::default()
            })?;
            written.items += 1;
        }
        for milestone in &proposal.milestones {
            if !known.contains(&milestone.id) {
                self.create_milestone(&Milestone::new(
                    milestone.id.clone(),
                    milestone.title.clone(),
                    milestone.horizon,
                ))?;
                written.milestones += 1;
            }
            for title in &milestone.items {
                self.create_item(NewItem {
                    title: title.clone(),
                    status: Some(Status::Proposed),
                    milestone: Some(milestone.id.clone()),
                    ..NewItem::default()
                })?;
                written.items += 1;
            }
        }
        Ok(written)
    }

    /// The generic starting items of an empty project told by one sentence, as `proposed` items
    /// with their acceptance criteria; the sentence names the stack and the main feature.
    pub fn append_starters(&self, goal: &str) -> Result<Written, Error> {
        let known: Vec<String> = self.milestones()?.into_iter().map(|m| m.id).collect();
        let mut written = Written {
            milestones: 0,
            items: 0,
        };
        if !known.iter().any(|id| id == "starters") {
            self.create_milestone(&Milestone::new(
                "starters".to_owned(),
                "Démarrage".to_owned(),
                Horizon::Now,
            ))?;
            written.milestones += 1;
        }
        for (title, criteria) in starters(goal) {
            self.create_item(NewItem {
                title,
                status: Some(Status::Proposed),
                milestone: Some("starters".to_owned()),
                criteria: criteria
                    .into_iter()
                    .map(|text| Criterion { text, proof: None })
                    .collect(),
                ..NewItem::default()
            })?;
            written.items += 1;
        }
        Ok(written)
    }

    /// Accepts the draft in one gesture: every `proposed` item becomes `todo`; how many.
    pub fn accept_proposed(&self) -> Result<usize, Error> {
        let mut accepted = 0;
        for item in self.items()? {
            if item.status == Status::Proposed {
                self.set_status(&item.id, Status::Todo)?;
                accepted += 1;
            }
        }
        Ok(accepted)
    }
}

/// The title of a sentence told by the person, in its own words: its first sentence without the
/// end punctuation, a capital first letter and nothing else changed.
fn goal_title(goal: &str) -> String {
    let text = goal.trim();
    let end = text
        .char_indices()
        .find(|&(at, c)| {
            c == '\n'
                || (matches!(c, '.' | '!' | '?')
                    && text[at + c.len_utf8()..].starts_with(char::is_whitespace))
        })
        .map_or(text.len(), |(at, _)| at);
    let text = text[..end].trim().trim_end_matches(['.', '!', '?', ' ']);
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

/// The four starting items a sentence about a new project calls for, by rules: set the project
/// up, the main feature, keeping the data, the tests; each with what makes it done.
fn starters(goal: &str) -> Vec<(String, Vec<String>)> {
    let low = goal.to_lowercase();
    let stack: Vec<&str> = [
        ("typescript", "TypeScript"),
        ("react", "React"),
        ("next", "Next.js"),
        ("vue", "Vue"),
        ("svelte", "Svelte"),
        ("rust", "Rust"),
        ("python", "Python"),
        ("node", "Node.js"),
        ("go ", "Go"),
    ]
    .iter()
    .filter(|(word, _)| low.contains(word))
    .map(|(_, name)| *name)
    .collect();
    let setup = if stack.is_empty() {
        "Initialiser le projet".to_owned()
    } else {
        format!("Initialiser le projet ({})", stack.join(" + "))
    };
    let tasks = ["tâche", "todo", "to-do", "task"]
        .iter()
        .any(|word| low.contains(word));
    let feature = if tasks {
        "Afficher et gérer la liste des tâches".to_owned()
    } else {
        format!("Construire la fonctionnalité centrale : {}", goal.trim())
    };
    let own = |texts: &[&str]| texts.iter().map(|t| (*t).to_owned()).collect();
    vec![
        (
            setup,
            own(&[
                "Le projet s'installe et se lance avec une seule commande",
                "Le README dit comment le lancer",
            ]),
        ),
        (
            feature,
            own(&[
                "On peut ajouter, voir et supprimer un élément depuis l'écran",
                "L'état vide est expliqué à l'écran",
            ]),
        ),
        (
            "Garder les données entre deux lancements".to_owned(),
            own(&[
                "Ce qui est saisi est encore là après un rechargement",
                "Une donnée illisible ne casse pas le démarrage",
            ]),
        ),
        (
            "Ajouter les tests".to_owned(),
            own(&[
                "Une commande lance tous les tests",
                "La fonctionnalité centrale et la persistance sont couvertes",
            ]),
        ),
    ]
}

/// The titles of the open issues of the repository, by `gh`; none when it is not there, not
/// signed in or not a GitHub repository.
pub fn open_issues(root: &Path) -> Vec<String> {
    #[derive(serde::Deserialize)]
    struct Issue {
        title: String,
    }
    let Ok(output) = Command::new("gh")
        .args([
            "issue", "list", "--state", "open", "--limit", "20", "--json", "title",
        ])
        .current_dir(root)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
    else {
        return Vec::new();
    };
    serde_json::from_slice::<Vec<Issue>>(&output.stdout)
        .map(|issues| issues.into_iter().map(|issue| issue.title).collect())
        .unwrap_or_default()
}

/// The open `- [ ]` boxes of the README and of the TODO files.
fn open_boxes(root: &Path) -> Vec<String> {
    let mut boxes = Vec::new();
    for name in NOTES {
        let Ok(text) = fs::read_to_string(root.join(name)) else {
            continue;
        };
        for line in text.lines() {
            let line = line.trim_start();
            let Some(line) = line.strip_prefix(['-', '*']) else {
                continue;
            };
            if let Some(title) = line.trim_start().strip_prefix("[ ]") {
                boxes.push(title.trim().to_owned());
            }
        }
    }
    boxes
}

/// One title per `TODO` or `FIXME` comment of the versioned code.
fn comments(root: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let walk = WalkBuilder::new(root)
        .filter_entry(|entry| entry.file_name() != ".tmrw")
        .build();
    for entry in walk.flatten() {
        if found.len() >= PER_MILESTONE * 2 {
            break;
        }
        let path = entry.path();
        let is_file = entry.file_type().is_some_and(|kind| kind.is_file());
        let small = entry
            .metadata()
            .is_ok_and(|meta| meta.len() <= LARGEST_FILE);
        if !is_file || !small || NOTES.iter().any(|name| root.join(name) == path) {
            continue;
        }
        let Ok(text) = fs::read_to_string(path) else {
            continue;
        };
        found.extend(text.lines().filter_map(comment));
    }
    found
}

/// The text of a `TODO` or `FIXME` comment on `line`, when it has one.
fn comment(line: &str) -> Option<String> {
    let (_, comment) = line.split_once("//").or_else(|| line.split_once('#'))?;
    let comment = comment.trim_start();
    let text = comment
        .strip_prefix("TODO")
        .or_else(|| comment.strip_prefix("FIXME"))?
        .trim_start_matches([':', ' '])
        .trim();
    (text.len() > 3).then(|| text.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(root: &Path, path: &str, text: &str) {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    #[test]
    fn the_repository_gives_a_proposal_written_as_proposed_items() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write(
            root,
            "README.md",
            "# App\n- [x] done\n- [ ] Add the login page\n* [ ] Add the login page\n",
        );
        write(
            root,
            "src/main.rs",
            "fn main() {} // TODO: handle the empty case\n",
        );
        write(root, "run.py", "x = 1  # FIXME: slow loop\n");

        let proposal = Proposal::scan(root, vec!["Crash on start".to_owned()]);
        let titles = |id: &str| {
            proposal
                .milestones
                .iter()
                .find(|milestone| milestone.id == id)
                .map(|milestone| milestone.items.clone())
                .unwrap()
        };
        assert_eq!(titles("start"), ["Add the login page"]);
        let mut debt = titles("debt");
        debt.sort();
        assert_eq!(debt, ["handle the empty case", "slow loop"]);
        assert_eq!(titles("issues"), ["Crash on start"]);

        let store = TrackedStore::open(root);
        let written = store.propose(&proposal).unwrap();
        assert_eq!((written.milestones, written.items), (3, 4));
        let items = store.items().unwrap();
        assert!(items.iter().all(|item| item.status == Status::Proposed));
        assert!(crate::check(root).is_empty());
        assert!(store.propose(&proposal).is_err());
    }

    #[test]
    fn a_silent_repository_asks_for_the_goal() {
        let dir = tempfile::tempdir().unwrap();
        let proposal = Proposal::scan(dir.path(), Vec::new());
        assert!(proposal.is_empty());
        let proposal = Proposal::goal(" ship a landing page ");
        let store = TrackedStore::open(dir.path());
        store.propose(&proposal).unwrap();
        assert_eq!(store.items().unwrap()[0].title, "Ship a landing page");
    }
}
