//! `tmrw backlog check`: lists the problems of the backlog files of `.tmrw/` (duplicate ids,
//! unknown milestones, invalid statuses, unreadable frontmatter, duplicate ranks); exit code 1
//! when there is any. `tmrw backlog import` fills `.tmrw/backlog` from a backlog file.

use std::io::Write;
use std::path::{Path, PathBuf};

use clap::{Args, Subcommand};

#[derive(Debug, Args)]
pub struct BacklogArgs {
    #[command(subcommand)]
    pub command: BacklogCommand,
}

#[derive(Debug, Subcommand)]
pub enum BacklogCommand {
    /// Check the items and milestones of `.tmrw/backlog` and `.tmrw/roadmap`
    Check,
    /// Convert a backlog file into items of `.tmrw/backlog`, one milestone per section; the
    /// file is kept
    Import {
        /// The backlog file, relative to the project (`tickets.source`, else `docs/backlog.md`)
        #[arg(long)]
        from: Option<PathBuf>,
    },
    /// File what an agent found (a bug, a sub-task, a risk) as a `proposed` item at the end of the
    /// backlog: nothing is notified, nothing is reordered, the pilot does not take it
    Add {
        /// The title of the item
        title: String,
        /// Why it matters, written as the body of the item
        #[arg(long)]
        body: Option<String>,
        /// The milestone it belongs to
        #[arg(long)]
        milestone: Option<String>,
    },
    /// Set fields of an item: `priority=urgent estimate=0.5 labels=api,web iteration=2026-W50
    /// lane=web parent=<id> field.<name>=<text>`; `key=` clears one
    Set {
        id: String,
        /// `key=value` pairs
        #[arg(required = true)]
        pairs: Vec<String>,
    },
    /// Decide a proposed item: `accept` (to do), `later` (to do, at the end) or `reject` (to the
    /// trash, `.tmrw/trash/`)
    Triage {
        /// The id of the item
        id: String,
        /// `accept`, `later` or `reject`
        verdict: String,
    },
    /// Fold a duplicate into another item: criteria, links and notes move, the duplicate goes to
    /// the trash
    Merge {
        /// The id of the duplicate
        from: String,
        /// The id of the item that keeps everything
        into: String,
    },
    /// Say how the milestones are going (green, amber or red, as the pilot last wrote it)
    Health {
        /// The milestone, by id or title; all of them when left out
        milestone: Option<String>,
    },
    /// Propose a roadmap from the repository (README, TODO files, comments, open issues): shown
    /// only, `--write` keeps it as `proposed` items that the pilot does not take
    Propose {
        /// Write the proposal under `.tmrw/` (a project with a backlog or a roadmap is left alone)
        #[arg(long)]
        write: bool,
        /// What to deliver first, when the repository says nothing
        #[arg(long)]
        goal: Option<String>,
    },
}

impl BacklogArgs {
    /// Returns the exit code.
    pub fn run(&self, root: &Path, out: &mut dyn Write) -> i32 {
        match &self.command {
            BacklogCommand::Import { from } => import(root, from.as_deref(), out),
            BacklogCommand::Add {
                title,
                body,
                milestone,
            } => add(root, title, body.as_deref(), milestone.as_deref(), out),
            BacklogCommand::Set { id, pairs } => set(root, id, pairs, out),
            BacklogCommand::Triage { id, verdict } => triage(root, id, verdict, out),
            BacklogCommand::Merge { from, into } => {
                let merged = tmrw_work::TrackedStore::open(root).merge_item(from, into);
                report(
                    merged.map(|item| format!("merged {from} into {}: {}", item.id, item.title)),
                    out,
                )
            }
            BacklogCommand::Health { milestone } => health(root, milestone.as_deref(), out),
            BacklogCommand::Propose { write, goal } => propose(root, *write, goal.as_deref(), out),
            BacklogCommand::Check => {
                let problems = tmrw_work::check(root);
                for problem in &problems {
                    let _ = writeln!(out, "{problem}");
                }
                i32::from(!problems.is_empty())
            }
        }
    }
}

/// Prints what `result` made, or its error; the exit code.
fn done(
    result: Result<tmrw_work::Item, tmrw_work::Error>,
    said: impl FnOnce(&tmrw_work::Item) -> String,
    out: &mut dyn Write,
) -> i32 {
    match result {
        Ok(item) => {
            let _ = writeln!(out, "{}", said(&item));
            0
        }
        Err(error) => {
            let _ = writeln!(out, "{error}");
            1
        }
    }
}

fn set(root: &Path, id: &str, pairs: &[String], out: &mut dyn Write) -> i32 {
    let mut set = std::collections::BTreeMap::new();
    let mut unset = Vec::new();
    for pair in pairs {
        let Some((key, value)) = pair.split_once('=') else {
            let _ = writeln!(out, "`{pair}` is not `key=value`");
            return 2;
        };
        if value.is_empty() {
            unset.push(key.to_owned());
        } else {
            set.insert(key.to_owned(), value.to_owned());
        }
    }
    done(
        tmrw_work::TrackedStore::open(root).set_fields(id, &set, &unset),
        |item| format!("updated {}: {}", item.id, item.title),
        out,
    )
}

