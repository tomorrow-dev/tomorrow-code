//! The workflow script that does a PR node: implement, verify, review cold, fix. The default is
//! built in; a project replaces it with `.tmrw/workflows/item.js`, the user for all projects with
//! `~/.config/tmrw/workflows/item.js`. The engine keeps admission, retries and the merge; the
//! script only says how one item is worked on.

use std::path::{Path, PathBuf};

use serde_json::json;

/// What `tmrw workflow` reads as the built-in script of an item.
pub const BUILTIN: &str = "builtin:item";

/// The default script, in the language of workflow scripts.
pub const DEFAULT: &str = include_str!("item_default.js");

/// The script to run for an item of the project at `root`: the project's file, then the user's,
/// then the built-in one.
pub fn script_of(root: &Path, config: Option<&Path>) -> String {
    let own: [Option<PathBuf>; 2] = [
        Some(root.join(".tmrw/workflows/item.js")),
        config.map(|dir| dir.join("workflows/item.js")),
    ];
    own.into_iter()
        .flatten()
        .find(|path| path.is_file())
        .map_or_else(|| BUILTIN.to_owned(), |path| path.display().to_string())
}

/// The folder, relative to the worktree, where the item keeps the proof of its delivery: the
/// before and after captures and the sentence of result.
pub fn proof_dir(item: Option<&str>) -> String {
    format!(".tmrw/proofs/{}", proof_name(item))
}

/// The name of the folder of the proof of `item`: its id for a tracked item, else the ticket
/// reduced to lowercase letters, digits and dashes.
pub fn proof_name(item: Option<&str>) -> String {
    let item = item.map(|ticket| super::pilot::tracked_item(ticket).map_or(ticket, |(_, id)| id));
    item.unwrap_or("item")
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect()
}

/// The file of the proof folder that says the captures could not be taken on this machine.
pub const NO_CAPTURE: &str = "no-capture";

/// Whether this machine has a browser the agent can take captures with.
fn has_browser() -> bool {
    const BROWSERS: [&str; 6] = [
        "chromium",
        "chromium-browser",
        "google-chrome",
        "google-chrome-stable",
        "firefox",
        "microsoft-edge",
    ];
    let paths = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&paths).any(|dir| BROWSERS.iter().any(|name| dir.join(name).is_file()))
}

/// The extensions of the files that make a screen.
const SCREENS: [&str; 9] = [
    "tsx", "jsx", "html", "css", "scss", "vue", "svelte", "swift", "kt",
];

/// The files the card of `task` lists under `## Files`.
fn card_files(task: &str) -> impl Iterator<Item = &str> + Clone {
    task.lines()
        .skip_while(|line| line.trim() != "## Files")
        .skip(1)
        .take_while(|line| !line.starts_with("## "))
        .filter_map(|line| line.trim().strip_prefix("- "))
}

fn is_screen(file: &str) -> bool {
    let extension = file.rsplit('.').next().unwrap_or_default();
    SCREENS.contains(&extension.trim_matches('`'))
}

/// Whether the item changes a screen: its card lists a file of one.
pub fn is_visual(task: &str) -> bool {
    card_files(task).any(is_screen)
}

/// The words of a card that say the item is about the interface.
const UI_WORDS: [&str; 5] = [" ui ", "interface", "écran", "screen", "maquette"];

/// The phrases where an interface word is not about a screen.
const NOT_UI: [&str; 6] = [
    "api interface",
    "interface api",
    "interface de stockage",
    "storage interface",
    "screen reader",
    "screen readers",
];

/// Whether the item touches the interface: the files its card lists under `## Files` decide when
/// it has some; otherwise its text names the interface, outside paths and phrases like « API
/// interface » or « screen reader ».
pub fn is_ui(task: &str) -> bool {
    if card_files(task).next().is_some() {
        return is_visual(task);
    }
    let words: String = task
        .split_whitespace()
        .filter(|word| {
            !word.contains('/') && !word.trim_end_matches(['.', ',', ':', ';']).contains('.')
        })
        .collect::<Vec<_>>()
        .join(" ");
    let mut text = format!(
        " {} ",
        words
            .to_lowercase()
            .replace(|c: char| !c.is_alphanumeric(), " ")
    );
    text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut text = format!(" {text} ");
    for phrase in NOT_UI {
        text = text.replace(&format!(" {phrase} "), " ");
    }
    UI_WORDS.iter().any(|word| text.contains(word))
}

