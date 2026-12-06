//! « Reprendre dans tmrw »: a session of another tool goes on in a new session of tmrw, in the
//! same project, from a compact recap of it (the goal, the files touched, the decisions, the last
//! exchanges and the last state), or whole for Claude Code, whose format tmrw shares. The
//! session of the other tool stays as it was.

use serde_json::json;
use tmrw_store::{Journal, SessionFile};

use super::{ExternalIndex, ExternalSession, Turn};

/// The exchanges the recap quotes, the last ones.
const LAST_TURNS: usize = 6;
/// The most characters of an exchange the recap quotes.
const QUOTE: usize = 600;
/// The most characters of the last answer the recap keeps.
const LAST_STATE: usize = 1500;
/// The most decisions the recap lists.
const DECISIONS: usize = 8;

/// The recap of a session of another tool, which the new session starts from.
pub struct Recap<'a> {
    session: &'a ExternalSession,
    turns: &'a [Turn],
}

impl<'a> Recap<'a> {
    pub fn new(session: &'a ExternalSession, turns: &'a [Turn]) -> Self {
        Self { session, turns }
    }

    pub fn text(&self) -> String {
        let session = self.session;
        let mut text = format!(
            "Context taken up from the session \"{}\" of {} in {} ({} messages). The session \
             itself was only read.\n",
            session.title,
            session.tool.label(),
            session.cwd,
            session.messages
        );
        if let Some(goal) = self.turns.iter().find(|turn| !turn.assistant) {
            text.push_str(&format!("\n## Goal\n\n{}\n", cut(&goal.text, QUOTE)));
        }
        let mut files: Vec<&str> = Vec::new();
        for file in self.turns.iter().flat_map(|turn| &turn.files) {
            if !files.contains(&file.as_str()) {
                files.push(file);
            }
        }
        if !files.is_empty() {
            text.push_str("\n## Files touched\n\n");
            files
                .iter()
                .for_each(|file| text.push_str(&format!("- {file}\n")));
        }
        let decisions = self.decisions();
        if !decisions.is_empty() {
            text.push_str("\n## Decisions\n\n");
            decisions
                .iter()
                .for_each(|line| text.push_str(&format!("- {line}\n")));
        }
        let skipped = self.turns.len().saturating_sub(LAST_TURNS);
        text.push_str("\n## Last exchanges\n\n");
        for turn in &self.turns[skipped..] {
            let who = if turn.assistant { "Agent" } else { "User" };
            text.push_str(&format!("**{who}:** {}\n\n", cut(&turn.text, QUOTE)));
        }
        if let Some(last) = self.turns.iter().rev().find(|turn| turn.assistant) {
            text.push_str(&format!(
                "## Last state\n\n{}\n",
                cut(&last.text, LAST_STATE)
            ));
        }
        text
    }

    /// The lines of the answers that say a choice was made.
    fn decisions(&self) -> Vec<String> {
        let mut found: Vec<String> = self
            .turns
            .iter()
            .filter(|turn| turn.assistant)
            .flat_map(|turn| turn.text.lines())
            .map(str::trim)
            .filter(|line| {
                let lower = line.to_lowercase();
                ["decid", "décid", "decision", "décision", "chose ", "choisi"]
                    .iter()
                    .any(|word| lower.contains(word))
            })
            .map(|line| cut(line, 200))
            .collect();
        let skipped = found.len().saturating_sub(DECISIONS);
        found.drain(..skipped);
        found
    }
}

/// The first `max` characters of `text`.
fn cut(text: &str, max: usize) -> String {
    let text = text.trim();
    match text.char_indices().nth(max) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text.to_owned(),
    }
}

/// A new session of tmrw, written in `journal`, that goes on with the session of `key`: from its
/// recap, or whole (`full`). Returns its id and its folder: the project of the session, else the
/// folder it ran in.
///
/// # Errors
/// A message for the person.
pub fn adopt(
    index: &ExternalIndex,
    journal: &Journal,
    key: &str,
    full: bool,
) -> Result<(String, String), String> {
    let session = index
        .find(key)
        .ok_or_else(|| format!("no session {key} of another tool"))?;
    let messages = match full {
        true => index.transcript(key)?,
        false => {
            let turns = index.thread(key)?;
            let recap = Recap::new(&session, &turns).text();
            let text = |text: &str| json!([{"type": "text", "text": text}]).to_string();
            vec![
                ("user".to_owned(), text(&recap)),
                (
                    "assistant".to_owned(),
                    text("I have the context of that session. Tell me how to go on."),
                ),
            ]
        }
    };
    let cwd = session.project.clone().unwrap_or(session.cwd.clone());
    let id = crate::session::uuid();
    journal
        .import_session(&SessionFile {
            id: id.clone(),
            cwd: cwd.clone(),
            messages,
        })
        .map_err(|error| format!("cannot write the journal: {error}"))?;
    Ok((id, cwd))
}
