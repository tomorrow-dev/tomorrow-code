//! Autonomous work: an intention handed off from a conversation, or typed as deep in the single
//! input, becomes a « To do » item of its project's backlog, which the pilot takes.

use std::path::Path;

use serde_json::{Value, json};
use tmrw_work::{NewItem, Status, TrackedStore};

use super::protocol::{INVALID_REQUEST, REFUSED, RpcError};

/// The title of an item keeps this many characters of the first line of its intention.
const TITLE_CHARS: usize = 80;

/// Files the `intention` of `params` in the backlog of the project of its `root`, which joins the
/// projects of the daemon.
pub(super) fn launch(journal: Option<&Path>, params: &Value) -> Result<Value, RpcError> {
    let intention = params["intention"]
        .as_str()
        .map(str::trim)
        .unwrap_or_default();
    if intention.is_empty() {
        return Err(RpcError::new(INVALID_REQUEST, "the intention is empty"));
    }
    let Some(folder) = params["root"].as_str().filter(|root| !root.is_empty()) else {
        return Err(RpcError::new(
            INVALID_REQUEST,
            "the intention has no project",
        ));
    };
    let folder = Path::new(folder);
    let root = crate::projects::Checkout::root_of(folder).unwrap_or_else(|| folder.to_owned());
    if let Some(data) = journal.and_then(Path::parent) {
        // A folder the registry refuses (a container, a temporary one) still gets its item.
        let _ = super::projects::ProjectList::new(data).add(&root);
    }
    let item = file(&root, intention).map_err(|error| RpcError::new(REFUSED, error))?;
    Ok(json!({ "item": item }))
}

/// Files `intention` as a « To do » item of the backlog of `project`, the whole intention as its
/// body; its id.
pub(super) fn file(project: &Path, intention: &str) -> Result<String, String> {
    let intention = intention.trim();
    TrackedStore::open(project)
        .create_item(NewItem {
            title: title(intention),
            status: Some(Status::Todo),
            body: intention.to_owned(),
            ..NewItem::default()
        })
        .map(|item| item.id)
        .map_err(|error| error.to_string())
}

/// The first line of `intention`, cut on a word when it is long.
fn title(intention: &str) -> String {
    let line = intention.lines().next().unwrap_or_default().trim();
    if line.chars().count() <= TITLE_CHARS {
        return line.to_owned();
    }
    let cut: String = line.chars().take(TITLE_CHARS).collect();
    let cut = cut.rsplit_once(' ').map_or(cut.as_str(), |(head, _)| head);
    format!("{}…", cut.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_intention_is_a_to_do_item_with_its_whole_text_in_the_body() {
        let project = tempfile::tempdir().unwrap();
        let intention = "Move the settings to one page\n\nKeep the language once.";
        let id = file(project.path(), intention).unwrap();
        let items = TrackedStore::open(project.path()).items().unwrap();
        let item = items.iter().find(|item| item.id == id).unwrap();
        assert_eq!(item.title, "Move the settings to one page");
        assert_eq!(item.status, Status::Todo);
        assert_eq!(item.body.trim(), intention);
    }

    #[test]
    fn a_long_first_line_is_cut_on_a_word() {
        let title = title(&"word ".repeat(40));
        assert!(title.ends_with("word…"), "{title}");
        assert!(title.chars().count() <= TITLE_CHARS + 1);
    }

    #[test]
    fn an_intention_without_a_project_is_refused() {
        let refused = launch(None, &json!({ "intention": "do it" })).unwrap_err();
        assert_eq!(refused.message(), "the intention has no project");
    }
}
