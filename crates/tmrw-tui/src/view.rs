//! Draws an [`App`] on a ratatui frame. Reads the state, changes only the scroll window.

use std::time::Duration;

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Position, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph};
use tmrw_config::Lang;
use tmrw_core::{
    Activity, Change, Question, QueuedPrompt, Refusal, RuleScope, Severity, StepState, Topic,
    WindowPace,
};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::agents_panel::Drawn;
use crate::app::{App, Hint};
use crate::autonomy_panel::Tone;
use crate::config_panel::{Emphasis, Screen};
use crate::conversation::{
    Denial, Doing, Entry, FindingsZoom, Level, Outcome, Shown, ToolCall, ToolState, Turn,
};
use crate::inquiry::{self, Form, Page};
use crate::links::Link;
use crate::narration;
use crate::permission::{CallChoice, Choice, DelegateChoice, EnterChoice, PlanChoice};
use crate::shell::ShellOutput;
use crate::theme::Theme;
use crate::words;
use crate::wrap;

const PROMPT: &str = "› ";
/// The footer turns the quota amber below this share left.
const QUOTA_LOW: u8 = 20;
/// Under this width the footer keeps one key.
const NARROW: usize = 80;
/// Rows the input grows to before it scrolls.
const MAX_INPUT_ROWS: usize = 8;

pub fn render(app: &mut App, frame: &mut Frame) {
    app.begin_frame();
    let area = frame.area();
    app.set_width(area.width);
    let side = app.shows_side() && area.width > crate::side_panel::WIDTH * 2;
    let width = area.width.saturating_sub(2) as usize;
    let (input_lines, cursor, max_rows) = if app.dialog().is_open() {
        let max_rows = (area.height as usize).saturating_sub(4).max(1);
        let (rows, cursor) = dialog_rows(app, width, max_rows);
        (rows, cursor, max_rows)
    } else {
        let (rows, cursor) = input_rows(app, width);
        (rows, Some(cursor), MAX_INPUT_ROWS)
    };
    let input_height = input_lines.len().clamp(1, max_rows) as u16 + 2;
    let tall = area.height > STACKED;
    // Nothing stands over the input: the pile (the wait, the progress, the agents) hangs under
    // the status line. The panel says what the pile would: the pile goes while it shows, but for
    // the wait line, the one sign that the agent works.
    let mut stack: Vec<Line<'static>> = progress_line(app, width).into_iter().collect();
    stack.extend(match side {
        true if app.is_running() && !app.dialog().is_open() => vec![wait_line(app, width)],
        true => Vec::new(),
        false => stack_rows(app, width, tall),
    });
    if !app.dialog().is_open() {
        stack.extend(image_row(app, width));
        if app.shows_todos() {
            stack.splice(0..0, todo_rows(app, width, area.height));
        }
    }
    let [conversation, input, status, wait] = Layout::vertical([
        Constraint::Min(1),
        Constraint::Length(input_height),
        Constraint::Length(1),
        Constraint::Length(stack.len() as u16),
    ])
    .areas(area);
    let conversation = match side {
        true => {
            let [main, panel] = Layout::horizontal([
                Constraint::Min(1),
                Constraint::Length(crate::side_panel::WIDTH),
            ])
            .areas(conversation);
            // A screen reader reads the rule as noise: flat rendering leaves it out.
            let edge = if app.spinner().flat() {
                Borders::NONE
            } else {
                Borders::LEFT
            };
            let block = Block::default()
                .borders(edge)
                .border_style(Style::new().fg(app.theme().dim));
            let inner = block.inner(panel);
            let mut rows = crate::side_panel::rows(app, inner.width.saturating_sub(1) as usize);
            rows.truncate(inner.height as usize);
            let inner = Rect::new(
                inner.x + 1,
                inner.y,
                inner.width.saturating_sub(1),
                inner.height,
            );
            frame.render_widget(block, panel);
            frame.render_widget(Paragraph::new(rows), inner);
            main
        }
        false => conversation,
    };

    if app.welcome_panel().is_some()
        || app.config_panel().is_some()
        || app.permissions_panel().is_some()
    {
        draw_panel(app, frame, conversation);
    } else if let Some(review) = app.review() {
        let rows = review.rows(
            conversation.width as usize,
            conversation.height as usize,
            &app.theme(),
            app.lang(),
        );
        frame.render_widget(Paragraph::new(rows), conversation);
    } else if app.pager().is_some() {
        draw_pager(app, frame, conversation);
    } else if app.skills_panel().is_some() {
        draw_skills(app, frame, conversation);
    } else if app.agents_panel().is_some() {
        draw_agents(app, frame, conversation);
    } else if app.autonomy_panel().is_some() {
        draw_autonomy(app, frame, conversation);
    } else if app.board().is_some() {
        draw_board(app, frame, conversation);
    } else if app.memory_panel().is_some() {
        draw_memory(app, frame, conversation);
    } else if app.picker().is_some() {
        draw_picker(app, frame, conversation);
    } else if app.shows_details() {
        draw_details(app, frame, conversation);
    } else if app.shows_help() {
        draw_help(app, frame, conversation);
    } else {
        draw_conversation(app, frame, conversation);
        if let Some(list) = draw_suggestions(app, frame, conversation) {
            app.cover(list);
        }
    }
    frame.render_widget(Paragraph::new(stack), wait);
    let total = input_lines.len();
    let (inner, first) = draw_input(
        frame,
        input,
        input_lines,
        cursor,
        app.theme(),
        app.spinner().flat(),
    );
    if !app.dialog().is_open() {
        // The text of the input, its prompt aside: the mouse selects there.
        let lead = PROMPT.width() as u16;
        let text = Rect::new(
            inner.x + lead,
            inner.y,
            inner.width.saturating_sub(lead),
            inner.height,
        );
        let width = width.saturating_sub(PROMPT.width()).max(1);
        app.set_input_drawn(
            crate::selection::Drawn {
                area: text,
                first,
                total,
            },
            width,
        );
    }
    frame.render_widget(
        Paragraph::new(status_line(app, status.width as usize)),
        status,
    );
    app.drawn(frame.buffer_mut());
}

fn draw_conversation(app: &mut App, frame: &mut Frame, area: Rect) {
    let height = area.height as usize;
    if app.conversation().is_empty() {
        let lines = welcome(app, area.width as usize);
        let first = app.viewport_mut().fit(lines.len(), height);
        let shown: Vec<Line> = lines.into_iter().skip(first).take(height).collect();
        frame.render_widget(Paragraph::new(shown), area);
        return;
    }
    let width = area.width as usize;
    let masthead = masthead(app, width);
    // The theme is fixed for the run: the cached lines never go stale for it.
    let theme = app.theme();
    let lang = app.lang();
    let flat = app.spinner().flat();
    let cursor = app.transcript_cursor();
    let selection = app.selection().cloned();
    // The prompts that wait, each in full at the bottom, greyed until they are sent.
    let waiting: Vec<Line> = app
        .queued()
        .iter()
        .flat_map(|prompt| queued_lines(prompt, width, theme, lang))
        .collect();
    let (conversation, cache, viewport, links) = app.render_parts();
    let raw = conversation.raw();
    let mut starts = Vec::with_capacity(conversation.entries().len());
    let mut total = masthead.len();
    for at in 0..conversation.entries().len() {
        starts.push(total);
        total += cache.fit(at, width, conversation.revision(at), |links| {
            shown_lines(conversation.shown(at), width, theme, lang, raw, flat, links)
        });
    }
    let waits_from = total;
    total += waiting.len();
    if let Some((at, true)) = cursor {
        viewport.reveal(starts[at], element_rows(cache.lines(at)), total, height);
    }
    let first = viewport.fit(total, height);
    let end = first + height;
    let mut shown: Vec<Line> = Vec::with_capacity(height);
    shown.extend(masthead.into_iter().skip(first).take(height));
    for (at, start) in starts.iter().enumerate() {
        let lines = cache.lines(at);
        if start + lines.len() <= first {
            continue;
        }
        if *start >= end {
            break;
        }
        let from = first.saturating_sub(*start);
        let to = lines.len().min(end - start);
        for link in cache.links(at) {
            if (from..to).contains(&link.row()) {
                let y = area.y + (start + link.row() - first) as u16;
                links.mark(area.x, y, area.right(), link);
            }
        }
        match cursor {
            // The element under the cursor of Ctrl+O is tinted whole, its blank row aside.
            Some((cursor, _)) if cursor == at => {
                let tinted = element_rows(lines);
                shown.extend(lines[from..to].iter().enumerate().map(|(row, line)| {
                    match from + row < tinted {
                        true => line.clone().patch_style(Style::new().bg(theme.selection)),
                        false => line.clone(),
                    }
                }));
            }
            _ => shown.extend_from_slice(&lines[from..to]),
        }
    }
    let from = first.max(waits_from) - waits_from;
    let to = end.min(total).saturating_sub(waits_from);
    if from < to {
        shown.extend_from_slice(&waiting[from..to]);
    }
    let widths: Vec<usize> = shown.iter().map(Line::width).collect();
    frame.render_widget(Paragraph::new(shown), area);
    if let Some(selection) = selection {
        let buffer = frame.buffer_mut();
        for (row, width) in widths.into_iter().enumerate() {
            let Some(columns) = selection.columns(first + row) else {
                continue;
            };
            let end = columns.end.min(width.max(1)).min(area.width as usize);
            for x in columns.start..end {
                buffer[(area.x + x as u16, area.y + row as u16)].set_bg(theme.selection);
            }
        }
    }
    app.set_drawn(crate::selection::Drawn { area, first, total });
}

/// The rows of an element without the blank row that parts it from the next.
fn element_rows(lines: &[Line<'static>]) -> usize {
    match lines.last() {
        Some(last) if last.width() == 0 => lines.len() - 1,
        _ => lines.len(),
    }
}

/// The text of `/diff` over the conversation: a title row, then the lines, cut at the width.
/// A diff is coloured by what its lines are: added, removed, a hunk, a file.
fn draw_pager(app: &mut App, frame: &mut Frame, area: Rect) {
    let theme = app.theme();
    let agent = app.shows_agent();
    let Some(pager) = app.pager_mut() else {
        return;
    };
    let width = area.width as usize;
    let hints = if agent { "" } else { " · Esc" };
    let title = wrap::truncate(&format!("{}{hints}", clean(pager.title())), width);
    let mut rows = vec![Line::from(Span::styled(
        title,
        Style::new().add_modifier(Modifier::BOLD),
    ))];
    let height = (area.height as usize).saturating_sub(1);
    rows.extend(pager.fit(height).iter().map(|line| {
        let style = match line.as_bytes() {
            [b'+', b'+', b'+', ..] | [b'-', b'-', b'-', ..] => {
                Style::new().add_modifier(Modifier::BOLD)
            }
            [b'+', ..] => Style::new().fg(theme.ok),
            [b'-', ..] => Style::new().fg(theme.error),
            [b'@', b'@', ..] => Style::new().fg(theme.accent),
            [b'd', b'i', b'f', b'f', ..] => Style::new().add_modifier(Modifier::BOLD),
            _ => Style::new(),
        };
        Line::from(Span::styled(wrap::truncate(&clean(line), width), style))
    }));
    frame.render_widget(Paragraph::new(rows), area);
}

/// Ctrl+T over the conversation: the whole team, then the plan step by step: how long each done
/// step took, the step in progress in bold with who carries it and since when, the subagent a
/// delegated step went to.
fn draw_details(app: &App, frame: &mut Frame, area: Rect) {
    let theme = app.theme();
    let lang = app.lang();
    let width = area.width as usize;
    let dim = Style::new().fg(theme.dim);
    let bold = Style::new().add_modifier(Modifier::BOLD);
    let mut rows = vec![Line::styled(narration::plan(lang), bold)];
    let team: Vec<(&str, &str)> = app.conversation().team().collect();
    if app.is_running() && !team.is_empty() {
        rows.push(Line::styled(narration::team(lang), bold));
        for (agent, task) in team {
            let left = format!(" {}  {}", clean(agent), clean(task));
            let state = narration::at_work(lang);
            let room = width.saturating_sub(state.width() + 4).max(1);
            let line = Line::from(vec![
                Span::styled("●", Style::new().fg(theme.working)),
                Span::raw(wrap::truncate(&left, room)),
            ]);
            rows.push(beside(line, state.to_owned(), width, theme));
        }
        rows.push(Line::default());
    }
    let agents: Vec<_> = app.tasks().agents_in_pile().collect();
    if !agents.is_empty() {
        rows.push(Line::from(vec![
            Span::styled(narration::pile_agents(lang), bold),
            Span::styled(format!(" · {}", narration::agents_keys(lang)), dim),
        ]));
        for (index, task) in agents.into_iter().enumerate() {
            rows.push(task_line(&theme, task, width, index == app.agent_cursor()));
        }
        rows.push(Line::default());
    }
    rows.extend(step_rows(app, width));
    rows.extend(mission_rows(app, width));
    rows.truncate(area.height as usize);
    frame.render_widget(Paragraph::new(rows), area);
}

/// The plan step by step: how long each done step took, the step in progress in bold with who
/// carries it and since when, the subagent a delegated step went to.
fn step_rows(app: &App, width: usize) -> Vec<Line<'static>> {
    let theme = app.theme();
    let lang = app.lang();
    let dim = Style::new().fg(theme.dim);
    let bold = Style::new().add_modifier(Modifier::BOLD);
    let mut rows = Vec::new();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    for step in app.steps() {
        let text = clean(step.text());
        let (mark, line, right) = match step.state() {
            StepState::Done if step.unverified() => (
                Span::styled("?", Style::new().fg(theme.warn)),
                Span::styled(text, Style::new().fg(theme.warn)),
                Some(narration::unverified(lang).to_owned()),
            ),
            StepState::Done => (
                Span::styled("✓", Style::new().fg(theme.ok)),
                Span::styled(text, dim),
                step.took()
                    .map(|took| narration::short(Duration::from_secs(took))),
            ),
            StepState::Running => {
                let agent = clean(step.agent().unwrap_or(narration::main_agent(lang)));
                let right = match step.since() {
                    Some(since) => format!(
                        "{agent} · {}",
                        narration::short(Duration::from_secs(now.saturating_sub(since)))
                    ),
                    None => agent,
                };
                (
                    Span::styled("◒", Style::new().fg(theme.working)),
                    Span::styled(text, bold),
                    Some(right),
                )
            }
            StepState::Pending => (Span::raw("☐"), Span::raw(text), step.agent().map(clean)),
        };
        let right = right.unwrap_or_default();
        let room = width.saturating_sub(right.width() + 4).max(1);
        let line = Line::from(vec![
            mark,
            Span::raw(" "),
            Span::styled(wrap::truncate(&line.content, room), line.style),
        ]);
        rows.push(beside(line, right, width, theme));
    }
    rows
}

/// Ctrl+T over the input: the task list alone, as in Claude Code, a third of the screen at most.
fn todo_rows(app: &App, width: usize, height: u16) -> Vec<Line<'static>> {
    let lang = app.lang();
    if app.steps().is_empty() {
        return Vec::new();
    }
    let done = app
        .steps()
        .iter()
        .filter(|step| matches!(step.state(), StepState::Done))
        .count();
    let head = format!("{} · {done}/{}", narration::plan(lang), app.steps().len());
    let mut rows = vec![Line::styled(
        head,
        Style::new().add_modifier(Modifier::BOLD),
    )];
    rows.extend(step_rows(app, width));
    rows.truncate((height / 3).max(2) as usize);
    rows
}

/// The mission under the plan: the nodes grouped by state (running, ready, waiting, delivered
/// folded to a count), each with what it costs and, for the ones that wait, the nodes in grey
/// it waits for.
fn mission_rows(app: &App, width: usize) -> Vec<Line<'static>> {
    let nodes = app.mission();
    if nodes.is_empty() {
        return Vec::new();
    }
    let theme = app.theme();
    let lang = app.lang();
    let dim = Style::new().fg(theme.dim);
    let bold = Style::new().add_modifier(Modifier::BOLD);
    let group_of = |state: &str| match state {
        "running" => 0,
        "ready" => 1,
        "done" => 3,
        _ => 2,
    };
    let mut rows = vec![
        Line::default(),
        Line::styled(narration::mission(lang), bold),
    ];
    for group in 0..4 {
        let members: Vec<_> = nodes
            .iter()
            .filter(|node| group_of(&node.state) == group)
            .collect();
        if members.is_empty() {
            continue;
        }
        let head = format!(
            "{} ({})",
            narration::mission_group(lang, group),
            members.len()
        );
        rows.push(Line::styled(head, bold));
        if group == 3 {
            continue;
        }
        for node in members {
            let waits = match node.depends_on.is_empty() {
                true => String::new(),
                false => {
                    let ids: Vec<String> =
                        node.depends_on.iter().map(|id| format!("#{id}")).collect();
                    format!(" ← {}", ids.join(" "))
                }
            };
            let cost = match node.cost_micro_usd {
                0 => String::new(),
                micro => format!("${:.2}", micro as f64 / 1_000_000.0),
            };
            let left = format!("  #{} {}", node.node, clean(&node.title));
            let room = width
                .saturating_sub(cost.width() + waits.width() + 2)
                .max(1);
            let line = Line::from(vec![
                Span::raw(wrap::truncate(&left, room)),
                Span::styled(waits, dim),
            ]);
            rows.push(beside(line, cost, width, theme));
        }
    }
    rows
}

/// The mission in one line over the input: how many nodes run, are ready, wait and are delivered.
fn mission_line(app: &App, width: usize) -> Option<Line<'static>> {
    let nodes = app.mission();
    if nodes.is_empty() {
        return None;
    }
    let lang = app.lang();
    let count = |states: &[&str]| {
        nodes
            .iter()
            .filter(|n| states.contains(&n.state.as_str()))
            .count()
    };
    let counts = [
        count(&["running"]),
        count(&["ready"]),
        count(&["pending", "waiting_decision", "parked", "failed"]),
        count(&["done"]),
    ];
    let mut text = narration::mission(lang).to_owned();
    for (group, n) in counts.iter().enumerate().filter(|(_, n)| **n > 0) {
        text.push_str(&format!(
            " · {n} {}",
            narration::mission_group(lang, group).to_lowercase()
        ));
    }
    Some(Line::styled(
        wrap::truncate(&text, width.max(1)),
        Style::new().fg(app.theme().dim),
    ))
}

/// The list of `/model` or `/resume` over the conversation: a title row, what is typed to narrow
/// it, then the rows that fit, the one under the cursor reversed.
fn draw_picker(app: &mut App, frame: &mut Frame, area: Rect) {
    let theme = app.theme();
    let lang = app.lang();
    let Some(picker) = app.picker_mut() else {
        return;
    };
    let width = area.width as usize;
    let title = wrap::truncate(
        &crate::words::keys::list_title(lang, &clean(picker.title())),
        width,
    );
    let mut rows = vec![Line::from(Span::styled(
        title,
        Style::new().add_modifier(Modifier::BOLD),
    ))];
    let menu = picker.is_menu();
    if !menu {
        rows.push(Line::from(vec![
            Span::raw(PROMPT),
            Span::raw(wrap::tail(
                &clean(picker.filter()),
                width.saturating_sub(PROMPT.width() + 1),
            )),
            Span::styled("▏", Style::new().fg(theme.dim)),
        ]));
    }
    // A model without effort says nothing of it.
    if let Some((levels, Some(chosen))) = picker.effort() {
        let shown: Vec<String> = levels
            .iter()
            .map(|level| match *level == chosen {
                true => format!("[{}]", level.as_str()),
                false => level.as_str().to_owned(),
            })
            .collect();
        let line = format!("  Effort ◀ {} ▶  ←→ to adjust", shown.join(" "));
        rows.push(dim(wrap::truncate(&line, width), theme));
    }
    if let Some(note) = picker.note() {
        rows.push(dim(wrap::truncate(&format!("  {note}"), width), theme));
    }
    if picker.is_empty() {
        rows.push(dim("  No match", theme));
    }
    let height = (area.height as usize).saturating_sub(rows.len());
    let top = picker.scroll(height);
    for (row, (item, selected)) in picker.window(height).into_iter().enumerate() {
        let mark = match (menu, item.current) {
            (true, current) if top + row < 9 => {
                format!("{}{}. ", if current { "●" } else { " " }, top + row + 1)
            }
            (_, true) => "● ".to_owned(),
            (_, false) => "  ".to_owned(),
        };
        let detail = if item.detail.is_empty() {
            String::new()
        } else {
            format!("  {}", clean(&item.detail))
        };
        let text = wrap::truncate(&format!("{mark}{}{detail}", clean(&item.label)), width);
        let style = if selected {
            Style::new().add_modifier(Modifier::REVERSED)
        } else {
            Style::new()
        };
        rows.push(Line::from(Span::styled(text, style)));
    }
    frame.render_widget(Paragraph::new(rows), area);
}

/// The dialog of `/skills` over the conversation, as Claude Code 2.1.330 shows it: a title row,
/// the search field, then a row per skill with its visibility, source and cost.
fn draw_skills(app: &mut App, frame: &mut Frame, area: Rect) {
    let theme = app.theme();
    let Some(panel) = app.skills_panel_mut() else {
        return;
    };
    let width = area.width as usize;
    let title = wrap::truncate(
        &format!("Skills · {} · ←→ visibility · Esc", panel.len()),
        width,
    );
    let field = match panel.filter() {
        "" => Span::styled("Search skills…", Style::new().fg(theme.dim)),
        filter => Span::raw(wrap::tail(
            &clean(filter),
            width.saturating_sub(PROMPT.width()),
        )),
    };
    let mut rows = vec![
        Line::from(Span::styled(
            title,
            Style::new().add_modifier(Modifier::BOLD),
        )),
        Line::from(vec![Span::raw(PROMPT), field]),
    ];
    if panel.is_empty() {
        rows.push(dim(
            format!("  No skills match \"{}\"", clean(panel.filter())),
            theme,
        ));
    }
    let message = panel.message();
    let room = (area.height as usize).saturating_sub(rows.len() + usize::from(message.is_some()));
    let name_width = panel
        .window(room)
        .iter()
        .map(|(row, _)| row.name.width())
        .max()
        .unwrap_or(0);
    for (row, selected) in panel.window(room) {
        let padding = " ".repeat(name_width - row.name.width());
        let text = wrap::truncate(
            &format!(
                "{} {}{padding}  {:<19}  {:<8}  ~{} tokens",
                row.shown.icon(),
                clean(&row.name),
                row.shown.name(),
                row.source,
                row.tokens
            ),
            width,
        );
        let style = if selected {
            Style::new().add_modifier(Modifier::REVERSED)
        } else {
            Style::new()
        };
        rows.push(Line::from(Span::styled(text, style)));
    }
    if let Some(message) = message {
        rows.push(dim(message, theme));
    }
    frame.render_widget(Paragraph::new(rows), area);
}

/// The dialog of `/agents` over the conversation: its title, then its headings, choices and
/// fields.
fn draw_agents(app: &App, frame: &mut Frame, area: Rect) {
    let theme = app.theme();
    let Some(panel) = app.agents_panel() else {
        return;
    };
    let width = area.width as usize;
    let rows = panel
        .drawn(area.height as usize)
        .into_iter()
        .map(|row| match row {
            Drawn::Title(text) => Line::from(Span::styled(
                wrap::truncate(&text, width),
                Style::new().add_modifier(Modifier::BOLD),
            )),
            Drawn::Heading(text) => Line::from(Span::styled(
                wrap::truncate(&format!(" {text}"), width),
                Style::new().fg(theme.dim),
            )),
            Drawn::Item { text, selected } => {
                let text = wrap::truncate(
                    &format!("{} {}", if selected { "❯" } else { " " }, clean(&text)),
                    width,
                );
                match selected {
                    true => Line::from(Span::styled(
                        text,
                        Style::new().add_modifier(Modifier::BOLD),
                    )),
                    false => Line::from(text),
                }
            }
            Drawn::Field(text) => Line::from(vec![
                Span::raw(PROMPT),
                Span::raw(wrap::tail(
                    &clean(&text),
                    width.saturating_sub(PROMPT.width()),
                )),
            ]),
            Drawn::Note(text) => dim(wrap::truncate(&format!("  {text}"), width), theme),
        })
        .collect::<Vec<_>>();
    frame.render_widget(Paragraph::new(rows), area);
}

/// The screen of `/autonomy`: its lines cut at the width, scrolled by the arrows.
fn draw_autonomy(app: &mut App, frame: &mut Frame, area: Rect) {
    let (theme, lang) = (app.theme(), app.lang());
    let Some(panel) = app.autonomy_panel_mut() else {
        return;
    };
    let width = area.width as usize;
    let rows: Vec<Line> = panel
        .lines(lang, width)
        .into_iter()
        .flat_map(|(tone, text)| {
            let style = match tone {
                Tone::Title => Style::new().add_modifier(Modifier::BOLD),
                Tone::Plain => Style::new(),
                Tone::Dim => Style::new().fg(theme.dim),
                Tone::Ok => Style::new().fg(theme.ok),
                Tone::Warn => Style::new().fg(theme.warn),
                Tone::Bad => Style::new().fg(theme.error),
            };
            let cut = wrap::words(&clean(&text), width);
            cut.into_iter()
                .map(|row| Line::from(Span::styled(row, style)))
                .collect::<Vec<_>>()
        })
        .collect();
    panel.keep_in(rows.len(), area.height as usize);
    let scroll = u16::try_from(panel.scroll()).unwrap_or(u16::MAX);
    frame.render_widget(Paragraph::new(rows).scroll((scroll, 0)), area);
}

/// The screen of `/board`: a title, the row « Yours » when a card waits for the person, then the
/// columns that hold a card side by side, the selected card marked.
fn draw_board(app: &App, frame: &mut Frame, area: Rect) {
    let (theme, lang) = (app.theme(), app.lang());
    let Some(board) = app.board() else {
        return;
    };
    let french = lang != Lang::En;
    let width = area.width as usize;
    let help = if french {
        "Tableau · flèches · ] avance · [ recule · Échap ferme"
    } else {
        "Board · arrows · ] moves on · [ moves back · Esc closes"
    };
    let mut head = vec![Line::from(Span::styled(
        wrap::truncate(help, width),
        Style::new().add_modifier(Modifier::BOLD),
    ))];
    let yours = board.yours();
    if !yours.is_empty() {
        let names = yours
            .iter()
            .map(|card| format!("{} {}", card.id, clean(&card.title)))
            .collect::<Vec<_>>()
            .join(" · ");
        let label = if french { "À toi" } else { "Yours" };
        head.push(Line::from(Span::styled(
            wrap::truncate(&format!("{label} : {names}"), width),
            Style::new().fg(theme.warn),
        )));
    }
    head.push(Line::default());
    let top = u16::try_from(head.len()).unwrap_or(u16::MAX);
    let [head_area, body] =
        Layout::vertical([Constraint::Length(top), Constraint::Min(0)]).areas(area);
    frame.render_widget(Paragraph::new(head), head_area);
    let columns = board.columns();
    if columns.is_empty() {
        let empty = if french {
            "Aucun élément."
        } else {
            "No item."
        };
        frame.render_widget(
            Paragraph::new(Span::styled(empty, Style::new().fg(theme.dim))),
            body,
        );
        return;
    }
    let selected = board.selected().map(|card| card.id.clone());
    let cells = Layout::horizontal(vec![Constraint::Fill(1); columns.len()]).split(body);
    for (column, cell) in columns.iter().zip(cells.iter()) {
        let cards = board.cards_in(*column);
        let inner = (cell.width as usize).saturating_sub(1);
        let mut rows = vec![Line::from(Span::styled(
            wrap::truncate(&format!("{} {}", column.title(lang), cards.len()), inner),
            Style::new().add_modifier(Modifier::BOLD),
        ))];
        for card in cards {
            let on = selected.as_deref() == Some(card.id.as_str());
            let mark = if on { "❯" } else { " " };
            let style = if on {
                Style::new().add_modifier(Modifier::REVERSED)
            } else if card.yours() {
                Style::new().fg(theme.warn)
            } else {
                Style::new()
            };
            rows.push(Line::from(Span::styled(
                wrap::truncate(&format!("{mark}{}", clean(&card.title)), inner),
                style,
            )));
        }
        frame.render_widget(Paragraph::new(rows), *cell);
    }
}

