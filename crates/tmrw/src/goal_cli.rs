//! `tmrw goal`, `tmrw ticket` and `tmrw pilot`: the objectives, the tickets and the backlog pilot of
//! the project of the current folder, from the shell. What the web and the TUI switch, switched
//! here: the same files, so the daemon sees the change on its next reading.

use std::io::Write;
use std::path::Path;

use clap::{Args, Subcommand, ValueEnum};

use crate::daemon::autopilot;

#[derive(Debug, Args)]
pub struct GoalArgs {
    #[command(subcommand)]
    command: GoalCommand,
}

#[derive(Debug, Subcommand)]
enum GoalCommand {
    /// The objectives of the project with the mode of their pilot and how far they are
    List,
    /// Switch the pilot of an objective: `auto`, `night` (nights only) or `off`; without a mode,
    /// `auto` and `off` flip
    Pilot {
        /// The title of the objective, or the start of it
        name: String,
        #[arg(value_enum)]
        mode: Option<GoalMode>,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum GoalMode {
    Auto,
    Night,
    Off,
}

impl GoalMode {
    fn name(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Night => "night",
            Self::Off => "off",
        }
    }
}

impl GoalArgs {
    /// Returns the exit code.
    pub fn run(&self, root: &Path, out: &mut dyn Write) -> i32 {
        report(out, || {
            let dirs = tmrw_config::Dirs::from_env().map_err(|error| error.to_string())?;
            let project = autopilot::project_for(dirs.data(), root)?;
            match &self.command {
                GoalCommand::List => {
                    let rows = autopilot::goals(dirs.data(), &project)?;
                    if rows.is_empty() {
                        return Ok("no objective yet".to_owned());
                    }
                    Ok(rows
                        .iter()
                        .map(|row| {
                            format!("{}: {}, {}/{}", row.name, row.mode, row.done, row.total)
                        })
                        .collect::<Vec<_>>()
                        .join("\n"))
                }
                GoalCommand::Pilot { name, mode } => {
                    let row =
                        autopilot::set_goal(dirs.data(), &project, name, mode.map(GoalMode::name))?;
                    Ok(format!("{}: {}", row.name, row.mode))
                }
            }
        })
    }
}

#[derive(Debug, Args)]
pub struct TicketArgs {
    #[command(subcommand)]
    command: TicketCommand,
}

#[derive(Debug, Subcommand)]
enum TicketCommand {
    /// The tickets of the project (`.tmrw/backlog`), the delivered ones apart unless `--all`
    List {
        #[arg(long)]
        all: bool,
    },
    /// Add a ticket at the end of the backlog
    Add {
        title: String,
        /// The objective it belongs to
        #[arg(long)]
        goal: Option<String>,
        /// Why it matters, written as the body of the ticket
        #[arg(long)]
        description: Option<String>,
        /// `urgent`, `soon` or `later`
        #[arg(long)]
        priority: Option<String>,
        /// Comma-separated labels
        #[arg(long)]
        labels: Option<String>,
        /// The ticket it is a sub-ticket of
        #[arg(long)]
        parent: Option<String>,
    },
    /// Move a ticket to a column: `todo`, `doing`, `test`, `done` or `blocked`
    Move { id: String, status: String },
}

impl TicketArgs {
    /// Returns the exit code.
    pub fn run(&self, root: &Path, out: &mut dyn Write) -> i32 {
        let store = tmrw_work::TrackedStore::open(root);
        report(out, || match &self.command {
            TicketCommand::List { all } => {
                let items = store.items().map_err(|error| error.to_string())?;
                let lines: Vec<String> = items
                    .iter()
                    .filter(|item| *all || item.status != tmrw_work::Status::Done)
                    .map(|item| {
                        format!(
                            "{} [{}] {}{}",
                            item.id,
                            item.status.as_str(),
                            item.title,
                            item.milestone
                                .as_deref()
                                .map(|goal| format!(" ({goal})"))
                                .unwrap_or_default()
                        )
                    })
                    .collect();
                Ok(match lines.is_empty() {
                    true => "no ticket".to_owned(),
                    false => lines.join("\n"),
                })
            }
            TicketCommand::Add {
                title,
                goal,
                description,
                priority,
                labels,
                parent,
            } => {
                if title.trim().is_empty() {
                    return Err("the ticket has no title".to_owned());
                }
                let item = store
                    .create_item(tmrw_work::NewItem {
                        title: title.trim().to_owned(),
                        status: Some(tmrw_work::Status::Todo),
                        milestone: goal.clone(),
                        body: description.clone().unwrap_or_default(),
                        parent: parent.clone(),
                        ..tmrw_work::NewItem::default()
                    })
                    .map_err(|error| error.to_string())?;
                let fields: std::collections::BTreeMap<String, String> =
                    [("priority", priority), ("labels", labels)]
                        .into_iter()
                        .filter_map(|(key, value)| Some((key.to_owned(), value.clone()?)))
                        .collect();
                let item = if fields.is_empty() {
                    item
                } else {
                    store
                        .set_fields(&item.id, &fields, &[])
                        .map_err(|error| error.to_string())?
                };
                Ok(format!("{}: {}", item.id, item.title))
            }
            TicketCommand::Move { id, status } => {
                let status = status
                    .parse()
                    .map_err(|()| format!("unknown status `{status}`"))?;
                let item = store
                    .set_status(id, status)
                    .map_err(|error| error.to_string())?;
                Ok(format!(
                    "{} [{}] {}",
                    item.id,
                    item.status.as_str(),
                    item.title
                ))
            }
        })
    }
}

#[derive(Debug, Args)]
pub struct PilotArgs {
    #[command(subcommand)]
    command: Option<PilotCommand>,
}

#[derive(Debug, Subcommand)]
enum PilotCommand {
    /// Whether the pilot of the project goes, how far, and why it stopped
    Status,
    /// Cut the pilot of the project
    Off,
    /// Restart the pilot of the project: always (the level Autopilot, green deliveries merge
    /// alone), by day only, or each merge asked
    On {
        #[arg(value_enum, default_value = "always")]
        how: How,
    },
    /// The next item of the backlog, now
    Next,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum How {
    Always,
    Day,
    Validate,
}

impl PilotArgs {
    /// Returns the exit code.
    pub fn run(&self, root: &Path, out: &mut dyn Write) -> i32 {
        use tmrw_web_types::Pilot;
        report(out, || {
            let dirs = tmrw_config::Dirs::from_env().map_err(|error| error.to_string())?;
            let project = autopilot::project_for(dirs.data(), root)?;
            match &self.command {
                None | Some(PilotCommand::Status) => {}
                Some(PilotCommand::Off) => {
                    autopilot::set_pilot_of(dirs.data(), &project, Pilot::Off)?;
                }
                Some(PilotCommand::On { how }) => {
                    let pilot = match how {
                        How::Always => Pilot::Always,
                        How::Day => Pilot::Day,
                        How::Validate => Pilot::Validate,
                    };
                    autopilot::set_pilot_of(dirs.data(), &project, pilot)?;
                    crate::daemon::level::follow_pilot(
                        dirs.config(),
                        dirs.data(),
                        Path::new(&project),
                        pilot,
                    )?;
                }
                Some(PilotCommand::Next) => autopilot::ask_next(dirs.data(), &project)?,
            }
            let (on, pilot, stop) = autopilot::pilot_state(dirs.data(), &project);
            let how = match (on, pilot) {
                (false, _) | (_, Pilot::Off) => "off",
                (true, Pilot::Validate) => "on, each merge asked",
                (true, Pilot::Day) => "on, by day",
                (true, Pilot::Always) => "on, day and night",
            };
            let mut line = format!("pilot of {project}: {how}");
            if let Some(stop) = stop {
                line.push_str(&format!(" (stopped: {stop})"));
            }
            if let Some(pace) = autopilot::pilot_pace(dirs.data(), &project) {
                line.push_str(&format!(
                    "\n{} agent(s) running of {} possible, {} item(s) in flight",
                    pace.running, pace.places, pace.in_flight
                ));
                if let Some(reason) = pace.reason {
                    line.push_str(&format!(" · {reason}"));
                }
            }
            Ok(line)
        })
    }
}

/// Prints what `work` returns and gives the exit code: 0, or 1 with the error printed.
fn report(out: &mut dyn Write, work: impl FnOnce() -> Result<String, String>) -> i32 {
    match work() {
        Ok(text) => {
            let _ = writeln!(out, "{text}");
            0
        }
        Err(error) => {
            let _ = writeln!(out, "{error}");
            1
        }
    }
}
