//! The workflow script that does a PR node: implement, verify, review cold, fix. The default is
//! built in; a project replaces it with `.tmrw/workflows/item.js`, the user for all projects with
//! `~/.config/tmrw/workflows/item.js`. The engine keeps admission, retries and the merge; the
//! script only says how one item is worked on.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::json;
use tmrw_core::ModelTier;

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

/// The folder of the proof of the step `node` of `item`, inside the item's: each step writes
/// its own, so two steps of an item never conflict on the same `result.md` (nmhp: 6 merges of 10
/// in conflict on the proof files).
pub fn step_proof_dir(item: Option<&str>, node: i64) -> String {
    format!("{}/{node}", proof_dir(item))
}

/// The folder of the latest proof of an item in its folder `item`: the step folder with the
/// highest node, else the item folder itself (the layout before the step folders).
pub fn latest_proof(item: &Path) -> PathBuf {
    std::fs::read_dir(item)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.path().is_dir())
        .filter_map(|entry| {
            Some((
                entry.file_name().to_str()?.parse::<i64>().ok()?,
                entry.path(),
            ))
        })
        .max_by_key(|(node, _)| *node)
        .map_or_else(|| item.to_path_buf(), |(_, path)| path)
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

/// The extensions of the files that make a screen.
const SCREENS: [&str; 9] = [
    "tsx", "jsx", "html", "css", "scss", "vue", "svelte", "swift", "kt",
];

/// The files the card of `task` lists under `## Files`.
pub(super) fn files_of(task: &str) -> impl Iterator<Item = &str> + Clone {
    card_files(task)
}

/// The files the card of `task` lists under `## Files`.
fn card_files(task: &str) -> impl Iterator<Item = &str> + Clone {
    task.lines()
        .skip_while(|line| line.trim() != "## Files")
        .skip(1)
        .take_while(|line| !line.starts_with("## "))
        .filter_map(|line| line.trim().strip_prefix("- "))
}

