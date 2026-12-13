//! The modes of the backlog pilot, as the web sets them (`SetAutopilot`, `SetAutopilotGlobal`):
//! `autopilot.json` beside the journal holds the global switch. The mode of an objective is the
//! `pilot:` of its milestone (`.tmrw/roadmap/<id>.md`); one without it follows what an older
//! `autopilot.json` holds for the objective, else `autopilot.default` of its project: `auto`
//! (`on`, the default) or `manual` (`off`).
//!
//! Migration: a file of an older version (without `version`) only holds the modes the person set
//! through `SetAutopilot`, so they stay as they are (a `manual` chosen by hand stays manual); the
//! objectives it does not name were `manual` by default and now follow `autopilot.default`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tmrw_web_types::{AutonomyMemory, Autopilot, Pilot, PilotPace};
use tmrw_work::{PilotMode, TrackedStore};

/// The night of the `night` mode, in minutes since midnight: 22:00 → 07:00. The day of the
/// `day` pilot is the rest.
const NIGHT: (u32, u32) = (22 * 60, 7 * 60);

/// How long the line of a TUI keeps the stop of its pilot before reading it again.
const WATCH_EVERY: Duration = Duration::from_secs(5);

/// The version of `autopilot.json` this daemon writes.
const VERSION: u32 = 2;

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct Modes {
    #[serde(default)]
    version: u32,
    #[serde(default = "on")]
    pub(super) global: bool,
    #[serde(default)]
    objectives: BTreeMap<String, Autopilot>,
    /// The target date of each objective that has one, in seconds since the epoch.
    #[serde(default)]
    targets: BTreeMap<String, i64>,
    /// The projects whose pilot the person cut (`false`); one absent goes.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    projects: BTreeMap<String, bool>,
    /// The projects whose next item the person asked for (« go »).
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    go: BTreeSet<String>,
    /// The groups whose next item, among their projects, the person asked for.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    go_groups: BTreeSet<String>,
    /// Why the pilot of a project stopped, as the status line and the web show it.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    stops: BTreeMap<String, String>,
    /// The order of priority the person gave the tickets of a project whose source keeps none
    /// (GitHub issues), by their ids, the first one first.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    order: BTreeMap<String, Vec<String>>,
    /// What the pilot of a project says without stopping (an ignored backlog file).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    notes: BTreeMap<String, String>,
    /// How far the pilot of each project goes on its own; one absent goes day and night.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pilots: BTreeMap<String, Pilot>,
    /// The projects whose items the pilot holds for want of memory.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    memory: BTreeMap<String, AutonomyMemory>,
    /// How far the pilot of each project goes and why it waits, as of its last beat.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    paces: BTreeMap<String, PilotPace>,
    /// The start (seconds) of the night or weekend the pilot of each project last worked in,
    /// until its report is left in the morning.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    nights: BTreeMap<String, i64>,
}

fn on() -> bool {
    true
}

impl Default for Modes {
    fn default() -> Self {
        Self {
            version: VERSION,
            global: true,
            objectives: BTreeMap::new(),
            targets: BTreeMap::new(),
            projects: BTreeMap::new(),
            go: BTreeSet::new(),
            go_groups: BTreeSet::new(),
            stops: BTreeMap::new(),
            order: BTreeMap::new(),
            notes: BTreeMap::new(),
            pilots: BTreeMap::new(),
            memory: BTreeMap::new(),
            paces: BTreeMap::new(),
            nights: BTreeMap::new(),
        }
    }
}

impl Modes {
    /// The mode of the objective `id`: the `pilot:` of its milestone when it has one, else the
    /// one the person set in `autopilot.json` (the older place), else `autopilot.default` of its
    /// project.
    pub(super) fn mode(&self, id: &str) -> Autopilot {
        let project = id.split_once('#').map_or(id, |(project, _)| project);
        milestone_pilot(project, id)
            .or_else(|| self.objectives.get(id).copied())
            .unwrap_or_else(|| default_mode(Path::new(project)))
    }

    /// The target date of the objective `id`, when one was set.
    pub(super) fn target(&self, id: &str) -> Option<i64> {
        self.targets.get(id).copied()
    }

