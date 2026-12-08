//! `tmrw backlog check`: lists the problems of the backlog files of `.tmrw/` (duplicate ids,
//! unknown milestones, invalid statuses, unreadable frontmatter, duplicate ranks); exit code 1
//! when there is any.

use std::io::Write;
use std::path::Path;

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
}

impl BacklogArgs {
    /// Returns the exit code.
    pub fn run(&self, root: &Path, out: &mut dyn Write) -> i32 {
        match self.command {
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