fn draw_memory(app: &App, frame: &mut Frame, area: Rect) {
    let Some(panel) = app.memory_panel() else {
        return;
    };
    let width = area.width as usize;
    let mut rows = vec![
        Line::from(Span::styled(
            wrap::truncate("Memory · Enter opens · Esc closes", width),
            Style::new().add_modifier(Modifier::BOLD),
        )),
        Line::default(),
    ];
    for (text, selected) in panel.lines() {
        let text = wrap::truncate(
            &format!("{} {}", if selected { "❯" } else { " " }, clean(&text)),
            width,
        );
        rows.push(match selected {
            true => Line::from(Span::styled(
                text,
                Style::new().add_modifier(Modifier::BOLD),
            )),
            false => Line::from(text),
        });
    }
    frame.render_widget(Paragraph::new(rows), area);
}

/// The width of the longest label of origin in the `/` menu, `built-in`.
const ORIGIN_WIDTH: usize = 8;

/// The suggestions over the bottom of the conversation, right above the input.
/// Returns where the list is, over the conversation.
fn draw_suggestions(app: &App, frame: &mut Frame, area: Rect) -> Option<Rect> {
    let suggestions = app.suggestions()?;
    let items = suggestions.items();
    let height = (items.len() as u16).min(area.height);
    if height == 0 {
        return None;
    }
    let theme = app.theme();
    let list = Rect::new(area.x, area.bottom() - height, area.width, height);
    let label_width = items
        .iter()
        .map(|item| item.label.width())
        .max()
        .unwrap_or(0);
    let width = list.width as usize;
    let rows: Vec<Line> = items
        .iter()
        .enumerate()
        .map(|(at, item)| {
            let padding = " ".repeat(label_width - item.label.width());
            let origin = item.origin.map_or(String::new(), |origin| {
                format!(
                    "  {:<width$}",
                    crate::words::keys::origin(app.lang(), origin),
                    width = ORIGIN_WIDTH
                )
            });
            let detail = if item.detail.is_empty() {
                String::new()
            } else {
                format!("  {}", clean(&item.detail))
            };
            let text = wrap::truncate(
                &format!("  {}{padding}{origin}{detail}", clean(&item.label)),
                width,
            );
            let style = if at == suggestions.selected() {
                Style::new().add_modifier(Modifier::REVERSED)
            } else {
                Style::new().fg(theme.hint)
            };
            Line::from(Span::styled(text, style))
        })
        .collect();
    frame.render_widget(Clear, list);
    frame.render_widget(Paragraph::new(rows), list);
    Some(list)
}

/// The shortcuts of `?`, over the conversation: eight, in everyday words, on two columns from 80
/// columns and on one below, then the reminder that asking does it too.
fn draw_help(app: &App, frame: &mut Frame, area: Rect) {
    let theme = app.theme();
    let lang = app.lang();
    let width = area.width as usize;
    let dim = Style::new().fg(theme.dim);
    let rows = words::footer::help_rows(lang);
    let narrow = width < NARROW;
    let label_width = rows
        .iter()
        .map(|(label, _)| label.width())
        .max()
        .unwrap_or(0);
    let key_width = rows.iter().map(|(_, key)| key.width()).max().unwrap_or(0);
    let cell = |(label, key): &(&str, &str)| {
        let pad = label_width.saturating_sub(label.width());
        format!("{label}{}  {key:<key_width$}", " ".repeat(pad))
    };
    let mut lines = vec![
        Line::from(Span::styled(
            words::footer::help_title(lang),
            Style::new().add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
    ];
    let half = rows.len() / 2;
    if narrow {
        lines.extend(
            rows.iter()
                .map(|row| Line::from(format!("  {}", cell(row)))),
        );
    } else {
        for at in 0..half {
            let (left, right) = (cell(&rows[at]), cell(&rows[at + half]));
            lines.push(Line::from(format!("  {left}    {right}")));
        }
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        words::footer::help_note(lang, narrow),
        dim,
    )));
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        words::footer::help_close(lang),
        dim,
    )));
    frame.render_widget(Paragraph::new(lines), area);
}

/// The screen of the first launch or the settings, over the conversation.
fn draw_panel(app: &App, frame: &mut Frame, area: Rect) {
    let theme = app.theme();
    if let Some(greeting) = app.welcome_panel() {
        draw_screen(&greeting.screen(), theme, frame, area);
    } else if let Some(config) = app.config_panel() {
        draw_screen(&config.screen(), theme, frame, area);
    } else if let Some(permissions) = app.permissions_panel() {
        draw_screen(&permissions.screen(), theme, frame, area);
    }
}

/// A title row with the keys, then the lines of the screen, scrolled so that the one in focus
/// shows.
fn draw_screen(screen: &Screen, theme: Theme, frame: &mut Frame, area: Rect) {
    let width = area.width as usize;
    let title = wrap::truncate(&format!("{} · {}", screen.title, screen.keys), width);
    let mut rows = vec![Line::from(Span::styled(
        title,
        Style::new().add_modifier(Modifier::BOLD),
    ))];
    let height = (area.height as usize).saturating_sub(1);
    let first = (screen.focus + 1).saturating_sub(height);
    rows.extend(
        screen
            .lines
            .iter()
            .skip(first)
            .take(height)
            .map(|(text, emphasis)| {
                let style = match emphasis {
                    Emphasis::Plain => Style::new(),
                    Emphasis::Heading => Style::new().add_modifier(Modifier::BOLD),
                    Emphasis::Selected => Style::new().add_modifier(Modifier::REVERSED),
                    Emphasis::Dim => Style::new().fg(theme.dim),
                    Emphasis::Error => Style::new().fg(theme.error),
                };
                Line::from(Span::styled(wrap::truncate(&clean(text), width), style))
            }),
    );
    frame.render_widget(Paragraph::new(rows), area);
}

fn welcome(app: &App, width: usize) -> Vec<Line<'static>> {
    let theme = app.theme();
    let lang = app.lang();
    let dim_style = Style::new().fg(theme.dim);
    let mut lines = masthead(app, width);
    let now = narration::now_ms();
    lines.push(Line::from(Span::styled(
        words::welcome::back(lang),
        Style::new().add_modifier(Modifier::BOLD),
    )));
    lines.push(Line::from(""));
    let asks = app.parked_asks();
    if let Some((urgent, _)) = asks.first() {
        let project = clean(
            std::path::Path::new(&app.header().cwd)
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or_default(),
        );
        lines.push(dim(words::welcome::waiting(lang).to_owned(), theme));
        lines.push(Line::from(vec![
            Span::styled("● ", Style::new().fg(theme.warn)),
            Span::styled(project, Style::new().bold()),
            Span::raw(format!("  {}", words::welcome::questions(lang, asks.len()))),
        ]));
        let ask = urgent.lines().next().unwrap_or_default();
        let ask = words::welcome::most_urgent(lang, &clean(ask));
        lines.push(dim(wrap::truncate(&format!("  {ask}"), width), theme));
        lines.push(Line::from(""));
        lines.push(Line::from(vec![
            Span::styled("Enter", Style::new().bold()),
            Span::raw(
                words::welcome::answer(lang)
                    .trim_start_matches("Enter")
                    .to_owned(),
            ),
        ]));
        lines.push(Line::from(""));
    }
    if !app.waiting().is_empty() {
        for session in app.waiting() {
            lines.push(Line::from(vec![
                Span::styled(format!("● {}", clean(session.title())), Style::new().bold()),
                Span::raw(format!(" {}", narration::waits(lang))),
                Span::styled(
                    format!(
                        " · {}",
                        narration::age(lang, now, session.since() as i64 * 1_000)
                    ),
                    dim_style,
                ),
            ]));
        }
        lines.push(Line::from(""));
    }
    if let Some(point) = app.resume_point() {
        lines.push(dim(words::welcome::resume(lang).to_owned(), theme));
        for (at, session) in point.sessions().iter().enumerate() {
            let chosen = at == point.selected();
            let age = narration::age(lang, now, session.last_active_ms);
            let room = width.saturating_sub(age.width() + 8).max(1);
            let lead = if chosen { "❯ " } else { "  " };
            let title = format!("{lead}{}", wrap::truncate(&clean(&session.title), room));
            let line = beside(Line::raw(title), age, width.saturating_sub(2), theme);
            lines.push(match chosen {
                true => line.style(Style::new().bg(theme.selection)),
                false => line,
            });
        }
        lines.push(Line::from(""));
    }
    lines.push(dim(
        words::welcome::reminder(lang, width < NARROW).to_owned(),
        theme,
    ));
    lines
}

/// The head of the story: the Horizon mark, then the folder and the branch. The
/// model shows in the footer, the state of the checkout in `/status`. It leads the conversation
/// and scrolls with it.
fn masthead(app: &App, width: usize) -> Vec<Line<'static>> {
    let theme = app.theme();
    let dim_style = Style::new().fg(theme.dim);
    let mut place = clean(&home_relative(&app.header().cwd));
    if let Some(checkout) = app.checkout() {
        place.push_str(&format!(
            " ({})",
            clean(checkout.branch().unwrap_or("HEAD"))
        ));
    }
    // The Horizon mark: a t whose bar is the horizon, and a sun that rises in teal while an agent
    // works, as in the web.
    let (sun, sun_style) = match app.is_running() {
        true => ("▄██▄", Style::new().fg(theme.working)),
        false => (" ▄▄ ", dim_style),
    };
    let mut first = vec![
        Span::raw("  █  "),
        Span::styled(sun, sun_style),
        Span::raw("  "),
        Span::styled("tmrw", Style::new().add_modifier(Modifier::BOLD)),
    ];
    let place = Span::styled(place, dim_style);
    let mut lines = vec![Line::from("")];
    if width < 40 {
        first.drain(..3);
        lines.extend([Line::from(first), Line::from(place)]);
    } else {
        lines.extend([
            Line::from(first),
            Line::from(vec![Span::raw("▀▀█▀▀▀▀▀▀▀ "), place]),
            Line::from("  ▀▄▄"),
        ]);
    }
    lines.push(Line::from(""));
    lines
}

/// The most rows of a `!` command's output the conversation shows.
const COMMAND_ROWS: usize = 30;

/// The rows of one entry as it shows, with the blank row that separates it from the next.
/// The lines of an entry as it shows; the paths they show go to `links`.
fn shown_lines(
    shown: Shown<'_>,
    width: usize,
    theme: Theme,
    lang: Lang,
    raw: bool,
    flat: bool,
    links: &mut Vec<Link>,
) -> Vec<Line<'static>> {
    match shown {
        Shown::Hidden => Vec::new(),
        Shown::Entry(entry) => entry_lines(entry, width, theme, lang, raw, flat, links),
        Shown::Prompt(text, turn) => {
            let mut lines = prompt_lines(text, "› ", turn.at().map(narration::clock), width, theme);
            lines.push(Line::from(""));
            lines
        }
        Shown::Folded(text, turn) => {
            let mut lines = prompt_lines(text, "▸ ", turn.at().map(narration::clock), width, theme);
            lines.push(Line::from(""));
            lines
        }
        Shown::Step(entry) => entry_lines(entry, width, theme, lang, raw, flat, links)
            .into_iter()
            .take(1)
            .collect(),
        Shown::Ended(turn) => {
            vec![Line::from(recap_spans(turn, theme, lang)), Line::from("")]
        }
        Shown::Explored(entries) => explored_lines(entries, theme, lang),
        Shown::Open(call) => tool_lines(call, width, theme, lang, flat, true, links),
        Shown::Judged(call, reason) => {
            let mut lines = tool_lines(call, width, theme, lang, flat, true, links);
            lines.push(judged_line(reason, width, theme, lang));
            lines
        }
    }
}

/// Why the judge let a call run, under it in Ctrl+O: `⎿  Allowed by judge · runs the tests`, the
/// word in green, the rest in grey, cut to the width.
fn judged_line(reason: &str, width: usize, theme: Theme, lang: Lang) -> Line<'static> {
    const LEAD: &str = "  ⎿  ";
    let dim = Style::new().fg(theme.dim);
    let (allowed, by) = narration::allowed_by_judge(lang);
    let used = LEAD.width() + allowed.width() + by.width();
    let reason = wrap::truncate(
        &format!(" · {}", clean(reason.lines().next().unwrap_or_default())),
        width.saturating_sub(used).max(1),
    );
    Line::from(vec![
        Span::styled(LEAD, dim),
        Span::styled(allowed, Style::new().fg(theme.ok)),
        Span::styled(by, dim),
        Span::styled(reason, dim),
    ])
}

/// `line` with `right` at the right edge, in grey, when both fit.
fn beside(line: Line<'static>, right: String, width: usize, theme: Theme) -> Line<'static> {
    let used = line.width();
    if used + right.width() + 2 > width {
        return line;
    }
    let mut spans = line.spans;
    spans.push(Span::raw(" ".repeat(width - used - right.width())));
    spans.push(Span::styled(right, Style::new().fg(theme.dim)));
    Line::from(spans)
}

/// The recap of a turn: `✓ 3 files · 112 tests ok · 6m · $1.10`, `interrupted` for a turn cut
/// short.
fn recap_spans(turn: &Turn, theme: Theme, lang: Lang) -> Vec<Span<'static>> {
    let dim = Style::new().fg(theme.dim);
    let summary = turn.summary();
    let parts = narration::recap(
        lang,
        turn.recap(),
        summary.and_then(|summary| summary.elapsed),
        summary.and_then(|summary| summary.cost),
    );
    let failed = turn.recap().tests().is_some_and(|(_, failed)| failed > 0);
    let mut spans = match turn.outcome() {
        Outcome::Interrupted => vec![Span::styled(words::interruption::interrupted(lang), dim)],
        _ if failed => vec![Span::styled("✕", Style::new().fg(theme.error))],
        _ if turn.recap().unverified() => vec![Span::styled("?", Style::new().fg(theme.warn))],
        _ => vec![Span::styled("✓", Style::new().fg(theme.ok))],
    };
    for part in parts {
        let lead = if spans.len() == 1 { " " } else { " · " };
        spans.push(Span::styled(format!("{lead}{part}"), dim));
    }
    if turn.outcome() != Outcome::Interrupted && turn.recap().unverified() {
        spans.push(Span::styled(
            format!(" · {}", narration::unverified(lang)),
            Style::new().fg(theme.warn),
        ));
    }
    spans
}

/// Reads and searches in a row, on one line: `⏺ Read 9 files, searched 2 patterns`; Ctrl+O shows
/// each of them, and so does a failure.
fn explored_lines(entries: &[Entry], theme: Theme, lang: Lang) -> Vec<Line<'static>> {
    let mut files: Vec<&str> = Vec::new();
    let mut searches = 0;
    let mut commands = 0;
    let mut running = false;
    for entry in entries {
        let Entry::Tool(call) = entry else {
            continue;
        };
        running |= *call.state() == ToolState::Running;
        match call.activity() {
            tmrw_core::Activity::Reading { path } => {
                if !files.contains(&path.as_str()) {
                    files.push(path);
                }
            }
            tmrw_core::Activity::Searching { .. } => searches += 1,
            tmrw_core::Activity::Running { .. } => commands += 1,
            _ => {}
        }
    }
    let color = if running { theme.warn } else { theme.ok };
    vec![Line::from(vec![
        Span::styled("⏺", Style::new().fg(color)),
        Span::raw(format!(
            " {}",
            narration::explored(lang, files.len(), searches, commands)
        )),
        Span::styled(
            format!(" {}", narration::unfold(lang)),
            Style::new().fg(theme.dim),
        ),
    ])]
}

/// The rows of one entry, with the blank row that separates it from the next.
fn entry_lines(
    entry: &Entry,
    width: usize,
    theme: Theme,
    lang: Lang,
    raw: bool,
    flat: bool,
    links: &mut Vec<Link>,
) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    match entry {
        Entry::User(text) => lines.extend(prompt_lines(text, "› ", None, width, theme)),
        // Raw: the text as the model wrote it, no gutter and no wrapping, so a selection copies it whole.
        Entry::Assistant(text) if raw => {
            lines.extend(text.lines().map(|line| Line::from(clean(line))))
        }
        Entry::Assistant(text) => lines.extend(answer_lines(text, width, theme)),
        Entry::Thinking { text, .. } if !text.trim().is_empty() => {
            lines.extend(block(text.trim(), width, "✻ ", Style::new().fg(theme.dim)));
        }
        Entry::Thinking { chars, .. } => {
            lines.push(dim(format!("✻ thinking ({chars} characters)"), theme));
        }
        Entry::Tool(call) => {
            lines.extend(tool_lines(call, width, theme, lang, flat, false, links));
        }
        Entry::Notice { level, text } => {
            lines.extend(block(text, width, "", notice_style(*level, theme)));
        }
        Entry::Interrupted { interruption, cut } => {
            lines.push(interrupted_line(interruption, cut, width, theme, lang));
        }
        // Drawn from its turn, or dropped from it.
        Entry::TurnEnd(_) | Entry::Evicted => {}
        // A short marker: the summary and the numbers are in Ctrl+O and `/context`.
        Entry::Compacted { at, .. } => {
            lines.push(dim(
                format!("── compacted {}", narration::clock(*at)),
                theme,
            ));
        }
        Entry::Chapter { chapter, .. } => {
            lines.push(dim(format!("── chapter {chapter}"), theme));
        }
        Entry::Command { command, output } => {
            lines.extend(command_lines(command, output.as_ref(), width, theme));
        }
        Entry::Findings { findings, zoom } => {
            lines.extend(findings_lines(findings, *zoom, width, theme, links));
        }
        Entry::Progress(progress) => lines.extend(progress_lines(progress, width, theme, lang)),
        Entry::Proof { proof, opened } => {
            lines.push(Line::from(vec![
                Span::styled("✓ ", Style::new().fg(theme.ok)),
                Span::styled(
                    wrap::truncate(&clean(&proof.label()), width.saturating_sub(4).max(1)),
                    Style::new().fg(theme.dim),
                ),
            ]));
            for line in opened.iter().flat_map(|text| text.lines()) {
                lines.push(dim(
                    wrap::truncate(&format!("  {}", clean(line)), width.max(1)),
                    theme,
                ));
            }
        }
    }
    if !matches!(entry, Entry::Tool(_) | Entry::Thinking { .. }) {
        lines.push(Line::from(""));
    }
    lines
}

/// The findings of a review, ranked: `⏺ Review · 2 findings · high`, then one line each,
/// `  1. important  src/a.rs:12  Off by one  confirmed`, the place clickable; deeper, the summary
/// under each, then its failure scenario.
fn findings_lines(
    findings: &tmrw_core::Findings,
    zoom: FindingsZoom,
    width: usize,
    theme: Theme,
    links: &mut Vec<Link>,
) -> Vec<Line<'static>> {
    const LEAD: &str = "  ";
    let dim = Style::new().fg(theme.dim);
    let list = findings.findings();
    // A review without findings is its line alone.
    let mut head = match list.len() {
        0 => String::new(),
        1 => " · 1 finding".to_owned(),
        n => format!(" · {n} findings"),
    };
    if findings.after_fix() {
        head.push_str(" · after fixes");
    }
    if let Some(level) = findings.level() {
        head.push_str(&format!(" · {}", level.as_str()));
    }
    let mut lines = vec![Line::from(vec![
        Span::styled("⏺", Style::new().fg(theme.ok)),
        Span::styled(" Review", Style::new().bold()),
        Span::styled(head, dim),
    ])];
    let tag = list
        .iter()
        .filter_map(|finding| finding.severity())
        .map(|severity| severity.as_str().width())
        .max()
        .unwrap_or(0);
    for (at, finding) in list.iter().enumerate() {
        let mut spans = vec![Span::styled(format!("{LEAD}{}. ", at + 1), dim)];
        if tag > 0 {
            let severity = finding.severity();
            let color = match severity {
                Some(tmrw_core::FindingSeverity::Important) => theme.error,
                Some(tmrw_core::FindingSeverity::PreExisting) => theme.warn,
                _ => theme.dim,
            };
            let text = severity.map_or("", |severity| severity.as_str());
            spans.push(Span::styled(
                format!("{text:<tag$}  "),
                Style::new().fg(color),
            ));
        }
        let location = clean(&finding.location());
        let column = spans_width(&spans);
        if location == finding.location() && column + location.width() <= width {
            links.extend(Link::new(
                lines.len(),
                column,
                location.width(),
                finding.file(),
            ));
        }
        spans.push(Span::styled(location, Style::new().fg(theme.accent)));
        let mut tail = String::new();
        if let Some(outcome) = finding.outcome() {
            tail.push_str(&format!(" · {}", outcome.as_str()));
        }
        if let Some(verdict) = finding.verdict() {
            tail.push_str(&format!(" · {}", verdict.as_str()));
        }
        let room = width
            .saturating_sub(spans_width(&spans) + 2 + tail.width())
            .max(1);
        spans.push(Span::raw(format!(
            "  {}",
            wrap::truncate(&clean(finding.label()), room)
        )));
        spans.push(Span::styled(tail, dim));
        lines.push(Line::from(spans));
        let indent = format!("{LEAD}   ");
        if zoom != FindingsZoom::Lines {
            lines.extend(block(finding.summary(), width, &indent, Style::new()));
        }
        if zoom == FindingsZoom::Scenarios {
            lines.extend(block(
                &format!("↳ {}", finding.failure_scenario()),
                width,
                &indent,
                dim,
            ));
        }
    }
    lines
}

/// `⎿  Interrupted · 1 edit kept · cargo test stopped · 2 background tasks still running`, the
/// word in amber, what follows in grey, cut to the width.
fn interrupted_line(
    interruption: &tmrw_core::Interruption,
    cut: &[String],
    width: usize,
    theme: Theme,
    lang: Lang,
) -> Line<'static> {
    const LEAD: &str = "⎿  ";
    let cut: Vec<String> = cut.iter().map(|call| clean(call)).collect();
    let mut parts = words::interruption::left_behind(lang, interruption, &cut).into_iter();
    let head = parts.next().unwrap_or_default();
    let tail: String = parts.map(|part| format!(" · {part}")).collect();
    let room = width.saturating_sub(LEAD.width() + head.width()).max(1);
    Line::from(vec![
        Span::styled(LEAD, Style::new().fg(theme.dim)),
        Span::styled(head, Style::new().fg(theme.warn)),
        Span::styled(wrap::truncate(&tail, room), Style::new().fg(theme.dim)),
    ])
}

/// A `!` command and what it printed: the command in bold after `!`, then the output under it,
/// cut after [`COMMAND_ROWS`] rows, in the colour of the failure when the command failed.
fn command_lines(
    command: &str,
    output: Option<&ShellOutput>,
    width: usize,
    theme: Theme,
) -> Vec<Line<'static>> {
    let mut lines = block(command, width, "! ", Style::new().bold());
    let Some(output) = output else {
        lines.push(dim("  running…", theme));
        return lines;
    };
    let style = if output.ok {
        Style::new()
    } else {
        Style::new().fg(theme.error)
    };
    let text = output.text.trim_end();
    if text.is_empty() {
        return lines;
    }
    let rows = block(text, width, "  ", style);
    let total = rows.len();
    lines.extend(rows.into_iter().take(COMMAND_ROWS));
    if total > COMMAND_ROWS {
        lines.push(dim(
            format!("  … {} more rows", total - COMMAND_ROWS),
            theme,
        ));
    }
    lines
}

/// `text` wrapped to the width, the first row after `lead` and the others under it.
fn block(text: &str, width: usize, lead: &str, style: Style) -> Vec<Line<'static>> {
    let indent = " ".repeat(lead.width());
    let inner = width.saturating_sub(lead.width()).max(1);
    text.lines()
        .flat_map(|line| wrap::words(&clean(line), inner))
        .enumerate()
        .map(|(row, text)| {
            let lead = if row == 0 { lead } else { &indent };
            Line::from(vec![
                Span::styled(lead.to_owned(), style),
                Span::styled(text, style),
            ])
        })
        .collect()
}

/// An answer as Markdown, its first row marked with ⏺ as Claude Code marks it.
fn answer_lines(text: &str, width: usize, theme: Theme) -> Vec<Line<'static>> {
    let mut lines = crate::markdown::lines(text, width, theme);
    if let Some(first) = lines.first_mut()
        && first.spans.first().is_some_and(|lead| lead.content == "  ")
    {
        first.spans[0] = Span::styled("⏺ ", Style::new().add_modifier(Modifier::BOLD));
    }
    lines
}

/// The rows of a prompt of the user on the surface colour, the full width, with the time it was
/// sent at the right of the first.
/// A prompt on its tint, `lead` before its first row, `at` its time at the right.
fn prompt_lines(
    text: &str,
    lead: &str,
    at: Option<String>,
    width: usize,
    theme: Theme,
) -> Vec<Line<'static>> {
    let mut lines = block(text, width, lead, Style::new().bold());
    if let (Some(at), Some(first)) = (at, lines.first_mut()) {
        *first = beside(first.clone(), at, width, theme);
    }
    lines
        .into_iter()
        .map(|mut line| {
            let pad = width.saturating_sub(line.width());
            if pad > 0 {
                line.spans.push(Span::raw(" ".repeat(pad)));
            }
            line.patch_style(Style::new().bg(theme.surface))
        })
        .collect()
}

/// The rows of a prompt that waits in the queue: a prompt as it will show once sent, greyed,
/// with what it waits for at the right of the first.
fn queued_lines(
    prompt: &QueuedPrompt,
    width: usize,
    theme: Theme,
    lang: Lang,
) -> Vec<Line<'static>> {
    let label = narration::queued(lang, prompt.after_turn());
    let text = prompt
        .text()
        .lines()
        .map(clean)
        .collect::<Vec<_>>()
        .join("\n");
    let mut lines = prompt_lines(&text, "› ", Some(label), width, theme);
    for line in &mut lines {
        for span in &mut line.spans {
            span.style = span.style.fg(theme.dim).remove_modifier(Modifier::BOLD);
        }
    }
    lines.push(Line::from(""));
    lines
}

/// Coloured runs cut into rows of `width` columns, at any character.
pub(crate) fn cut_segments(
    segments: &[crate::syntax::Segment],
    width: usize,
) -> Vec<Vec<Span<'static>>> {
    let mut rows = vec![Vec::new()];
    let mut used = 0;
    for (text, color) in segments {
        let style = color.map_or_else(Style::new, |color| Style::new().fg(color));
        let mut run = String::new();
        for ch in text.chars() {
            let wide = ch.width().unwrap_or(0);
            if used + wide > width && used > 0 {
                if let Some(row) = rows.last_mut()
                    && !run.is_empty()
                {
                    row.push(Span::styled(std::mem::take(&mut run), style));
                }
                rows.push(Vec::new());
                used = 0;
            }
            run.push(ch);
            used += wide;
        }
        if let Some(row) = rows.last_mut()
            && !run.is_empty()
        {
            row.push(Span::styled(run, style));
        }
    }
    rows
}

/// The most lines of a diff the conversation shows; a longer one folds.
const DIFF_ROWS: usize = 8;
/// The most failed tests listed under a test run.
const FAILURE_ROWS: usize = 5;