fn health(root: &Path, only: Option<&str>, out: &mut dyn Write) -> i32 {
    let milestones = match tmrw_work::TrackedStore::open(root).milestones() {
        Ok(milestones) => milestones,
        Err(error) => {
            let _ = writeln!(out, "{error}");
            return 1;
        }
    };
    let mut shown = false;
    for milestone in milestones
        .iter()
        .filter(|m| only.is_none_or(|only| m.id == only || m.title == only))
    {
        shown = true;
        let health = milestone
            .health
            .map_or("not said yet", tmrw_work::Health::as_str);
        let note = milestone.health_note.as_deref().unwrap_or_default();
        let _ = writeln!(out, "{}: {health} {note}", milestone.title);
    }
    if !shown {
        let _ = writeln!(out, "no such milestone");
        return 1;
    }
    0
}

fn add(
    root: &Path,
    title: &str,
    body: Option<&str>,
    milestone: Option<&str>,
    out: &mut dyn Write,
) -> i32 {
    if title.trim().is_empty() {
        let _ = writeln!(out, "the item has no title");
        return 2;
    }
    let created = tmrw_work::TrackedStore::open(root).create_item(tmrw_work::NewItem {
        title: title.trim().to_owned(),
        milestone: milestone.map(str::to_owned),
        body: body.unwrap_or_default().to_owned(),
        ..tmrw_work::NewItem::default()
    });
    match created {
        Ok(item) => {
            let _ = writeln!(out, "proposed {}: {}", item.id, item.title);
            0
        }
        Err(error) => {
            let _ = writeln!(out, "{error}");
            1
        }
    }
}

fn triage(root: &Path, id: &str, verdict: &str, out: &mut dyn Write) -> i32 {
    let Ok(parsed) = verdict.parse::<tmrw_work::Verdict>() else {
        let _ = writeln!(out, "the verdict is accept, later or reject");
        return 2;
    };
    let done = tmrw_work::TrackedStore::open(root).triage(id, parsed);
    report(
        done.map(|item| format!("{verdict} {}: {}", item.id, item.title)),
        out,
    )
}

fn report(result: Result<String, tmrw_work::Error>, out: &mut dyn Write) -> i32 {
    match result {
        Ok(line) => {
            let _ = writeln!(out, "{line}");
            0
        }
        Err(error) => {
            let _ = writeln!(out, "{error}");
            1
        }
    }
}

fn propose(root: &Path, write: bool, goal: Option<&str>, out: &mut dyn Write) -> i32 {
    let mut proposal = tmrw_work::Proposal::scan(root, tmrw_work::open_issues(root));
    if proposal.is_empty() {
        match goal.filter(|goal| !goal.trim().is_empty()) {
            Some(goal) => proposal = tmrw_work::Proposal::goal(goal),
            None => {
                let _ = writeln!(out, "{}", tmrw_work::Proposal::QUESTION);
                let _ = writeln!(out, "answer with `tmrw backlog propose --goal \"...\"`");
                return 2;
            }
        }
    }
    for milestone in &proposal.milestones {
        let _ = writeln!(out, "{} ({})", milestone.title, milestone.horizon.as_str());
        for item in &milestone.items {
            let _ = writeln!(out, "  - {item}");
        }
    }
    if !write {
        let _ = writeln!(
            out,
            "nothing written: add `--write` to keep it as proposed items"
        );
        return 0;
    }
    match tmrw_work::TrackedStore::open(root).propose(&proposal) {
        Ok(written) => {
            let _ = writeln!(
                out,
                "wrote {} milestones and {} proposed items: move an item to `todo` to accept it",
                written.milestones, written.items
            );
            0
        }
        Err(error) => {
            let _ = writeln!(out, "{error}");
            1
        }
    }
}