/// The files the card of `task` lists under `## Files`, without their backticks.
pub fn files(task: &str) -> BTreeSet<String> {
    card_files(task)
        .map(|file| file.trim().trim_matches('`').to_owned())
        .filter(|file| !file.is_empty())
        .collect()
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

/// What the proof folder of an item of the interface holds of its captures.
#[derive(Debug, PartialEq, Eq)]
pub enum Captures {
    Taken,
    /// These captures are missing, and a browser could take them.
    Missing(Vec<&'static str>),
    /// No capture can be taken here: no browser, or the agent marked them impossible. The proof
    /// folder says so (its [`NO_CAPTURE`] file); the visual proof is not required.
    Unavailable(String),
}

impl Captures {
    /// The captures of the proof folder `folder`, `browser` saying whether this machine has one;
    /// marks the folder when none can be taken.
    pub fn settle(folder: &Path, browser: bool) -> Self {
        let missing: Vec<&str> = CAPTURES
            .into_iter()
            .filter(|shot| !folder.join(shot).is_file())
            .collect();
        let marked = folder.join(NO_CAPTURE).is_file();
        match (missing.is_empty(), marked, browser) {
            (true, _, _) => Self::Taken,
            (false, true, _) => Self::Unavailable(
                "the captures could not be taken (the step marked them `no-capture`): the visual \
                 proof is not required"
                    .to_owned(),
            ),
            (false, false, false) => {
                let _ = std::fs::create_dir_all(folder)
                    .and_then(|()| std::fs::write(folder.join(NO_CAPTURE), ""));
                Self::Unavailable(
                    "no browser on this machine (no Chromium in PATH and none downloaded by \
                     tmrw): the Show phase and the captures are skipped, the visual proof is not \
                     required"
                        .to_owned(),
                )
            }
            (false, false, true) => Self::Missing(missing),
        }
    }

    /// Whether the proof folder `folder` says no capture could be taken.
    pub fn impossible(folder: &Path) -> bool {
        folder.join(NO_CAPTURE).is_file() && !folder.join(CAPTURES[0]).is_file()
    }
}

/// The instruction of visual quality a step of an item that touches the interface receives: the
/// installed hub that proves interfaces (`hub`, found by capability), else the floor of
/// [`DESIGN_FLOOR`] alone.
pub fn design(hub: Option<&tmrw_core::Hub>) -> String {
    let lead = match hub {
        Some(hub) => format!(
            "\n\n## Visual quality\nThis item touches the interface: follow the skill `/{}`, \
             the hub of interfaces installed here. Whatever it says, hold to this floor: ",
            hub.name()
        ),
        None => "\n\n## Visual quality\nThis item touches the interface and no hub of interfaces \
                 is installed here (`tmrw doctor` tells how to add one): hold to this: "
            .to_owned(),
    };
    lead + DESIGN_FLOOR
}

/// The rules of visual quality that hold with or without a hub of interfaces.
const DESIGN_FLOOR: &str = "no raw native control (a bare `<select>`, `<input type=date>`, default button) where the \
project has a component; one assumed visual direction, the tokens of the project for colours, \
spacing and type. Then loop, at most 3 rounds: render the screen, capture it at 1440 px wide, at \
360 px wide and in the dark theme, score each capture out of 5 on hierarchy, alignment, spacing, \
contrast, consistency, states, raw native controls, density, mobile and dark, and fix every \
criterion under 4. Capture with `tmrw capture <address> --out <folder>` (desktop.png at 1440 px, \
mobile.png at 390 px, dark.png, whole page, with the errors of the console; start the server in \
the same command, it is waited for), or `--out <file>.png --width <px> [--dark]` for one; if it \
exits with code 3 (no browser here), a configured browser MCP server (Playwright, chrome-devtools \
or another); with neither, create the empty file `no-capture` in the proof folder and go on: the \
visual proof is then not required.";

/// Whether the item is small enough to skip the capture of its result and the lessons: its card
/// lists at most two files under `## Files`, none of them a screen.
pub fn is_light(task: &str) -> bool {
    let files = card_files(task);
    files.clone().next().is_some() && files.clone().count() <= 2 && !files.clone().any(is_screen)
}

/// The model and effort of each phase of the item script.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Phases {
    /// Implement and Fix: the phases that write the code.
    pub build: ModelTier,
    pub review: ModelTier,
    /// The show of the result: launch the app, capture it.
    pub show: ModelTier,
}

impl Phases {
    /// Every phase on `model`, at its usual effort.
    #[cfg(test)]
    pub fn same(model: &str) -> Self {
        let tier = |effort| ModelTier {
            model: model.to_owned(),
            effort,
        };
        Self {
            build: tier("high"),
            review: tier("medium"),
            show: tier("low"),
        }
    }
}

/// What the engine tells the item script of a step, beside its task.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub phases: Phases,
    /// What failed in the attempt before, with its output: the step starts from Fix in its
    /// worktree instead of implementing again.
    pub fix: Option<String>,
    /// The card of the step, its criteria and its ticket, once: what the review, a Fix and the
    /// show of the result read instead of the whole task.
    pub brief: Option<String>,
    /// The commit the diff of the step starts from: the agents that read the diff get it.
    pub base: Option<String>,
    /// The folder of the proof of the step, relative to its worktree; the item's when `None`.
    pub proof: Option<String>,
}

impl Step {
    /// A step that starts from its beginning, with the models of `phases`.
    pub fn new(phases: Phases) -> Self {
        Self {
            phases,
            fix: None,
            brief: None,
            base: None,
            proof: None,
        }
    }
}

