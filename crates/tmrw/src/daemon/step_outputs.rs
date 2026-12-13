//! What a step of the pilot leaves behind, and what the engine makes of it once the step ends
//! (decision of 2026-12-13: tmrw uses its own capabilities by itself, without the person).
//!
//! Every step reads the skill of the harness and is offered its tools. A step that offers a
//! choice between designs must end on two published pages at least and one question whose every
//! option is linked to its page, or it is sent back with what it lacks. A mockup left as an HTML
//! file is published and captured; a question asked in text goes to « À toi » as a decision.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use tmrw_store::{ArtifactVersion, Journal, MissionLedger, TaskNode, TitleKind};
use tmrw_work::Decision;

use super::review;
use super::{Card, Executor};
use crate::artifacts::link_in as artifact_link;
use crate::daemon::pilot::tracked_item;

/// What a step of a choice between designs must leave, which its prompt says and the engine checks.
const DESIGN_CHOICE: &str = "\n\n## What this step leaves\nThis step offers the person a \
choice between designs. Publish each direction as its own page with the `Artifact` tool (one \
HTML file per direction, two at least), then ask the choice with `AskUserQuestion`: one option \
per direction, the `preview` of each option the link `/a/<id>` of its page. Never propose the \
directions in text only nor leave a mockup as a file only: nobody sees them. The engine checks \
both once the step ends and sends the step back otherwise.";

/// The kind of a step, read from its card, which says what it must leave.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum StepKind {
    /// The person chooses between designs the step proposes.
    DesignChoice,
    Other,
}

/// The words of a card about the look of a product.
const DESIGN_WORDS: [&str; 8] = [
    "direction artistique",
    "directions artistiques",
    "art direction",
    "design direction",
    "maquette",
    "mockup",
    "charte graphique",
    "identité visuelle",
];

/// The words of a card that offer a choice.
const CHOICE_WORDS: [&str; 9] = [
    "directions",
    "propos",
    "choix",
    "choisir",
    "choose",
    "pistes",
    "variantes",
    "variants",
    "alternatives",
];

impl StepKind {
    /// The kind of the step whose card is `card`: a choice between designs when it speaks of
    /// the look of the product (or of « DA ») and of options to choose from.
    pub(super) fn of(card: &str) -> Self {
        let lower = card.to_lowercase();
        let da = card
            .split(|c: char| !c.is_alphanumeric())
            .any(|word| word == "DA");
        let design = da || DESIGN_WORDS.iter().any(|word| lower.contains(word));
        match design && CHOICE_WORDS.iter().any(|word| lower.contains(word)) {
            true => Self::DesignChoice,
            false => Self::Other,
        }
    }
}

/// What every step of the pilot reads after its task: the skill of the harness, whatever the
/// settings say of the bundled skills, then what its kind must leave.
pub(super) fn instructions(node: &TaskNode) -> String {
    let mut text = format!(
        "\n\n## The capabilities of tmrw\n{}",
        tmrw_tools::bundled::instructions("tmrw").unwrap_or_default()
    );
    if StepKind::of(&node.title) == StepKind::DesignChoice {
        text.push_str(DESIGN_CHOICE);
    }
    text
}

/// Takes the captures of the page `body` into `shots` (desktop, mobile and dark), off the loop
/// of the engine: `tmrw capture` on the page written beside them.
pub(super) fn capture_page(shots: PathBuf, body: String) {
    std::thread::spawn(move || {
        let page = shots.join("page.html");
        if std::fs::create_dir_all(&shots)
            .and_then(|()| std::fs::write(&page, body))
            .is_err()
        {
            return;
        }
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        let _ = std::process::Command::new(exe)
            .arg("capture")
            .arg(format!("file://{}", page.display()))
            .arg("--out")
            .arg(&shots)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    });
}

/// A question a session asked in text at its end, instead of with the question tool.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct TextQuestion {
    pub question: String,
    pub options: Vec<String>,
    pub recommended: Option<String>,
}