    /// Whether the pilot of `project` goes: the switch and the project's own.
    pub(super) fn on(&self, project: &str) -> bool {
        self.global && self.projects.get(project).copied().unwrap_or(true)
    }

    /// How far the pilot of `project` goes on its own: `Off` when it is cut.
    pub(super) fn pilot(&self, project: &str) -> Pilot {
        match self.projects.get(project) {
            Some(false) => Pilot::Off,
            _ => self.pilots.get(project).copied().unwrap_or_default(),
        }
    }

    /// The order of priority the person gave the tickets of `project`, by their ids.
    pub(super) fn order(&self, project: &str) -> &[String] {
        self.order.get(project).map_or(&[], Vec::as_slice)
    }

    /// Whether the person asked for the next item of `project`.
    pub(super) fn asked(&self, project: &str) -> bool {
        self.go.contains(project)
    }

    /// The groups whose next item the person asked for.
    pub(super) fn asked_groups(&self) -> impl Iterator<Item = &str> {
        self.go_groups.iter().map(String::as_str)
    }

    /// Whether the person asked for the next item of the group `group`.
    pub(super) fn group_asked(&self, group: &str) -> bool {
        self.go_groups.contains(group)
    }

    /// Why the pilot of `project` stopped, when it did.
    pub(super) fn stop(&self, project: &str) -> Option<&str> {
        self.stops.get(project).map(String::as_str)
    }

    /// The memory an item of `project` waits for, while the pilot holds it for want of it.
    pub(super) fn memory(&self, project: &str) -> Option<AutonomyMemory> {
        self.memory.get(project).copied()
    }

    /// How far the pilot of `project` goes and why it waits, as of its last beat.
    pub(super) fn pace(&self, project: &str) -> Option<PilotPace> {
        self.paces.get(project).cloned()
    }

    /// The start of the night or weekend whose report `project` still owes, when it does.
    pub(super) fn night(&self, project: &str) -> Option<i64> {
        self.nights.get(project).copied()
    }

    /// What the pilot of `project` says without stopping, when it does.
    pub(super) fn note(&self, project: &str) -> Option<&str> {
        self.notes.get(project).map(String::as_str)
    }

    /// Whether the pilot may start the next ticket of `id` at `minute` (since local midnight).
    pub(super) fn runs(&self, id: &str, minute: u32) -> bool {
        let project = id.split_once('#').map_or(id, |(project, _)| project);
        let night = minute >= NIGHT.0 || minute < NIGHT.1;
        self.on(project)
            && !(self.pilot(project) == Pilot::Day && night)
            && match self.mode(id) {
                Autopilot::Auto => true,
                Autopilot::Night => night,
                Autopilot::Manual => false,
            }
    }
}

/// Takes everything `autopilot.json` of `data` holds about `project` (and its objectives
/// `project#…`), so that a project recreated at the same path starts without the old settings.
pub(crate) fn forget_project(data: &Path, project: &str) -> Result<(), String> {
    let file = ModesFile::new(data);
    if !file.0.exists() {
        return Ok(());
    }
    let mut modes = file.load();
    let prefix = format!("{project}#");
    let ours = |key: &String| key == project || key.starts_with(&prefix);
    modes.objectives.retain(|key, _| !ours(key));
    modes.targets.retain(|key, _| !ours(key));
    modes.projects.remove(project);
    modes.go.remove(project);
    modes.stops.remove(project);
    modes.order.remove(project);
    modes.notes.remove(project);
    modes.pilots.remove(project);
    modes.nights.remove(project);
    file.save(&modes)
}

/// `autopilot.json` of the daemon's folder.
pub(super) struct ModesFile(PathBuf);

impl ModesFile {
    pub(super) fn new(data: &Path) -> Self {
        Self(data.join("autopilot.json"))
    }

