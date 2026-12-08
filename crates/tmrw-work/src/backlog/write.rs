//! The edits tmrw makes in a backlog file: each one touches a single line and leaves the rest of
//! the file as it was, bytes included (decision D6).

use crate::{Error, TicketRef, TicketState};

use super::{identity, parse};

/// The text of the file with the box of `reference` checked or unchecked, `None` when no ticket
/// of the file has this reference or `state` is not one a box shows.
pub(super) fn with_box(
    text: &str,
    previous: &[crate::Ticket],
    reference: &TicketRef,
    state: TicketState,
) -> Result<Option<String>, Error> {
    let (_, lines) = parse::parse(text);
    let tickets = identity::reconcile(
        previous,
        lines.iter().map(|line| line.ticket.clone()).collect(),
    );
    let Some(at) = tickets
        .iter()
        .position(|ticket| ticket.reference() == reference)
        .map(|index| lines[index].at)
    else {
        return Err(Error::UnknownTicket(reference.to_string()));
    };
    let (marks, to): (&[&str], &str) = if state == TicketState::Delivered {
        (&["[ ]"], "[x]")
    } else {
        (&["[x]", "[X]"], "[ ]")
    };
    Ok(edit_line(text, at, |line| {
        let found = marks.iter().find_map(|mark| line.find(mark))?;
        Some(format!("{}{}{}", &line[..found], to, &line[found + 3..]))
    }))
}

/// The text with `- [ ] title` added: under the line of `parent` (one level deeper), else at the
/// end of the section of `objective` (a new section when the file has none), else at the end of
/// the items outside any section, which come first.
pub(super) fn with_line(
    text: &str,
    title: &str,
    objective: Option<&str>,
    parent_at: Option<usize>,
) -> String {
    let rows: Vec<&str> = text.split_inclusive('\n').collect();
    match parent_at {
        Some(parent) => {
            let indent = indent_of(rows[parent]) + 2;
            let line = format!("{}- [ ] {title}\n", " ".repeat(indent));
            insert(&rows, block(&rows, parent).end, &line)
        }
        None => placed(&rows, objective, &format!("- [ ] {title}\n")),
    }
}

/// The text with the item at `at` titled `title`: its first line rewritten after the box, the
/// lines its text carried on over dropped, its children kept.
pub(super) fn with_title(text: &str, at: usize, title: &str) -> String {
    let rows: Vec<&str> = text.split_inclusive('\n').collect();
    let range = block(&rows, at);
    let children = (at + 1..range.end)
        .find(|&n| parse::is_list_item(rows[n].trim_start()))
        .unwrap_or(range.end);
    let edited = edit_line(text, at, |line| {
        let found = ["[ ]", "[x]", "[X]"]
            .iter()
            .filter_map(|mark| line.find(mark))
            .min()?;
        Some(format!("{} {title}", &line[..found + 3]))
    })
    .unwrap_or_else(|| text.to_owned());
    let rows: Vec<&str> = edited.split_inclusive('\n').collect();
    let mut out: String = rows[..=at].concat();
    out.push_str(&rows[children..].concat());
    out
}

/// The text with the item at `at`, its children with it, moved to the end of the section of
/// `objective` (made when the file has none), or among the items outside any section.
pub(super) fn with_objective(text: &str, at: usize, objective: Option<&str>) -> String {
    let rows: Vec<&str> = text.split_inclusive('\n').collect();
    let range = block(&rows, at);
    let moved = reindented(&rows[range.clone()], indent_of(rows[at]), 0);
    let rest: Vec<&str> = rows[..range.start]
        .iter()
        .chain(&rows[range.end..])
        .copied()
        .collect();
    placed(&rest, objective, &moved)
}

/// The text with the items at `ats` in that order, in the places they held: the first one in the
/// place nearest the top. An item under another one of the list moves with it.
pub(super) fn reordered(text: &str, ats: &[usize]) -> String {
    let rows: Vec<&str> = text.split_inclusive('\n').collect();
    let mut blocks: Vec<std::ops::Range<usize>> = Vec::new();
    for &at in ats {
        let range = block(&rows, at);
        if !blocks.contains(&range) {
            blocks.push(range);
        }
    }
    let inner = |range: &std::ops::Range<usize>| {
        blocks
            .iter()
            .any(|other| other.start < range.start && range.start < other.end)
    };
    let kept: Vec<std::ops::Range<usize>> = blocks.iter().filter(|b| !inner(b)).cloned().collect();
    let mut slots = kept.clone();
    slots.sort_by_key(|range| range.start);
    let mut out = String::new();
    let mut n = 0;
    let mut slot = 0;
    while n < rows.len() {
        match (slots.get(slot), kept.get(slot)) {
            (Some(place), Some(item)) if place.start == n => {
                let from = indent_of(rows[item.start]);
                out.push_str(&reindented(&rows[item.clone()], from, indent_of(rows[n])));
                n = place.end;
                slot += 1;
            }
            _ => {
                out.push_str(rows[n]);
                n += 1;
            }
        }
    }
    if !text.ends_with('\n') && out.ends_with('\n') {
        out.pop();
    }
    out
}

