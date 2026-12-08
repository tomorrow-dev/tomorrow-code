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