    pub(super) fn load(&self) -> Modes {
        std::fs::read_to_string(&self.0)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    /// Sets the mode of the objective `id`: in its milestone when the project keeps a tracked
    /// backlog with that milestone, else in this file.
    pub(super) fn set(&self, id: &str, mode: Autopilot) -> Result<(), String> {
        if let Some((project, name)) = id.split_once('#')
            && TrackedStore::open(project)
                .set_milestone_pilot(name, pilot_mode(mode))
                .map_err(|error| error.to_string())?
        {
            return Ok(());
        }
        let mut modes = self.load();
        modes.objectives.insert(id.to_owned(), mode);
        self.save(&modes)
    }

    pub(super) fn set_target(&self, id: &str, at: i64) -> Result<(), String> {
        let mut modes = self.load();
        modes.targets.insert(id.to_owned(), at);
        self.save(&modes)
    }

    pub(super) fn set_global(&self, on: bool) -> Result<(), String> {
        let mut modes = self.load();
        modes.global = on;
        self.save(&modes)
    }

    /// Cuts or restarts the pilot of `project`.
    pub(super) fn set_project(&self, project: &str, on: bool) -> Result<(), String> {
        let mut modes = self.load();
        modes.projects.insert(project.to_owned(), on);
        if on && modes.pilots.get(project) == Some(&Pilot::Off) {
            modes.pilots.remove(project);
        }
        self.save(&modes)
    }

    /// Sets how far the pilot of `project` goes: `Off` cuts it, the others restart it.
    pub(super) fn set_pilot(&self, project: &str, pilot: Pilot) -> Result<(), String> {
        let mut modes = self.load();
        modes
            .projects
            .insert(project.to_owned(), pilot != Pilot::Off);
        modes.pilots.insert(project.to_owned(), pilot);
        self.save(&modes)
    }

    /// Asks for the next item of `project` (`true`), or takes the request once served.
    pub(super) fn set_go(&self, project: &str, go: bool) -> Result<(), String> {
        let mut modes = self.load();
        let changed = match go {
            true => modes.go.insert(project.to_owned()),
            false => modes.go.remove(project),
        };
        if changed { self.save(&modes) } else { Ok(()) }
    }

    /// Asks for the next item of `group` among its projects (`true`), or takes the request once
    /// served.
    pub(super) fn set_group_go(&self, group: &str, go: bool) -> Result<(), String> {
        let mut modes = self.load();
        let changed = match go {
            true => modes.go_groups.insert(group.to_owned()),
            false => modes.go_groups.remove(group),
        };
        if changed { self.save(&modes) } else { Ok(()) }
    }

    /// Keeps the order of priority of the tickets of `project`, by their ids.
    pub(super) fn set_order(&self, project: &str, tickets: Vec<String>) -> Result<(), String> {
        let mut modes = self.load();
        modes.order.insert(project.to_owned(), tickets);
        self.save(&modes)
    }

    /// Files why the pilot of `project` stopped, or that it goes on again (`None`).
    pub(super) fn set_stop(&self, project: &str, stop: Option<&str>) -> Result<(), String> {
        let mut modes = self.load();
        match stop {
            Some(reason) => modes.stops.insert(project.to_owned(), reason.to_owned()),
            None => modes.stops.remove(project),
        };
        self.save(&modes)
    }

    /// Files the projects whose items the pilot holds for want of memory, in place of the last
    /// ones; the file is written only when they changed.
    pub(super) fn set_memory(&self, held: BTreeMap<String, AutonomyMemory>) -> Result<(), String> {
        let mut modes = self.load();
        if modes.memory == held {
            return Ok(());
        }
        modes.memory = held;
        self.save(&modes)
    }

    /// Files how far the pilot of `project` goes; the file is written only when it changed.
    pub(super) fn set_pace(&self, project: &str, pace: PilotPace) -> Result<(), String> {
        let mut modes = self.load();
        if modes.paces.get(project) == Some(&pace) {
            return Ok(());
        }
        modes.paces.insert(project.to_owned(), pace);
        self.save(&modes)
    }

    /// Files what the pilot of `project` says without stopping.
    /// Keeps (`Some`) or forgets the start of the night whose report `project` owes.
    pub(super) fn set_night(&self, project: &str, start: Option<i64>) -> Result<(), String> {
        let mut modes = self.load();
        if modes.nights.get(project).copied() == start {
            return Ok(());
        }
        match start {
            Some(start) => modes.nights.insert(project.to_owned(), start),
            None => modes.nights.remove(project),
        };
        self.save(&modes)
    }

    pub(super) fn set_note(&self, project: &str, note: &str) -> Result<(), String> {
        let mut modes = self.load();
        modes.notes.insert(project.to_owned(), note.to_owned());
        self.save(&modes)
    }

    fn save(&self, modes: &Modes) -> Result<(), String> {
        let modes = Modes {
            version: VERSION,
            global: modes.global,
            objectives: modes.objectives.clone(),
            targets: modes.targets.clone(),
            projects: modes.projects.clone(),
            go: modes.go.clone(),
            go_groups: modes.go_groups.clone(),
            stops: modes.stops.clone(),
            order: modes.order.clone(),
            notes: modes.notes.clone(),
            pilots: modes.pilots.clone(),
            memory: modes.memory.clone(),
            paces: modes.paces.clone(),
            nights: modes.nights.clone(),
        };
        let text = serde_json::to_string_pretty(&modes).map_err(|error| error.to_string())?;
        // Written aside then renamed: the CLI, the TUI and the daemon read it at any time, and a
        // half-written file reads as no pilot at all.
        let aside = self
            .0
            .with_extension(format!("json.{}.tmp", std::process::id()));
        std::fs::write(&aside, text)
            .and_then(|()| std::fs::rename(&aside, &self.0))
            .map_err(|error| format!("{}: {error}", self.0.display()))
    }
}

/// The project of the daemon that holds `root`, reached by its own path or through links: the
/// deepest one. A registry that cannot be read is an error, never an empty list.
fn project_of(data: &Path, root: &Path) -> Result<Option<String>, String> {
    let real = root.canonicalize().ok();
    let holds = |project: &String| {
        root.starts_with(project)
            || real
                .as_deref()
                .is_some_and(|real| real.starts_with(project))
    };
    Ok(super::projects::ProjectList::new(data)
        .try_paths()?
        .into_iter()
        .filter(holds)
        .max_by_key(String::len))
}

/// Why the pilot of the project of a TUI session stopped, for the line over its input: read
/// again every few seconds rather than at each frame.
pub(crate) struct PilotWatch {
    data: PathBuf,
    cwd: PathBuf,
    last: Mutex<Option<(Instant, Option<String>)>>,
}

impl std::fmt::Debug for PilotWatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PilotWatch")
    }
}