/// The command line, after the options of the client, that runs `script` on `task` for `step`.
/// `model` and `effort` stay those of the build, for the scripts written before the phases had
/// models of their own.
pub fn argv(script: &str, task: &str, step: &Step, item: Option<&str>) -> Vec<String> {
    let phases = &step.phases;
    let tier = |tier: &ModelTier| json!({ "model": tier.model, "effort": tier.effort });
    let visual = is_ui(task);
    // The browser is downloaded while the item is worked on, for its Show phase.
    let browser = if visual {
        crate::capture::prepare()
    } else {
        crate::capture::available()
    };
    vec![
        "workflow".to_owned(),
        script.to_owned(),
        "--args".to_owned(),
        json!({
            "task": task,
            "model": phases.build.model,
            "effort": phases.build.effort,
            "review": tier(&phases.review),
            "show": tier(&phases.show),
            "proof": step.proof.clone().unwrap_or_else(|| proof_dir(item)),
            "light": is_light(task),
            "visual": visual,
            "browser": browser,
            "fix": step.fix,
            "brief": step.brief,
            "base": step.base,
        })
        .to_string(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::future::BoxFuture;
    use serde_json::Value;
    use std::sync::Mutex;

    /// The agents of a run of the default script: their options, in order, each answered by
    /// `answer` from its phase.
    struct Played {
        calls: Mutex<Vec<Value>>,
        phase: Mutex<String>,
        answer: fn(&str) -> Result<Value, String>,
    }

    impl tmrw_repl::AgentRunner for Played {
        fn agent(&self, options: Value) -> BoxFuture<'_, Result<Value, String>> {
            let phase = self.phase.lock().unwrap().clone();
            let mut options = options;
            options["phase"] = Value::String(phase.clone());
            self.calls.lock().unwrap().push(options);
            let answer = (self.answer)(&phase);
            Box::pin(async move { answer })
        }

        fn phase(&self, title: String) {
            *self.phase.lock().unwrap() = title;
        }
    }

    /// Runs the default script on `args`, each agent answered by `answer`: the calls and the
    /// result (or the error) of the run.
    fn play(args: Value, answer: fn(&str) -> Result<Value, String>) -> (Vec<Value>, String) {
        let script = tmrw_repl::Workflow::parse(DEFAULT).unwrap();
        let played = Played {
            calls: Mutex::new(Vec::new()),
            phase: Mutex::new(String::new()),
            answer,
        };
        let output = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(script.run(&args, &played, &tmrw_repl::StopSignal::new()))
            .unwrap();
        let end = output
            .error()
            .map(|error| format!("error: {error}"))
            .unwrap_or_else(|| output.result().unwrap_or(output.stdout()).to_owned());
        (played.calls.into_inner().unwrap(), end)
    }

    /// The arguments the engine gives the script, `extra` over them.
    fn args_with(extra: Value) -> Value {
        let argv = argv(
            BUILTIN,
            "# Task\nDo it",
            &Step::new(Phases {
                build: ModelTier {
                    model: "claude-opus-5-5".into(),
                    effort: "high",
                },
                review: ModelTier {
                    model: "claude-sonnet-5-5".into(),
                    effort: "medium",
                },
                show: ModelTier {
                    model: "claude-sonnet-5-5".into(),
                    effort: "low",
                },
            }),
            None,
        );
        let mut args: Value = serde_json::from_str(&argv[3]).unwrap();
        for (key, value) in extra.as_object().unwrap() {
            args[key] = value.clone();
        }
        args
    }

    #[test]
    fn implement_and_fix_run_on_the_build_model_review_and_show_on_the_light_one() {
        let (calls, _) = play(
            args_with(json!({ "visual": true, "browser": true })),
            |phase| {
                Ok(match phase {
                    "Review" => json!({ "blocking": ["a bug"], "notes": [] }),
                    _ => json!("done"),
                })
            },
        );
        let tier = |call: &Value| {
            (
                call["phase"].as_str().unwrap().to_owned(),
                call["model"].as_str().unwrap_or_default().to_owned(),
                call["effort"].as_str().unwrap_or_default().to_owned(),
            )
        };
        for call in &calls {
            let (phase, model, effort) = tier(call);
            let expected = match phase.as_str() {
                "Implement" | "Verify" | "Fix" => ("claude-opus-5-5", "high"),
                "Review" => ("claude-sonnet-5-5", "medium"),
                "Show" => ("claude-sonnet-5-5", "low"),
                other => panic!("unknown phase {other}"),
            };
            assert_eq!((model.as_str(), effort.as_str()), expected, "{phase}");
        }
        assert!(calls.iter().any(|call| call["phase"] == "Show"));
        assert!(calls.iter().any(|call| call["phase"] == "Fix"));
    }

    #[test]
    fn only_what_blocks_goes_to_fix_the_notes_go_to_the_report() {
        let phases = |calls: &[Value]| -> Vec<String> {
            calls
                .iter()
                .map(|call| call["phase"].as_str().unwrap().to_owned())
                .collect()
        };
        let (calls, report) = play(args_with(json!({})), |phase| {
            Ok(match phase {
                "Review" => json!({ "blocking": [], "notes": ["rename `x` in a.rs:3"] }),
                _ => json!("done"),
            })
        });
        assert_eq!(
            phases(&calls),
            ["Implement", "Review"],
            "a note fixes nothing"
        );
        assert!(report.contains("rename `x` in a.rs:3"), "{report}");
        let review = &calls[1];
        assert_eq!(review["schema"]["required"], json!(["blocking", "notes"]));

        let (calls, report) = play(args_with(json!({})), |phase| {
            Ok(match phase {
                "Review" => json!({ "blocking": ["`parse` panics on empty input"], "notes": [] }),
                _ => json!("done"),
            })
        });
        assert_eq!(phases(&calls), ["Implement", "Review", "Fix"]);
        let fix = calls[2]["prompt"].as_str().unwrap();
        assert!(fix.contains("`parse` panics on empty input"), "{fix}");
        assert!(report.starts_with("fixed 1 blocking"), "{report}");

        // A review that gives no answer (an empty output, twice) blocks nothing and kills nothing.
        let (calls, report) = play(args_with(json!({})), |phase| match phase {
            "Review" => Err("the agent gave no result: EOF while parsing".into()),
            _ => Ok(json!("done")),
        });
        assert_eq!(phases(&calls), ["Implement", "Review"]);
        assert!(report.contains("The review gave no answer"), "{report}");
    }

    #[test]
    fn a_step_taken_up_after_a_failure_starts_from_fix_then_is_reviewed() {
        let (calls, report) = play(
            args_with(json!({ "fix": "The proof failed: `cargo test`\n```\npanicked\n```" })),
            |phase| {
                Ok(match phase {
                    "Review" => json!({ "blocking": ["the fix hides the panic"], "notes": [] }),
                    _ => json!("done"),
                })
            },
        );
        let phases: Vec<&str> = calls
            .iter()
            .map(|call| call["phase"].as_str().unwrap())
            .collect();
        assert_eq!(
            phases,
            ["Fix", "Review", "Fix"],
            "no Implement, the fix reviewed like any diff"
        );
        assert!(report.contains("fixed 1 blocking"), "{report}");
        assert_eq!(calls[0]["phase"], "Fix");
        assert_eq!(calls[0]["model"], "claude-opus-5-5");
        assert!(
            calls[0]["prompt"]
                .as_str()
                .unwrap()
                .contains("Do not start over")
        );
    }

    #[test]
    fn the_review_and_fix_read_the_brief_and_the_diff_not_the_whole_task() {
        let (calls, _) = play(
            args_with(json!({ "brief": "## Card\nthe card", "base": "abc123" })),
            |phase| {
                Ok(match phase {
                    "Review" => json!({ "blocking": ["a bug"], "notes": [] }),
                    _ => json!("done"),
                })
            },
        );
        for call in &calls {
            assert_eq!(call["diff"], "abc123", "{}", call["phase"]);
        }
        for call in &calls[1..] {
            let prompt = call["prompt"].as_str().unwrap();
            assert!(prompt.contains("the card"), "{prompt}");
            assert!(!prompt.contains("Do it"), "not the whole task: {prompt}");
        }
    }

    #[test]
    fn no_agent_verifies_the_engine_runs_the_checks() {
        let (calls, _) = play(args_with(json!({ "light": false })), |phase| {
            Ok(match phase {
                "Review" => json!({ "blocking": [], "notes": [] }),
                _ => json!("done"),
            })
        });
        let phases: Vec<&str> = calls
            .iter()
            .map(|call| call["phase"].as_str().unwrap())
            .collect();
        assert_eq!(phases, ["Implement", "Review"]);
        let implement = calls[0]["prompt"].as_str().unwrap();
        assert!(implement.contains("skills-proposed"), "the lessons");
        assert!(!DEFAULT.contains("'Verify'"));
    }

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
    fn without_a_browser_the_captures_are_not_required() {
        let proof = tempfile::tempdir().unwrap();
        let folder = proof.path().join("item");
        assert_eq!(
            Captures::settle(&folder, true),
            Captures::Missing(CAPTURES.to_vec())
        );
        assert!(!Captures::impossible(&folder));
        assert!(matches!(
            Captures::settle(&folder, false),
            Captures::Unavailable(_)
        ));
        assert!(folder.join(NO_CAPTURE).is_file(), "the folder says so");
        assert!(Captures::impossible(&folder));
        assert!(
            matches!(Captures::settle(&folder, true), Captures::Unavailable(_)),
            "a step that marked them impossible is not sent back"
        );
        for shot in CAPTURES {
            std::fs::write(folder.join(shot), "png").unwrap();
        }
        assert_eq!(Captures::settle(&folder, true), Captures::Taken);
        assert!(!Captures::impossible(&folder));
    }

    #[test]
    fn the_built_in_script_is_a_valid_workflow() {
        let script = tmrw_repl::Workflow::parse(DEFAULT).unwrap();
        assert_eq!(script.meta().name, "item");
    }
}