/// The rows of the item at `at`: its line, the text it carries on and its children, without the
/// blank lines that close it.
fn block(rows: &[&str], at: usize) -> std::ops::Range<usize> {
    let base = indent_of(rows[at]);
    let mut end = (at + 1..rows.len())
        .find(|&n| !rows[n].trim().is_empty() && indent_of(rows[n]) <= base)
        .unwrap_or(rows.len());
    while end > at + 1 && rows[end - 1].trim().is_empty() {
        end -= 1;
    }
    at..end
}

fn indent_of(row: &str) -> usize {
    row.len() - row.trim_start().len()
}

/// `rows` moved from the indent `from` to `to`, ending with a new line.
fn reindented(rows: &[&str], from: usize, to: usize) -> String {
    let mut out = String::new();
    for row in rows {
        if row.trim().is_empty() {
            out.push_str(row);
            continue;
        }
        let kept = indent_of(row).saturating_sub(from);
        out.push_str(&" ".repeat(to + kept));
        out.push_str(row.trim_start());
    }
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

/// `lines` added at the end of the section of `objective`, a new section at the end of the file
/// when it has none; without one, at the end of the items before the first section.
fn placed(rows: &[&str], objective: Option<&str>, lines: &str) -> String {
    let section = |row: &str| row.starts_with("## ");
    let Some(name) = objective else {
        let end = rows
            .iter()
            .position(|row| section(row))
            .unwrap_or(rows.len());
        return insert(rows, end, lines);
    };
    match rows
        .iter()
        .position(|row| row.trim_end().strip_prefix("## ").map(str::trim) == Some(name))
    {
        Some(start) => {
            let end = (start + 1..rows.len())
                .find(|&n| rows[n].starts_with("# ") || section(rows[n]))
                .unwrap_or(rows.len());
            insert(rows, end, lines)
        }
        None => {
            let mut out = rows.concat();
            if !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
            if !out.is_empty() && !out.ends_with("\n\n") {
                out.push('\n');
            }
            out.push_str(&format!("## {name}\n\n{lines}"));
            out
        }
    }
}

/// `lines` added before the row `at`, after the blank lines that close the block above, so the
/// spacing of the file is kept; a blank line parts them from a heading.
fn insert(rows: &[&str], at: usize, lines: &str) -> String {
    let mut at = at;
    while at > 0 && rows[at - 1].trim().is_empty() {
        at -= 1;
    }
    let mut out: String = rows[..at].concat();
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    if at > 0 && rows[at - 1].starts_with('#') {
        out.push('\n');
    }
    out.push_str(lines);
    out.push_str(&rows[at..].concat());
    out
}

/// The text with `edit` applied to the line `at`, `None` when `edit` changes nothing there.
fn edit_line(text: &str, at: usize, edit: impl Fn(&str) -> Option<String>) -> Option<String> {
    let rows: Vec<&str> = text.split_inclusive('\n').collect();
    let row = rows.get(at)?;
    let body = row.trim_end_matches(['\n', '\r']);
    let edited = edit(body)?;
    let mut out: String = rows[..at].concat();
    out.push_str(&edited);
    out.push_str(&row[body.len()..]);
    out.push_str(&rows[at + 1..].concat());
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checking_a_box_changes_one_line() {
        let text = "## A\r\n\r\n- [ ] one #1\r\n- [ ] two #2\r\n";
        let out = with_box(text, &[], &TicketRef::issue(2), TicketState::Delivered)
            .unwrap()
            .unwrap();
        assert_eq!(out, "## A\r\n\r\n- [ ] one #1\r\n- [x] two #2\r\n");
    }

    #[test]
    fn a_line_without_objective_goes_before_the_first_section() {
        let text = "# Backlog\n\n## A\n\n- [ ] one\n";
        assert_eq!(
            with_line(text, "new", None, None),
            "# Backlog\n\n- [ ] new\n\n## A\n\n- [ ] one\n"
        );
        assert_eq!(
            with_line("# Backlog\n", "x", Some("B"), None),
            "# Backlog\n\n## B\n\n- [ ] x\n"
        );
    }

    #[test]
    fn an_item_is_retitled_moved_and_reordered_with_its_children() {
        let text = "- [ ] one\n  carried on\n  - [ ] child\n- [ ] two\n\n## A\n\n- [ ] three\n";
        assert_eq!(
            with_title(text, 0, "uno"),
            "- [ ] uno\n  - [ ] child\n- [ ] two\n\n## A\n\n- [ ] three\n"
        );
        assert_eq!(
            with_objective(text, 3, Some("A")),
            "- [ ] one\n  carried on\n  - [ ] child\n\n## A\n\n- [ ] three\n- [ ] two\n"
        );
        assert_eq!(
            reordered(text, &[3, 0]),
            "- [ ] two\n- [ ] one\n  carried on\n  - [ ] child\n\n## A\n\n- [ ] three\n"
        );
        assert_eq!(
            reordered(text, &[7, 3]),
            "- [ ] one\n  carried on\n  - [ ] child\n- [ ] three\n\n## A\n\n- [ ] two\n"
        );
    }

    #[test]
    fn a_new_line_goes_to_the_end_of_its_objective() {
        let text = "## A\n\n- [ ] one\n\n## B\n\n- [ ] two\n";
        assert_eq!(
            with_line(text, "new", Some("A"), None),
            "## A\n\n- [ ] one\n- [ ] new\n\n## B\n\n- [ ] two\n"
        );
    }
}