impl PilotWatch {
    pub(crate) fn new(data: PathBuf, cwd: PathBuf) -> Self {
        Self {
            data,
            cwd,
            last: Mutex::new(None),
        }
    }

    fn read(&self) -> Option<String> {
        let project = project_of(&self.data, &self.cwd).ok().flatten()?;
        let modes = ModesFile::new(&self.data).load();
        modes.stop(&project).map(str::to_owned)
    }
}

impl tmrw_tui::PilotWatch for PilotWatch {
    fn stop(&self) -> Option<String> {
        let mut last = self.last.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((at, stop)) = last.as_ref()
            && at.elapsed() < WATCH_EVERY
        {
            return stop.clone();
        }
        let stop = self.read();
        *last = Some((Instant::now(), stop.clone()));
        stop
    }
}

/// The pilot of the project that holds `params.root`, driven from the TUI: `pilot.switch` cuts or
/// restarts it (`on`, else it flips), `pilot.next` asks for its next item. Returns the project and
/// whether its pilot goes, with why it stopped when it did.
pub(super) fn drive(data: &Path, method: &str, params: &Value) -> Result<Value, String> {
    let root = Path::new(params["root"].as_str().unwrap_or_default());
    let project = project_for(data, root)?;
    let file = ModesFile::new(data);
    if method == super::protocol::PILOT_NEXT {
        file.set_go(&project, true)?;
    } else {
        let on = params["on"]
            .as_bool()
            .unwrap_or_else(|| !file.load().on(&project));
        file.set_project(&project, on)?;
    }
    let modes = file.load();
    Ok(json!({
        "project": project,
        "on": modes.on(&project),
        "stop": modes.stop(&project),
        "note": modes.note(&project),
    }))
}

/// An objective of a project: its name, the mode of its pilot, and how far it is.
#[derive(Debug, Clone)]
pub(crate) struct GoalRow {
    pub name: String,
    pub mode: &'static str,
    pub done: u32,
    pub total: u32,
}