/// How far from the end of the last words a question still ends them.
const TAIL_LINES: usize = 12;
/// How many lines may stand between a list of options and the question that follows it.
const GAP_LINES: usize = 2;
/// The words of a question that asks to choose between the items of a list, whole words.
const CHOICE_WORDS_EXACT: [&str; 12] = [
    "which",
    "lequel",
    "laquelle",
    "lesquels",
    "lesquelles",
    "quel",
    "quelle",
    "quels",
    "quelles",
    "choix",
    "or",
    "ou",
];
/// The stems of a question that asks to choose, at the start of a word.
const CHOICE_STEMS: [&str; 6] = [
    "préfér",
    "prefer",
    "choose",
    "choisi",
    "option",
    "direction",
];
/// The longest option kept from an item of a list.
const OPTION_CHARS: usize = 80;

impl TextQuestion {
    /// The question that ends `text`, with the options of the list next to it; `None` when the
    /// text does not end on a question.
    pub(super) fn of(text: &str) -> Option<Self> {
        let mut fenced = false;
        let lines: Vec<&str> = text
            .lines()
            .map(str::trim)
            .filter(|line| {
                if line.starts_with("```") {
                    fenced = !fenced;
                    return false;
                }
                !fenced && !line.is_empty()
            })
            .collect();
        let at = lines.iter().rposition(|line| {
            line.trim_end_matches(['*', '_', ' ', ')'])
                .ends_with(['?', '？'])
        })?;
        if at + TAIL_LINES < lines.len() {
            return None;
        }
        let after: Vec<&str> = lines[at + 1..]
            .iter()
            .map_while(|line| item(line).map(|_| *line))
            .collect();
        let before = {
            let mut end = at;
            let mut skipped = 0;
            while end > 0 && item(lines[end - 1]).is_none() && skipped < GAP_LINES {
                end -= 1;
                skipped += 1;
            }
            let start = lines[..end]
                .iter()
                .rposition(|line| item(line).is_none())
                .map_or(0, |at| at + 1);
            lines[start..end].to_vec()
        };
        let list = match (after.len(), before.len()) {
            (2.., _) => after,
            (_, 2..) => before,
            _ => Vec::new(),
        };
        // A list before a question that offers no choice is a report, not its options.
        let question = plain(lines[at]);
        let list = match offers_choice(&question) {
            true => list,
            false => Vec::new(),
        };
        let options: Vec<String> = list.iter().filter_map(|line| item(line)).collect();
        let recommended = list
            .iter()
            .zip(&options)
            .find(|(line, _)| {
                let lower = line.to_lowercase();
                ["recommand", "recommend", "conseill"]
                    .iter()
                    .any(|word| lower.contains(word))
            })
            .map(|(_, option)| option.clone());
        Some(Self {
            question,
            options,
            recommended,
        })
    }
}

/// Whether `question` asks to choose: one of its words is a word of choice, whole, or starts
/// with a stem of one (« quelque » is no « quel »).
fn offers_choice(question: &str) -> bool {
    question
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .any(|word| {
            CHOICE_WORDS_EXACT.contains(&word)
                || CHOICE_STEMS.iter().any(|stem| word.starts_with(stem))
        })
}

/// The option an item of a list gives (`- …`, `1. …`, `A) …`): its head, plain; `None` for a
/// line that is no item.
fn item(line: &str) -> Option<String> {
    let rest = ["- ", "* ", "• "]
        .iter()
        .find_map(|bullet| line.strip_prefix(bullet))
        .or_else(|| {
            let marks = line.trim_start_matches('*');
            let digits = marks.chars().take_while(char::is_ascii_digit).count();
            let letter =
                usize::from(digits == 0 && marks.starts_with(|c: char| c.is_ascii_uppercase()));
            let head = digits + letter;
            (head > 0 && head <= 2)
                .then(|| marks[head..].strip_prefix(['.', ')']))
                .flatten()
                .and_then(|rest| rest.strip_prefix(' ').or(rest.strip_prefix("** ")))
        })?;
    let text = plain(rest);
    let head = [" — ", " – ", " : ", ": ", " - "]
        .iter()
        .filter_map(|cut| text.split_once(cut).map(|(head, _)| head.trim()))
        .filter(|head| !head.is_empty())
        .min_by_key(|head| head.len())
        .unwrap_or(&text);
    let head: String = head.chars().take(OPTION_CHARS).collect();
    (!head.is_empty()).then_some(head)
}

/// `text` without its marks of Markdown.
fn plain(text: &str) -> String {
    text.replace(['*', '`'], "")
        .trim_start_matches(['#', '>', ' '])
        .trim()
        .to_owned()
}