/// A call on one line; `open` (Ctrl+O) or a failure adds what it ran and printed under it.
fn tool_lines(
    call: &ToolCall,
    width: usize,
    theme: Theme,
    lang: Lang,
    flat: bool,
    open: bool,
    links: &mut Vec<Link>,
) -> Vec<Line<'static>> {
    let open = open || matches!(call.state(), ToolState::Failed(_) | ToolState::Denied(_));
    let (mark, color) = match call.state() {
        ToolState::Running => ("⏺", theme.warn),
        ToolState::Done(_) => ("⏺", theme.ok),
        ToolState::Failed(_) | ToolState::Denied(_) => ("⏺", theme.error),
        ToolState::Cancelled => ("⏺", theme.dim),
    };
    // A screen reader reads the dot as nothing: flat rendering says the state in a word.
    let said = match (flat, call.state()) {
        (false, _) => "",
        (_, ToolState::Running) => "running: ",
        (_, ToolState::Done(_)) => "done: ",
        (_, ToolState::Failed(_)) => "failed: ",
        (_, ToolState::Denied(_)) => "denied: ",
        (_, ToolState::Cancelled) => "cancelled: ",
    };
    // The title of the call, in words, with the command a shell runs when the model gave it no
    // description; open, what it runs or reads in grey under it.
    let head = format!("{said}{}", clean(&call.title().progress(lang)));
    let diff = call.diff();
    let tests = call.tests();
    let tail = match call.state() {
        ToolState::Done(_) if diff.is_some() || tests.is_some() => String::new(),
        // A call that runs counts its time, so that a long one does not look stuck.
        ToolState::Running => call
            .running_for()
            .filter(|ran| ran.as_secs() >= 1)
            .map_or(String::new(), |ran| format!(" · {}", narration::short(ran))),
        ToolState::Done(text) => format!(" — {text}"),
        ToolState::Failed(text) => format!(" — error: {text}"),
        ToolState::Denied(_) => " — denied".to_owned(),
        ToolState::Cancelled => " — cancelled".to_owned(),
    };
    let counts = diff.map(|diff| {
        let mut counts = vec![Span::raw("  ")];
        if diff.added() > 0 {
            counts.push(Span::styled(
                format!("+{}", diff.added()),
                Style::new().fg(theme.ok),
            ));
        }
        if diff.removed() > 0 {
            let lead = if diff.added() > 0 { " " } else { "" };
            counts.push(Span::styled(
                format!("{lead}−{}", diff.removed()),
                Style::new().fg(theme.error),
            ));
        }
        counts
    });
    let counts_width: usize = counts
        .iter()
        .flatten()
        .map(|span| span.content.width())
        .sum();
    let text = wrap::truncate(
        &format!("{head}{tail}"),
        width.saturating_sub(2 + counts_width),
    );
    let mut first = vec![
        Span::styled(mark, Style::new().fg(color)),
        Span::raw(format!(" {text}")),
    ];
    if let (Some(tint), Activity::Delegating { agent, .. }) = (call.color(), call.activity()) {
        let agent = clean(agent);
        first.truncate(1);
        first.push(Span::raw(" "));
        first.push(Span::styled(agent.clone(), Style::new().fg(tint).bold()));
        first.push(Span::raw(wrap::truncate(
            &format!(" · {text}"),
            width
                .saturating_sub(3 + agent.width() + counts_width)
                .max(1),
        )));
    }
    first.extend(counts.into_iter().flatten());
    let mut lines = vec![Line::from(first)];
    // The raw detail of the call (the command, the path), in grey, unless the title says it.
    let detail = clean(call.summary());
    if open && !detail.is_empty() && !head.contains(&detail) {
        const LEAD: &str = "  ";
        let text = wrap::truncate(&detail, width.saturating_sub(LEAD.width()).max(1));
        // The path of a read or an edit, when it shows whole.
        if let Activity::Reading { path } | Activity::Editing { path } = call.activity()
            && detail == *path
            && text == detail
        {
            links.extend(Link::new(1, LEAD.width(), path.width(), path));
        }
        lines.push(Line::styled(
            format!("{LEAD}{text}"),
            Style::new().fg(theme.dim),
        ));
    }
    // Open, a long command shows the last lines it printed, in grey, until it ends.
    for (at, printed) in call.tail().iter().enumerate().filter(|_| open) {
        let lead = if at == 0 { "  ⎿ " } else { "    " };
        let text = wrap::truncate(&clean(printed), width.saturating_sub(lead.width()).max(1));
        lines.push(Line::styled(
            format!("{lead}{text}"),
            Style::new().fg(theme.dim),
        ));
    }
    if let ToolState::Denied(denial) = call.state() {
        match narration::blocked(lang, denial.by()) {
            Some((blocked, by)) => {
                lines.push(blocked_line(denial, blocked, by, width, theme));
            }
            None => {
                let style = Style::new().fg(theme.error);
                lines.extend(block(&clean(denial.reason()), width, "  ⎿ ", style));
            }
        }
    }
    if let Some(diff) = diff {
        let grammar = crate::syntax::Grammar::of_path(diff.path()).filter(|_| theme.syntax);
        lines.extend(diff_lines(diff.lines(), grammar, width, theme, lang));
    }
    lines.extend(diff_lines(call.changed(), None, width, theme, lang));
    if let Some(tests) = tests {
        let first = lines.len();
        lines.extend(test_lines(tests, width, theme, lang, first, links));
    }
    lines
}

/// Who refused a call, on one line under it: `Blocked by rule Bash(rm:*) · ~/.claude/settings.json`,
/// or the source and the first line of what the model was told (a hook, the sandbox).
fn blocked_line(
    denial: &Denial,
    blocked: &'static str,
    by: &'static str,
    width: usize,
    theme: Theme,
) -> Line<'static> {
    let dim = Style::new().fg(theme.dim);
    let mut spans = vec![
        Span::styled("  ⎿  ", dim),
        Span::styled(blocked, Style::new().fg(theme.error)),
        Span::styled(by, dim),
    ];
    let (what, detail) = match denial.by() {
        Refusal::Rule { rule, file } => (
            clean(rule),
            file.as_ref()
                .map(|file| format!(" · {}", clean(&file.to_string_lossy()))),
        ),
        Refusal::Judge { reason } => (String::new(), Some(format!(" · {}", clean(reason)))),
        _ => {
            let first = denial
                .reason()
                .lines()
                .map(str::trim)
                .find(|line| !line.is_empty());
            (
                String::new(),
                first.map(|line| format!(" · {}", clean(line))),
            )
        }
    };
    let room = width.saturating_sub(spans_width(&spans));
    let what = wrap::truncate(&what, room);
    let room = room.saturating_sub(what.width());
    spans.push(Span::raw(what));
    if let Some(detail) = detail.filter(|_| room > 3) {
        spans.push(Span::styled(wrap::truncate(&detail, room), dim));
    }
    Line::from(spans)
}

/// What the screen leaves on the terminal when the user quits: what the session did, what it
/// leaves open, then the command that resumes it. Nothing for a session where nothing was sent.
pub(crate) fn farewell(app: &App) -> Vec<Line<'static>> {
    let Some(recap) = app.conversation().recap() else {
        return Vec::new();
    };
    let theme = app.theme();
    let lang = app.lang();
    let dim = Style::new().fg(theme.dim);
    let joined = |parts: Vec<String>| parts.join(" · ");
    let (_, cost) = app.totals();
    let took = narration::session_took(lang, recap.turns, app.open_for(), cost);
    let mut lines = vec![Line::from(vec![
        Span::styled(
            clean(recap.title),
            Style::new().add_modifier(Modifier::BOLD),
        ),
        Span::styled(format!(" · {}", joined(took)), dim),
    ])];
    let work = narration::session_work(lang, recap.files, recap.tests);
    if !work.is_empty() {
        let mark = match recap.tests {
            Some((_, failed)) if failed > 0 => Span::styled("✕", Style::new().fg(theme.error)),
            _ => Span::styled("✓", Style::new().fg(theme.ok)),
        };
        lines.push(Line::from(vec![
            mark,
            Span::styled(format!(" {}", joined(work)), dim),
        ]));
    }
    if let Some(open) = narration::session_open(lang, recap.open_steps, &recap.agents) {
        lines.push(Line::from(vec![
            Span::styled("!", Style::new().fg(theme.warn)),
            Span::styled(format!(" {open}"), dim),
        ]));
    }
    lines
}

/// How many columns `spans` take.
fn spans_width(spans: &[Span<'_>]) -> usize {
    spans.iter().map(|span| span.content.width()).sum()
}

/// The lines of an edit under its call, each on its tint, up to [`DIFF_ROWS`]; a longer diff
/// folds into a count. With the `grammar` of its file, the code is coloured on the tint.
fn diff_lines(
    changed: &[tmrw_core::DiffLine],
    grammar: Option<&'static crate::syntax::Grammar>,
    width: usize,
    theme: Theme,
    lang: Lang,
) -> Vec<Line<'static>> {
    if changed.is_empty() {
        return Vec::new();
    }
    if changed.len() > DIFF_ROWS {
        return vec![dim(
            format!("  ⎿  {}", narration::changed_lines(lang, changed.len())),
            theme,
        )];
    }
    let digits = changed
        .iter()
        .filter_map(|line| line.number)
        .max()
        .map_or(0, |most| most.to_string().len());
    let inner = width
        .saturating_sub(5 + digits + usize::from(digits > 0))
        .max(1);
    let mut highlighter = grammar.map(crate::syntax::Highlighter::new);
    changed
        .iter()
        .enumerate()
        .map(|(row, line)| {
            let lead = if row == 0 { "  ⎿  " } else { "     " };
            let (sign, tint) = match line.change {
                Change::Added => ('+', theme.added),
                Change::Removed => ('-', theme.removed),
            };
            let text = wrap::truncate(&format!("{sign} {}", clean(&line.text)), inner);
            let pad = " ".repeat(inner.saturating_sub(text.width()));
            let number = match (digits, line.number) {
                (0, _) => String::new(),
                (digits, Some(number)) => format!("{number:>digits$} "),
                (digits, None) => " ".repeat(digits + 1),
            };
            let lead = Span::styled(format!("{lead}{number}"), Style::new().fg(theme.dim));
            let Some(highlighter) = highlighter.as_mut() else {
                return Line::from(vec![
                    lead,
                    Span::styled(format!("{text}{pad}"), Style::new().bg(tint)),
                ]);
            };
            let mut segments = vec![(format!("{sign} "), None)];
            segments.extend(highlighter.line(&clean(&line.text), theme));
            // The first row only, as the plain line is truncated: the tint runs to the width.
            let row = cut_segments(&segments, inner)
                .into_iter()
                .next()
                .unwrap_or_default();
            let pad = " ".repeat(inner.saturating_sub(spans_width(&row)));
            let mut spans = vec![lead];
            spans.extend(row.into_iter().map(|span| {
                let style = span.style.bg(tint);
                span.style(style)
            }));
            spans.push(Span::styled(pad, Style::new().bg(tint)));
            Line::from(spans)
        })
        .collect()
}

/// What a test run proved: `46 passed · 2 failed`, then the failures with their `file:line`.
/// The lines start at row `first` of their entry; the files of the failures go to `links`.
fn test_lines(
    tests: &tmrw_core::TestReport,
    width: usize,
    theme: Theme,
    lang: Lang,
    first: usize,
    links: &mut Vec<Link>,
) -> Vec<Line<'static>> {
    let (passed, failed) = narration::tests(lang, tests.passed(), tests.failed());
    let mut head = vec![
        Span::styled("  ⎿  ", Style::new().fg(theme.dim)),
        Span::raw(passed),
    ];
    if let Some(failed) = failed {
        head.push(Span::styled(" · ", Style::new().fg(theme.dim)));
        head.push(Span::styled(failed, Style::new().fg(theme.error)));
    }
    let mut lines = vec![Line::from(head)];
    for failure in tests.failures().iter().take(FAILURE_ROWS) {
        let name = wrap::truncate(&clean(&failure.name), width.saturating_sub(7).max(1));
        let mut spans = vec![
            Span::raw("     "),
            Span::styled("✕", Style::new().fg(theme.error)),
            Span::raw(format!(" {name}")),
        ];
        if let Some(location) = &failure.location {
            let file = location.split(':').next().unwrap_or_default();
            // After the spans so far and the two blanks that lead the location.
            let column = spans_width(&spans) + 2;
            if column + location.width() <= width && clean(location) == *location {
                links.extend(Link::new(
                    first + lines.len(),
                    column,
                    location.width(),
                    file,
                ));
            }
            spans.push(Span::styled(
                format!("  {}", clean(location)),
                Style::new()
                    .fg(theme.dim)
                    .add_modifier(Modifier::UNDERLINED),
            ));
        }
        lines.push(Line::from(spans));
    }
    if tests.failures().len() > FAILURE_ROWS {
        lines.push(dim(
            format!(
                "     {}",
                narration::more_failures(lang, tests.failures().len() - FAILURE_ROWS)
            ),
            theme,
        ));
    }
    lines
}

/// The rows of the input, with the prompt, and where the cursor is among them.
fn input_rows(app: &App, width: usize) -> (Vec<Line<'static>>, (usize, usize)) {
    let lead = PROMPT.width();
    let inner = width.saturating_sub(lead).max(1);
    let composer = app.composer();
    let (cursor_line, cursor_col) = composer.cursor();
    let mut rows = Vec::new();
    let mut cursor = (0, lead);
    // The selection of vim's visual mode or of the mouse, in characters of the whole input.
    let selection = app.vim_selection().or_else(|| app.input_selection(inner));
    let mut offset = 0;
    for (index, line) in composer.lines().iter().enumerate() {
        let chars: Vec<char> = line.chars().collect();
        let line_offset = offset;
        offset += chars.len() + 1;
        for range in wrap::chunks(line, inner) {
            let first = index == 0 && rows.is_empty();
            let prefix = if first { PROMPT } else { "  " };
            if index == cursor_line && (range.start..=range.end).contains(&cursor_col) {
                let before: String = chars[range.start..cursor_col].iter().collect();
                cursor = (rows.len(), lead + before.width());
            }
            let mut spans = vec![Span::raw(prefix)];
            match selection {
                Some((from, to)) => {
                    let from = from
                        .saturating_sub(line_offset)
                        .clamp(range.start, range.end);
                    let to = to.saturating_sub(line_offset).clamp(range.start, range.end);
                    spans.push(Span::raw(
                        chars[range.start..from].iter().collect::<String>(),
                    ));
                    spans.push(Span::styled(
                        chars[from..to].iter().collect::<String>(),
                        Style::new().add_modifier(Modifier::REVERSED),
                    ));
                    spans.push(Span::raw(chars[to..range.end].iter().collect::<String>()));
                }
                None => spans.extend(colored_ultrathink(
                    &chars[range.clone()].iter().collect::<String>(),
                )),
            }
            rows.push(Line::from(spans));
        }
    }
    if composer.is_empty()
        && app.suggestion().is_none()
        && let Some(first) = rows.first_mut()
    {
        let started = !app.conversation().is_empty();
        first.spans.push(Span::styled(
            words::welcome::placeholder(app.lang(), started),
            Style::new().fg(app.theme().dim),
        ));
    }
    if let (Some(text), Some(first)) = (app.suggestion(), rows.first_mut()) {
        first.spans.push(Span::styled(
            text.to_owned(),
            Style::new().add_modifier(Modifier::DIM),
        ));
    }
    (rows, cursor)
}

/// `text` in spans, the word `ultrathink` colored as Claude Code colors it in the input.
fn colored_ultrathink(text: &str) -> Vec<Span<'static>> {
    const WORD: &str = "ultrathink";
    let lower = text.to_ascii_lowercase();
    let is_word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
    let mut spans = Vec::new();
    let mut from = 0;
    for (at, _) in lower.match_indices(WORD) {
        let end = at + WORD.len();
        if at < from
            || is_word(text[..at].chars().next_back())
            || is_word(text[end..].chars().next())
        {
            continue;
        }
        spans.push(Span::raw(text[from..at].to_owned()));
        spans.push(Span::styled(
            text[at..end].to_owned(),
            Style::new().fg(Color::Magenta),
        ));
        from = end;
    }
    spans.push(Span::raw(text[from..].to_owned()));
    spans
}

/// The rows of the permission question in front, at most `height`, and where the cursor is when
/// the user types what to do instead. The title and the choices always show: a plan gets the rows
/// left between them, and scrolls.
fn dialog_rows(
    app: &App,
    width: usize,
    height: usize,
) -> (Vec<Line<'static>>, Option<(usize, usize)>) {
    let dialog = app.dialog();
    let theme = app.theme();
    if let Some(form) = dialog.form() {
        return form_rows(app, form, width, height);
    }
    let Some(question) = dialog.question() else {
        return (Vec::new(), None);
    };
    let lang = app.lang();
    let (place, total) = dialog.position();
    let topic = &question.topic;
    let mut title = match topic {
        Topic::Call { .. } => question.tool.clone(),
        Topic::EnterPlan => words::permission::enter_plan_title(lang).to_owned(),
        Topic::ExitPlan { .. } => words::permission::exit_plan_title(lang).to_owned(),
        Topic::Delegation { .. } => words::permission::delegate_title(lang).to_owned(),
        Topic::Inquiry(_) => question.tool.clone(),
    };
    if total > 1 {
        title.push_str(&format!(
            " · {}",
            words::permission::place(lang, place, total)
        ));
    }
    let bold = Style::new().add_modifier(Modifier::BOLD);
    let full = width.max(1);
    let inner = width.saturating_sub(2).max(1);
    let line = |text: &str| wrap::truncate(&format!("  {text}"), full);
    // What cannot be taken back is framed in red (decision « Mise en page du TUI »).
    let caution = match topic {
        Topic::Call { caution, .. } => caution.as_ref(),
        _ => None,
    };
    let irreversible = caution.is_some_and(|caution| caution.irreversible);
    let title = Line::from(Span::styled(
        wrap::truncate(&clean(&title), full),
        bold.fg(if irreversible {
            theme.error
        } else {
            theme.warn
        }),
    ));
    // What follows the body: the choices, then what to type or the keys.
    let mut tail = Vec::new();
    for (at, choice) in dialog.choices().into_iter().enumerate() {
        let label = match choice {
            Choice::Call(CallChoice::Yes) => words::permission::yes(lang).to_owned(),
            Choice::Call(CallChoice::Always) => always_label(
                lang,
                dialog.rule().unwrap_or_default(),
                dialog.scope(),
                &app.header().cwd,
            ),
            Choice::Call(CallChoice::No) => words::permission::no(lang).to_owned(),
            Choice::EnterPlan(EnterChoice::Enter) => words::permission::enter_plan(lang).to_owned(),
            Choice::EnterPlan(EnterChoice::Decline) => {
                words::permission::decline_plan(lang).to_owned()
            }
            Choice::ExitPlan(PlanChoice::AcceptEdits) => {
                words::permission::accept_edits(lang).to_owned()
            }
            Choice::ExitPlan(PlanChoice::Manual) => words::permission::manual(lang).to_owned(),
            Choice::ExitPlan(PlanChoice::KeepPlanning) => {
                words::permission::keep_planning(lang).to_owned()
            }
            Choice::Delegate(DelegateChoice::HandOff) => {
                words::permission::hand_off(lang).to_owned()
            }
            Choice::Delegate(DelegateChoice::Here) => words::permission::here(lang).to_owned(),
        };
        let (mark, style) = match at == dialog.selected() {
            true => ("❯", Style::new().fg(theme.accent)),
            false => (" ", Style::new()),
        };
        tail.push(Line::from(Span::styled(
            wrap::truncate(&format!("{mark} {}. {label}", at + 1), full),
            style,
        )));
    }
    let mut cursor = None;
    if let Some(draft) = dialog.draft() {
        let lead = format!("  {}", words::permission::rule(lang));
        let typed = wrap::truncate(draft, width.saturating_sub(lead.width() + 1).max(1));
        cursor = Some((tail.len(), lead.width() + typed.width()));
        tail.push(Line::from(format!("{lead}{typed}")));
        tail.push(dim(
            line(words::permission::scope(lang, dialog.scope())),
            theme,
        ));
        tail.push(dim(line(words::permission::rule_keys(lang)), theme));
    } else if let Some(instruction) = dialog.instruction() {
        let plan = matches!(topic, Topic::ExitPlan { .. });
        let lead = format!("  {}", words::permission::instruction(lang, plan));
        let typed = wrap::truncate(instruction, width.saturating_sub(lead.width() + 1).max(1));
        cursor = Some((tail.len(), lead.width() + typed.width()));
        tail.push(Line::from(format!("{lead}{typed}")));
        tail.push(dim(line(words::permission::instruction_keys(lang)), theme));
    } else if matches!(topic, Topic::ExitPlan { .. }) {
        tail.push(dim(line(words::permission::plan_keys(lang)), theme));
    } else {
        let rule = dialog.choices().contains(&Choice::Call(CallChoice::Always));
        let keys = words::permission::call_keys(lang, rule, app.proposal().is_some());
        tail.push(dim(line(&keys), theme));
    }
    let mut body = Vec::new();
    match topic {
        Topic::Call {
            summary, reason, ..
        } => {
            // What cannot be taken back shows in red, with Claude Code's note.
            let style = match irreversible {
                true => Style::new().fg(theme.error),
                false => Style::new(),
            };
            body.extend(
                wrap::words(&clean(summary), inner)
                    .into_iter()
                    .take(3)
                    .map(|text| Line::styled(format!("  {text}"), style)),
            );
            match caution {
                Some(caution) if caution.irreversible => body.push(Line::styled(
                    line(&format!(
                        "▲ {}",
                        words::permission::irreversible(lang, &caution.note)
                    )),
                    style.add_modifier(Modifier::BOLD),
                )),
                Some(caution) => body.push(Line::styled(
                    line(&caution.note),
                    Style::new().fg(theme.warn),
                )),
                None => {}
            }
            // An edit tells how many lines it changes, in the colours of a diff.
            if let Some((_, Some(diff))) = app.proposal() {
                body.push(Line::from(vec![
                    Span::raw("  "),
                    Span::styled(format!("+{}", diff.added()), Style::new().fg(theme.ok)),
                    Span::raw(" "),
                    Span::styled(format!("−{}", diff.removed()), Style::new().fg(theme.error)),
                ]));
            }
            body.push(dim(line(&clean(reason)), theme));
        }
        Topic::EnterPlan => {
            body.extend(words::permission::enter_plan_body(lang).map(|text| dim(line(text), theme)))
        }
        Topic::ExitPlan { plan, file } => {
            let lead = dim(line(words::permission::exit_plan_lead(lang)), theme);
            // The rows the plan has: what the title, the two lines around it and the tail leave.
            let room = height.saturating_sub(tail.len() + 4).max(1);
            body.push(Line::from(line(words::permission::here_is_the_plan(lang))));
            body.extend(plan_rows(
                lang,
                plan.as_deref(),
                file.as_deref(),
                inner,
                room,
                dialog.scroll(),
            ));
            body.push(lead);
        }
        Topic::Delegation { title, reason, .. } => {
            body.extend(
                wrap::words(&clean(title), inner)
                    .into_iter()
                    .take(2)
                    .map(|text| Line::styled(format!("  {text}"), bold)),
            );
            body.extend(
                wrap::words(&clean(reason), inner)
                    .into_iter()
                    .take(3)
                    .map(|text| Line::from(format!("  {text}"))),
            );
            body.push(dim(line(words::permission::delegate_body(lang)), theme));
        }
        // Shown by `inquiry_rows`.
        Topic::Inquiry(_) => {}
    }
    let mut rows = vec![title];
    let tabs = dialog.tabs();
    if tabs.iter().any(|(agent, _)| agent.is_some()) {
        if tabs.len() > 1 {
            rows.push(call_tabs(&tabs, full, theme, lang));
        }
        rows.push(origin_line(app, question.agent.as_deref(), full));
    }
    rows.extend(body);
    let offset = rows.len();
    rows.extend(tail);
    (rows, cursor.map(|(row, col)| (row + offset, col)))
}

/// At most `room` rows of the plan, wrapped to `width`, from row `scroll`. When the plan has
/// more, the last row says how many and where the plan file is.
fn plan_rows(
    lang: Lang,
    plan: Option<&str>,
    file: Option<&str>,
    width: usize,
    room: usize,
    scroll: usize,
) -> Vec<Line<'static>> {
    let Some(plan) = plan else {
        return vec![Line::from(format!(
            "  {}",
            words::permission::no_plan(lang)
        ))];
    };
    let wrapped = plan
        .lines()
        .map(clean)
        .flat_map(|line| match line.is_empty() {
            true => vec![String::new()],
            false => wrap::words(&line, width),
        })
        .collect::<Vec<_>>();
    let mut shown = match wrapped.len() > room {
        // Keep a row to say what is not shown.
        true => {
            let window = room.saturating_sub(1).max(1);
            let start = scroll.min(wrapped.len().saturating_sub(window));
            let rest = wrapped.len() - start - window.min(wrapped.len() - start);
            let mut shown = wrapped[start..start + window.min(wrapped.len() - start)].to_vec();
            if rest > 0 || start > 0 {
                let place =
                    file.map_or_else(|| words::permission::the_plan_file(lang).to_owned(), clean);
                shown.push(words::permission::plan_rest(lang, start, rest, &place));
            }
            shown
        }
        false => wrapped,
    };
    shown.truncate(room.max(1));
    shown
        .into_iter()
        .map(|text| Line::from(format!("  {text}")))
        .collect()
}

/// Under this many columns, the preview of an option goes under the list rather than beside it.
const PREVIEW_BESIDE: usize = 120;

/// The rows of the form of the agents' questions, at most about `height`, and where the cursor
/// is: the bar of tabs, who asks and while doing what, then the question shown or the review.
fn form_rows(
    app: &App,
    form: &Form,
    width: usize,
    height: usize,
) -> (Vec<Line<'static>>, Option<(usize, usize)>) {
    let theme = app.theme();
    let lang = app.lang();
    let full = width.max(1);
    let dim_style = Style::new().fg(theme.dim);
    let mut rows = vec![
        tab_bar(form, full, theme, lang),
        origin_line(app, form.asker(), full),
    ];
    let question = match form.page() {
        Some(Page::Question(question)) => question,
        Some(Page::Review) => {
            rows.extend(review_rows(form, full, theme, lang));
            return (rows, None);
        }
        None => return (rows, None),
    };
    // A question of a whole page keeps a quarter of the height: the choices and the keys stay shown.
    let mut asked = wrap::words(&clean(&question.question), full);
    let most = (height / 4).max(2);
    if asked.len() > most {
        asked.truncate(most);
        if let Some(last) = asked.last_mut() {
            *last = wrap::truncate(&format!("{last}…"), full);
        }
    }
    rows.extend(
        asked
            .into_iter()
            .map(|text| Line::styled(text, Style::new().bold())),
    );
    let recommended = inquiry::recommended(question);
    if recommended.is_some() {
        rows.push(Line::styled(
            wrap::truncate(words::question::applied_alone(lang), full),
            dim_style,
        ));
    }
    rows.push(Line::default());
    let previews = question
        .options
        .iter()
        .any(|option| option.preview.is_some());
    let beside = previews && width >= PREVIEW_BESIDE;
    let column = match beside {
        true => (width * 2 / 5).max(1),
        false => full,
    };
    // The list, the field and the note: the left column when the preview stands beside.
    let mut list = Vec::new();
    for (at, option) in question.options.iter().enumerate() {
        let selected = at == form.selected();
        let mark = match selected {
            true => Span::styled("❯ ", Style::new().fg(theme.accent)),
            false => Span::raw("  "),
        };
        let check = match (question.multi_select, form.is_checked(at)) {
            (false, _) => "",
            (true, true) => "[x] ",
            (true, false) => "[ ] ",
        };
        let label = format!("{check}{}. {}", at + 1, clean(inquiry::bare_label(option)));
        let rec = recommended.is_some_and(|recommended| std::ptr::eq(recommended, option));
        let tail = match rec {
            true => format!("  {}", words::question::recommended(lang)),
            false => String::new(),
        };
        let room = column.saturating_sub(2 + tail.width()).max(1);
        let label_style = match selected {
            true => Style::new().fg(theme.accent),
            false => Style::new(),
        };
        let mut spans = vec![
            mark,
            Span::styled(wrap::truncate(&label, room), label_style),
        ];
        if rec {
            spans.push(Span::styled(tail, Style::new().fg(theme.ok)));
        }
        list.push(Line::from(spans));
        if !option.description.trim().is_empty() {
            list.push(Line::styled(
                wrap::truncate(&format!("     {}", clean(&option.description)), column),
                dim_style,
            ));
        }
        if selected && let Some(note) = form.note() {
            list.push(Line::from(vec![
                Span::styled("     ✎ ", Style::new().fg(theme.accent)),
                Span::raw(wrap::truncate(
                    &clean(note),
                    column.saturating_sub(7).max(1),
                )),
            ]));
        }
    }
    if question.multi_select {
        let at = question.options.len();
        let selected = at == form.selected();
        let mark = if selected { "❯ " } else { "  " };
        let style = match selected {
            true => Style::new().fg(theme.accent),
            false => Style::new(),
        };
        let label = words::question::next(lang, !form.has_tabs());
        list.push(Line::styled(format!("{mark}{}. {label}", at + 1), style));
    }
    let typed = form.typed();
    let lead = "  › ";
    let field = match typed.is_empty() {
        true => Line::from(vec![
            Span::raw(lead),
            Span::styled(words::question::type_something(lang), dim_style),
        ]),
        false => Line::from(format!(
            "{lead}{}",
            wrap::truncate(
                &clean(typed),
                column.saturating_sub(lead.width() + 1).max(1)
            )
        )),
    };
    let field_row = list.len();
    let field_col = lead.width() + wrap::truncate(&clean(typed), column).width();
    list.push(field);
    let chat = Form::chat_choice(question);
    let chat_selected = chat == form.selected();
    let chat_style = match chat_selected {
        true => Style::new().fg(theme.accent),
        false => Style::new(),
    };
    list.push(Line::styled(
        format!(
            "{}{}. {}",
            if chat_selected { "❯ " } else { "  " },
            chat + 1,
            words::question::chat(lang)
        ),
        chat_style,
    ));
    // Where the cursor is in the list: in the note while it is written, else in the field.
    let note_row = list.iter().position(|line| {
        line.spans
            .first()
            .is_some_and(|span| span.content.as_ref() == "     ✎ ")
    });
    let cursor = match (form.noting(), note_row) {
        (true, Some(row)) => (row, list[row].width()),
        _ => (field_row, field_col),
    };
    let preview = question
        .options
        .get(form.selected())
        .and_then(|option| option.preview.as_deref())
        .unwrap_or_default();
    let keys = dim(
        words::question::form_keys(lang, form.has_tabs(), form.noting(), form.recommendations()),
        theme,
    );
    let offset = rows.len();
    if beside {
        let right = width.saturating_sub(column + 3).max(1);
        let preview_rows = preview
            .lines()
            .map(|line| wrap::truncate(&clean(line), right))
            .collect::<Vec<_>>();
        let room = height.saturating_sub(offset + 2).max(list.len());
        let count = list.len().max(preview_rows.len().min(room));
        let mut preview_rows = preview_rows.into_iter();
        for at in 0..count {
            let mut line = list.get(at).cloned().unwrap_or_default();
            let pad = column.saturating_sub(line.width()) + 3;
            line.spans.push(Span::raw(" ".repeat(pad)));
            if let Some(text) = preview_rows.next() {
                line.spans.push(Span::raw(text));
            }
            rows.push(line);
        }
    } else {
        rows.extend(list);
        if previews {
            rows.push(Line::styled(
                format!("  {}", "─".repeat(full.min(40))),
                dim_style,
            ));
            let room = height.saturating_sub(rows.len() + 2).max(1);
            rows.extend(preview.lines().take(room).map(|line| {
                Line::raw(format!(
                    "  {}",
                    wrap::truncate(&clean(line), full.saturating_sub(2).max(1))
                ))
            }));
        }
    }
    rows.push(Line::default());
    rows.push(keys);
    (rows, Some((cursor.0 + offset, cursor.1)))
}