fn mode_name(mode: Autopilot) -> &'static str {
    match mode {
        Autopilot::Auto => "auto",
        Autopilot::Night => "night",
        Autopilot::Manual => "manual",
    }
}

/// The project of the daemon that holds `root`, or the error the shell and the TUI show.
pub(crate) fn project_for(data: &Path, root: &Path) -> Result<String, String> {
    project_of(data, root)
        .map_err(|error| format!("the projects of the daemon cannot be read: {error}"))?
        .ok_or_else(|| {
            "this folder is not a project of the daemon: add it to pilot its backlog".to_owned()
        })
}

/// The objectives (milestones of the tracked backlog) of `project` with their pilot mode.
pub(crate) fn goals(data: &Path, project: &str) -> Result<Vec<GoalRow>, String> {
    let store = TrackedStore::open(project);
    let items = store.items().map_err(|error| error.to_string())?;
    let modes = ModesFile::new(data).load();
    let rows = store
        .milestones()
        .map_err(|error| error.to_string())?
        .into_iter()
        .map(|milestone| {
            let of: Vec<_> = items
                .iter()
                .filter(|item| item.milestone.as_deref() == Some(milestone.title.as_str()))
                .collect();
            GoalRow {
                mode: mode_name(modes.mode(&format!("{project}#{}", milestone.title))),
                done: of
                    .iter()
                    .filter(|item| item.status == tmrw_work::Status::Done)
                    .count() as u32,
                total: of.len() as u32,
                name: milestone.title,
            }
        })
        .collect();
    Ok(rows)
}

/// Sets the pilot of the objective `name` of `project` (an exact title or id, else the only one
/// that starts with it) to `mode`; without one, `auto` becomes `manual` and the others `auto`.
pub(crate) fn set_goal(
    data: &Path,
    project: &str,
    name: &str,
    mode: Option<&str>,
) -> Result<GoalRow, String> {
    let rows = goals(data, project)?;
    let wanted = name.trim().to_lowercase();
    let exact: Vec<&GoalRow> = rows
        .iter()
        .filter(|row| row.name.to_lowercase() == wanted)
        .collect();
    let found = match exact.as_slice() {
        [one] => (*one).clone(),
        _ => {
            let near: Vec<&GoalRow> = rows
                .iter()
                .filter(|row| row.name.to_lowercase().starts_with(&wanted))
                .collect();
            match near.as_slice() {
                [one] => (*one).clone(),
                [] => return Err(format!("no objective named `{name}`")),
                _ => return Err(format!("`{name}` names several objectives")),
            }
        }
    };
    let next = match mode {
        Some("auto") => Autopilot::Auto,
        Some("night") => Autopilot::Night,
        Some("manual" | "off") => Autopilot::Manual,
        Some(other) => return Err(format!("unknown mode `{other}`: auto, night or off")),
        None if found.mode == "manual" => Autopilot::Auto,
        None => Autopilot::Manual,
    };
    ModesFile::new(data).set(&format!("{project}#{}", found.name), next)?;
    Ok(GoalRow {
        mode: mode_name(next),
        ..found
    })
}

/// How the pilot of `project` stands: whether it goes, how far, and why it stopped.
pub(crate) fn pilot_state(data: &Path, project: &str) -> (bool, Pilot, Option<String>) {
    let modes = ModesFile::new(data).load();
    (
        modes.on(project),
        modes.pilot(project),
        modes.stop(project).map(str::to_owned),
    )
}

/// How far the pilot of `project` goes and why it waits, as of its last beat.
pub(crate) fn pilot_pace(data: &Path, project: &str) -> Option<PilotPace> {
    ModesFile::new(data).load().pace(project)
}

/// Sets how far the pilot of `project` goes, or asks for its next item.
/// Sets the pilot of `project`; turning it on forgets why it stopped last time.
pub(crate) fn set_pilot_of(data: &Path, project: &str, pilot: Pilot) -> Result<(), String> {
    let file = ModesFile::new(data);
    file.set_pilot(project, pilot)?;
    if pilot != Pilot::Off {
        file.set_stop(project, None)?;
    }
    Ok(())
}