/// The text of the last message of the model in `messages` that says something.
fn last_text(messages: &[tmrw_core::JournaledMessage]) -> Option<String> {
    messages
        .iter()
        .rev()
        .filter(|message| message.role == tmrw_provider::Role::Assistant)
        .find_map(|message| {
            let blocks: Vec<tmrw_provider::ContentBlock> =
                serde_json::from_str(&message.json).ok()?;
            let text = blocks
                .into_iter()
                .filter_map(|block| match block {
                    tmrw_provider::ContentBlock::Text { text, .. } => Some(text),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("\n");
            (!text.trim().is_empty()).then_some(text)
        })
}

/// The files the step changed in `worktree`: committed since its base, modified or left
/// untracked.
fn touched_files(worktree: &Path) -> Vec<String> {
    let base = review::merge_base(worktree).unwrap_or_else(|| review::base(worktree));
    let mut files = review::changed_files(worktree, &base);
    for args in [
        &["ls-files", "--others", "--exclude-standard"][..],
        &["diff", "--name-only", "HEAD"][..],
    ] {
        let out = std::process::Command::new("git")
            .args(args)
            .current_dir(worktree)
            .output()
            .ok()
            .filter(|out| out.status.success())
            .map(|out| String::from_utf8_lossy(&out.stdout).into_owned())
            .unwrap_or_default();
        files.extend(out.lines().map(str::to_owned));
    }
    files.sort();
    files.dedup();
    files
}

/// Whether `option` names one of `files`, by its path or the name of its file: the line of a
/// report, never the option of a choice.
fn names_a_file(option: &str, files: &[String]) -> bool {
    files.iter().any(|file| {
        let name = Path::new(file)
            .file_name()
            .map_or(file.as_str(), |name| name.to_str().unwrap_or(file));
        option.contains(file.as_str()) || option.contains(name)
    })
}

/// The options of a question asked at the end of a step: none that names a file the step
/// changed, mockups aside, and none at all when fewer than two remain.
fn choices(options: Vec<String>, worktree: &Path, kind: StepKind) -> Vec<String> {
    let pages = mockups(worktree, kind);
    let report: Vec<String> = touched_files(worktree)
        .into_iter()
        .filter(|file| !pages.contains(file))
        .collect();
    let options: Vec<String> = options
        .into_iter()
        .filter(|option| !names_a_file(option, &report))
        .collect();
    match options.len() {
        2.. => options,
        _ => Vec::new(),
    }
}

/// The files of a mockup the step left in `worktree`, committed or not: HTML files of the
/// change, all of them for a choice between designs, else those named as mockups.
fn mockups(worktree: &Path, kind: StepKind) -> Vec<String> {
    let files = touched_files(worktree);
    files
        .into_iter()
        .filter(|file| {
            let lower = file.to_lowercase();
            (lower.ends_with(".html") || lower.ends_with(".htm"))
                && !["node_modules/", "dist/", "build/", ".tmrw/"]
                    .iter()
                    .any(|dir| lower.contains(dir))
                && (kind == StepKind::DesignChoice
                    || ["maquette", "mockup", "direction", "moodboard", "/da/"]
                        .iter()
                        .any(|word| lower.contains(word)))
                && worktree.join(file).is_file()
        })
        .collect()
}

/// The title of a page: its `<title>`, else the name of its file.
fn title_of(file: &str, body: &str) -> String {
    let lower = body.to_lowercase();
    lower
        .find("<title>")
        .and_then(|start| {
            let start = start + "<title>".len();
            let end = start + lower[start..].find("</title>")?;
            Some(body.get(start..end)?.trim().to_owned())
        })
        .filter(|title| !title.is_empty())
        .unwrap_or_else(|| file.to_owned())
}

/// The page of `pages` that `option` offers: the one its link names, else the one whose title
/// it names or that names it.
fn page_of<'a>(option: &str, pages: &'a [ArtifactVersion]) -> Option<&'a ArtifactVersion> {
    if let Some(link) = artifact_link(option) {
        return pages.iter().find(|page| link == format!("/a/{}", page.id));
    }
    let label = option.to_lowercase();
    let label = label.trim();
    pages.iter().find(|page| {
        let title = page.title.to_lowercase();
        let title = title.trim();
        !title.is_empty() && !label.is_empty() && (label.contains(title) || title.contains(label))
    })
}