/// `←  tests: Bash   lint: Edit  →`: the calls waiting, each prefixed by its agent, the one in
/// front in the tint of the selection.
fn call_tabs(
    tabs: &[(Option<&str>, &str)],
    width: usize,
    theme: Theme,
    lang: Lang,
) -> Line<'static> {
    let dim_style = Style::new().fg(theme.dim);
    let mut spans = vec![Span::styled("←  ", dim_style)];
    for (at, (agent, tool)) in tabs.iter().enumerate() {
        let agent = agent.map_or_else(|| narration::main_agent(lang).to_owned(), clean);
        let text = format!(" {agent}: {} ", clean(tool));
        spans.push(match at {
            0 => Span::styled(text, Style::new().bg(theme.selection).bold()),
            _ => Span::raw(text),
        });
        spans.push(Span::raw(" "));
    }
    spans.push(Span::styled(" →", dim_style));
    let line = Line::from(spans);
    match line.width() > width {
        true => Line::raw(wrap::truncate(
            &line
                .spans
                .iter()
                .map(|span| span.content.as_ref())
                .collect::<String>(),
            width,
        )),
        false => line,
    }
}

/// `←  ☒ Library   ☐ Targets   ✔ Submit  →`, the tab shown in the tint of the selection; a lone
/// question has its header alone.
fn tab_bar(form: &Form, width: usize, theme: Theme, lang: Lang) -> Line<'static> {
    let current = Style::new().bg(theme.selection).bold();
    let dim_style = Style::new().fg(theme.dim);
    let mut spans = Vec::new();
    let total = form.tabs().count();
    if words::question::many(total) {
        // Many questions: a bar of blocks and « 3 of 16 » instead of a row of tabs.
        let at = match form.on_review() {
            true => total,
            false => form
                .tabs()
                .position(|tab| tab.current)
                .map_or(0, |at| at + 1),
        };
        const BAR: usize = 16;
        let filled = (at * BAR).div_ceil(total).min(BAR);
        return Line::from(vec![
            Span::styled("█".repeat(filled), Style::new().fg(theme.accent)),
            Span::styled("░".repeat(BAR - filled), dim_style),
            Span::raw(format!("  {}", words::question::progress(lang, at, total))),
        ]);
    }
    if form.has_tabs() {
        spans.push(Span::styled("←  ", dim_style));
    }
    for tab in form.tabs() {
        let box_ = if tab.answered { "☒" } else { "☐" };
        let agent = tab
            .agent
            .map(|agent| match agent.is_empty() {
                true => format!("{}: ", narration::main_agent(lang)),
                false => format!("{}: ", clean(agent)),
            })
            .unwrap_or_default();
        let text = format!(" {box_} {agent}{} ", clean(tab.header));
        spans.push(match tab.current {
            true => Span::styled(text, current),
            false => Span::raw(text),
        });
        spans.push(Span::raw(" "));
    }
    if form.has_tabs() {
        let text = format!(" ✔ {} ", words::question::submit(lang));
        spans.push(match form.on_review() {
            true => Span::styled(text, current),
            false => Span::styled(text, dim_style),
        });
        spans.push(Span::styled("  →", dim_style));
    }
    let line = Line::from(spans);
    match line.width() > width {
        // Too many tabs for the row: the text alone, cut.
        true => Line::raw(wrap::truncate(
            &line
                .spans
                .iter()
                .map(|span| span.content.as_ref())
                .collect::<String>(),
            width,
        )),
        false => line,
    }
}

/// Who asks and while doing what, in grey: `Asked by ● tests (subagent) · while adding the zone
/// cases · ctrl+o context`. The task comes from the team, the session's from its plan.
fn origin_line(app: &App, asker: Option<&str>, width: usize) -> Line<'static> {
    let theme = app.theme();
    let lang = app.lang();
    let conversation = app.conversation();
    let dim_style = Style::new().fg(theme.dim);
    let mut spans = vec![Span::styled(
        format!("{} ", words::question::asked_by(lang)),
        dim_style,
    )];
    let task = match asker {
        Some(agent) => {
            spans.push(Span::styled("● ", Style::new().fg(theme.working)));
            spans.push(Span::styled(clean(agent), Style::new().bold()));
            spans.push(Span::styled(
                format!(" {}", words::question::subagent(lang)),
                dim_style,
            ));
            conversation
                .team()
                .find(|(kind, _)| *kind == agent)
                .map(|(_, task)| task.to_owned())
        }
        None => {
            spans.push(Span::styled(words::question::the_session(lang), dim_style));
            conversation
                .plan()
                .and_then(|plan| plan.current())
                .map(str::to_owned)
        }
    };
    let mut tail = String::new();
    if let Some(task) = task {
        tail.push_str(&format!(
            " · {}",
            words::question::while_doing(lang, &clean(&task))
        ));
    }
    tail.push_str(&format!(" · {}", words::question::context_key(lang)));
    let used: usize = spans.iter().map(|span| span.content.width()).sum();
    spans.push(Span::styled(
        wrap::truncate(&tail, width.saturating_sub(used).max(1)),
        dim_style,
    ));
    Line::from(spans)
}

/// The review before the answers go: each question with its answer and its note, then send or
/// cancel.
fn review_rows(form: &Form, width: usize, theme: Theme, lang: Lang) -> Vec<Line<'static>> {
    let dim_style = Style::new().fg(theme.dim);
    let mut rows = vec![Line::styled(
        words::question::review(lang),
        Style::new().bold(),
    )];
    for reviewed in form.review() {
        rows.push(Line::raw(wrap::truncate(
            &format!("● {}", clean(reviewed.question)),
            width,
        )));
        let answer = match reviewed.answer {
            Some(tmrw_core::Reply::Picked(labels)) => Line::raw(wrap::truncate(
                &format!("  → {}", clean(&labels.join(", "))),
                width,
            )),
            Some(tmrw_core::Reply::Wrote(text)) => {
                Line::raw(wrap::truncate(&format!("  → {}", clean(text)), width))
            }
            None => Line::styled(
                format!("  → {}", words::question::not_answered(lang)),
                dim_style,
            ),
        };
        rows.push(answer);
        if let Some(note) = reviewed.note {
            rows.push(Line::from(vec![
                Span::styled("    ✎ ", Style::new().fg(theme.accent)),
                Span::raw(wrap::truncate(&clean(note), width.saturating_sub(6).max(1))),
            ]));
        }
    }
    rows.push(Line::default());
    if !form.complete() {
        rows.push(Line::styled(
            format!("⚠ {}", words::question::not_all(lang)),
            Style::new().fg(theme.warn),
        ));
    }
    rows.push(Line::raw(words::question::ready(lang)));
    for (at, label) in [
        words::question::submit_answers(lang),
        words::question::cancel(lang),
    ]
    .into_iter()
    .enumerate()
    {
        rows.push(match at == form.selected() {
            true => Line::styled(
                format!("❯ {}. {label}", at + 1),
                Style::new().fg(theme.accent),
            ),
            false => Line::raw(format!("  {}. {label}", at + 1)),
        });
    }
    rows.push(Line::default());
    rows.push(dim(words::question::review_keys(lang), theme));
    rows
}

fn draw_input(
    frame: &mut Frame,
    area: Rect,
    rows: Vec<Line<'static>>,
    cursor: Option<(usize, usize)>,
    theme: Theme,
    flat: bool,
) -> (Rect, usize) {
    let edges = if flat {
        Borders::NONE
    } else {
        Borders::TOP | Borders::BOTTOM
    };
    let visible = area.height.saturating_sub(if flat { 0 } else { 2 }) as usize;
    // Keep the cursor row on screen when the input is taller than its box; without a cursor, the
    // end of the rows.
    let anchor = cursor.map_or(rows.len().saturating_sub(1), |(row, _)| row);
    let first = (anchor + 1).saturating_sub(visible.max(1));
    let shown: Vec<Line> = rows.into_iter().skip(first).collect();
    let block = Block::new()
        .borders(edges)
        .border_style(Style::new().fg(theme.dim));
    let inner = block.inner(area);
    frame.render_widget(Paragraph::new(shown).block(block), area);
    if let Some((row, col)) = cursor {
        frame.set_cursor_position(Position::new(
            inner.x + (col as u16).min(inner.width.saturating_sub(1)),
            inner.y + (row - first) as u16,
        ));
    }
    (inner, first)
}

/// The background tasks in the pile: one line each with what it does, how long it ran and, for
/// an agent, its last tool; the outcome of those that ended a few seconds ago, before they fold
/// into the story.
fn task_rows(app: &App, width: usize) -> Vec<Line<'static>> {
    app.tasks()
        .in_pile()
        .map(|task| task_line(&app.theme(), task, width, false))
        .collect()
}

/// `820 tok`, `12.4k tok`.
fn tokens_short(tokens: u64) -> String {
    match tokens {
        0..1000 => format!("{tokens} tok"),
        _ => format!("{:.1}k tok", tokens as f64 / 1000.0),
    }
}

/// The live line of a task: at work in the colour of work, stuck (quiet for a minute) in the
/// colour of warnings, stopped or failed in the colour of errors.
fn task_line(
    theme: &Theme,
    task: &crate::tasks::Task,
    width: usize,
    selected: bool,
) -> Line<'static> {
    use crate::tasks::Health;
    let dim = Style::new().fg(theme.dim);
    let (mark, color) = match task.health() {
        Health::Working => ("◷", theme.working),
        Health::Stuck => ("◷", theme.warn),
        Health::Down => ("✗", theme.error),
        Health::Done => ("✓", theme.dim),
    };
    let mut tail = format!(" · {}", narration::short(task.ran()));
    if task.tokens > 0 {
        tail.push_str(&format!(" · {}", tokens_short(task.tokens)));
    }
    if let Some(tool) = task.last_tool() {
        tail.push_str(&format!(" · {tool}"));
    }
    let room = width.saturating_sub(tail.width() + 2).max(1);
    // The assignment tells the agents apart; what the agent does now follows it.
    let line = match task.doing() == task.label || task.label.is_empty() {
        true => format!("{} {}", task.name, task.doing()),
        false => format!("{} {} · {}", task.name, task.label, task.doing()),
    };
    let text = wrap::truncate(&clean(&line), room);
    let text = match selected {
        true => Span::styled(
            format!(" {text}"),
            Style::new().add_modifier(Modifier::REVERSED),
        ),
        false => Span::raw(format!(" {text}")),
    };
    Line::from(vec![
        Span::styled(mark, Style::new().fg(color)),
        text,
        Span::styled(tail, dim),
    ])
}

/// The images that go with the prompt, each with what it costs:
/// `[Image #1] ~410 tokens  [Image #2] ~1.6k tokens`. The selected one is
/// reversed and the keys of the selection follow.
fn image_row(app: &App, width: usize) -> Option<Line<'static>> {
    let theme = app.theme();
    let dim = Style::new().fg(theme.dim);
    let text = app.composer().text();
    let attachments = app.attachments();
    let selected = attachments.selected().map(crate::images::Image::chip);
    let mut spans = Vec::new();
    for image in attachments.shown(&text) {
        let chip = image.chip();
        let style = match selected.as_deref() == Some(chip.as_str()) {
            true => Style::new().add_modifier(Modifier::REVERSED),
            false => Style::new(),
        };
        if !spans.is_empty() {
            spans.push(Span::raw("  "));
        }
        spans.push(Span::styled(chip, style));
        spans.push(Span::styled(
            format!(" {}", crate::images::tokens_label(image.tokens())),
            dim,
        ));
    }
    if spans.is_empty() {
        return None;
    }
    if selected.is_some() {
        spans.push(Span::styled(
            "  ←→ · tab to preview · del to remove · esc to cancel",
            dim,
        ));
    }
    let mut line = Line::from(spans);
    if spans_width(&line.spans) > width {
        line = Line::from(wrap::truncate(&line.to_string(), width.max(1)));
    }
    Some(line)
}

/// Over this many rows the pile over the input is stacked; under it, it takes one line.
const STACKED: u16 = 40;
/// Below this many cells for the tip of the day itself, the whole line is cut instead.
const TIP_ROOM: usize = 12;
/// The most subagents listed one a line; over it, one line counts them.
const TEAM_ROWS: usize = 4;

/// What stands over the input: the queued prompts, the plan, the team of subagents and the wait,
/// one line each on a tall terminal, else one line for them all.
fn stack_rows(app: &App, width: usize, tall: bool) -> Vec<Line<'static>> {
    let theme = app.theme();
    let lang = app.lang();
    let conversation = app.conversation();
    let waits = app.is_running() && !app.dialog().is_open();
    let team = if app.is_running() {
        conversation.team().count()
    } else {
        0
    };
    let dialog = app.dialog();
    let asker = dialog
        .asker()
        .or_else(|| dialog.announced().and_then(Form::asker))
        .or_else(|| {
            dialog
                .waiting()
                .find_map(|question| question.agent.as_deref())
        });
    let dim = Style::new().fg(theme.dim);
    // What waits for the user stays detailed, on a short terminal too.
    let mut rows: Vec<Line<'static>> = app
        .offers_service()
        .then_some(())
        .filter(|()| !app.is_running())
        .map(|()| {
            Line::styled(
                wrap::truncate(words::footer::service_offer(lang), width.max(1)),
                dim,
            )
        })
        .into_iter()
        .collect();
    rows.extend(app.project_offer().map(|offer| {
        Line::styled(
            wrap::truncate(
                &words::footer::project_offer(lang, offer.shown()),
                width.max(1),
            ),
            dim,
        )
    }));
    rows.extend(app.tip_of_day().map(|tip| {
        // The tip gives way before « x + enter »: the key stays whole on a narrow terminal.
        let width = width.max(1);
        let room = width.saturating_sub(words::footer::tip_of_day(lang, "").width());
        let line = match room {
            0..TIP_ROOM => wrap::truncate(&words::footer::tip_of_day(lang, tip), width),
            room => words::footer::tip_of_day(lang, &wrap::truncate(tip, room)),
        };
        Line::styled(line, dim)
    }));
    rows.extend(
        dialog
            .announced()
            .map(|form| announce_rows(form, width, theme, lang))
            .unwrap_or_default(),
    );
    rows.extend(
        dialog
            .waiting()
            .map(|question| announce_call(question, width, theme, lang)),
    );
    if !tall {
        if !waits {
            return rows;
        }
        let mut extra = Vec::new();
        if team > 0 {
            extra.push(Span::raw("  "));
            extra.push(Span::styled("●", Style::new().fg(theme.working)));
            extra.push(Span::styled(
                format!(" {}", narration::agents(lang, team)),
                dim,
            ));
        }
        let background = app.tasks().running().count();
        if background > 0 {
            extra.push(Span::styled(format!("  ◷ {background} bg"), dim));
        }
        let used: usize = extra.iter().map(|span| span.content.width()).sum();
        let mut line = wait_line(app, width.saturating_sub(used));
        line.spans.extend(extra);
        rows.push(line);
        return rows;
    }
    if let Some(plan) = conversation.plan().filter(|_| app.is_running()) {
        rows.push(plan_line(plan, width, theme, lang));
    }
    rows.extend(task_rows(app, width));
    rows.extend(mission_line(app, width));
    if waits {
        rows.push(wait_line(app, width));
        if let Some(tip) = app
            .spinner()
            .tip(conversation.turn_count(), app.lang() == Lang::En)
        {
            let tip = match app.spinner().flat() {
                true => format!("Tip: {tip}"),
                false => format!("⎿ Tip: {tip}"),
            };
            rows.push(Line::styled(
                wrap::truncate(&tip, width.max(1)),
                Style::new().fg(theme.dim),
            ));
        }
    }
    if team > TEAM_ROWS {
        rows.push(Line::from(vec![
            Span::styled("●", Style::new().fg(theme.working)),
            Span::raw(format!(
                " {} · {}",
                narration::agents(lang, team),
                narration::at_work(lang)
            )),
        ]));
    } else if team > 0 {
        let name_width = conversation
            .team()
            .map(|(agent, _)| agent.width())
            .max()
            .unwrap_or(0);
        for (agent, task, ran) in conversation.team_calls() {
            let asks = asker == Some(agent);
            let state = match asks {
                true => narration::waits(lang).to_owned(),
                false => narration::short(ran),
            };
            let pad = " ".repeat(name_width - agent.width());
            let room = width.saturating_sub(name_width + state.width() + 6).max(1);
            let task = wrap::truncate(&clean(task), room);
            let gap = " ".repeat(room.saturating_sub(task.width()) + 2);
            let style = match asks {
                true => Style::new().bold(),
                false => Style::new(),
            };
            let tint = conversation.agent_color(agent);
            rows.push(Line::from(vec![
                Span::styled("●", Style::new().fg(tint.unwrap_or(theme.working))),
                Span::raw(" "),
                Span::styled(clean(agent), tint.map_or(style, |tint| style.fg(tint))),
                Span::styled(format!("{pad}  {task}{gap}"), style),
                Span::styled(state, if asks { style } else { dim }),
            ]));
        }
    }
    rows
}

/// A call of an agent that came while the user typed: `● tests asks to use Bash · enter to
/// answer`.
fn announce_call(question: &Question, width: usize, theme: Theme, lang: Lang) -> Line<'static> {
    let agent = question
        .agent
        .as_deref()
        .map_or_else(|| narration::main_agent(lang).to_owned(), clean);
    let asks = words::question::asks_to_use(lang, &agent, &clean(&question.tool));
    let hint = format!(" · {}", words::question::open_questions(lang));
    let room = width.saturating_sub(2).max(1);
    let asks = wrap::truncate(&asks, room);
    let hint = wrap::truncate(&hint, room.saturating_sub(asks.width()).max(1));
    Line::from(vec![
        Span::styled("● ", Style::new().fg(theme.working)),
        Span::styled(asks, Style::new().bold()),
        Span::styled(hint, Style::new().fg(theme.dim)),
    ])
}

/// The questions that came while the user typed, one line per agent that asks: `● tests asks 1
/// question · enter to answer`.
fn announce_rows(form: &Form, width: usize, theme: Theme, lang: Lang) -> Vec<Line<'static>> {
    form.askers()
        .into_iter()
        .map(|(agent, count)| {
            let agent = agent.map_or_else(|| narration::main_agent(lang).to_owned(), clean);
            let asks = words::question::asks(lang, &agent, count);
            let hint = format!(" · {}", words::question::open_questions(lang));
            let room = width.saturating_sub(2).max(1);
            let asks = wrap::truncate(&asks, room);
            let hint = wrap::truncate(&hint, room.saturating_sub(asks.width()).max(1));
            Line::from(vec![
                Span::styled("● ", Style::new().fg(theme.working)),
                Span::styled(asks, Style::new().bold()),
                Span::styled(hint, Style::new().fg(theme.dim)),
            ])
        })
        .collect()
}

/// `☐ Plan 2/4 · Fixing the half-hour offsets`.
fn plan_line(plan: &tmrw_core::Plan, width: usize, theme: Theme, lang: Lang) -> Line<'static> {
    let head = format!("☐ {} ", narration::plan(lang));
    let count = format!("{}/{}", plan.done(), plan.total());
    let mut spans = vec![
        Span::raw(head.clone()),
        Span::styled(count.clone(), Style::new().bold()),
    ];
    if let Some(current) = plan.current() {
        let room = width
            .saturating_sub(head.width() + count.width() + 3)
            .max(1);
        spans.push(Span::styled(" · ", Style::new().fg(theme.dim)));
        spans.push(Span::raw(wrap::truncate(&clean(current), room)));
    }
    Line::from(spans)
}

/// The fixed line of the pushed state, over the input and beside the side panel too:
/// `3 agents · 2/5 · ETA 25 min · 1 question attend`, what waits in bold. The gauge shows only
/// while the agent works, what waits only when something does: at rest, nothing.
fn progress_line(app: &App, width: usize) -> Option<Line<'static>> {
    let stop = app.pilot_stop();
    let progress = app.progress();
    if progress.is_none() && stop.is_none() {
        return None;
    }
    let french = app.lang() != Lang::En;
    let running = app.is_running();
    let mut parts = Vec::new();
    if running {
        let agents = app.conversation().team().count();
        if agents > 0 {
            parts.push(format!(
                "{agents} agent{}",
                if agents > 1 { "s" } else { "" }
            ));
        }
        if let Some(plan) = app.conversation().plan() {
            parts.push(format!("{}/{}", plan.done(), plan.total()));
        }
        if let Some(eta) = progress.and_then(tmrw_core::Progress::eta_secs) {
            parts.push(format!("ETA {} min", eta.div_ceil(60).max(1)));
        }
    }
    let dialog = app.dialog();
    let asks = dialog.is_open() || dialog.waiting().next().is_some();
    let waits = match (asks, progress.filter(|progress| progress.waiting() > 0)) {
        (true, None) if french => "1 question attend".to_owned(),
        (true, None) => "1 question waits".to_owned(),
        (true, Some(progress)) => progress.waits(french),
        (false, _) => String::new(),
    };
    // A stopped pilot waits for the person: its reason takes the place of what waits.
    let theme = app.theme();
    let (waits, waits_style) = match (stop, asks) {
        (Some(stop), _) => (stop, Style::new().fg(theme.warn).bold()),
        (None, _) => (waits, Style::new().bold()),
    };
    if parts.is_empty() && waits.is_empty() {
        return None;
    }
    let mut head = parts.join(" · ");
    if !head.is_empty() && !waits.is_empty() {
        head.push_str(" · ");
    }
    let room = width.saturating_sub(waits.width()).max(1);
    Some(Line::from(vec![
        Span::styled(wrap::truncate(&head, room), Style::new().fg(theme.dim)),
        Span::styled(waits, waits_style),
    ]))
}

/// A pushed state in the story: what was done, what runs, what comes next, empty rows left out.
/// The end of a turn says nothing: its recap already does.
fn progress_lines(
    progress: &tmrw_core::Progress,
    width: usize,
    theme: Theme,
    lang: Lang,
) -> Vec<Line<'static>> {
    if progress.trigger() == tmrw_core::ProgressTrigger::Turn {
        return Vec::new();
    }
    let french = lang != Lang::En;
    let words = |fr: &'static str, en: &'static str| if french { fr } else { en };
    let done = progress
        .done()
        .iter()
        .map(|item| match item.proof() {
            Some(proof) => format!("{} ({proof})", item.text()),
            None => format!("{} ({})", item.text(), narration::unverified(lang)),
        })
        .collect::<Vec<_>>();
    let unverified = progress.done().iter().any(tmrw_core::DoneItem::unverified);
    let rows = [
        (words("Fait :", "Done:"), done.join(" · ")),
        (
            words("En cours :", "Running:"),
            progress.doing().join(" · "),
        ),
        (
            words("Suivant :", "Next:"),
            progress.next().unwrap_or_default().to_owned(),
        ),
    ];
    let mut lines = Vec::new();
    for (row, (label, text)) in rows.into_iter().enumerate() {
        if text.is_empty() {
            continue;
        }
        let head = format!("⎿  {label} ");
        let room = width.saturating_sub(head.width()).max(1);
        // An element done without proof turns the line of what was done amber.
        let style = match row == 0 && unverified {
            true => Style::new().fg(theme.warn),
            false => Style::new(),
        };
        lines.push(Line::from(vec![
            Span::styled(head, Style::new().fg(theme.dim)),
            Span::styled(wrap::truncate(&clean(&text), room), style),
        ]));
    }
    lines
}

/// What the agent is doing while the turn runs: `◒ Running the tests · 1m 12s · esc to
/// interrupt`.
fn wait_line(app: &App, width: usize) -> Line<'static> {
    let theme = app.theme();
    let lang = app.lang();
    let spinner = app.spinner();
    let conversation = app.conversation();
    let turn = conversation.turn_count();
    let pulse = conversation.pulse();
    let known = conversation.doing();
    // A verb for the whole wait, another at each step; what a tool does stays on its line.
    let verb = match known {
        Doing::Compacting => None,
        _ if app.dialog().is_open() => None,
        _ => spinner.verb(turn, pulse.step(), lang == Lang::En),
    };
    let doing = match verb {
        _ if app.hook_status().is_some() => app.hook_status().unwrap_or_default(),
        Some(verb) => format!("{verb}…"),
        None => narration::doing(lang, known, app.dialog().is_open()),
    };
    let mut parts = pulse.tally(
        lang,
        app.elapsed().unwrap_or_default(),
        std::time::Instant::now(),
    );
    // How to interrupt, the first turn only.
    if turn <= 1 {
        parts.push(words::footer::interrupt(lang).to_owned());
    }
    let tail = match parts.is_empty() {
        true => String::new(),
        false => format!(" ({})", parts.join(" · ")),
    };
    let room = width.saturating_sub(tail.width() + 2).max(1);
    Line::from(vec![
        Span::styled(spinner.sign(app.frame()), Style::new().fg(theme.working)),
        Span::raw(format!(" {}", wrap::truncate(&clean(&doing), room))),
        Span::styled(tail, Style::new().fg(theme.dim)),
    ])
}