pub(crate) fn ask_next(data: &Path, project: &str) -> Result<(), String> {
    ModesFile::new(data).set_go(project, true)
}

fn autopilot(mode: PilotMode) -> Autopilot {
    match mode {
        PilotMode::Auto => Autopilot::Auto,
        PilotMode::Manual => Autopilot::Manual,
        PilotMode::Night => Autopilot::Night,
    }
}

fn pilot_mode(mode: Autopilot) -> PilotMode {
    match mode {
        Autopilot::Auto => PilotMode::Auto,
        Autopilot::Manual => PilotMode::Manual,
        Autopilot::Night => PilotMode::Night,
    }
}

/// The `pilot:` of the milestone the objective `id` names in the tracked backlog of `project`.
fn milestone_pilot(project: &str, id: &str) -> Option<Autopilot> {
    let name = id.split_once('#')?.1;
    TrackedStore::open(project)
        .milestones()
        .ok()?
        .into_iter()
        .find(|milestone| milestone.title == name)
        .and_then(|milestone| milestone.pilot)
        .map(autopilot)
}

/// The mode of an objective of `project` the person did not set: `autopilot.default`.
fn default_mode(project: &Path) -> Autopilot {
    let on = tmrw_config::Dirs::from_env().ok().is_none_or(|dirs| {
        tmrw_config::Config::load(project, dirs.config())
            .autopilot_default()
            .unwrap_or(true)
    });
    if on {
        Autopilot::Auto
    } else {
        Autopilot::Manual
    }
}