impl Executor {
    /// The ticket of `node` as its sessions name it (`<root>#<id>`).
    fn ticket_key(node: &TaskNode) -> Option<String> {
        let (root, id) = tracked_item(node.ticket.as_deref()?)?;
        Some(format!("{root}#{id}"))
    }

    /// The sessions the step of `card` ran: its own, then those its workflow started.
    fn step_sessions(journal: &Journal, card: &Card) -> Vec<String> {
        let mut sessions = vec![card.id.clone()];
        sessions.extend(journal.children(&card.id).unwrap_or_default());
        sessions
    }

    /// The last words of the sessions that did the work of the step: neither the review nor the
    /// show of its result.
    fn last_words(journal: &Journal, sessions: &[String]) -> Option<String> {
        sessions.iter().rev().find_map(|session| {
            let title = journal.title(session, TitleKind::Custom).ok().flatten();
            if matches!(title.as_deref(), Some("Review" | "Show")) {
                return None;
            }
            last_text(&journal.messages(session).ok()?)
        })
    }

    /// The pages the options of a question to the person offer, which « À toi » shows beside
    /// them: those of the ticket of `node`.
    pub(super) fn previews(&self, node: &TaskNode, options: &[String]) -> Value {
        let pages = Self::ticket_key(node)
            .and_then(|ticket| {
                Journal::open(&self.journal)
                    .ok()?
                    .ticket_artifacts(&ticket)
                    .ok()
            })
            .unwrap_or_default();
        Value::Array(
            options
                .iter()
                .filter_map(|option| {
                    let page = page_of(option, &pages)?;
                    Some(json!({"option": option, "artifact": page.id, "title": page.title}))
                })
                .collect(),
        )
    }

    /// Publishes the mockup `file` of the worktree as a page of the ticket, a new version of the
    /// page of the same title when there is one; nothing when its content is published already.
    fn publish_mockup(
        journal: &Journal,
        ticket: &str,
        session: &str,
        worktree: &Path,
        file: &str,
    ) -> Result<bool, tmrw_store::Error> {
        let Ok(body) = std::fs::read_to_string(worktree.join(file)) else {
            return Ok(false);
        };
        let pages = journal.ticket_artifacts(ticket)?;
        if pages.iter().any(|page| page.body == body) {
            return Ok(false);
        }
        let title = title_of(file, &body);
        let id = match pages.iter().find(|page| page.title == title) {
            Some(page) => page.id.clone(),
            None => {
                let mut bytes = [0u8; 8];
                if getrandom::fill(&mut bytes).is_err() {
                    return Ok(false);
                }
                bytes.iter().map(|byte| format!("{byte:02x}")).collect()
            }
        };
        journal.publish_artifact(&id, session, &title, "html", &body)?;
        journal.link_artifact(&id, ticket)?;
        Ok(true)
    }