/// The footer, one sober line: at the left a dot and what is happening, how careful the session
/// is and what the account leaves; at the right the alerts that change a decision, what the
/// user's status line printed, then the two keys that matter (one on a narrow terminal). The
/// model, the tokens and the cost are in `/status`.
fn status_line(app: &App, width: usize) -> Line<'static> {
    let theme = app.theme();
    let lang = app.lang();
    let dim = Style::new().fg(theme.dim);
    let alerts = alerts(app);
    let keys = if app.dialog().is_open() || app.shows_transcript() {
        String::new()
    } else {
        words::footer::keys(lang, width < NARROW).to_owned()
    };
    let right_width = spans_width(&alerts)
        + keys.width()
        + if alerts.is_empty() || keys.is_empty() {
            0
        } else {
            3
        };
    let budget = width.saturating_sub(right_width + 1);

    let mut left: Vec<Span<'static>> = Vec::new();
    if let Some(indicator) = app.vim_indicator() {
        left.push(Span::styled(indicator, Style::new().bold()));
        left.push(Span::raw(" "));
    }
    // The state, in words, behind a dot: filled while it moves or waits.
    let waits = !app.waiting().is_empty() || app.parked().count() > 0 || app.dialog().is_open();
    let (dot, state, color) = if waits {
        (
            "●",
            words::footer::waiting_for_you(lang).to_owned(),
            theme.warn,
        )
    } else if app.is_running() {
        let minutes = app.elapsed().map_or(0, |elapsed| elapsed.as_secs() / 60);
        ("●", words::footer::working(lang, minutes), theme.working)
    } else {
        ("○", words::footer::ready(lang).to_owned(), theme.dim)
    };
    left.push(Span::styled(format!("{dot} "), Style::new().fg(color)));
    left.push(Span::raw(state));
    // `/goal active` or `/goal paused`, as in Claude Code.
    if let Some(goal) = app.goal() {
        let label = match goal.paused {
            Some(_) => "/goal paused",
            None => "/goal active",
        };
        left.push(Span::styled(" · ", dim));
        left.push(Span::styled(label, Style::new().fg(theme.working)));
    }
    let hint = match app.hint() {
        Some(Hint::QuitArmed) => Some(words::footer::quit_armed(lang)),
        Some(Hint::LeaveWithWork) => Some(words::footer::leave_with_work(lang)),
        Some(Hint::TurnRunning) => Some(words::footer::turn_running(lang)),
        Some(Hint::FilesBusy) => Some(words::footer::files_busy(lang)),
        Some(Hint::ShellRunning) => Some(words::footer::shell_running(lang)),
        Some(Hint::Preparing) => Some(words::footer::preparing(lang)),
        Some(Hint::TurnUnchanged) => Some(words::review::turn_unchanged(lang)),
        Some(Hint::Copied) => Some(words::footer::copied(lang)),
        Some(Hint::Stashed) => Some(words::keys::stashed(lang)),
        None => None,
    };
    let skipped = app
        .auto_skipped()
        .map(|why| crate::mode::unavailable(why, lang));
    let hint = hint.or(skipped.as_deref());
    let room = budget.saturating_sub(spans_width(&left) + 3).max(1);
    // The news of the moment takes the place of the profile and of the quota.
    let news: Option<(String, Style)> = if let Some(keys) = app.keymap().pending() {
        Some((
            words::keys::pending(lang, &keys),
            Style::new().fg(theme.warn),
        ))
    } else if let Some(hint) = hint {
        Some((hint.to_owned(), Style::new().fg(theme.warn)))
    } else if app.shows_transcript() {
        Some((words::footer::transcript_keys(lang).to_owned(), dim))
    } else if app.is_running() {
        // The dialog says its own keys; while the agent works, how to take back the prompts that
        // wait, once some do.
        (!app.dialog().is_open() && !app.queued().is_empty())
            .then(|| (words::footer::queued_keys(lang).to_owned(), dim))
    } else if let Some(keys) = app.interruption_keys() {
        Some((keys.to_owned(), dim))
    } else if app.resume_armed() {
        Some((words::welcome::resume_keys(lang).to_owned(), dim))
    } else {
        app.status().map(|status| (clean(status), dim))
    };
    if let Some((text, style)) = news {
        left.push(Span::styled(" · ", dim));
        left.push(Span::styled(wrap::truncate(&text, room), style));
    } else {
        let profile = words::footer::Profile::of(app.level(), &app.header().permission_mode);
        let mut facts = vec![(profile.label(lang).to_owned(), dim)];
        if let Some(left_percent) = quota_left(app) {
            let style = match left_percent < QUOTA_LOW {
                true => Style::new().fg(theme.warn),
                false => dim,
            };
            facts.push((words::footer::quota_left(lang, left_percent), style));
        }
        if let Some(secs) = work_left(app) {
            facts.push((words::footer::work_left(lang, secs), dim));
        }
        for (text, style) in facts {
            if spans_width(&left) + 3 + text.width() > budget {
                break;
            }
            left.push(Span::styled(" · ", dim));
            left.push(Span::styled(text, style));
        }
    }
    let used = spans_width(&left);
    let mut right = alerts;
    if !keys.is_empty() {
        if !right.is_empty() {
            right.push(Span::styled(" · ", dim));
        }
        right.push(Span::styled(keys, dim));
    }
    // What the user's status line printed, last, in what the rest leaves, after the spaces of its
    // `padding`.
    if let Some(text) = app.status_text() {
        let lead = if right.is_empty() { "" } else { " · " };
        let room = width.saturating_sub(used + right_width + lead.width() + 1);
        let padding = app.status_padding().min(room.saturating_sub(1));
        if room > padding {
            if !lead.is_empty() {
                right.push(Span::styled(lead, dim));
            }
            right.push(Span::raw(" ".repeat(padding)));
            right.extend(text.spans(room - padding));
        }
    }
    let gap = width.saturating_sub(used + spans_width(&right));
    let mut spans = left;
    spans.push(Span::raw(" ".repeat(gap)));
    spans.extend(right);
    Line::from(spans)
}

/// What the tightest window of the account leaves, in percent; `None` when it is not known.
fn quota_left(app: &App) -> Option<u8> {
    let windows = app
        .quota()
        .iter()
        .map(|pace| 100u8.saturating_sub(pace.used().percent().min(100)));
    let standing = app
        .standing()
        .into_iter()
        .flat_map(|standing| [standing.five_hour_left, standing.seven_day_left]);
    windows.chain(standing).min()
}

/// How long the work goes on at its pace before the tightest window reaches its limit, in
/// seconds; `None` when no window reaches it before its reset.
fn work_left(app: &App) -> Option<u64> {
    let now = u64::try_from(narration::now_ms() / 1_000).unwrap_or_default();
    app.quota()
        .iter()
        .filter_map(WindowPace::limit_before_reset)
        .map(|at| at.saturating_sub(now))
        .min()
}

/// `sonnet 4.5` for `claude-sonnet-4-5-20250929`: the family and the version; any other name as
/// it is.
pub(crate) fn model_label(model: &str) -> String {
    let name = model.strip_prefix("claude-").unwrap_or(model);
    let mut parts: Vec<&str> = name.split('-').collect();
    if parts.len() > 1
        && parts
            .last()
            .is_some_and(|date| date.len() == 8 && date.bytes().all(|b| b.is_ascii_digit()))
    {
        parts.pop();
    }
    let number = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    let versions = parts.iter().rev().take_while(|part| number(part)).count();
    if name == model || versions == 0 || versions == parts.len() {
        return clean(model);
    }
    let (family, version) = parts.split_at(parts.len() - versions);
    clean(&format!("{} {}", family.join("-"), version.join(".")))
}

/// The colour of a gauge, `None` when it keeps quiet.
fn severity_color(severity: Severity, theme: Theme) -> Option<ratatui::style::Color> {
    match severity {
        Severity::Quiet => None,
        Severity::Shown => Some(theme.dim),
        Severity::Warning => Some(theme.warn),
        Severity::Critical => Some(theme.error),
    }
}

/// The right of the footer: what changes a decision, in the colour of its severity (the context
/// nearly full, a budget past its threshold, the account to switch to, the reopening). The
/// windows, the cost and the account are in `/status`.
fn alerts(app: &App) -> Vec<Span<'static>> {
    let theme = app.theme();
    let lang = app.lang();
    let dim = Style::new().fg(theme.dim);
    let mut spans = Vec::new();
    let mut push = |text: String, style: Style| {
        if !spans.is_empty() {
            spans.push(Span::styled(" · ", dim));
        }
        spans.push(Span::styled(text, style));
    };
    if let Some(context) = app
        .context_gauge()
        .filter(|context| context.severity() >= Severity::Warning)
    {
        let color = severity_color(context.severity(), theme).unwrap_or(theme.dim);
        push(
            format!("ctx {}%", context.percent()),
            Style::new().fg(color),
        );
    }
    if let Some(cost) = app.tree_cost()
        && let Some(limit) = cost.limit_usd()
        && let Some(color) = severity_color(cost.severity(), theme)
        && cost.severity() >= Severity::Warning
    {
        push(
            format!("${:.2}/${limit:.2}", cost.spent_usd()),
            Style::new().fg(color),
        );
    }
    if let Some(standing) = app.standing() {
        if let Some(to) = &standing.switch_to {
            let key = app
                .keymap()
                .key_for(&crate::app::Action::SwitchAccount)
                .unwrap_or_else(|| "meta+s".to_owned());
            push(
                words::footer::switch_offer(lang, &key, &clean(to)),
                Style::new().fg(theme.warn).bold(),
            );
        }
        if let Some(at) = standing.resumes_at {
            push(
                words::footer::resumes(lang, &narration::clock(at)),
                Style::new().fg(theme.warn),
            );
        }
    }
    spans
}

fn dim(text: impl Into<String>, theme: Theme) -> Line<'static> {
    Line::from(Span::styled(text.into(), Style::new().fg(theme.dim)))
}

fn notice_style(level: Level, theme: Theme) -> Style {
    match level {
        Level::Info => Style::new().fg(theme.dim),
        Level::Warning => Style::new().fg(theme.warn),
        Level::Error => Style::new().fg(theme.error),
    }
}

/// The choice that keeps `rule` in `scope`, worded as Claude Code: a Bash prefix rule names its
/// commands and the folder it holds for, any other rule is shown as written; the user settings
/// hold in any project, the session only for itself.
fn always_label(lang: Lang, rule: &str, scope: RuleScope, cwd: &str) -> String {
    let prefix = rule
        .strip_prefix("Bash(")
        .and_then(|rest| rest.strip_suffix(')'))
        .and_then(|content| {
            content
                .strip_suffix(":*")
                .or_else(|| content.strip_suffix(" *"))
        })
        .filter(|prefix| !prefix.trim().is_empty() && !prefix.contains('*'));
    let what = match prefix {
        Some(prefix) => words::permission::commands(lang, &clean(prefix)),
        None => clean(rule),
    };
    let project = prefix.map(|_| clean(&home_relative(cwd)));
    words::permission::always(lang, &what, scope, project.as_deref())
}

/// `cwd` with the home folder written `~`, as Claude Code shows it.
fn home_relative(cwd: &str) -> String {
    let home = std::env::var("HOME").unwrap_or_default();
    let home = home.trim_end_matches('/');
    match cwd.strip_prefix(home) {
        Some(rest) if !home.is_empty() && (rest.is_empty() || rest.starts_with('/')) => {
            format!("~{rest}")
        }
        _ => cwd.to_owned(),
    }
}