fn import(root: &Path, from: Option<&Path>, out: &mut dyn Write) -> i32 {
    let configured = crate::daemon::tickets_source(root);
    let from = from.or(configured.backlog());
    let Some(mut file) = tmrw_work::BacklogFile::locate(root, from) else {
        let _ = writeln!(
            out,
            "no backlog file at {}",
            root.join(from.unwrap_or(Path::new(tmrw_work::BacklogFile::DEFAULT)))
                .display()
        );
        return 1;
    };
    let store = tmrw_work::TrackedStore::open(root);
    match file.read().and_then(|snapshot| store.import(&snapshot)) {
        Ok(summary) => {
            let _ = writeln!(
                out,
                "imported {} items ({} done, {} to do) and {} milestones into .tmrw/backlog; {} is kept",
                summary.items,
                summary.done,
                summary.items - summary.done,
                summary.milestones.len(),
                tmrw_work::TicketSource::id(&file).trim_start_matches("backlog:"),
            );
            let _ = writeln!(
                out,
                "remove `tickets.source` from the settings if it names this file: two sources stop the pilot"
            );
            0
        }
        Err(error) => {
            let _ = writeln!(out, "{error}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use tmrw_work::{Horizon, PilotMode, Status, TrackedStore};

    /// The fenced blocks of `skill` whose info string is `kind`.
    fn blocks<'a>(skill: &'a str, kind: &str) -> Vec<&'a str> {
        let open = format!("```{kind}\n");
        skill
            .split(&open)
            .skip(1)
            .filter_map(|rest| rest.split_once("```").map(|(block, _)| block))
            .collect()
    }

    fn write(root: &Path, path: &str, text: &str) {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn the_backlog_skill_describes_the_format_the_parser_reads() {
        let data = tempfile::tempdir().unwrap();
        let skills = tmrw_tools::bundled::materialize(data.path()).unwrap();
        let skill = std::fs::read_to_string(skills.join("backlog/SKILL.md")).unwrap();

        let project = tempfile::tempdir().unwrap();
        let items = blocks(&skill, "item");
        assert!(
            items.len() >= 2,
            "the skill shows an item and one that waits for it"
        );
        for (n, item) in items.iter().enumerate() {
            write(project.path(), &format!(".tmrw/backlog/{n}.md"), item);
        }
        let milestones = blocks(&skill, "milestone");
        assert_eq!(milestones.len(), 1);
        write(project.path(), ".tmrw/roadmap/launch.md", milestones[0]);

        let store = TrackedStore::open(project.path());
        let items = store.items().unwrap();
        assert_eq!(items[0].status, Status::Todo);
        assert_eq!(items[0].criteria.len(), 2);
        assert_eq!(items[0].links.len(), 1);
        assert_eq!(items[1].after, [items[0].id.clone()]);
        let milestone = &store.milestones().unwrap()[0];
        assert_eq!(milestone.horizon, Horizon::Now);
        assert_eq!(milestone.pilot, Some(PilotMode::Auto));
        let problems = tmrw_work::check(project.path());
        assert!(problems.is_empty(), "{problems:?}");

        // Each status the parser knows is named, and so are the commands.
        for status in Status::ALL {
            assert!(skill.contains(&format!("`{status}`")), "{status}");
        }
        for command in [
            "tmrw backlog check",
            "tmrw backlog import",
            "tmrw backlog add",
            "tmrw backlog propose",
        ] {
            assert!(skill.contains(command), "{command}");
        }
        assert!(skill.contains("Never edit or invent a rank"));
    }

    #[test]
    fn an_item_an_agent_files_is_proposed_at_the_end_and_the_pilot_does_not_take_it() {
        let project = tempfile::tempdir().unwrap();
        let store = TrackedStore::open(project.path());
        store
            .create_item(tmrw_work::NewItem {
                title: "first".into(),
                status: Some(Status::Todo),
                ..tmrw_work::NewItem::default()
            })
            .unwrap();
        let mut out = Vec::new();
        let code = super::add(
            project.path(),
            " a bug ",
            Some("seen in login"),
            None,
            &mut out,
        );
        assert_eq!(code, 0);
        let items = store.items().unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[1].title, "a bug");
        assert_eq!(items[1].status, Status::Proposed);
        assert_eq!(items[1].body.trim(), "seen in login");
        assert_eq!(super::add(project.path(), "  ", None, None, &mut out), 2);
    }

    #[test]
    fn fields_are_set_from_pairs_and_a_proposed_item_is_decided() {
        let project = tempfile::tempdir().unwrap();
        let store = TrackedStore::open(project.path());
        let item = store
            .create_item(tmrw_work::NewItem {
                title: "idea".into(),
                ..tmrw_work::NewItem::default()
            })
            .unwrap();
        let mut out = Vec::new();
        let pairs = |p: &[&str]| p.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert_eq!(
            super::set(
                project.path(),
                &item.id,
                &pairs(&["priority=urgent", "field.x=1"]),
                &mut out
            ),
            0
        );
        assert_eq!(store.items().unwrap()[0].fields["x"], "1");
        assert_eq!(
            super::set(
                project.path(),
                &item.id,
                &pairs(&["priority=soon"]),
                &mut out
            ),
            1
        );
        assert_eq!(
            super::set(project.path(), &item.id, &pairs(&["priority"]), &mut out),
            2
        );
        assert_eq!(
            super::triage(project.path(), &item.id, "accept", &mut out),
            0
        );
        assert_eq!(store.items().unwrap()[0].status, Status::Todo);
        assert_eq!(super::health(project.path(), Some("none"), &mut out), 1);
    }
}
