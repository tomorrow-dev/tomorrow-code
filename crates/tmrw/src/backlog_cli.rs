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
}

impl BacklogArgs {
    /// Returns the exit code.
    pub fn run(&self, root: &Path, out: &mut dyn Write) -> i32 {
        match &self.command {
            BacklogCommand::Import { from } => import(root, from.as_deref(), out),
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
        for command in ["tmrw backlog check", "tmrw backlog import"] {
            assert!(skill.contains(command), "{command}");
        }
        assert!(skill.contains("Never edit or invent a rank"));
    }
}