/// Text from the model or a tool may hold escape sequences: drawn as they are they would move the
/// cursor or recolour the screen. A tab becomes spaces for the same reason as in the input.
pub(crate) fn clean(line: &str) -> String {
    line.chars()
        .filter_map(|ch| match ch {
            '\t' => Some(' '),
            ch if ch.is_control() => None,
            ch => Some(ch),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use tmrw_core::{Answer, Command, Event, Question, Refusal, SessionId};
    use tmrw_provider::{ContentBlock, Message, Role, StopReason, ToolContent, Usage};

    use super::*;
    use crate::app::{Action, Header, Update};
    use crate::permission::PermissionControl;

    #[test]
    fn the_code_of_an_answer_is_coloured_unless_the_theme_says_not() {
        let text = "Here:\n```rust\nfn main() {}\n```\nDone.";
        let theme = Theme::default();
        let lines = answer_lines(text, 40, theme);
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0].spans[0].content, "⏺ ");
        let coloured = |lines: &[Line]| {
            lines[1]
                .spans
                .iter()
                .any(|span| span.content == "fn" && span.style.fg == Some(theme.accent))
        };
        assert!(coloured(&lines), "{:?}", lines[1]);
        let plain = answer_lines(
            text,
            40,
            Theme {
                syntax: false,
                ..theme
            },
        );
        assert!(!coloured(&plain));
    }

    #[test]
    fn a_long_line_of_code_is_cut_at_the_width() {
        let rows = cut_segments(
            &[("abcdef".into(), None), ("gh".into(), Some(Color::Red))],
            4,
        );
        let text: Vec<String> = rows
            .iter()
            .map(|row| row.iter().map(|span| span.content.as_ref()).collect())
            .collect();
        assert_eq!(text, ["abcd", "efgh"]);
    }

    fn app() -> App {
        App::new(Header {
            model: "claude-sonnet-4-5".into(),
            session_id: "0123456789abcdef".into(),
            permission_mode: "default".into(),
            cwd: "/work".into(),
            effort: None,
        })
    }

    fn screen(app: &mut App, width: u16, height: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| render(app, frame)).unwrap();
        let buffer = terminal.backend().buffer().clone();
        (0..height)
            .map(|y| {
                (0..width)
                    .map(|x| buffer[(x, y)].symbol().to_owned())
                    .collect::<String>()
                    .trim_end()
                    .to_owned()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn session() -> SessionId {
        SessionId("s".into())
    }

    fn text(text: &str) -> Event {
        Event::TextDelta {
            session_id: session(),
            text: text.into(),
        }
    }

    fn tool_call(id: &str, name: &str, input: serde_json::Value) -> Event {
        Event::ToolCall {
            session_id: session(),
            id: id.into(),
            name: name.into(),
            input,
        }
    }

    fn tool_result(id: &str, output: &str, is_error: bool) -> Event {
        Event::ToolResult {
            session_id: session(),
            id: id.into(),
            content: ToolContent::Text(output.into()),
            is_error,
            refusal: None,
            masked: 0,
        }
    }

    fn refusal(id: &str, reason: &str) -> Event {
        Event::ToolResult {
            session_id: session(),
            id: id.into(),
            content: ToolContent::Text(reason.into()),
            is_error: true,
            refusal: Some(Refusal::Person),
            masked: 0,
        }
    }

    #[test]
    fn the_choice_to_keep_a_rule_is_worded_as_in_claude_code() {
        assert_eq!(
            always_label(
                Lang::En,
                "Bash(npm run:*)",
                RuleScope::LocalSettings,
                "/srv/app"
            ),
            "Yes, and don't ask again for npm run commands in /srv/app"
        );
        assert_eq!(
            always_label(
                Lang::En,
                "Bash(git push *)",
                RuleScope::LocalSettings,
                "/srv/app"
            ),
            "Yes, and don't ask again for git push commands in /srv/app"
        );
        assert_eq!(
            always_label(
                Lang::En,
                "WebFetch(domain:docs.rs)",
                RuleScope::LocalSettings,
                "/srv/app"
            ),
            "Yes, and don't ask again for WebFetch(domain:docs.rs)"
        );
        assert_eq!(
            always_label(
                Lang::En,
                "Bash(npm run build)",
                RuleScope::LocalSettings,
                "/srv/app"
            ),
            "Yes, and don't ask again for Bash(npm run build)"
        );
        assert_eq!(
            always_label(
                Lang::En,
                "WebFetch(domain:docs.rs)",
                RuleScope::UserSettings,
                "/srv/app"
            ),
            "Yes, and don't ask again for WebFetch(domain:docs.rs) in any project (user settings)"
        );
        assert_eq!(
            always_label(Lang::En, "Bash(npm run:*)", RuleScope::Session, "/srv/app"),
            "Yes, and don't ask again for npm run commands during this session"
        );
    }

    #[test]
    fn an_empty_conversation_shows_the_welcome_and_the_status() {
        let mut app = app();

        let screen = screen(&mut app, 100, 12);

        assert!(screen.contains("tmrw"), "{screen}");
        assert!(screen.contains("/work"), "{screen}");
        let footer = screen.split('\n').next_back().unwrap_or_default();
        assert_eq!(
            footer.split_whitespace().collect::<Vec<_>>().join(" "),
            "○ ready · Ask Ctrl+A agents · ? help",
            "{screen}"
        );
    }

    #[test]
    fn a_turn_shows_the_prompt_the_text_the_folded_tool_and_the_summary() {
        let mut app = app();
        app.send("list the files".into());
        app.on_event(&text("I will look."));
        app.on_event(&tool_call(
            "t1",
            "Bash",
            serde_json::json!({"command": "ls -la"}),
        ));
        app.on_event(&tool_result("t1", "a\nb\nc", false));
        app.on_event(&Event::TurnEnd {
            session_id: session(),
            stop_reason: StopReason::EndTurn,
            usage: Usage {
                input_tokens: 1_200,
                output_tokens: 345,
                ..Usage::default()
            },
        });

        let screen = screen(&mut app, 80, 16);

        assert!(screen.contains("› list the files"), "{screen}");
        assert!(screen.contains("I will look."), "{screen}");
        assert!(screen.contains("⏺ Running ls -la"), "{screen}");
        assert!(!screen.contains("\n    ls -la\n"), "{screen}");
        assert!(
            !screen.contains("$0.01"),
            "a cheap turn keeps its cost to itself: {screen}"
        );
        assert!(!screen.contains("esc to interrupt"), "{screen}");
    }

    fn started(at: u64) -> Event {
        Event::TurnStarted {
            session_id: session(),
            at,
        }
    }

    fn ended() -> Event {
        Event::TurnEnd {
            session_id: session(),
            stop_reason: StopReason::EndTurn,
            usage: Usage::default(),
        }
    }

    /// A turn that edits a file and runs the tests, in full.
    fn editing_turn(app: &mut App, prompt: &str, at: u64) {
        app.send(prompt.into());
        app.on_event(&started(at));
        app.on_event(&tool_call(
            "e",
            "Edit",
            serde_json::json!({
                "file_path": "src/date.rs",
                "old_string": "let offset = parse(tz)?;\n",
                "new_string": "let offset = match parse(tz) {\n    Ok(o) => o,\n};\n",
            }),
        ));
        app.on_event(&tool_result("e", "The file was updated.", false));
        app.on_event(&tool_call(
            "t",
            "Bash",
            serde_json::json!({"command": "cargo test", "description": "Run the tests"}),
        ));
        app.on_event(&tool_result(
            "t",
            "test result: ok. 112 passed; 0 failed; 0 ignored",
            false,
        ));
        app.on_event(&Event::Proof {
            session_id: session(),
            proof: tmrw_core::Proof::Check {
                command: "cargo test".into(),
                exit_code: 0,
                excerpt: "test result: ok. 112 passed".into(),
            },
        });
        app.on_event(&text("Done."));
        app.on_event(&ended());
    }

    #[test]
    fn enter_in_ctrl_o_opens_the_output_of_a_verification_that_proved_the_work() {
        let mut app = app();
        app.send("test".into());
        app.on_event(&started(1_000));
        app.on_event(&Event::Proof {
            session_id: session(),
            proof: tmrw_core::Proof::Check {
                command: "cargo test".into(),
                exit_code: 0,
                excerpt: "test result: ok. 12 passed".into(),
            },
        });
        app.on_event(&ended());
        assert!(
            !screen(&mut app, 100, 20).contains("cargo test → 0"),
            "only Ctrl+O shows a proof"
        );

        app.apply(Action::Transcript);
        assert!(screen(&mut app, 100, 20).contains("✓ cargo test → 0"));
        app.apply(Action::Up);
        app.apply(Action::Submit);

        let screen = screen(&mut app, 100, 20);
        assert!(screen.contains("test result: ok. 12 passed"), "{screen}");
    }

    #[test]
    fn a_turn_that_changed_files_and_proved_nothing_is_not_verified() {
        let mut app = app();
        app.send("edit".into());
        app.on_event(&started(1_000));
        app.on_event(&tool_call(
            "e",
            "Edit",
            serde_json::json!({
                "file_path": "/src/date.rs",
                "old_string": "a\n",
                "new_string": "b\n",
            }),
        ));
        app.on_event(&tool_result("e", "The file was updated.", false));
        app.on_event(&text("Done."));
        app.on_event(&ended());

        let screen = screen(&mut app, 100, 20);

        assert!(screen.contains("? 1 file · not verified"), "{screen}");
    }

    #[test]
    fn a_finished_turn_keeps_its_prompt_and_answer_and_folds_its_steps_once_another_begins() {
        let mut app = app();
        editing_turn(&mut app, "add the --agents flag", 1_000);
        let open = screen(&mut app, 100, 20);
        assert!(open.contains("⏺ Editing date.rs  +3 −1"), "{open}");
        assert!(open.contains("✓ 1 file · 112 tests ok"), "{open}");

        app.send("fix the date parser".into());
        app.on_event(&started(2_000));

        let screen = screen(&mut app, 100, 20);
        let first = screen
            .lines()
            .find(|line| line.contains("--agents"))
            .unwrap();
        assert!(first.starts_with("▸ add the --agents flag"), "{screen}");
        assert!(first.ends_with(&narration::clock(1_000)), "{screen}");
        assert!(screen.contains("✓ 1 file · 112 tests ok"), "{screen}");
        assert!(screen.contains("Done."), "the answer stays: {screen}");
        assert!(
            screen.contains("Editing date.rs  +3 −1"),
            "the call keeps its line: {screen}"
        );
        let last = screen
            .lines()
            .find(|line| line.contains("date parser"))
            .unwrap();
        assert!(last.starts_with("› fix the date parser"), "{screen}");
        assert!(last.ends_with(&narration::clock(2_000)), "{screen}");
    }

    /// The row of `screen` that holds `needle`, and its background where it starts.
    fn row_of(app: &mut App, needle: &str) -> Option<(String, ratatui::style::Color)> {
        let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
        terminal.draw(|frame| render(app, frame)).unwrap();
        let buffer = terminal.backend().buffer();
        (0..30).find_map(|y| {
            let row: String = (0..100).map(|x| buffer[(x, y)].symbol()).collect();
            let at = row.find(needle)?;
            let x = row[..at].chars().count() as u16;
            Some((row.trim_end().to_owned(), buffer[(x, y)].bg))
        })
    }

    #[test]
    fn ctrl_o_opens_every_turn_moves_a_tinted_cursor_and_enter_folds_one() {
        let mut app = app();
        editing_turn(&mut app, "add the --agents flag", 1_000);
        app.send("fix the date parser".into());
        app.on_event(&started(2_000));
        app.on_event(&tool_call(
            "f",
            "Bash",
            serde_json::json!({"command": "cargo build", "description": "Build"}),
        ));
        app.on_event(&tool_result("f", "error: no such crate", true));
        app.on_event(&ended());
        let tint = app.theme().selection;

        app.apply(Action::Transcript);
        let keys = screen(&mut app, 100, 30);
        assert!(keys.contains("? keys · ctrl+o closes"), "{keys}");
        let (_, last) = row_of(&mut app, "⏺ Build").unwrap();
        assert_ne!(last, tint, "the cursor starts on the last element");

        app.apply(Action::Insert('N'));
        let (_, failure) = row_of(&mut app, "⏺ Build").unwrap();
        assert_eq!(failure, tint, "N goes back to the failure");

        app.apply(Action::Insert('['));
        app.apply(Action::Insert('['));
        let (row, prompt) = row_of(&mut app, "add the --agents flag").unwrap();
        assert!(!row.starts_with("▸"), "Ctrl+O opens every turn: {row}");
        assert_eq!(prompt, tint);
        assert!(screen(&mut app, 100, 30).contains("Editing date.rs"));

        app.apply(Action::Submit);
        let (row, _) = row_of(&mut app, "add the --agents flag").unwrap();
        assert!(
            row.starts_with("▸ add the --agents flag"),
            "Enter folds: {row}"
        );
        let folded = screen(&mut app, 100, 30);
        assert!(folded.contains("Editing date.rs"), "{folded}");

        app.apply(Action::Submit);
        let opened = screen(&mut app, 100, 30);
        assert!(
            opened.contains("Editing date.rs"),
            "Enter reopens: {opened}"
        );

        app.apply(Action::Insert('y'));
        let copied = app.take_clipboard().expect("y copies the element");
        assert!(copied.contains("add the --agents flag"), "{copied}");

        app.apply(Action::Interrupt);
        let (row, closed) = row_of(&mut app, "add the --agents flag").unwrap();
        assert_ne!(closed, tint, "Esc leaves Ctrl+O");
        assert!(
            row.starts_with("▸ add the --agents flag"),
            "the turn folds again: {row}"
        );
    }

    const FAILED_RUN: &str = "\
test date::dst_gap ... FAILED

failures:

---- date::dst_gap stdout ----

thread 'date::dst_gap' panicked at crates/tmrw-config/src/date.rs:141:9:
assertion failed
test result: FAILED. 46 passed; 1 failed; 0 ignored
";

    /// A turn whose tests fail in `crates/tmrw-config/src/date.rs:141`.
    fn failing_turn(app: &mut App, prompt: &str) {
        app.send(prompt.into());
        app.on_event(&started(2_000));
        app.on_event(&tool_call(
            "f",
            "Bash",
            serde_json::json!({"command": "cargo test", "description": "Run the tests"}),
        ));
        app.on_event(&tool_result("f", FAILED_RUN, false));
        app.on_event(&ended());
    }

    #[test]
    fn ctrl_o_e_opens_the_file_of_the_element_at_its_line() {
        let mut app = app();
        editing_turn(&mut app, "add the --agents flag", 1_000);
        failing_turn(&mut app, "fix the date parser");
        app.apply(Action::Transcript);
        let keys = screen(&mut app, 140, 30);
        assert!(keys.contains("? keys · ctrl+o closes"), "{keys}");

        app.apply(Action::Insert('N'));
        app.apply(Action::Insert('e'));
        assert_eq!(
            app.take_editor(),
            crate::editor::Place::located("crates/tmrw-config/src/date.rs:141")
        );
        assert_eq!(app.take_editor(), None, "once");

        app.apply(Action::Insert('['));
        app.apply(Action::Insert('['));
        app.apply(Action::Insert('j'));
        app.apply(Action::Insert('e'));
        assert_eq!(
            app.take_editor(),
            Some(crate::editor::Place::holding(
                "src/date.rs",
                "let offset = match parse(tz) {"
            )),
            "an edit opens where it wrote"
        );

        app.apply(Action::Insert('['));
        app.apply(Action::Insert('e'));
        assert_eq!(app.take_editor(), None, "a prompt has no file");
        assert!(app.shows_transcript());
    }

    #[test]
    fn ctrl_o_r_sends_the_prompt_of_the_turn_again_once_none_runs() {
        let mut app = app();
        editing_turn(&mut app, "add the --agents flag", 1_000);
        failing_turn(&mut app, "fix the date parser");
        app.apply(Action::Transcript);
        app.apply(Action::Insert('['));
        app.apply(Action::Insert('['));
        app.apply(Action::Insert('j'));

        let command = app.apply(Action::Insert('r'));

        assert_eq!(
            command,
            Some(Command::Prompt {
                text: "add the --agents flag".into(),
                images: Vec::new(),
            })
        );
        assert!(!app.shows_transcript());
        assert!(app.is_running());

        app.apply(Action::Transcript);
        assert_eq!(app.apply(Action::Insert('r')), None, "a turn runs");
        assert_eq!(app.hint(), Some(Hint::TurnRunning));
    }

    #[test]
    fn the_paths_of_the_story_are_noted_where_they_show_for_links() {
        let mut app = app();
        editing_turn(&mut app, "add the --agents flag", 1_000);
        failing_turn(&mut app, "fix the date parser");
        app.apply(Action::Transcript);

        let screen = screen(&mut app, 100, 40);

        let rows: Vec<&str> = screen.lines().collect();
        let paths = app.links().paths();
        assert_eq!(paths.len(), 2, "{paths:?}\n{screen}");
        let (x, y, path) = paths[0];
        assert_eq!(path, "src/date.rs");
        assert!(rows[y as usize - 1].contains("Editing date.rs"), "{screen}");
        assert_eq!(
            rows[y as usize]
                .chars()
                .skip(x as usize)
                .take(11)
                .collect::<String>(),
            "src/date.rs"
        );
        let (x, y, path) = paths[1];
        assert_eq!(path, "crates/tmrw-config/src/date.rs");
        assert_eq!(
            rows[y as usize]
                .chars()
                .skip(x as usize)
                .collect::<String>(),
            "crates/tmrw-config/src/date.rs:141"
        );
    }

    #[test]
    fn leaving_prints_what_the_session_did_left_open_and_how_to_resume_it() {
        let mut app = app();
        assert!(farewell(&app).is_empty(), "nothing was sent");
        editing_turn(&mut app, "add the --agents flag\nand its tests", 1_000);
        failing_turn(&mut app, "fix the date parser");
        app.send("delegate".into());
        app.on_event(&tool_call(
            "a",
            "Task",
            serde_json::json!({"subagent_type": "explore", "description": "map the parser"}),
        ));

        let text: Vec<String> = farewell(&app).iter().map(ToString::to_string).collect();

        assert_eq!(
            text,
            [
                "add the --agents flag · 3 turns",
                "✕ 1 file changed · 1 failed",
                "! open: explore still running",
            ]
        );
    }

    #[test]
    fn a_turn_that_folds_under_the_cursor_keeps_it_on_its_recap() {
        let mut app = app();
        editing_turn(&mut app, "add the --agents flag", 1_000);
        app.apply(Action::Transcript);

        app.send("fix the date parser".into());

        let (row, _) = row_of(&mut app, "add the --agents flag").unwrap();
        assert!(row.starts_with("▸ add the --agents flag"), "{row}");
        let (_, background) = row_of(&mut app, "✓ 1 file").unwrap();
        assert_eq!(background, app.theme().selection);
    }

    #[test]
    fn a_failed_turn_stays_open() {
        let mut app = app();
        app.send("break".into());
        app.on_event(&text("Trying."));
        app.on_event(&Event::Error {
            session_id: session(),
            kind: tmrw_provider::ErrorKind::Network,
            message: "boom".into(),
        });
        app.send("again".into());

        let screen = screen(&mut app, 80, 16);

        assert!(screen.contains("› break"), "{screen}");
        assert!(screen.contains("Trying."), "{screen}");
        assert!(!screen.contains("▸"), "{screen}");
    }

    #[test]
    fn reads_and_searches_in_a_row_show_as_one_line_that_ctrl_o_or_a_failure_opens() {
        let mut app = app();
        app.send("look".into());
        let reads = [
            ("a", "Read", serde_json::json!({"file_path": "src/date.rs"})),
            ("b", "Grep", serde_json::json!({"pattern": "parse_offset"})),
            ("c", "Read", serde_json::json!({"file_path": "src/cli.rs"})),
            ("d", "Read", serde_json::json!({"file_path": "src/date.rs"})),
        ];
        for (id, name, input) in reads {
            app.on_event(&tool_call(id, name, input));
            app.on_event(&tool_result(id, "x\ny", false));
        }
        app.on_event(&tool_call(
            "e",
            "Read",
            serde_json::json!({"file_path": "a.rs"}),
        ));

        let folded = screen(&mut app, 80, 16);

        assert!(
            folded.contains("⏺ Read 3 files, searched 1 pattern (ctrl+o to expand)"),
            "{folded}"
        );
        assert!(!folded.contains("cli.rs"), "{folded}");
        app.apply(Action::Transcript);
        let open = screen(&mut app, 80, 16);
        assert!(open.contains("Reading cli.rs"), "{open}");
        assert!(!open.contains("Read 3 files"), "{open}");
        app.apply(Action::Transcript);
        app.on_event(&tool_result("e", "no such file", true));
        let failed = screen(&mut app, 80, 16);
        assert!(
            failed.contains("Reading a.rs — error: no such file"),
            "{failed}"
        );
        assert!(failed.contains("Reading cli.rs"), "{failed}");
    }

    fn screen_of(app: &mut App, width: u16) -> String {
        screen(app, width, 16)
    }

    #[test]
    fn a_diff_folds_to_its_line_and_a_test_run_lists_its_failures() {
        let mut app = app();
        app.send("go".into());
        let long = (0..12).map(|n| format!("line {n}\n")).collect::<String>();
        app.on_event(&tool_call(
            "w",
            "Write",
            serde_json::json!({"file_path": "new.rs", "content": long}),
        ));
        app.on_event(&tool_result("w", "File created", false));
        app.on_event(&tool_call(
            "t",
            "Bash",
            serde_json::json!({"command": "cargo test"}),
        ));
        app.on_event(&tool_result(
            "t",
            "---- date::dst_gap stdout ----\n\
             thread 'date::dst_gap' panicked at src/date.rs:141:9:\n\
             test result: FAILED. 46 passed; 2 failed; 0 ignored",
            true,
        ));

        let screen = screen(&mut app, 80, 16);

        assert!(screen.contains("⏺ Writing new.rs  +12"), "{screen}");
        assert!(
            !screen.contains("changed lines"),
            "the diff is in Ctrl+O: {screen}"
        );
        assert!(screen.contains("⎿  46 passed · 2 failed"), "{screen}");
        assert!(
            screen.contains("✕ date::dst_gap  src/date.rs:141"),
            "{screen}"
        );
    }

    #[test]
    fn the_wait_line_carries_a_verb_in_the_words_of_the_language() {
        let mut english = app();
        english.send("go".into());
        english.on_event(&tool_call(
            "t",
            "Bash",
            serde_json::json!({"command": "cargo test -p tmrw-config", "description": "Running the tests of tmrw-config"}),
        ));
        let shown = screen(&mut english, 80, 10);
        let verb = english.spinner().verb(1, 1, true).unwrap_or_default();
        assert!(
            shown.contains(&format!("{verb}… (esc to interrupt)")),
            "{shown}"
        );

        let store = tmrw_config::SettingsStore::open(
            tmrw_config::Schema::builtin(),
            std::path::Path::new("/nowhere"),
            std::path::Path::new("/nowhere"),
        );
        let mut french = app().with_settings(Arc::new(store), tmrw_config::Lang::Fr);
        french.send("va".into());
        french.on_event(&tool_call(
            "r",
            "Read",
            serde_json::json!({"file_path": "src/date.rs"}),
        ));
        let shown = screen(&mut french, 80, 10);
        let verb = french.spinner().verb(1, 1, false).unwrap_or_default();
        assert!(
            shown.contains(&format!("{verb}… (échap pour interrompre)")),
            "{shown}"
        );
    }

    /// A turn that wrote a plan and runs two subagents.
    fn team_at_work(app: &mut App) {
        app.send("go".into());
        let todo = |content: &str, status: &str| serde_json::json!({"content": content, "status": status, "activeForm": format!("{content}ing")});
        app.on_event(&tool_call(
            "p",
            "TodoWrite",
            serde_json::json!({"todos": [todo("Read", "completed"), todo("Fix", "in_progress"), todo("Test", "pending")]}),
        ));
        app.on_event(&tool_result("p", "ok", false));
        app.on_event(&tool_call(
            "a",
            "Task",
            serde_json::json!({"description": "finding the other callers", "subagent_type": "explore"}),
        ));
        app.on_event(&tool_call(
            "b",
            "Task",
            serde_json::json!({"description": "adding zone cases", "subagent_type": "tests"}),
        ));
    }

    fn pushed(app: &mut App, waiting: u32) {
        let progress = serde_json::json!({"trigger": "step",
            "done": [{"text": "Read", "proof": "commit 1a2b3c4"}], "doing": ["adding zone cases"],
            "agents": 2, "next": "Test", "finished": 1, "total": 3, "eta_secs": 1500,
            "waiting": waiting, "question": waiting > 0});
        app.on_event(&Event::Progress {
            session_id: session(),
            progress: serde_json::from_value(progress).unwrap(),
        });
    }

    #[test]
    fn the_pushed_state_stands_over_the_input_with_the_side_panel_open_too() {
        let mut app = app();
        team_at_work(&mut app);
        pushed(&mut app, 0);

        let shown = screen(&mut app, 100, 30);
        assert!(shown.contains("2 agents · 1/3 · ETA 25 min"), "{shown}");
        assert!(!shown.contains("nothing waits"), "{shown}");
        assert!(shown.contains("⎿  Done: Read (commit 1a2b3c4)"), "{shown}");
        assert!(shown.contains("⎿  Running: adding zone cases"), "{shown}");
        assert!(shown.contains("⎿  Next: Test"), "{shown}");

        app.apply(Action::SidePanel);
        let side = screen(&mut app, 100, 30);
        assert!(side.contains("ETA 25 min"), "{side}");
    }

    #[test]
    fn a_tall_terminal_stacks_the_plan_the_team_and_the_wait_over_the_input() {
        let mut app = app();
        team_at_work(&mut app);

        let screen = screen(&mut app, 80, 45);

        let rows: Vec<&str> = screen.split('\n').collect();
        let plan = rows
            .iter()
            .position(|row| row.starts_with("☐ Plan 1/3 · Fixing"))
            .unwrap();
        let wait = rows
            .iter()
            .position(|row| row.contains("esc to interrupt)"))
            .unwrap();
        let explore = rows
            .iter()
            .position(|row| row.starts_with("● explore  finding the other callers"))
            .unwrap();
        assert!(plan < wait && wait < explore, "{screen}");
        assert!(rows[explore].ends_with(" 0s"), "{screen}");
        assert!(rows[explore + 1].starts_with("● tests"), "{screen}");
    }

    #[test]
    fn a_short_terminal_sums_the_pile_up_on_one_line() {
        let mut app = app();
        team_at_work(&mut app);

        let screen = screen(&mut app, 100, 20);

        assert!(!screen.contains("☐ Plan"), "{screen}");
        let line = screen
            .lines()
            .find(|row| row.contains("esc to interrupt"))
            .unwrap();
        assert!(line.contains("  ● 2 agents"), "{screen}");
        assert!(!line.contains("☐"), "{screen}");
    }

    fn queued(app: &mut App, text: &str) {
        app.on_event(&Event::Queue {
            session_id: SessionId("s".into()),
            prompts: serde_json::from_value(serde_json::json!([{"id": 0, "text": text}])).unwrap(),
        });
    }

    #[test]
    fn the_queued_prompts_show_in_full_at_the_bottom_of_the_conversation() {
        let mut app = app();
        team_at_work(&mut app);
        queued(&mut app, "also check the CLI --since flag\nand the docs");

        let screen = screen(&mut app, 80, 45);

        let rows: Vec<&str> = screen.split('\n').collect();
        let at = rows
            .iter()
            .position(|row| row.starts_with("› also check the CLI --since flag"))
            .expect(&screen);
        assert!(rows[at].trim_end().ends_with("queued"), "{screen}");
        assert!(rows[at + 1].starts_with("  and the docs"), "{screen}");
        assert!(!screen.contains("↳"), "{screen}");
    }

    #[test]
    fn a_prompt_held_for_the_end_of_the_turn_says_so() {
        let mut app = app();
        team_at_work(&mut app);
        app.on_event(&Event::Queue {
            session_id: SessionId("s".into()),
            prompts: serde_json::from_value(
                serde_json::json!([{"id": 0, "text": "then the docs", "after_turn": true}]),
            )
            .unwrap(),
        });

        let screen = screen(&mut app, 80, 45);

        let row = screen
            .split('\n')
            .find(|row| row.starts_with("› then the docs"))
            .expect(&screen);
        assert!(row.trim_end().ends_with("after the turn"), "{screen}");
    }

    #[test]
    fn a_short_terminal_shows_the_queued_prompts_in_full_too() {
        let mut app = app();
        team_at_work(&mut app);
        queued(&mut app, "also check the CLI");

        let screen = screen(&mut app, 100, 20);

        assert!(screen.contains("› also check the CLI"), "{screen}");
        assert!(!screen.contains("1 queued"), "{screen}");
    }

    #[test]
    fn a_denied_call_shows_the_refusal_under_it() {
        let mut app = app();
        app.send("write it".into());
        app.on_event(&tool_call(
            "t1",
            "Write",
            serde_json::json!({"file_path": "/work/a.txt"}),
        ));
        app.on_event(&refusal("t1", "tmrw cannot ask for approval yet"));

        let screen = screen(&mut app, 80, 14);

        assert!(screen.contains("⏺ Writing a.txt — denied"), "{screen}");
        assert!(screen.contains("\n  /work/a.txt\n"), "{screen}");
        assert!(
            screen.contains("⎿ tmrw cannot ask for approval yet"),
            "{screen}"
        );
    }

    #[test]
    fn an_accord_of_the_judge_shows_under_its_call_in_ctrl_o_only() {
        use tmrw_core::security::{JudgeDecision, JudgeMode, JudgeOpinion};
        let mut app = app();
        app.send("test it".into());
        app.on_event(&tool_call(
            "t1",
            "Bash",
            serde_json::json!({"command": "cargo test"}),
        ));
        app.on_event(&tool_result("t1", "ok", false));
        let decision = JudgeDecision::Allow {
            reason: "runs the project's tests".into(),
        };
        let opinion = JudgeOpinion::new(
            "Bash",
            "t1",
            JudgeMode::On,
            "small-model",
            decision,
            9,
            None,
        );
        app.on_event(&Event::Security {
            session_id: session(),
            id: "t1".into(),
            event: tmrw_core::SecurityEvent::Judge(opinion),
        });
        let accord = "⎿  Allowed by judge · runs the project's tests";

        let story = screen(&mut app, 100, 14);
        assert!(story.contains("Running cargo test"), "{story}");
        assert!(!story.contains("Allowed by judge"), "{story}");
        app.apply(Action::Transcript);
        let transcript = screen(&mut app, 100, 14);
        assert!(transcript.contains(accord), "{transcript}");
        app.apply(Action::Transcript);
        assert!(!screen(&mut app, 100, 14).contains("Allowed by judge"));
    }

    #[test]
    fn a_blocked_call_says_who_blocked_it_on_one_line() {
        let mut app = app();
        app.send("push it".into());
        app.on_event(&tool_call(
            "r",
            "Bash",
            serde_json::json!({"command": "git push --force"}),
        ));
        app.on_event(&Event::ToolResult {
            session_id: session(),
            id: "r".into(),
            content: ToolContent::Text("Permission to use Bash has been denied.".into()),
            is_error: true,
            refusal: Some(Refusal::Rule {
                rule: "Bash(git push --force:*)".into(),
                file: Some("/home/me/.claude/settings.json".into()),
            }),
            masked: 0,
        });
        app.on_event(&tool_call(
            "h",
            "Write",
            serde_json::json!({"file_path": ".env"}),
        ));
        app.on_event(&Event::ToolResult {
            session_id: session(),
            id: "h".into(),
            content: ToolContent::Text("\nno writes to .env\nsecond line".into()),
            is_error: true,
            refusal: Some(Refusal::Hook),
            masked: 0,
        });

        let screen = screen(&mut app, 100, 14);

        assert!(
            screen.contains(
                "⎿  Blocked by rule Bash(git push --force:*) · /home/me/.claude/settings.json"
            ),
            "{screen}"
        );
        assert!(
            screen.contains("⎿  Blocked by hook · no writes to .env"),
            "{screen}"
        );
        assert!(!screen.contains("second line"), "{screen}");
        assert!(!screen.contains("has been denied"), "{screen}");
    }

    #[test]
    fn the_status_of_the_host_shows_while_no_turn_runs() {
        let mut app = app();
        app.update(Update::Status(Some("MCP: connecting docs".into())));

        assert!(
            screen(&mut app, 100, 8).contains("MCP: connecting docs"),
            "idle"
        );

        app.send("go".into());
        assert!(
            !screen(&mut app, 100, 8).contains("MCP: connecting docs"),
            "a turn runs"
        );
    }

    #[test]
    fn the_cached_lines_follow_the_changes_and_the_width() {
        let mut app = app();
        app.on_event(&text("alpha beta"));
        app.on_event(&tool_call(
            "t1",
            "Bash",
            serde_json::json!({"command": "ls"}),
        ));
        assert!(screen(&mut app, 80, 12).contains("⏺ alpha beta\n"));

        app.on_event(&tool_result("t1", "done", false));
        app.on_event(&text("gamma"));
        let wide = screen(&mut app, 80, 12);
        assert!(wide.contains("Running ls — done"), "{wide}");
        assert!(wide.contains("⏺ gamma"), "{wide}");

        let narrow = screen(&mut app, 8, 12);
        assert!(narrow.contains("⏺ alpha\n  beta"), "{narrow}");
    }

    #[test]
    fn a_long_history_shows_its_last_rows_and_scrolls_up_to_the_first() {
        let mut app = app();
        for n in 0..50 {
            app.on_event(&text(&format!("line {n}")));
            app.on_event(&tool_call(&format!("t{n}"), "Bash", serde_json::json!({})));
        }

        let end = screen(&mut app, 40, 10);
        assert!(end.contains("Running a command"), "{end}");
        assert!(!end.contains("line 0\n"), "{end}");

        app.apply(Action::ScrollUp(10_000));
        let start = screen(&mut app, 40, 10);
        assert!(start.contains("line 0"), "{start}");
    }

    fn reviewed(undone: bool) -> Event {
        let review = serde_json::json!({ "files": [
            { "path": "src/date.rs",
              "hunks": [{ "hunk": { "oldStart": 86, "oldLines": 1, "newStart": 86, "newLines": 1,
                "lines": ["-  parse_offset(tz)?;", "+  parse_offset(tz).unwrap_or(Utc);"] },
                "undone": undone }] },
            { "path": "tests/date.rs", "created": true,
              "hunks": [{ "hunk": { "oldStart": 0, "oldLines": 0, "newStart": 1, "newLines": 1,
                "lines": ["+#[test]"] } }] },
        ]});
        Event::Review {
            session_id: session(),
            review: Ok(serde_json::from_value(review).unwrap()),
            snapshot: None,
        }
    }

    #[test]
    fn the_review_shows_files_and_hunks_and_takes_a_hunk_back() {
        let mut app = app();
        app.on_event(&text("the conversation"));
        app.apply(Action::Paste("/diff".into()));
        assert_eq!(
            app.apply(Action::Submit),
            Some(Command::Review { snapshot: None })
        );
        app.on_event(&reviewed(false));

        let shown = screen(&mut app, 80, 12);
        assert!(
            shown.starts_with("Review of the last turn · 2 files +2 −1"),
            "{shown}"
        );
        assert!(
            shown.contains("src/date.rs    +1 −1 │ @@ -86,1 +86,1 @@"),
            "{shown}"
        );
        assert!(shown.contains("kept"), "{shown}");
        assert!(
            shown.contains("+  parse_offset(tz).unwrap_or(Utc);"),
            "{shown}"
        );
        assert!(!shown.contains("the conversation"), "{shown}");

        assert_eq!(
            app.apply(Action::Insert('u')),
            Some(Command::Revert {
                path: "src/date.rs".into(),
                hunk: Some(86),
                snapshot: None,
            })
        );
        app.on_event(&reviewed(true));
        let shown = screen(&mut app, 80, 12);
        assert!(shown.contains("2 files +1 −0 · 1 undone"), "{shown}");
        assert!(shown.contains("undone"), "{shown}");
        assert!(
            !shown.contains("+  parse_offset"),
            "a hunk taken back shows its first line"
        );
        assert_eq!(app.apply(Action::Insert('u')), None, "already taken back");

        app.apply(Action::Complete);
        assert!(screen(&mut app, 80, 12).contains("@@ -0,0 +1,1 @@"));
        app.apply(Action::Insert('c'));
        assert_eq!(app.composer().text(), "tests/date.rs:1 ");
        assert!(screen(&mut app, 80, 12).contains("the conversation"));

        // The core tells the model what was taken back: the prompt goes as typed.
        app.apply(Action::Paste("why?".into()));
        let Some(Command::Prompt { text, .. }) = app.apply(Action::Submit) else {
            panic!("no prompt");
        };
        assert!(!text.contains("took back"), "{text}");
    }

    #[test]
    fn d_on_an_earlier_turn_reviews_that_turn_and_takes_back_from_it() {
        let mut app = app();
        for (prompt, snapshot) in [("first", "refs/tmrw/s/1"), ("second", "refs/tmrw/s/2")] {
            app.send(prompt.into());
            app.on_event(&started(1_000));
            app.on_event(&text("done"));
            app.on_event(&ended());
            app.on_event(&Event::TurnSnapshot {
                session_id: session(),
                snapshot: snapshot.into(),
            });
        }
        app.apply(Action::Transcript);
        app.apply(Action::Insert('['));
        app.apply(Action::Insert('['));
        assert_eq!(
            app.apply(Action::Insert('d')),
            Some(Command::Review {
                snapshot: Some("refs/tmrw/s/1".into())
            })
        );
        let Event::Review {
            review: Ok(review), ..
        } = reviewed(false)
        else {
            unreachable!()
        };
        // The core tells that a later turn changed files since.
        let mut earlier = serde_json::to_value(review).unwrap();
        earlier["earlier"] = true.into();
        app.on_event(&Event::Review {
            session_id: session(),
            review: Ok(serde_json::from_value(earlier).unwrap()),
            snapshot: Some("refs/tmrw/s/1".into()),
        });

        let shown = screen(&mut app, 80, 12);
        assert!(
            shown.starts_with("Review of an earlier turn · 2 files"),
            "{shown}"
        );
        assert_eq!(
            app.apply(Action::Insert('u')),
            Some(Command::Revert {
                path: "src/date.rs".into(),
                hunk: Some(86),
                snapshot: Some("refs/tmrw/s/1".into()),
            })
        );
        // The review of another turn does not take the place of the one open.
        app.on_event(&Event::Review {
            session_id: session(),
            review: Ok(tmrw_core::TurnReview::default()),
            snapshot: None,
        });
        assert!(screen(&mut app, 80, 12).contains("src/date.rs"));
    }

    #[test]
    fn d_on_a_turn_without_snapshot_says_it_changed_nothing() {
        let mut app = app();
        app.send("look".into());
        app.on_event(&started(1_000));
        app.on_event(&text("done"));
        app.on_event(&ended());
        app.apply(Action::Transcript);
        app.apply(Action::Insert('['));
        assert_eq!(app.apply(Action::Insert('d')), None);
        assert!(app.shows_transcript(), "Ctrl+O stays open");
        let shown = screen(&mut app, 120, 12);
        assert!(
            shown.contains("This turn changed no files: nothing to review."),
            "{shown}"
        );
    }

    #[test]
    fn the_review_comes_from_ctrl_o_and_an_empty_one_is_a_notice() {
        let mut app = app();
        app.on_event(&text("the conversation"));
        app.apply(Action::Transcript);
        assert_eq!(
            app.apply(Action::Insert('d')),
            Some(Command::Review { snapshot: None })
        );
        app.on_event(&Event::Review {
            session_id: session(),
            review: Ok(tmrw_core::TurnReview::default()),
            snapshot: None,
        });
        assert!(screen(&mut app, 80, 8).contains("No turn changed files: nothing to review."));

        // A review nobody asked for opens nothing.
        app.on_event(&reviewed(false));
        assert!(!screen(&mut app, 80, 8).contains("Review of the last turn"));
    }

    #[test]
    fn a_pager_replaces_the_conversation_and_scrolls() {
        let mut app = app();
        app.on_event(&text("the conversation"));
        let patch: Vec<String> = (0..40).map(|n| format!("+added {n}")).collect();
        app.show(crate::pager::Pager::new("Changes", &patch.join("\n")));

        let top = screen(&mut app, 60, 12);
        assert!(top.starts_with("Changes · "), "{top}");
        assert!(top.contains("+added 0\n"), "{top}");
        assert!(!top.contains("the conversation"), "{top}");

        app.apply(Action::PageDown);
        let next = screen(&mut app, 60, 12);
        assert!(
            !next.contains("+added 0\n") && next.contains("+added 11"),
            "{next}"
        );

        app.apply(Action::Interrupt);
        assert!(screen(&mut app, 60, 12).contains("the conversation"));
    }

    #[test]
    fn the_settings_replace_the_conversation_and_show_the_selected_setting() {
        let user = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        let store = tmrw_config::SettingsStore::open(
            tmrw_config::Schema::builtin(),
            project.path(),
            user.path(),
        );
        let mut app = app().with_settings(std::sync::Arc::new(store), tmrw_config::Lang::En);
        app.on_event(&text("the conversation"));
        app.open_config();

        let shown = screen(&mut app, 100, 14);

        assert!(shown.contains("account = (not set)  [default]"), "{shown}");
        assert!(shown.contains("Esc closes"), "{shown}");
        assert!(!shown.contains("the conversation"), "{shown}");
        app.apply(Action::Interrupt);
        assert!(screen(&mut app, 60, 12).contains("the conversation"));
    }

    #[test]
    fn the_first_launch_screen_shows_the_machine_and_ends_on_accept_or_adjust() {
        let user = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        let store = tmrw_config::SettingsStore::open(
            tmrw_config::Schema::builtin(),
            project.path(),
            user.path(),
        );
        let machine = tmrw_config::Machine::new(
            8,
            Some(tmrw_config::Memory::new(16_000, 9_000)),
            None,
            None,
            vec![tmrw_config::Tool::missing(
                "bwrap",
                tmrw_config::Role::Required,
            )],
        );
        let tuning = tmrw_config::Tuning::automatic(&machine);
        let report = tmrw_config::Report::new(&machine, &tuning, tmrw_config::Lang::En);
        let build = || {
            let mut app = app()
                .with_settings(std::sync::Arc::new(store.clone()), tmrw_config::Lang::En)
                .with_welcome(&report);
            app.on_event(&text("the conversation"));
            app
        };

        let mut accepted = build();
        let shown = screen(&mut accepted, 100, 24);
        assert!(shown.contains("Welcome to tmrw"), "{shown}");
        assert!(shown.contains("CPU: 8 cores"), "{shown}");
        assert!(shown.contains("Concurrent subagents: 7"), "{shown}");
        assert!(shown.contains("bwrap is not installed"), "{shown}");
        assert!(!shown.contains("the conversation"), "{shown}");
        accepted.apply(Action::Insert('x'));
        assert!(screen(&mut accepted, 100, 24).contains("Welcome to tmrw"));
        accepted.apply(Action::Submit);
        assert!(screen(&mut accepted, 100, 24).contains("the conversation"));

        let mut adjusted = build();
        adjusted.apply(Action::Insert('c'));
        let shown = screen(&mut adjusted, 100, 80);
        assert!(shown.contains("Settings"), "{shown}");
        assert!(shown.contains("subagents = auto"), "{shown}");
    }

    #[test]
    fn a_running_turn_shows_the_spinner_and_how_to_interrupt() {
        let mut app = app();
        app.send("go".into());

        let screen = screen(&mut app, 80, 10);

        assert!(screen.contains("… (esc to interrupt)"), "{screen}");
        assert!(!screen.contains("ctrl+q"), "the help says it: {screen}");
    }

    /// The wait line of the screen: the row that holds the elapsed time of the turn.
    fn wait_row(shown: &str) -> String {
        shown
            .lines()
            .find(|line| line.contains("esc to interrupt)"))
            .unwrap_or_else(|| panic!("no wait line: {shown}"))
            .to_owned()
    }

    #[test]
    fn no_spinner_waits_without_a_word_beside_it() {
        let waiting = |app: &mut App| screen(app, 80, 10);
        let mut app = app();
        app.send("go".into());
        let row = wait_row(&waiting(&mut app));
        let before = row.split(" (").next().unwrap_or_default().trim();
        assert!(
            before.chars().filter(|c| c.is_alphabetic()).count() >= 3,
            "{row}"
        );

        app.on_event(&text("Done"));
        let row = wait_row(&waiting(&mut app));
        let before = row.split(" (").next().unwrap_or_default().trim();
        assert!(
            before.chars().filter(|c| c.is_alphabetic()).count() >= 3,
            "{row}"
        );

        app.on_event(&tool_call(
            "t1",
            "Bash",
            serde_json::json!({"command": "cargo test"}),
        ));
        let row = wait_row(&waiting(&mut app));
        let before = row.split(" (").next().unwrap_or_default().trim();
        assert!(
            before.chars().filter(|c| c.is_alphabetic()).count() >= 3,
            "{row}"
        );
    }

    #[test]
    fn the_first_screen_is_drawn_within_the_first_input_budget() {
        // The spec target is 50 ms from the spawn to the first input (`bench/perf.sh` times the
        // process); the screen itself keeps well under it, measured here on fresh apps.
        let mut times: Vec<std::time::Duration> = (0..5)
            .map(|_| {
                let started = std::time::Instant::now();
                let mut app = app();
                let _ = screen(&mut app, 120, 40);
                started.elapsed()
            })
            .collect();
        times.sort();
        assert!(
            times[2] < std::time::Duration::from_millis(50),
            "the first screen took {:?}",
            times[2]
        );
    }

    #[test]
    fn an_interruption_says_what_it_kept_and_offers_resume_undo_and_stop() {
        let mut app = app();
        app.send("go".into());
        app.on_event(&tool_call(
            "t1",
            "Bash",
            serde_json::json!({"command": "cargo test"}),
        ));
        let interruption =
            tmrw_core::Interruption::new(vec!["a.rs".into()], 0, vec!["t1".into()], 2);
        app.on_event(&Event::Interrupted {
            session_id: session(),
            interruption,
        });

        let shown = screen(&mut app, 150, 14);
        assert!(
            shown.contains(
                "⎿  Interrupted · 1 edit kept · cargo test stopped · 2 background tasks still \
                 running"
            ),
            "{shown}"
        );
        assert!(
            shown.contains(
                "r resume · u undo this turn · s stop the background tasks too · or type a new \
                 instruction"
            ),
            "{shown}"
        );
        assert_eq!(app.apply(Action::Insert('s')), None, "the letter is typed");
        let shown = screen(&mut app, 150, 14);
        assert!(shown.contains("› s"), "{shown}");
        assert!(shown.contains("r resume · u undo"), "{shown}");
        assert_eq!(app.apply(Action::Submit), Some(Command::StopBackground));
        assert!(app.composer().is_empty());
        app.on_event(&Event::BackgroundStopped {
            session_id: session(),
            count: 2,
        });
        let shown = screen(&mut app, 150, 14);
        assert!(shown.contains("2 background tasks stopped."), "{shown}");
        assert!(
            shown.contains("r resume · u undo this turn · or type"),
            "{shown}"
        );
        app.apply(Action::Insert('u'));
        assert_eq!(app.apply(Action::Submit), Some(Command::Undo));
        app.on_event(&Event::Undone {
            session_id: session(),
            undo: Ok(tmrw_core::Undo::Restored {
                paths: vec!["a.rs".into()],
                kept: Vec::new(),
            }),
        });
        app.apply(Action::Insert('r'));
        assert_eq!(app.apply(Action::Submit), Some(Command::Resume));
        assert!(app.is_running());
        assert!(screen(&mut app, 150, 14).contains("Go on where you were"));
    }

    #[test]
    fn typing_after_an_interruption_is_a_new_instruction() {
        let mut app = app();
        app.send("go".into());
        app.on_event(&Event::Interrupted {
            session_id: session(),
            interruption: tmrw_core::Interruption::default(),
        });
        assert_eq!(
            app.apply(Action::Insert('r')),
            None,
            "typed, not yet a choice"
        );
        app.apply(Action::Insert('e'));
        app.apply(Action::Insert('d'));
        let shown = screen(&mut app, 80, 10);
        assert!(shown.contains("red"), "{shown}");
        assert!(!shown.contains("r resume"), "{shown}");
        assert!(
            matches!(app.apply(Action::Submit), Some(Command::Prompt { .. })),
            "a longer text is an instruction"
        );
    }

    #[test]
    fn a_letter_that_offers_nothing_is_an_instruction() {
        let mut app = app();
        app.send("go".into());
        app.on_event(&Event::Interrupted {
            session_id: session(),
            interruption: tmrw_core::Interruption::default(),
        });
        app.apply(Action::Insert('u'));
        assert!(!screen(&mut app, 80, 10).contains("r resume"));
        assert!(matches!(
            app.apply(Action::Submit),
            Some(Command::Prompt { .. })
        ));
    }

    #[test]
    fn the_question_of_an_edit_counts_its_lines_and_offers_the_editor() {
        let mut app = app();
        app.send("go".into());
        app.on_event(&tool_call(
            "t1",
            "Edit",
            serde_json::json!({"file_path": "src/a.rs", "old_string": "a\nb", "new_string": "c"}),
        ));
        app.on_event(&Event::PermissionRequest {
            session_id: session(),
            id: "perm-1".into(),
            question: Question {
                tool: "Edit".into(),
                agent: None,
                topic: tmrw_core::Topic::Call {
                    summary: "src/a.rs".into(),
                    reason: "Edits need approval".into(),
                    rule: None,
                    caution: None,
                },
            },
            call: Some("t1".into()),
            agent: None,
        });

        let shown = screen(&mut app, 100, 20);
        assert!(shown.contains("  +1 −2"), "{shown}");
        assert!(
            shown.contains("↑/↓ choose · e edit in your editor · Enter confirms · Esc says no"),
            "{shown}"
        );
    }

    #[test]
    fn a_multiline_input_shows_every_line_under_the_prompt() {
        let mut app = app();
        app.apply(Action::Paste("first\nsecond".into()));

        let screen = screen(&mut app, 40, 10);

        assert!(screen.contains("› first"), "{screen}");
        assert!(screen.contains("  second"), "{screen}");
    }

    #[test]
    fn a_long_message_wraps_under_its_margin() {
        let mut app = app();
        app.on_event(&text("alpha beta gamma delta"));

        let screen = screen(&mut app, 14, 10);

        assert!(screen.contains("⏺ alpha beta\n  gamma delta"), "{screen}");
    }

    #[test]
    fn a_resumed_session_is_shown_from_its_messages() {
        let mut app = app();
        app.replay(&[
            Message {
                role: Role::User,
                content: vec![ContentBlock::text("earlier question")],
            },
            Message {
                role: Role::Assistant,
                content: vec![ContentBlock::text("earlier answer")],
            },
        ]);

        let screen = screen(&mut app, 60, 10);

        assert!(screen.contains("› earlier question"), "{screen}");
        assert!(screen.contains("earlier answer"), "{screen}");
    }

    fn request(id: &str, agent: Option<&str>) -> Event {
        Event::PermissionRequest {
            session_id: session(),
            id: id.into(),
            question: Question {
                tool: "Bash".into(),
                agent: agent.map(str::to_owned),
                topic: tmrw_core::Topic::Call {
                    summary: "cargo test --lib".into(),
                    reason: "Bash commands need approval".into(),
                    rule: Some("Bash(cargo test:*)".into()),
                    caution: None,
                },
            },
            call: None,
            agent: None,
        }
    }

    struct Modes;

    impl PermissionControl for Modes {
        fn remember(&self, _: &str, _: tmrw_core::RuleScope) -> Result<(), String> {
            Ok(())
        }

        fn cycle_mode(&self) -> crate::Cycle {
            crate::Cycle::To("plan".into())
        }

        fn mode(&self) -> String {
            "plan".into()
        }

        fn may_attach(&self, _path: &std::path::Path) -> bool {
            true
        }
    }

    fn asking() -> App {
        let mut app = app().with_control(Arc::new(Modes));
        app.send("go".into());
        app.on_event(&request("perm-1", None));
        app.settle_dialog();
        app
    }

    fn plan_request(topic: Topic) -> Event {
        Event::PermissionRequest {
            session_id: session(),
            id: "perm-1".into(),
            question: Question {
                tool: "ExitPlanMode".into(),
                agent: None,
                topic,
            },
            call: None,
            agent: None,
        }
    }

    fn plan_of(lines: usize) -> Topic {
        let steps = (1..=lines)
            .map(|n| format!("{n}. step {n}"))
            .collect::<Vec<_>>();
        Topic::ExitPlan {
            plan: Some(format!("# Plan\n\n{}", steps.join("\n"))),
            file: Some("/home/me/.config/tmrw/plans/fix-calm-river.md".into()),
        }
    }

    #[test]
    fn a_plan_is_shown_with_claude_codes_three_choices() {
        let mut app = app().with_control(Arc::new(Modes));
        app.send("go".into());
        app.on_event(&plan_request(plan_of(30)));
        app.settle_dialog();

        let screen = screen(&mut app, 100, 40);

        assert!(screen.contains("Ready to code?"), "{screen}");
        assert!(screen.contains("  Here is the plan:"), "{screen}");
        assert!(screen.contains("  # Plan"), "{screen}");
        assert!(screen.contains("  25. step 25"), "{screen}");
        assert!(!screen.contains("26. step 26"), "{screen}");
        assert!(
            screen.contains("… 5 more lines in /home/me/.config/tmrw/plans/fix-calm-river.md"),
            "{screen}"
        );
        assert!(screen.contains("❯ 1. Yes, auto-accept edits"), "{screen}");
        assert!(
            screen.contains("  2. Yes, manually approve edits"),
            "{screen}"
        );
        assert!(screen.contains("  3. No, keep planning"), "{screen}");

        app.apply(Action::PageDown);
        let screen = self::screen(&mut app, 100, 40);
        assert!(screen.contains("  30. step 30"), "{screen}");
        assert!(!screen.contains("  # Plan"), "{screen}");

        app.apply(Action::Down);
        app.apply(Action::Down);
        app.apply(Action::Submit);
        let screen = self::screen(&mut app, 100, 40);
        assert!(screen.contains("Tell tmrw what to change:"), "{screen}");
    }

    #[test]
    fn a_short_terminal_keeps_the_title_and_the_choices_of_a_plan() {
        let mut app = app().with_control(Arc::new(Modes));
        app.send("go".into());
        app.on_event(&plan_request(plan_of(30)));

        let screen = screen(&mut app, 100, 14);

        assert!(screen.contains("Ready to code?"), "{screen}");
        assert!(screen.contains("3. No, keep planning"), "{screen}");
        assert!(screen.contains("more lines in"), "{screen}");
    }

    #[test]
    fn a_plan_never_written_says_so() {
        let mut app = app().with_control(Arc::new(Modes));
        app.send("go".into());
        app.on_event(&plan_request(Topic::ExitPlan {
            plan: None,
            file: None,
        }));

        let screen = screen(&mut app, 100, 20);

        assert!(
            screen.contains("No plan found. Please write your plan to the plan file first."),
            "{screen}"
        );
    }

    #[test]
    fn entering_plan_mode_is_asked_in_claude_codes_words() {
        let mut app = app().with_control(Arc::new(Modes));
        app.send("go".into());
        app.on_event(&plan_request(Topic::EnterPlan));

        let screen = screen(&mut app, 100, 20);

        assert!(screen.contains("Enter plan mode?"), "{screen}");
        assert!(screen.contains("No code changes will be made"), "{screen}");
        assert!(screen.contains("❯ 1. Yes, enter plan mode"), "{screen}");
        assert!(
            screen.contains("  2. No, start implementing now"),
            "{screen}"
        );
    }

    #[test]
    fn a_big_task_is_offered_to_hand_off_with_continue_here_recommended() {
        let mut app = app().with_control(Arc::new(Modes));
        app.send("go".into());
        app.on_event(&plan_request(Topic::Delegation {
            title: "Port the store to SQLite".into(),
            reason: "It spans twelve files and three migrations.".into(),
            intention: "Port the store to SQLite.".into(),
        }));

        let screen = screen(&mut app, 100, 20);

        assert!(screen.contains("Hand off to autonomous work?"), "{screen}");
        assert!(screen.contains("Port the store to SQLite"), "{screen}");
        assert!(screen.contains("twelve files"), "{screen}");
        assert!(
            screen.contains("❯ 1. Hand off to autonomous work"),
            "{screen}"
        );
        assert!(
            screen.contains("  2. Continue here (recommended)"),
            "{screen}"
        );
    }

    #[test]
    fn a_question_replaces_the_input_with_the_call_and_the_three_choices() {
        let mut app = asking();

        let screen = screen(&mut app, 80, 16);

        assert!(screen.contains("Bash"), "{screen}");
        assert!(screen.contains("  cargo test --lib"), "{screen}");
        assert!(screen.contains("Bash commands need approval"), "{screen}");
        assert!(screen.contains("❯ 1. Yes"), "{screen}");
        assert!(
            screen.contains("  2. Yes, and don't ask again for cargo test commands in /work"),
            "{screen}"
        );
        assert!(
            screen.contains("  3. No, and tell tmrw what to do differently"),
            "{screen}"
        );
        assert!(
            !screen.contains(" of "),
            "one question has no count: {screen}"
        );
    }

    #[test]
    fn the_queue_and_the_asking_agent_show_in_the_title() {
        let mut app = asking();
        app.on_event(&request("perm-2", Some("Explore")));

        let first = screen(&mut app, 80, 16);
        app.apply(Action::Submit);
        let second = screen(&mut app, 80, 16);

        assert!(first.contains("Bash · 1 of 2"), "{first}");
        assert!(second.contains("Asked by ● Explore (subagent)"), "{second}");
        assert!(!second.contains(" of "), "{second}");
    }

    #[test]
    fn the_selection_moves_and_the_instruction_field_opens_on_no() {
        let mut app = asking();
        app.apply(Action::Down);
        assert!(screen(&mut app, 80, 16).contains("❯ 2. Yes, and don't"));

        app.apply(Action::Insert('3'));
        app.apply(Action::Paste("use --lib".into()));
        let screen = screen(&mut app, 80, 16);

        assert!(
            screen.contains("Tell tmrw what to do instead: use --lib"),
            "{screen}"
        );
    }

    #[test]
    fn the_status_shows_the_mode_while_a_turn_runs() {
        let mut app = app().with_control(Arc::new(Modes));
        app.send("go".into());
        app.apply(Action::CycleMode);

        let screen = screen(&mut app, 100, 10);

        let footer = status_row(&screen);
        assert!(footer.starts_with("● working · Plan"), "{screen}");
        assert!(!footer.contains("claude-sonnet-4-5"), "{screen}");
        assert!(screen.contains("esc to interrupt"), "{screen}");
        assert_eq!(
            status_colour(&mut app, "● working"),
            Some(app.theme().working)
        );
    }

    #[test]
    fn a_dialog_in_a_short_terminal_keeps_the_choices() {
        let mut app = asking();

        let screen = screen(&mut app, 60, 8);

        assert!(screen.contains("1. Yes"), "{screen}");
        assert!(screen.contains("3. No, and tell"), "{screen}");
    }

    #[test]
    fn a_terminal_without_room_draws_without_panicking() {
        let mut app = app();
        app.apply(Action::Paste("a\nb".into()));
        app.on_event(&text("hello"));

        for (width, height) in [(0, 0), (1, 1), (3, 2), (80, 3)] {
            screen(&mut app, width, height);
        }
        let mut asking = asking();
        for (width, height) in [(0, 0), (1, 1), (3, 2), (80, 3)] {
            screen(&mut asking, width, height);
        }
    }

    #[test]
    fn control_characters_from_the_model_never_reach_the_screen() {
        let mut app = app();
        app.on_event(&text("red \u{1b}[31mtext"));

        let screen = screen(&mut app, 40, 8);

        assert!(screen.contains("red [31mtext"), "{screen}");
        assert!(!screen.contains('\u{1b}'));
    }

    /// The colour of the first cell of the first row that holds `needle`.
    fn color_of(app: &mut App, needle: &str) -> Option<ratatui::style::Color> {
        let (width, height) = (80, 12);
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| render(app, frame)).unwrap();
        let buffer = terminal.backend().buffer().clone();
        (0..height).find_map(|y| {
            let row: String = (0..width).map(|x| buffer[(x, y)].symbol()).collect();
            let at = row.find(needle)?;
            let x = row[..at].chars().count() as u16;
            buffer[(x, y)].fg.into()
        })
    }

    #[derive(Debug)]
    struct Silent;

    impl crate::shell::Shell for Silent {
        fn run(&self, _command: &str) -> futures::future::BoxFuture<'static, ShellOutput> {
            unreachable!("the view never runs a command")
        }
    }

    fn command_screen(output: Option<ShellOutput>) -> String {
        let mut app = app().with_shell(Arc::new(Silent));
        type_command(&mut app, "ls -l");
        if let Some(output) = output {
            app.finish_shell(output);
        }
        screen(&mut app, 60, 10)
    }

    fn type_command(app: &mut App, command: &str) {
        for ch in format!("!{command}").chars() {
            app.apply(Action::Insert(ch));
        }
        app.apply(Action::Submit);
    }

    #[test]
    fn a_command_shows_after_a_bang_then_its_output_under_it() {
        let running = command_screen(None);
        assert!(running.contains("! ls -l"), "{running}");
        assert!(running.contains("running…"), "{running}");

        let done = command_screen(Some(ShellOutput {
            ok: true,
            text: "total 0\nfile\n".into(),
        }));
        assert!(done.contains("! ls -l"), "{done}");
        assert!(done.contains("  total 0"), "{done}");
        assert!(!done.contains("running…"), "{done}");

        let silent = command_screen(Some(ShellOutput {
            ok: true,
            text: String::new(),
        }));
        assert!(!silent.contains("(no output)"), "{silent}");
    }

    #[test]
    fn a_long_output_is_cut_and_says_how_much() {
        let text: String = (0..COMMAND_ROWS + 5)
            .map(|n| format!("line {n}\n"))
            .collect();
        let mut app = app().with_shell(Arc::new(Silent));
        type_command(&mut app, "seq");
        app.finish_shell(ShellOutput { ok: true, text });

        let screen = screen(&mut app, 60, 60);

        assert!(screen.contains("… 5 more rows"), "{screen}");
        assert!(
            !screen.contains(&format!("line {COMMAND_ROWS}")),
            "{screen}"
        );
    }

    #[test]
    fn the_effort_stays_off_the_screen_and_in_status() {
        let mut app = app();
        app.set_effort(tmrw_provider::Effort::XHigh);

        assert!(!screen(&mut app, 80, 8).contains("● xhigh"));
        for ch in "/status".chars() {
            app.apply(Action::Insert(ch));
        }
        app.apply(Action::Submit);
        assert!(screen(&mut app, 80, 16).contains("Effort: xhigh"));
    }

    #[test]
    fn the_sessions_that_wait_turn_the_footer_to_waiting_for_you() {
        let mut app = app();
        app.on_event(&Event::Checkout {
            session_id: session(),
            checkout: tmrw_core::Checkout::new("slot-1".into(), Some("main".into()), 0, 0),
        });
        let waits = |titles: &[&str]| Event::Waiting {
            session_id: session(),
            sessions: titles
                .iter()
                .map(|title| tmrw_core::WaitingSession::new((*title).into(), 0))
                .collect(),
        };

        app.on_event(&waits(&["fix the parser"]));
        let one = screen(&mut app, 100, 8);
        assert!(status_row(&one).starts_with("● waiting for you"), "{one}");

        app.on_event(&waits(&["a", "b"]));
        assert!(status_row(&screen(&mut app, 100, 8)).starts_with("● waiting for you"));

        app.on_event(&waits(&[]));
        assert!(!screen(&mut app, 100, 8).contains("slot-1"));
    }

    #[test]
    fn what_the_status_command_printed_shows_at_the_right_of_the_footer() {
        let mut app = app().with_status_command(crate::statusline::StatusCommand::new("x"));
        let plain = screen(&mut app, 80, 8);
        assert!(status_row(&plain).starts_with("○ ready · Ask"), "{plain}");

        app.take_status_request().expect("a first run is due");
        app.finish_status(Some(crate::statusline::Styled::parse("branch main")));

        let custom = screen(&mut app, 80, 8);
        let footer = status_row(&custom);
        assert!(footer.starts_with("○ ready "), "{custom}");
        assert!(footer.ends_with(" branch main"), "at the right: {custom}");

        app.update(Update::Status(None));
        app.apply(Action::Insert('a'));
        app.apply(Action::Submit);
        let working = screen(&mut app, 80, 8);
        assert!(
            status_row(&working).ends_with(" branch main"),
            "it stays while a turn runs: {working}"
        );
    }

    /// A host whose models hold 10k tokens.
    #[derive(Debug)]
    struct SmallWindow;

    impl crate::host::SessionHost for SmallWindow {
        fn models(&self) -> Vec<String> {
            Vec::new()
        }

        fn sessions(&self) -> Result<Vec<crate::host::SessionEntry>, String> {
            Ok(Vec::new())
        }

        fn context_window(&self, _model: &str) -> Option<u64> {
            Some(10_000)
        }

        fn open(
            &self,
            _switch: crate::host::Switch,
        ) -> futures::future::BoxFuture<'static, Result<crate::host::Opened, String>> {
            Box::pin(async { Err(String::new()) })
        }
    }

    /// A host whose folder has two other sessions.
    #[derive(Debug)]
    struct Recent;

    impl crate::host::SessionHost for Recent {
        fn models(&self) -> Vec<String> {
            Vec::new()
        }

        fn sessions(&self) -> Result<Vec<crate::host::SessionEntry>, String> {
            let now = narration::now_ms();
            Ok(["fix the date parser", "add the --agents flag"]
                .iter()
                .enumerate()
                .map(|(at, title)| crate::host::SessionEntry {
                    id: format!("s{at}"),
                    title: (*title).into(),
                    last_active_ms: now - (at as i64 + 2) * 3_600_000,
                    pr: None,
                })
                .collect())
        }

        fn open(
            &self,
            _switch: crate::host::Switch,
        ) -> futures::future::BoxFuture<'static, Result<crate::host::Opened, String>> {
            Box::pin(async { Err(String::new()) })
        }
    }

    #[test]
    fn the_welcome_is_a_point_of_resumption() {
        let mut app = app().with_host(Arc::new(Recent));
        app.on_event(&Event::Checkout {
            session_id: session(),
            checkout: tmrw_core::Checkout::new("slot-1".into(), Some("main".into()), 2, 3),
        });
        app.on_event(&Event::Waiting {
            session_id: session(),
            sessions: vec![tmrw_core::WaitingSession::new("tests".into(), 0)],
        });

        let shown = screen(&mut app, 80, 20);

        assert!(shown.contains("/work (main)\n"), "{shown}");
        assert!(shown.contains("● tests waits for you · "), "{shown}");
        assert!(shown.contains("\nResume\n"), "{shown}");
        let chosen = shown
            .lines()
            .find(|row| row.contains("❯ fix the date parser"))
            .expect("the last session is chosen");
        assert!(chosen.ends_with("2 h ago"), "{shown}");
        assert!(shown.contains("\n  add the --agents flag"), "{shown}");
        assert!(shown.contains("enter resume · ↑↓ choose"), "{shown}");
        assert_eq!(
            background_of(&mut app, "❯ fix the date parser"),
            Some(app.theme().selection)
        );
    }

    #[test]
    fn enter_resumes_the_chosen_session_and_typing_leaves_the_list_aside() {
        let mut chosen = app().with_host(Arc::new(Recent));
        chosen.apply(Action::Down);
        chosen.apply(Action::Submit);
        assert_eq!(
            chosen.take_switch(),
            Some(crate::host::Switch::Resume("s1".into()))
        );

        let mut typed = app().with_host(Arc::new(Recent));
        typed.apply(Action::Insert('a'));
        assert!(!screen(&mut typed, 80, 20).contains("enter resume"));
        let sent = typed.apply(Action::Submit);
        assert!(sent.is_some(), "the input is sent");
        assert_eq!(typed.take_switch(), None);
        assert!(!screen(&mut typed, 80, 20).contains("Resume"));
    }

    fn background_of(app: &mut App, needle: &str) -> Option<ratatui::style::Color> {
        let mut terminal = Terminal::new(TestBackend::new(80, 20)).unwrap();
        terminal.draw(|frame| render(app, frame)).unwrap();
        let buffer = terminal.backend().buffer();
        (0..20).find_map(|y| {
            let row: String = (0..80).map(|x| buffer[(x, y)].symbol()).collect();
            let at = row.find(needle)?;
            let x = row[..at].chars().count() as u16;
            Some(buffer[(x, y)].bg)
        })
    }

    fn answered(app: &mut App, input_tokens: u64) {
        app.on_event(&Event::AssistantMessage {
            session_id: session(),
            message: Message {
                role: Role::Assistant,
                content: vec![ContentBlock::text("ok")],
            },
            usage: tmrw_provider::Usage {
                input_tokens,
                output_tokens: 10,
                ..tmrw_provider::Usage::default()
            },
            stop_reason: StopReason::EndTurn,
            api_ms: 1,
            effort: None,
        });
    }

    /// The status row of a screen: the one under the second rule that frames the input.
    fn status_row(screen: &str) -> &str {
        let rows: Vec<&str> = screen.split('\n').collect();
        let second = rows
            .iter()
            .enumerate()
            .filter(|(_, row)| row.starts_with('─'))
            .nth(1)
            .map_or(rows.len() - 1, |(at, _)| at);
        rows.get(second + 1).copied().unwrap_or_default()
    }

    /// The colour of the first cell of `text` on the status row.
    fn status_colour(app: &mut App, text: &str) -> Option<ratatui::style::Color> {
        let backend = TestBackend::new(120, 8);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|frame| render(app, frame)).unwrap();
        let buffer = terminal.backend().buffer();
        let rows: Vec<String> = (0..8)
            .map(|y| (0..120).map(|x| buffer[(x, y)].symbol()).collect())
            .collect();
        let status = rows
            .iter()
            .enumerate()
            .filter(|(_, row)| row.starts_with('─'))
            .nth(1)
            .map(|(at, _)| at + 1)?;
        let at = rows[status].find(text)?;
        let x = rows[status][..at].chars().count() as u16;
        buffer[(x, status as u16)].fg.into()
    }

    #[test]
    fn the_context_shows_in_the_status_only_amber_from_85() {
        let mut app = app().with_host(Arc::new(SmallWindow));
        answered(&mut app, 6_000);
        assert!(
            !screen(&mut app, 120, 8).contains("ctx"),
            "{}",
            screen(&mut app, 120, 8)
        );

        answered(&mut app, 6_100);
        assert!(!screen(&mut app, 120, 8).contains("ctx"), "a calm footer");
        answered(&mut app, 8_600);
        assert_eq!(
            status_colour(&mut app, "ctx 86%"),
            Some(Theme::default().warn)
        );
        answered(&mut app, 9_500);
        assert_eq!(
            status_colour(&mut app, "ctx 95%"),
            Some(Theme::default().error)
        );
    }

    fn quota(app: &mut App, utilization: f64, reset_in: u64) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let quota = tmrw_provider::Quota {
            updated_at: 0,
            status: "allowed".into(),
            claim: None,
            reset: None,
            five_hour: Some(tmrw_provider::Window {
                utilization,
                reset: Some(now + reset_in),
                status: None,
            }),
            seven_day: None,
            overage_status: None,
        };
        app.on_event(&Event::Quota {
            session_id: session(),
            windows: tmrw_core::WindowPace::of(&quota, now),
            quota: Box::new(quota.clone()),
        });
    }

    #[test]
    fn the_quota_left_turns_amber_under_20_percent() {
        let mut app = app();
        // Half the time gone, 30 % used: on pace, under the threshold.
        quota(&mut app, 0.3, 9_000);
        assert!(screen(&mut app, 120, 8).contains("70% left"));

        // Two hours gone, 86 % used: under 20 % left, in amber.
        quota(&mut app, 0.86, 3 * 3600);
        let screen = screen(&mut app, 120, 8);
        assert!(screen.contains("14% left"), "{screen}");
        assert_eq!(
            status_colour(&mut app, "14% left"),
            Some(Theme::default().warn)
        );
    }

    #[derive(Debug)]
    struct Held(Option<u64>);

    impl crate::host::Accounting for Held {
        fn standing(&self) -> Option<crate::host::Standing> {
            Some(crate::host::Standing {
                account: "perso".into(),
                five_hour_left: 12,
                seven_day_left: 64,
                resumes_at: self.0,
                switch_to: None,
            })
        }
    }

    #[test]
    fn the_footer_shows_the_tightest_window_and_the_reopening() {
        let mut open = app().with_accounting(std::sync::Arc::new(Held(None)));
        let shown = screen(&mut open, 140, 8);
        assert!(status_row(&shown).contains("12% left"), "{shown}");
        assert!(!shown.contains("resumes at"), "{shown}");
        let mut held = app().with_accounting(std::sync::Arc::new(Held(Some(1_800_000_000))));
        let shown = screen(&mut held, 140, 8);
        assert!(shown.contains("resumes at "), "{shown}");
    }

    #[derive(Debug)]
    struct Offered;

    impl crate::host::Accounting for Offered {
        fn standing(&self) -> Option<crate::host::Standing> {
            Some(crate::host::Standing {
                account: "perso".into(),
                five_hour_left: 10,
                seven_day_left: 60,
                resumes_at: None,
                switch_to: Some("pro".into()),
            })
        }
    }

    #[test]
    fn the_status_line_offers_the_account_with_room_and_a_key_takes_it() {
        let mut app = app().with_accounting(std::sync::Arc::new(Offered));
        let shown = screen(&mut app, 160, 8);
        assert!(shown.contains("meta+s: switch to pro"), "{shown}");
        assert_eq!(
            app.exit(),
            crate::host::Exit::Closed,
            "offered, not imposed"
        );

        app.apply(Action::SwitchAccount);

        assert_eq!(app.exit(), crate::host::Exit::SwitchAccount);
        assert_eq!(app.account_switch(), Some("pro"));
    }

    #[derive(Debug)]
    struct Stopped;

    impl crate::host::PilotWatch for Stopped {
        fn stop(&self) -> Option<String> {
            Some("pilot stopped: a question waits for you".into())
        }
    }

    #[test]
    fn the_line_over_the_input_says_why_the_pilot_stopped() {
        let mut quiet = app();
        assert!(!screen(&mut quiet, 120, 8).contains("pilot stopped"));
        let mut stopped = app().with_pilot_watch(std::sync::Arc::new(Stopped));
        let shown = screen(&mut stopped, 120, 8);
        assert!(
            shown.contains("pilot stopped: a question waits for you"),
            "{shown}"
        );
    }

    #[test]
    fn usage_shows_the_bar_of_a_window_with_where_the_pace_would_be() {
        let mut app = app();
        // Two hours gone of five (40 %), 60 % used.
        quota(&mut app, 0.6, 3 * 3600);
        for ch in "/usage".chars() {
            app.apply(Action::Insert(ch));
        }
        app.apply(Action::Submit);

        let screen = screen(&mut app, 120, 12);

        assert!(
            screen.contains("5h ██████|███░░░░░░ 60%  reset "),
            "{screen}"
        );
    }

    #[test]
    fn ctrl_t_shows_the_plan_step_by_step_with_times_and_agents() {
        let mut app = app();
        team_at_work(&mut app);
        let steps = serde_json::json!([
            {"text": "Find the crash", "state": "done", "took": 180, "proofs": [{"kind": "commit", "sha": "1a2b3c4"}]},
            {"text": "Read the logs", "state": "done", "took": 20},
            {"text": "Fixing half-hour offsets", "state": "running", "agent": "tests"},
            {"text": "Check the callers", "state": "pending"},
        ]);
        app.on_event(&Event::Plan {
            session_id: session(),
            steps: serde_json::from_value(steps).unwrap(),
        });
        app.apply(Action::Details);

        let screen = screen(&mut app, 80, 30);

        let row = |start: &str| {
            screen
                .lines()
                .find(|row| row.starts_with(start))
                .unwrap_or_else(|| panic!("{start}: {screen}"))
                .trim_end()
                .to_owned()
        };
        row("Plan");
        assert!(row("✓ Find the crash").ends_with("3m"), "{screen}");
        assert!(
            row("? Read the logs").ends_with("not verified"),
            "a step done with no proof: {screen}"
        );
        assert!(
            row("◒ Fixing half-hour offsets").ends_with("tests"),
            "{screen}"
        );
        assert_eq!(row("☐ Check the callers"), "☐ Check the callers");
        assert!(row("● explore  finding the other callers").ends_with("working"));
        app.apply(Action::Details);
        assert!(!screen_of(&mut app, 80).contains("ctrl+t closes"));
        app.apply(Action::Todos);
        let todos = screen_of(&mut app, 80);
        assert!(todos.contains("Plan · 2/4"), "{todos}");
        assert!(todos.contains("✓ Find the crash"), "{todos}");
    }

    #[test]
    fn the_footer_hides_the_model_and_the_branch_and_the_help_lists_eight_shortcuts() {
        let mut app = app();
        app.on_event(&Event::Checkout {
            session_id: session(),
            checkout: tmrw_core::Checkout::new("slot-1".into(), Some("parity/x".into()), 2, 3),
        });
        let calm = screen(&mut app, 100, 12);
        assert!(!status_row(&calm).contains("parity/x"), "{calm}");
        assert!(!status_row(&calm).contains("sonnet"), "{calm}");

        app.apply(Action::Insert('?'));
        let help = screen(&mut app, 100, 14);

        assert!(help.contains("Shortcuts"), "{help}");
        for key in [
            "Enter",
            "Shift+Enter",
            "Ctrl+A",
            "Ctrl+Q",
            "Esc",
            "Shift+Tab",
            "?",
        ] {
            assert!(help.contains(key), "{key}: {help}");
        }
        assert!(help.contains("Everything here is also possible by asking me."));
        assert!(help.contains("Esc to close"), "{help}");
        // Two columns at 100: the first row holds two shortcuts.
        let first = help
            .lines()
            .find(|row| row.contains("Send"))
            .unwrap_or_default();
        assert!(first.contains("Stop what I'm doing"), "{help}");
        let mut small = self::app();
        small.apply(Action::Insert('?'));
        let narrow = screen(&mut small, 60, 16);
        let first = narrow
            .lines()
            .find(|row| row.contains("Send"))
            .unwrap_or_default();
        assert!(!first.contains("Stop"), "{narrow}");
        assert!(narrow.contains("Or just ask me."), "{narrow}");
    }

    #[test]
    fn the_footer_keeps_two_keys_at_100_columns_and_one_at_60() {
        for (width, keys) in [(100, "Ctrl+A agents · ? help"), (60, "? help")] {
            let mut app = app();
            let shown = screen(&mut app, width, 10);
            let footer = status_row(&shown);
            assert!(footer.ends_with(keys), "{width}: {shown}");
            assert!(
                width != 60 || !footer.contains("Ctrl+A"),
                "{width}: {shown}"
            );
            assert!(footer.width() <= width as usize, "{width}: {shown}");
        }
    }

    #[test]
    fn the_footer_says_working_with_the_profile_in_both_widths() {
        for width in [100, 60] {
            let mut app = app();
            app.send("go".into());
            let shown = screen(&mut app, width, 10);
            assert!(
                status_row(&shown).starts_with("● working · Ask"),
                "{width}: {shown}"
            );
        }
    }

    #[test]
    fn the_start_screen_greets_and_reminds_the_keys_at_100_and_60_columns() {
        for (width, reminder) in [
            (100, "/ commands · ? shortcuts · Ctrl+A agents"),
            (60, "/ · ? · Ctrl+A"),
        ] {
            let mut app = app();
            let shown = screen(&mut app, width, 14);
            assert!(shown.contains("Welcome back"), "{width}: {shown}");
            assert!(shown.contains(reminder), "{width}: {shown}");
            assert!(shown.contains("› Tell me what to do…"), "{width}: {shown}");
            assert!(
                shown.lines().all(|row| row.width() <= width as usize),
                "{width}: {shown}"
            );
        }
    }

    #[test]
    fn the_status_page_says_everything_is_running_well_in_plain_words() {
        let mut app = app();
        for ch in "/status".chars() {
            app.apply(Action::Insert(ch));
        }
        app.apply(Action::Submit);
        let shown = screen(&mut app, 60, 20);
        assert!(shown.contains("✓ Everything is running well"), "{shown}");
        assert!(shown.contains("Autopilot"), "{shown}");
        assert!(shown.contains("Ask"), "{shown}");
        for banned in ["framing", "scoping", "objective", "slug", "node"] {
            assert!(!shown.to_lowercase().contains(banned), "{banned}: {shown}");
        }
    }

    #[test]
    fn nothing_stands_over_the_input_and_the_agents_hang_under_the_status_line() {
        let mut app = app();
        app.send("go".into());
        app.on_event(&tool_call(
            "t",
            "Task",
            serde_json::json!({"subagent_type": "explore", "description": "map the parser"}),
        ));

        let rows: Vec<String> = screen(&mut app, 80, 45)
            .split('\n')
            .map(str::to_owned)
            .collect();

        let rule = |row: &String| row.starts_with('─');
        let top = rows.iter().position(rule).expect("top rule");
        let status = top + 3;
        assert!(rows[top + 1].starts_with('›'), "{rows:?}");
        assert!(rule(&rows[top + 2]), "{rows:?}");
        assert!(rows[status].starts_with("● working"), "{rows:?}");
        let agent = rows
            .iter()
            .position(|row| row.starts_with("● explore  map the parser"))
            .expect("agent row");
        assert!(agent > status, "{rows:?}");
        assert!(
            rows[top.saturating_sub(1)..top]
                .iter()
                .all(|row| !row.contains("working") && !row.contains("explore")),
            "{rows:?}"
        );
    }

    #[test]
    fn calls_in_a_row_stack_into_one_line_that_an_edit_or_an_answer_cuts() {
        let mut app = app();
        app.send("work".into());
        let calls = [
            ("a", "Read", serde_json::json!({"file_path": "src/a.rs"})),
            ("b", "Read", serde_json::json!({"file_path": "src/b.rs"})),
            ("c", "Read", serde_json::json!({"file_path": "src/c.rs"})),
            ("d", "Bash", serde_json::json!({"command": "cargo check"})),
            ("e", "Bash", serde_json::json!({"command": "cargo test"})),
            (
                "f",
                "Edit",
                serde_json::json!({"file_path": "src/z.rs", "old_string": "a", "new_string": "b"}),
            ),
        ];
        for (id, name, input) in calls {
            app.on_event(&tool_call(id, name, input));
            app.on_event(&tool_result(id, "ok", false));
        }
        app.on_event(&text("Done."));
        app.on_event(&tool_call(
            "g",
            "Bash",
            serde_json::json!({"command": "git status"}),
        ));
        app.on_event(&tool_result("g", "ok", false));
        app.on_event(&tool_call(
            "h",
            "Bash",
            serde_json::json!({"command": "git log"}),
        ));
        app.on_event(&tool_result("h", "ok", false));

        let folded = screen(&mut app, 100, 24);

        assert!(
            folded.contains("⏺ Read 3 files, ran 2 commands (ctrl+o to expand)"),
            "{folded}"
        );
        assert!(
            folded.contains("⏺ Ran 2 commands (ctrl+o to expand)"),
            "{folded}"
        );
        assert!(folded.contains("Done."), "{folded}");
        assert!(!folded.contains("cargo test"), "{folded}");
        app.apply(Action::Transcript);
        let open = screen(&mut app, 100, 40);
        assert!(!open.contains("Ran 2 commands"), "{open}");
        assert!(open.contains("cargo test"), "{open}");
    }

    #[test]
    fn the_story_has_no_margin_at_the_left() {
        let mut app = app();
        app.send("look".into());
        app.on_event(&tool_call(
            "a",
            "Read",
            serde_json::json!({"file_path": "src/a.rs"}),
        ));
        app.on_event(&tool_result("a", "x", false));

        let screen = screen(&mut app, 80, 12);

        assert!(
            screen.split('\n').any(|row| row.starts_with("⏺ ")),
            "{screen}"
        );
    }

    #[test]
    fn model_labels_keep_the_family_and_the_version() {
        assert_eq!(model_label("claude-sonnet-4-5"), "sonnet 4.5");
        assert_eq!(model_label("claude-opus-4-7-20260101"), "opus 4.7");
        assert_eq!(model_label("gpt-5"), "gpt-5");
        assert_eq!(model_label("o3"), "o3");
        assert_eq!(model_label("gemini-2.5-pro"), "gemini-2.5-pro");
    }

    #[test]
    fn the_theme_colours_the_failures_and_the_notices() {
        let failed = |theme: Theme| {
            let mut app = app().with_theme(theme).with_shell(Arc::new(Silent));
            type_command(&mut app, "false");
            app.finish_shell(ShellOutput {
                ok: false,
                text: "boom".into(),
            });
            color_of(&mut app, "boom")
        };

        let dark = Theme::named("dark").unwrap();
        let colour_blind = Theme::named("dark-daltonized").unwrap();
        assert_eq!(failed(dark), Some(dark.error));
        assert_eq!(failed(colour_blind), Some(colour_blind.error));
        assert_ne!(failed(dark), failed(colour_blind));
    }

    fn option(label: &str, preview: Option<&str>) -> tmrw_core::InquiryOption {
        tmrw_core::InquiryOption {
            label: label.into(),
            description: format!("about {}", label.trim_end_matches(" (Recommended)")),
            preview: preview.map(str::to_owned),
            undo: None,
        }
    }

    fn inquiry(id: &str, agent: Option<&str>, questions: &[(&str, &str, bool)]) -> Event {
        Event::PermissionRequest {
            session_id: session(),
            id: id.into(),
            question: Question {
                tool: "AskUserQuestion".into(),
                agent: agent.map(str::to_owned),
                topic: Topic::Inquiry(
                    tmrw_core::Inquiry::new(
                        questions
                            .iter()
                            .map(|(question, header, previews)| tmrw_core::InquiryQuestion {
                                question: (*question).into(),
                                header: (*header).into(),
                                options: vec![
                                    option("Yes (Recommended)", previews.then_some("fn yes() {}")),
                                    option("No", previews.then_some("fn no() {}")),
                                ],
                                multi_select: false,
                            })
                            .collect(),
                    )
                    .unwrap(),
                ),
            },
            call: None,
            agent: None,
        }
    }

    #[test]
    fn sixteen_questions_show_a_bar_of_progress_instead_of_sixteen_tabs() {
        let mut app = app();
        let names: Vec<String> = (1..=16).map(|n| format!("Question number {n}?")).collect();
        let questions: Vec<(&str, &str, bool)> = names
            .iter()
            .map(|name| (name.as_str(), "Shop", false))
            .collect();
        for (id, group) in questions.chunks(4).enumerate() {
            app.on_event(&inquiry(&format!("q{id}"), None, group));
        }
        app.settle_dialog();

        for width in [100, 60] {
            let shown = screen(&mut app, width, 30);
            assert!(shown.contains("█░░░░░░░░░░░░░░░  1 of 16"), "{shown}");
            assert!(!shown.contains("☐ Shop"), "{shown}");
            assert!(
                shown.lines().all(|row| row.width() <= width as usize),
                "{shown}"
            );
        }
        app.apply(Action::Insert('1'));
        assert!(
            screen(&mut app, 100, 30).contains("██░░░░░░░░░░░░░░  2 of 16"),
            "the bar moves with the answers"
        );
    }

    #[test]
    fn the_questions_of_an_agent_come_in_tabs_with_the_recommendation_and_the_origin() {
        let mut app = app();
        team_at_work(&mut app);
        app.on_event(&inquiry(
            "q",
            Some("tests"),
            &[
                ("Cover the 45 minute zones?", "Zones", false),
                ("Check the CLI flag?", "Flag", false),
            ],
        ));
        app.settle_dialog();

        let screen = screen(&mut app, 110, 45);

        assert!(
            screen.contains("←   ☐ Zones   ☐ Flag   ✔ Submit   →"),
            "{screen}"
        );
        assert!(
            screen
                .contains("Asked by ● tests (subagent) · while adding zone cases · ctrl+o context"),
            "{screen}"
        );
        assert!(screen.contains("❯ 1. Yes  recommended"), "{screen}");
        assert!(!screen.contains("(Recommended)"), "{screen}");
        assert!(screen.contains("     about No"), "{screen}");
        assert!(screen.contains("› Type something."), "{screen}");
        assert!(
            screen
                .contains("tab to add a note · a to accept the 2 recommendations · Esc to cancel"),
            "{screen}"
        );
        assert!(screen.contains("tests    adding zone cases"), "{screen}");
        assert_eq!(
            row_of(&mut app, "☐ Zones").map(|(_, colour)| colour),
            Some(app.theme().selection)
        );

        app.apply(Action::Insert('2'));
        let answered = super::tests::screen(&mut app, 110, 30);
        assert!(answered.contains("☒ Zones"), "{answered}");
        app.apply(Action::Insert('1'));
        let review = super::tests::screen(&mut app, 110, 30);
        assert!(review.contains("Review your answers"), "{review}");
        assert!(review.contains("● Cover the 45 minute zones?"), "{review}");
        assert!(review.contains("  → No"), "{review}");
        assert!(review.contains("❯ 1. Submit answers"), "{review}");
    }

    #[test]
    fn a_preview_stands_beside_the_list_from_120_columns_and_under_it_below() {
        let mut app = asking_with(inquiry("q", None, &[("Which shape?", "Shape", true)]));

        let wide = screen(&mut app, 130, 30);
        let narrow = screen(&mut app, 100, 30);

        let row = wide.lines().find(|line| line.contains("❯ 1. Yes")).unwrap();
        assert!(row.ends_with("fn yes() {}"), "{wide}");
        assert!(
            !narrow
                .lines()
                .any(|line| line.contains("❯ 1. Yes") && line.contains("fn yes"))
        );
        assert!(narrow.contains("─\n  fn yes() {}"), "{narrow}");
        app.apply(Action::Down);
        assert!(screen(&mut app, 100, 30).contains("fn no() {}"));
        assert!(
            narrow.contains("Asked by the session · ctrl+o context"),
            "{narrow}"
        );
    }

    fn asking_with(event: Event) -> App {
        let mut app = app();
        app.send("go".into());
        app.on_event(&event);
        app.settle_dialog();
        app
    }

    #[test]
    fn a_question_that_comes_while_the_user_types_is_announced_over_the_input() {
        let mut app = app();
        team_at_work(&mut app);
        "also check".chars().for_each(|ch| {
            app.apply(Action::Insert(ch));
        });
        app.on_event(&inquiry(
            "q",
            Some("tests"),
            &[("A?", "A", false), ("B?", "B", false)],
        ));

        let screen = screen(&mut app, 100, 45);
        assert!(
            screen.contains("● tests asks 2 questions · enter to answer"),
            "{screen}"
        );
        assert!(screen.contains("› also check"), "{screen}");
        assert!(screen.contains("tests    adding zone cases"), "{screen}");

        app.apply(Action::Insert('!'));
        assert_eq!(app.composer().text(), "also check!", "the typing goes on");
        app.apply(Action::OpenQuestions);
        assert!(app.dialog().form().is_some());
        assert_eq!(app.composer().text(), "also check!", "the draft stays");
        assert!(super::tests::screen(&mut app, 100, 30).contains("☐ A"));
    }

    #[test]
    fn a_note_goes_with_the_answer_and_one_send_answers_every_agent() {
        let mut app = app();
        app.send("go".into());
        app.on_event(&inquiry("t", Some("tests"), &[("A?", "A", false)]));
        app.on_event(&inquiry("e", Some("explore"), &[("B?", "B", false)]));
        app.settle_dialog();
        let screen_text = screen(&mut app, 100, 30);
        assert!(screen_text.contains("☐ tests: A"), "{screen_text}");
        assert!(screen_text.contains("☐ explore: B"), "{screen_text}");

        app.apply(Action::Complete);
        "only here".chars().for_each(|ch| {
            app.apply(Action::Insert(ch));
        });
        assert!(screen(&mut app, 100, 30).contains("✎ only here"));
        app.apply(Action::Submit);
        app.apply(Action::Insert('2'));
        let commands = app.commands(Action::Submit);

        let [
            Command::Permission {
                id,
                answer: Answer::Replied { replies, notes },
            },
            rest @ ..,
        ] = commands.as_slice()
        else {
            panic!("{commands:?}");
        };
        assert_eq!(id, "t");
        assert_eq!(
            replies["A?"],
            tmrw_core::Reply::Picked(vec!["Yes (Recommended)".into()])
        );
        assert_eq!(notes["A?"], "only here");
        assert!(matches!(
            rest,
            [Command::Permission { id, answer: Answer::Replied { .. } }] if id == "e"
        ));
        assert!(!app.dialog().is_open());
    }

    #[test]
    fn ctrl_o_shows_the_story_behind_a_question_and_escape_comes_back_to_it() {
        let mut app = asking_with(inquiry("q", None, &[("A?", "A", false)]));
        app.apply(Action::Transcript);
        assert!(app.shows_transcript());
        app.apply(Action::Down);
        assert!(app.dialog().form().is_some(), "the keys went to the story");
        app.apply(Action::Interrupt);
        assert!(!app.shows_transcript());
        assert!(app.dialog().form().is_some());
    }

    /// A host that counts the « go » it is asked for.
    #[derive(Debug, Default)]
    struct GoHost(std::sync::atomic::AtomicUsize);

    impl crate::host::SessionHost for GoHost {
        fn models(&self) -> Vec<String> {
            Vec::new()
        }

        fn sessions(&self) -> Result<Vec<crate::host::SessionEntry>, String> {
            Ok(Vec::new())
        }

        fn open(
            &self,
            _switch: crate::host::Switch,
        ) -> futures::future::BoxFuture<'static, Result<crate::host::Opened, String>> {
            Box::pin(async { Err("not in this test".to_owned()) })
        }

        fn pilot_next(&self) -> Result<crate::host::Pilot, String> {
            self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            Ok(crate::host::Pilot {
                project: "/work".into(),
                on: true,
                stop: None,
            })
        }
    }

    #[test]
    fn enter_on_an_empty_input_opens_the_question_first_and_says_go_when_all_is_quiet() {
        let host = Arc::new(GoHost::default());
        let gone = || host.0.load(std::sync::atomic::Ordering::Relaxed);
        let mut first = app().with_host(host.clone());
        first.apply(Action::Submit);
        assert_eq!(gone(), 1, "nothing waits, nothing runs: go");

        let mut asked = app().with_host(host.clone());
        team_at_work(&mut asked);
        asked.apply(Action::Insert('x'));
        asked.on_event(&inquiry("q", Some("tests"), &[("A?", "A", false)]));
        asked.apply(Action::ClearInput);
        asked.apply(Action::Submit);
        assert!(asked.dialog().form().is_some(), "the question first");
        assert_eq!(gone(), 1);

        let mut busy = app().with_host(host.clone());
        team_at_work(&mut busy);
        busy.apply(Action::Submit);
        assert_eq!(gone(), 1, "the team at work: no go");
    }

    /// Texts no layout expects: one word of 2 000 cells, a deep path, a URL, wide characters.
    fn extremes() -> [String; 4] {
        [
            "x".repeat(2000),
            format!("/home/me/{}file.rs", "very-deep-directory/".repeat(40)),
            format!(
                "https://example.com/{}?q={}",
                "segment/".repeat(60),
                "y".repeat(200)
            ),
            "漢字のテキスト".repeat(120),
        ]
    }

    /// The screen at `width`, checked cell by cell: no wide character is cut at the right edge.
    fn whole_screen(app: &mut App, width: u16, height: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| render(app, frame)).unwrap();
        let buffer = terminal.backend().buffer().clone();
        for y in 0..height {
            let last = buffer[(width - 1, y)].symbol();
            assert!(
                unicode_width::UnicodeWidthStr::width(last) <= 1,
                "a wide character is cut at the edge of row {y} at {width} columns"
            );
        }
        screen(app, width, height)
    }

    #[test]
    fn extreme_texts_keep_the_conversation_the_dialogs_and_the_footer_within_the_width() {
        for width in [60, 200] {
            for text in extremes() {
                let mut app = app();
                app.send(text.clone());
                app.on_event(&super::tests::text(&text));
                app.on_event(&tool_call(
                    "t1",
                    "Bash",
                    serde_json::json!({ "command": text }),
                ));
                app.on_event(&tool_result("t1", &text, true));
                app.on_event(&tool_call(
                    "t2",
                    "Read",
                    serde_json::json!({ "file_path": text }),
                ));
                whole_screen(&mut app, width, 40);

                app.on_event(&Event::PermissionRequest {
                    session_id: session(),
                    id: "perm-x".into(),
                    question: Question {
                        tool: "Bash".into(),
                        agent: None,
                        topic: tmrw_core::Topic::Call {
                            summary: text.clone(),
                            reason: text.clone(),
                            rule: Some(format!("Bash({text}:*)")),
                            caution: None,
                        },
                    },
                    call: None,
                    agent: None,
                });
                app.settle_dialog();
                let asked = whole_screen(&mut app, width, 40);
                assert!(asked.contains("❯ 1. Yes"), "{width}: {asked}");
                assert!(asked.contains("Esc"), "{width}: {asked}");

                let mut footer = App::new(Header {
                    model: text.clone(),
                    session_id: text.clone(),
                    permission_mode: "plan".into(),
                    cwd: text.clone(),
                    effort: None,
                });
                footer.send(text.clone());
                let shown = whole_screen(&mut footer, width, 20);
                assert!(shown.contains("working"), "{width}: {shown}");
            }
        }
    }

    #[test]
    fn extreme_questions_keep_their_choices_on_screen() {
        for width in [60, 200] {
            for text in extremes() {
                let mut app = asking_with(Event::PermissionRequest {
                    session_id: session(),
                    id: "q".into(),
                    question: Question {
                        tool: "AskUserQuestion".into(),
                        agent: None,
                        topic: Topic::Inquiry(
                            tmrw_core::Inquiry::new(vec![tmrw_core::InquiryQuestion {
                                question: text.clone(),
                                header: text.clone(),
                                options: vec![option(&text, None), option("No", None)],
                                multi_select: false,
                            }])
                            .unwrap(),
                        ),
                    },
                    call: None,
                    agent: None,
                });
                let asked = whole_screen(&mut app, width, 40);
                assert!(asked.contains("❯ 1. "), "{width}: {asked}");
                assert!(asked.contains("2. No"), "{width}: {asked}");
                assert!(asked.contains("Esc to cancel"), "{width}: {asked}");
            }
        }
    }

    /// A host whose skills, agents, commands and MCP resources all carry `text`.
    #[derive(Debug)]
    struct Extreme(String);

    impl crate::skills::SlashCommands for Extreme {
        fn knows(&self, _name: &str) -> bool {
            true
        }

        fn menu(&self) -> Vec<crate::skills::MenuCommand> {
            vec![crate::skills::MenuCommand {
                name: format!("s{}", self.0),
                summary: self.0.clone(),
                origin: crate::skills::Origin::Mcp,
            }]
        }

        fn skill_rows(&self) -> Option<Vec<crate::skills::SkillRow>> {
            Some(vec![crate::skills::SkillRow {
                name: self.0.clone(),
                source: self.0.clone(),
                tokens: 123_456_789,
                shown: crate::skills::Shown::On,
                plugin: false,
            }])
        }

        fn agent_rows(&self) -> Option<Vec<crate::agents_panel::AgentRow>> {
            Some(vec![crate::agents_panel::AgentRow {
                name: self.0.clone(),
                description: self.0.clone(),
                source: crate::agents_panel::AgentSource::Project,
                file: Some(self.0.clone().into()),
                tools: Some(vec![self.0.clone()]),
                model: Some(self.0.clone()),
                color: None,
                prompt: self.0.clone(),
            }])
        }

        fn expand(
            &self,
            _: &str,
            _: &str,
        ) -> futures::future::BoxFuture<'static, crate::skills::Expanded> {
            Box::pin(async { crate::skills::Expanded::Local(String::new()) })
        }
    }

    impl crate::mcp::McpServers for Extreme {
        fn command(&self, _args: String) {}

        fn read_resource(
            &self,
            _server: String,
            _uri: String,
        ) -> futures::future::BoxFuture<'static, Option<Result<String, String>>> {
            Box::pin(async { None })
        }

        fn resources(&self) -> Vec<(String, String)> {
            vec![(format!("srv:{}", self.0), self.0.clone())]
        }
    }

    fn typed(app: &mut App, text: &str) {
        text.chars().for_each(|ch| {
            app.apply(Action::Insert(ch));
        });
    }

    #[test]
    fn extreme_texts_keep_the_lists_and_panels_within_the_width() {
        for width in [60, 200] {
            for text in extremes() {
                let host = Arc::new(Extreme(text.clone()));
                let hosted = || app().with_commands(host.clone()).with_mcp(host.clone());

                let mut skills = hosted();
                typed(&mut skills, "/skills");
                skills.apply(Action::Submit);
                let shown = whole_screen(&mut skills, width, 30);
                assert!(shown.contains("Skills ·"), "{width}: {shown}");

                let mut agents = hosted();
                typed(&mut agents, "/agents");
                agents.apply(Action::Submit);
                let shown = whole_screen(&mut agents, width, 30);
                assert!(shown.contains("❯"), "{width}: {shown}");
                agents.apply(Action::Down);
                agents.apply(Action::Submit);
                whole_screen(&mut agents, width, 30);

                let mut menu = hosted();
                typed(&mut menu, "/s");
                whole_screen(&mut menu, width, 30);
                let mut mention = hosted();
                typed(&mut mention, "@srv");
                whole_screen(&mut mention, width, 30);

                let mut picked = app();
                picked.pick(crate::picker::Picker::new(
                    text.clone(),
                    vec![
                        crate::picker::Item::new(
                            crate::picker::Choice::Prompt(text.clone()),
                            text.clone(),
                            text.clone(),
                        ),
                        crate::picker::Item::new(crate::picker::Choice::NeverMind, "short", ""),
                    ],
                ));
                typed(
                    &mut picked,
                    &text[..text.char_indices().nth(80).map_or(text.len(), |(at, _)| at)],
                );
                let shown = whole_screen(&mut picked, width, 30);
                assert!(!shown.contains("No match"), "{width}: {shown}");
                assert!(
                    shown.contains('▏'),
                    "the cursor of the filter stays shown: {shown}"
                );

                let mut team = app();
                team.send("go".into());
                team.on_event(&tool_call(
                    "a",
                    "Task",
                    serde_json::json!({"description": text, "subagent_type": text}),
                ));
                team.on_event(&tool_call(
                    "p",
                    "TodoWrite",
                    serde_json::json!({"todos": [{"content": text, "status": "in_progress", "activeForm": text}]}),
                ));
                whole_screen(&mut team, width, 30);
            }
        }
    }
}