/// The minutes since local midnight, now.
pub(super) fn minute_now() -> u32 {
    let now = jiff::tz::TimeZone::system().to_datetime(jiff::Timestamp::now());
    u32::try_from(i32::from(now.hour()) * 60 + i32::from(now.minute())).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_of_a_tui_in_the_project_reads_why_its_pilot_stopped() {
        use tmrw_tui::PilotWatch as _;
        let data = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        let root = project.path().canonicalize().unwrap();
        let folders = crate::projects::Folders::new(data.path().join("ws"), None, Vec::new());
        super::super::projects::ProjectList::with(data.path(), folders)
            .add(&root)
            .unwrap();
        let watch = PilotWatch::new(data.path().to_owned(), root.join("src"));
        assert_eq!(watch.stop(), None);

        let name = project_of(data.path(), &root).unwrap().unwrap();
        ModesFile::new(data.path())
            .set_stop(&name, Some("pilot stopped: a question waits for you"))
            .unwrap();
        let fresh = PilotWatch::new(data.path().to_owned(), root.join("src"));
        assert_eq!(
            fresh.stop().as_deref(),
            Some("pilot stopped: a question waits for you")
        );
    }

    /// `tmrw pilot` in a project said « not a project of the daemon » when the registry could
    /// not be read: the cause is said instead, and a folder reached through a link is found.
    #[test]
    fn the_shell_finds_its_project_through_a_link_and_never_takes_a_bad_registry_for_none() {
        let data = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        let root = project.path().canonicalize().unwrap();
        let folders = crate::projects::Folders::new(data.path().join("ws"), None, Vec::new());
        super::super::projects::ProjectList::with(data.path(), folders)
            .add(&root)
            .unwrap();
        std::fs::create_dir(root.join("src")).unwrap();
        let link = data.path().join("link");
        std::os::unix::fs::symlink(&root, &link).unwrap();
        let name = root.display().to_string();
        assert_eq!(
            project_for(data.path(), &link.join("src")),
            Ok(name.clone())
        );
        assert_eq!(project_for(data.path(), &root), Ok(name));

        std::fs::write(data.path().join("registry.json"), "{\"projects\": [").unwrap();
        let error = project_for(data.path(), &root).unwrap_err();
        assert!(error.contains("cannot be read"), "{error}");
    }

    #[test]
    fn a_night_objective_runs_only_at_night_and_the_switch_stops_all() {
        let dir = tempfile::tempdir().unwrap();
        let file = ModesFile::new(dir.path());
        assert!(file.load().runs("/p#A", 12 * 60), "unset is auto");
        file.set("/p#A", Autopilot::Night).unwrap();
        file.set("/p#B", Autopilot::Manual).unwrap();
        let modes = file.load();
        assert!(!modes.runs("/p#A", 12 * 60));
        assert!(modes.runs("/p#A", 23 * 60) && modes.runs("/p#A", 6 * 60));
        assert!(!modes.runs("/p#B", 23 * 60));
        file.set_global(false).unwrap();
        assert!(!file.load().runs("/p#C", 12 * 60));
        assert_eq!(file.load().mode("/p#A"), Autopilot::Night);
    }

    #[test]
    fn the_pilot_of_a_milestone_wins_over_autopilot_json() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("p");
        std::fs::create_dir_all(project.join(".tmrw/roadmap")).unwrap();
        for (id, title, pilot) in [("m1", "Launch", "pilot: manual\n"), ("m2", "Later", "")] {
            std::fs::write(
                project.join(format!(".tmrw/roadmap/{id}.md")),
                format!("---\nid: {id}\ntitle: {title}\nhorizon: now\n{pilot}---\n"),
            )
            .unwrap();
        }
        let root = project.display().to_string();
        let file = ModesFile::new(dir.path());
        std::fs::write(
            dir.path().join("autopilot.json"),
            format!(r#"{{"global": true, "objectives": {{"{root}#Launch": "auto", "{root}#Later": "night"}}}}"#),
        )
        .unwrap();
        let modes = file.load();
        assert_eq!(modes.mode(&format!("{root}#Launch")), Autopilot::Manual);
        assert_eq!(modes.mode(&format!("{root}#Later")), Autopilot::Night);
        assert!(!modes.runs(&format!("{root}#Launch"), 12 * 60));

        file.set(&format!("{root}#Launch"), Autopilot::Night)
            .unwrap();
        assert_eq!(
            file.load().mode(&format!("{root}#Launch")),
            Autopilot::Night
        );
        let text = std::fs::read_to_string(project.join(".tmrw/roadmap/m1.md")).unwrap();
        assert!(text.contains("pilot: night"), "{text}");
    }

    #[test]
    fn the_pilot_of_a_project_is_one_choice_from_off_to_day_and_night() {
        let dir = tempfile::tempdir().unwrap();
        let file = ModesFile::new(dir.path());
        assert_eq!(file.load().pilot("/p"), Pilot::Always);
        file.set_pilot("/p", Pilot::Day).unwrap();
        let modes = file.load();
        assert!(modes.runs("/p#A", 12 * 60) && !modes.runs("/p#A", 23 * 60));
        file.set_pilot("/p", Pilot::Off).unwrap();
        assert!(!file.load().on("/p"));
        file.set_project("/p", true).unwrap();
        assert_eq!(file.load().pilot("/p"), Pilot::Always);
    }

    #[test]
    fn an_older_file_keeps_the_chosen_manual_and_the_rest_follows_the_default() {
        let dir = tempfile::tempdir().unwrap();
        let (on, off) = (dir.path().join("on"), dir.path().join("off"));
        for (project, value) in [(&on, "on"), (&off, "off")] {
            std::fs::create_dir_all(project.join(".tmrw")).unwrap();
            std::fs::write(
                project.join(".tmrw/tmrw.jsonc"),
                format!(r#"{{"autopilot": {{"default": "{value}"}}}}"#),
            )
            .unwrap();
        }
        let (on, off) = (on.display().to_string(), off.display().to_string());
        std::fs::write(
            dir.path().join("autopilot.json"),
            format!(r#"{{"global": true, "objectives": {{"{on}#Chosen": "manual"}}}}"#),
        )
        .unwrap();
        let file = ModesFile::new(dir.path());
        let modes = file.load();
        assert_eq!(modes.mode(&format!("{on}#Chosen")), Autopilot::Manual);
        assert_eq!(modes.mode(&format!("{on}#Framed")), Autopilot::Auto);
        assert_eq!(modes.mode(&format!("{off}#Framed")), Autopilot::Manual);
        file.set_global(true).unwrap();
        let text = std::fs::read_to_string(dir.path().join("autopilot.json")).unwrap();
        assert!(text.contains(r#""version": 2"#), "{text}");
        assert_eq!(file.load().mode(&format!("{on}#Chosen")), Autopilot::Manual);
    }
}