    /// Settles what the step of `node` left once its session `card` ended: the pages its sessions
    /// published linked to its ticket, its mockups left as files published (6o74), every page of
    /// the ticket captured, a question asked in text handed to the person (pd4d), then the
    /// contract of its kind checked (4bu6). `true` when the step was sent back: the guard stops.
    pub(super) fn settle_outputs(
        &mut self,
        node: &TaskNode,
        card: &Card,
        worktree: &Path,
    ) -> Result<bool, tmrw_store::Error> {
        let Some(ticket) = Self::ticket_key(node) else {
            return Ok(false);
        };
        let kind = StepKind::of(&node.title);
        let journal = Journal::open(&self.journal)?;
        let sessions = Self::step_sessions(&journal, card);
        for page in journal.artifacts()? {
            if sessions.contains(&page.session_id) {
                journal.link_artifact(&page.id, &ticket)?;
            }
        }
        let mission = Self::mission_of(node);
        let ledger = MissionLedger::open(&self.journal)?;
        let mut published = 0;
        for file in mockups(worktree, kind) {
            published += usize::from(Self::publish_mockup(
                &journal, &ticket, &card.id, worktree, &file,
            )?);
        }
        if published > 0 {
            ledger.engine_fact(
                &mission,
                &format!("{published} mockup(s) left as files were published as pages"),
            )?;
        }
        let pages = journal.ticket_artifacts(&ticket)?;
        if (self.browser)() {
            for page in &pages {
                let shots = crate::artifacts::shots_dir(&self.journal, &page.id);
                if !shots.exists() && std::fs::create_dir_all(&shots).is_ok() {
                    (self.capture)(shots, page.body.clone());
                }
            }
        }
        let known =
            std::fs::read_to_string(review::side_file(&self.journal, "decisions", node.id.0))
                .ok()
                .and_then(|text| text.trim().parse::<usize>().ok())
                .unwrap_or(0);
        let mut sheet = Self::sheet_of(node);
        let asked = |sheet: &tmrw_work::Sheet| {
            sheet
                .decisions
                .iter()
                .enumerate()
                .skip(known)
                .rfind(|(_, decision)| decision.is_open() && decision.options.len() >= 2)
                .map(|(at, _)| at)
        };
        let open = sheet.decisions.iter().skip(known).any(Decision::is_open);
        let pending = sessions.iter().any(|session| {
            journal
                .inbox_pending_of(session)
                .is_ok_and(|pending| !pending.is_empty())
        });
        // pd4d: a question asked in text reaches nobody; one that stops a step which wrote
        // nothing, or that ends a choice between designs, goes to the person as a decision of the
        // ticket. vito: a step that wrote its code and asks whether to go on is delivered: its
        // question blocks nothing, and the files of its report are no options.
        if !open
            && !pending
            && let Some((asked, mut options)) = Self::last_words(&journal, &sessions)
                .as_deref()
                .and_then(TextQuestion::of)
                .map(|mut asked| {
                    let options = choices(std::mem::take(&mut asked.options), worktree, kind);
                    (asked, options)
                })
            && (review::nothing_written(worktree)
                || (kind == StepKind::DesignChoice && options.len() >= 2))
        {
            let step_pages: Vec<&ArtifactVersion> = pages
                .iter()
                .filter(|page| sessions.contains(&page.session_id))
                .collect();
            let linked = options
                .iter()
                .any(|option| page_of(option, &pages).is_some());
            if kind == StepKind::DesignChoice && !linked && step_pages.len() == options.len() {
                for (option, page) in options.iter_mut().zip(&step_pages) {
                    option.push_str(&format!(" (/a/{})", page.id));
                }
            }
            let recommended = asked.recommended.and_then(|head| {
                options
                    .iter()
                    .find(|option| option.starts_with(&head))
                    .cloned()
            });
            sheet.decisions.push(Decision {
                question: asked.question,
                options,
                recommended,
                reversible: false,
                why: Some("asked in text at the end of the step".to_owned()),
                answer: None,
                due_at: None,
            });
            self.save_sheet(node, &sheet);
            ledger.engine_fact(
                &mission,
                "the step ended on a question in text: it goes to the person in « À toi »",
            )?;
        }
        if kind != StepKind::DesignChoice
            || sheet
                .decisions
                .iter()
                .any(|decision| decision.answer.is_some() && decision.options.len() >= 2)
        {
            return Ok(false);
        }
        // 4bu6: a choice between designs leaves its pages and one question that links each of
        // its options to its page.
        let titles = pages
            .iter()
            .map(|page| format!("« {} » (/a/{})", page.title, page.id))
            .collect::<Vec<_>>()
            .join(", ");
        let lacks = if pages.len() < 2 {
            Some(format!(
                "This step offers a choice between designs and published {} page(s){}: publish \
                 each direction as its own page with the `Artifact` tool (one HTML file per \
                 direction, two at least), then ask the choice with `AskUserQuestion`, one \
                 option per direction, the `preview` of each option the link `/a/<id>` of its page.",
                pages.len(),
                if titles.is_empty() {
                    String::new()
                } else {
                    format!(" ({titles})")
                }
            ))
        } else {
            match asked(&sheet) {
                None => Some(format!(
                    "This step offers a choice between designs and asked no question: ask it with \
                     `AskUserQuestion`, one option per direction, the `preview` of each option \
                     the link `/a/<id>` of its page. The pages: {titles}."
                )),
                Some(at) => {
                    let unlinked: Vec<String> = sheet.decisions[at]
                        .options
                        .iter()
                        .filter(|option| page_of(option, &pages).is_none())
                        .cloned()
                        .collect();
                    (!unlinked.is_empty()).then(|| {
                        // The question goes again, linked: this one is withdrawn.
                        sheet.decisions.remove(at);
                        self.save_sheet(node, &sheet);
                        format!(
                            "The question of the choice has options linked to no page: {}. Ask \
                             it again with `AskUserQuestion`, the `preview` of each option the \
                             link `/a/<id>` of its page. The pages: {titles}.",
                            unlinked.join(", ")
                        )
                    })
                }
            }
        };
        match lacks {
            Some(lacks) => {
                self.retry(node, card, &lacks)?;
                Ok(true)
            }
            None => Ok(false),
        }
    }