/// The captures the proof of an item that touches the interface needs, in its proof folder.
pub const CAPTURES: [&str; 2] = ["desktop.png", "mobile.png"];

/// The instruction of visual quality a step of an item that touches the interface receives.
pub const DESIGN: &str = "\n\n## Visual quality\nThis item touches the interface: follow the skill \
`design` of the plugin tomorrow-skills (`/tomorrow-skills:design`). If it is not available, hold to \
this: no raw native control (a bare `<select>`, `<input type=date>`, default button) where the \
project has a component; one assumed visual direction, the tokens of the project for colours, \
spacing and type. Then loop, at most 3 rounds: render the screen, capture it at 1440 px wide, at \
360 px wide and in the dark theme, score each capture out of 5 on hierarchy, alignment, spacing, \
contrast, consistency, states, raw native controls, density, mobile and dark, and fix every \
criterion under 4. Capture with the capture tool of tmrw when it has one, else a configured \
browser MCP server (Playwright, chrome-devtools or another); with neither, say the captures are \
impossible: the item then waits for the person, it is never done without them.";

/// Whether the item is small enough to skip the capture of its result and the lessons: its card
/// lists at most two files under `## Files`, none of them a screen.
pub fn is_light(task: &str) -> bool {
    let files = card_files(task);
    files.clone().next().is_some() && files.clone().count() <= 2 && !files.clone().any(is_screen)
}

/// The command line, after the options of the client, that runs `script` on `task` with `model`.
pub fn argv(script: &str, task: &str, model: &str, item: Option<&str>) -> Vec<String> {
    vec![
        "workflow".to_owned(),
        script.to_owned(),
        "--args".to_owned(),
        json!({ "task": task, "model": model, "proof": proof_dir(item), "light": is_light(task), "visual": is_ui(task), "browser": has_browser() })
            .to_string(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_project_script_wins_over_the_user_one_and_the_built_in() {
        let project = tempfile::tempdir().unwrap();
        let config = tempfile::tempdir().unwrap();
        assert_eq!(script_of(project.path(), Some(config.path())), BUILTIN);
        std::fs::create_dir_all(config.path().join("workflows")).unwrap();
        std::fs::write(config.path().join("workflows/item.js"), "x").unwrap();
        let user = script_of(project.path(), Some(config.path()));
        assert!(user.starts_with(config.path().to_str().unwrap()));
        std::fs::create_dir_all(project.path().join(".tmrw/workflows")).unwrap();
        std::fs::write(project.path().join(".tmrw/workflows/item.js"), "x").unwrap();
        let own = script_of(project.path(), Some(config.path()));
        assert!(own.starts_with(project.path().to_str().unwrap()));
    }

    #[test]
    fn the_proof_folder_is_named_after_the_item() {
        assert_eq!(proof_dir(Some("backlog:K7m2")), ".tmrw/proofs/backlog-k7m2");
        assert_eq!(proof_dir(None), ".tmrw/proofs/item");
    }

    #[test]
    fn a_card_with_one_plain_file_is_light() {
        let card = |files: &str| format!("# Task\nx\n\n## Files\n{files}\n## Proofs\n- a\n");
        assert!(is_light(&card("- HELLO.md\n")));
        assert!(!is_light(&card("- web/page.tsx\n")));
        assert!(!is_light(&card("- a.rs\n- b.rs\n- c.rs\n")));
        assert!(!is_light(&card("")));
        assert!(!is_light("no card"));
        assert!(is_visual(&card("- web/page.tsx\n")));
        assert!(!is_visual(&card("- a.rs\n")));
        assert!(is_ui(&card("- web/page.tsx\n")));
        assert!(is_ui("# Settings screen\nA new page of the UI."));
        assert!(!is_ui(&card("- a.rs\n")));
        assert!(!is_ui(&card("- src/screen.rs\n")), "the files decide");
        assert!(!is_ui("Expose the API interface of the store"));
        assert!(!is_ui("Une interface de stockage pour les jetons"));
        assert!(!is_ui("Announce the progress to a screen reader"));
        assert!(!is_ui("Fix crates/tmrw-tui/src/screen_state.rs"));
    }

    #[test]
    fn the_built_in_script_is_a_valid_workflow() {
        let script = tmrw_repl::Workflow::parse(DEFAULT).unwrap();
        assert_eq!(script.meta().name, "item");
    }
}