    /// Writes `sheet` as the sheet of the ticket of `node`.
    fn save_sheet(&self, node: &TaskNode, sheet: &tmrw_work::Sheet) {
        if let Some((root, id)) = node.ticket.as_deref().and_then(tracked_item) {
            let _ = tmrw_work::TrackedStore::open(Path::new(root)).set_sheet(id, sheet.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_that_offers_designs_to_choose_from_is_a_design_choice() {
        for card in [
            "Proposer trois directions de DA pour l'accueil",
            "Propose two art direction options",
            "Maquettes au choix de la page d'accueil",
        ] {
            assert_eq!(StepKind::of(card), StepKind::DesignChoice, "{card}");
        }
        for card in [
            "Appliquer la direction artistique retenue",
            "Add a settings page",
            "Fix the DATA export",
            "Add the design options to the settings",
        ] {
            assert_eq!(StepKind::of(card), StepKind::Other, "{card}");
        }
    }

    #[test]
    fn the_question_that_ends_a_text_gives_the_options_of_its_list() {
        let text = "Voici trois directions :\n\n1. **Brutaliste** — contrastes forts\n2. Douce : \
                    pastels (recommandée)\n3. Éditoriale - serif\n\nLaquelle préfères-tu ?";
        let asked = TextQuestion::of(text).unwrap();
        assert_eq!(asked.question, "Laquelle préfères-tu ?");
        assert_eq!(asked.options, ["Brutaliste", "Douce", "Éditoriale"]);
        assert_eq!(asked.recommended.as_deref(), Some("Douce"));
        let after = TextQuestion::of("Which one?\n- A) red\n- B) blue").unwrap();
        assert_eq!(after.options, ["A) red", "B) blue"]);
        assert!(TextQuestion::of("Done.\n```\nwhy?\n```").is_none());
        assert!(TextQuestion::of("All good, the tests pass.").is_none());
        let bare = TextQuestion::of("Should I also migrate the old table?").unwrap();
        assert!(bare.options.is_empty());
        let report = TextQuestion::of("Changed:\n- a.rs\n- b.rs\nShould I add tests?").unwrap();
        assert!(report.options.is_empty(), "a report is no choice");
        let some = TextQuestion::of("Changé :\n- a.rs\n- b.rs\nQuelque chose à ajouter ?").unwrap();
        assert!(some.options.is_empty(), "« quelque » is no « quel »");
        let which = TextQuestion::of("- Rouge\n- Bleu\nQuelle couleur ?").unwrap();
        assert_eq!(which.options, ["Rouge", "Bleu"]);
    }

    #[test]
    fn an_option_that_names_a_file_of_the_change_is_a_line_of_a_report() {
        let files = ["src/a.rs".to_owned(), "docs/da/soft.html".to_owned()];
        assert!(names_a_file("src/a.rs", &files));
        assert!(names_a_file("a.rs (parser)", &files));
        assert!(!names_a_file("Soft", &files));
    }

    #[test]
    fn an_option_finds_its_page_by_link_or_by_title() {
        let page = |id: &str, title: &str| ArtifactVersion {
            id: id.into(),
            version: 1,
            session_id: "s".into(),
            title: title.into(),
            kind: "html".into(),
            body: String::new(),
            at_ms: 0,
        };
        let pages = [page("ab12", "Brutaliste"), page("cd34", "Douce")];
        assert_eq!(page_of("Bold (/a/cd34)", &pages).unwrap().id, "cd34");
        assert_eq!(page_of("Direction brutaliste", &pages).unwrap().id, "ab12");
        assert!(page_of("Éditoriale", &pages).is_none());
        assert!(page_of("Bold (/a/ffff)", &pages).is_none());
    }
}
