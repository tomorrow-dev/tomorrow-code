//! The screen of the first launch of a project, before the session starts: three steps (the goal
//! and its draft roadmap, an existing or a new project, the level of autonomy), each skipped with
//! Tab. The host keeps the step, so that leaving with Ctrl+C resumes there next time.

use std::io;

use crossterm::event::{
    Event as Input, EventStream, KeyCode, KeyEvent, KeyEventKind, KeyModifiers,
};
use futures::StreamExt;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Paragraph, Wrap};

use crate::terminal::TerminalGuard;
use crate::theme::Theme;

/// A step of the first launch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FirstStep {
    Goal,
    Kind,
    Autonomy,
}

/// What the person answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FirstAnswer {
    /// Draws the draft roadmap, with the goal when told; stays on the step.
    Draft(Option<String>),
    /// Accepts the draft, in one gesture.
    Accept,
    Kind {
        greenfield: bool,
    },
    /// The index of the choice of [`AUTONOMY`].
    Autonomy(usize),
    Skip,
}

/// What the screen asks of the host: the draft, and the effect of an answer.
pub trait FirstRunHost {
    /// The titles of the draft roadmap, as written so far.
    fn draft(&self) -> Vec<String>;

    /// Applies `answer`: the step now at, none when the first launch is over.
    ///
    /// # Errors
    /// A message for the person.
    fn answer(&self, answer: FirstAnswer) -> Result<Option<FirstStep>, String>;
}

/// The three levels of autonomy; the second is the default.
pub const AUTONOMY: [&str; 3] = ["Je valide tout", "Je valide les livraisons", "Autopilote"];
const AUTONOMY_HELP: [&str; 3] = [
    "chaque action te demande",
    "le travail avance, tu valides ce qui est livré",
    "le travail avance et se livre seul, sauf blocage",
];
const KINDS: [&str; 2] = ["Un projet qui existe déjà", "Un projet neuf"];
const GOAL_QUESTION: &str = "Que veux-tu livrer en premier ?";
const SHOWN: usize = 8;

/// The screen: the step, what is typed, the choice under the cursor.
struct Wizard {
    step: FirstStep,
    input: String,
    cursor: usize,
    draft: Vec<String>,
    note: Option<String>,
}

/// What a key does.
enum Flow {
    Stay,
    Over,
    Leave,
}

impl Wizard {
    fn new(step: FirstStep, draft: Vec<String>) -> Self {
        let mut wizard = Self {
            step,
            input: String::new(),
            cursor: 0,
            draft,
            note: None,
        };
        wizard.reset_cursor();
        wizard
    }

    fn reset_cursor(&mut self) {
        self.cursor = usize::from(self.step == FirstStep::Autonomy);
    }

    fn number(&self) -> u8 {
        match self.step {
            FirstStep::Goal => 1,
            FirstStep::Kind => 2,
            FirstStep::Autonomy => 3,
        }
    }

    fn lines(&self, theme: &Theme) -> Vec<Line<'static>> {
        let bold = Style::default().add_modifier(Modifier::BOLD);
        let dim = Style::default().fg(theme.dim);
        let mut lines = vec![Line::styled(format!("Étape {} sur 3", self.number()), dim)];
        lines.push(Line::default());
        match self.step {
            FirstStep::Goal => {
                lines.push(Line::styled(GOAL_QUESTION, bold));
                lines.push(Line::from(vec![
                    Span::styled("❯ ", Style::default().fg(theme.accent)),
                    Span::raw(self.input.clone()),
                ]));
                if !self.draft.is_empty() {
                    lines.push(Line::default());
                    lines.push(Line::styled("Roadmap proposée (brouillon)", bold));
                    for title in self.draft.iter().take(SHOWN) {
                        lines.push(Line::raw(format!("  · {title}")));
                    }
                    if self.draft.len() > SHOWN {
                        lines.push(Line::styled(
                            format!("  … et {} autres", self.draft.len() - SHOWN),
                            dim,
                        ));
                    }
                }
            }
            FirstStep::Kind => {
                lines.push(Line::styled("C'est quel genre de projet ?", bold));
                lines.extend(self.choices(theme, &KINDS, &[]));
            }
            FirstStep::Autonomy => {
                lines.push(Line::styled("Combien d'autonomie pour les agents ?", bold));
                lines.extend(self.choices(theme, &AUTONOMY, &AUTONOMY_HELP));
            }
        }
        if let Some(note) = &self.note {
            lines.push(Line::default());
            lines.push(Line::styled(note.clone(), Style::default().fg(theme.error)));
        }
        lines.push(Line::default());
        lines.push(Line::styled(self.keys(), dim));
        lines
    }

    fn choices(&self, theme: &Theme, names: &[&str], help: &[&str]) -> Vec<Line<'static>> {
        names
            .iter()
            .enumerate()
            .map(|(index, name)| {
                let text = match help.get(index) {
                    Some(help) => format!("{name} : {help}"),
                    None => (*name).to_owned(),
                };
                match index == self.cursor {
                    true => Line::from(vec![
                        Span::styled("❯ ", Style::default().fg(theme.accent)),
                        Span::raw(text),
                    ]),
                    false => Line::raw(format!("  {text}")),
                }
            })
            .collect()
    }

    fn keys(&self) -> &'static str {
        match self.step {
            FirstStep::Goal if self.input.trim().is_empty() && !self.draft.is_empty() => {
                "entrée accepter la roadmap · tab passer · ctrl+c reprendre plus tard"
            }
            FirstStep::Goal => "entrée proposer · tab passer · ctrl+c reprendre plus tard",
            _ => "↑↓ choisir · entrée valider · tab passer · ctrl+c reprendre plus tard",
        }
    }

    fn key(&mut self, key: KeyEvent, host: &dyn FirstRunHost) -> Flow {
        if key.kind == KeyEventKind::Release {
            return Flow::Stay;
        }
        let control = key.modifiers.contains(KeyModifiers::CONTROL);
        let answer = match key.code {
            KeyCode::Char('c' | 'd') if control => return Flow::Leave,
            KeyCode::Tab => FirstAnswer::Skip,
            KeyCode::Up if self.step != FirstStep::Goal => {
                self.cursor = self.cursor.saturating_sub(1);
                return Flow::Stay;
            }
            KeyCode::Down if self.step != FirstStep::Goal => {
                let last = self.count() - 1;
                self.cursor = (self.cursor + 1).min(last);
                return Flow::Stay;
            }
            KeyCode::Char(c) if self.step == FirstStep::Goal && !control => {
                self.input.push(c);
                return Flow::Stay;
            }
            KeyCode::Backspace if self.step == FirstStep::Goal => {
                self.input.pop();
                return Flow::Stay;
            }
            KeyCode::Enter => match self.step {
                FirstStep::Goal if !self.input.trim().is_empty() => {
                    FirstAnswer::Draft(Some(self.input.trim().to_owned()))
                }
                FirstStep::Goal if self.draft.is_empty() => FirstAnswer::Draft(None),
                FirstStep::Goal => FirstAnswer::Accept,
                FirstStep::Kind => FirstAnswer::Kind {
                    greenfield: self.cursor == 1,
                },
                FirstStep::Autonomy => FirstAnswer::Autonomy(self.cursor),
            },
            _ => return Flow::Stay,
        };
        let stays = matches!(answer, FirstAnswer::Draft(_));
        match host.answer(answer) {
            Err(message) => {
                self.note = Some(message);
                Flow::Stay
            }
            Ok(None) => Flow::Over,
            Ok(Some(next)) => {
                self.note = None;
                self.draft = host.draft();
                if stays {
                    self.input.clear();
                } else if next != self.step {
                    self.step = next;
                    self.input.clear();
                    self.reset_cursor();
                }
                Flow::Stay
            }
        }
    }

    fn count(&self) -> usize {
        match self.step {
            FirstStep::Goal => 0,
            FirstStep::Kind => KINDS.len(),
            FirstStep::Autonomy => AUTONOMY.len(),
        }
    }

    fn draw(&self, frame: &mut Frame<'_>, theme: &Theme) {
        let block = Block::new()
            .borders(crate::spinner::panel_edges())
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(theme.accent))
            .title(Span::styled(
                "Premier lancement",
                Style::default()
                    .fg(theme.accent)
                    .add_modifier(Modifier::BOLD),
            ));
        let inner = block.inner(frame.area());
        frame.render_widget(block, frame.area());
        let [body] = Layout::vertical([Constraint::Min(1)]).areas(inner);
        frame.render_widget(
            Paragraph::new(self.lines(theme)).wrap(Wrap { trim: false }),
            body,
        );
    }
}

/// Puts the screen up from `step` until the first launch is over or the person leaves (Ctrl+C:
/// the step is kept, the next launch resumes there), and gives the terminal back.
///
/// # Errors
/// The terminal cannot be set up, drawn on or read.
pub async fn ask_first_run(
    host: &dyn FirstRunHost,
    step: FirstStep,
    theme: Theme,
) -> io::Result<()> {
    let mut guard = TerminalGuard::enter()?;
    let mut wizard = Wizard::new(step, host.draft());
    let mut keys = EventStream::new();
    loop {
        guard.terminal().draw(|frame| wizard.draw(frame, &theme))?;
        let Some(input) = keys.next().await else {
            break;
        };
        let Input::Key(key) = input? else {
            continue;
        };
        if !matches!(wizard.key(key, host), Flow::Stay) {
            break;
        }
    }
    guard.restore();
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    /// A host that goes through the steps and remembers the answers.
    struct Fake {
        step: RefCell<Option<FirstStep>>,
        answers: RefCell<Vec<FirstAnswer>>,
        draft: RefCell<Vec<String>>,
    }

    impl Fake {
        fn new() -> Self {
            Self {
                step: RefCell::new(Some(FirstStep::Goal)),
                answers: RefCell::default(),
                draft: RefCell::default(),
            }
        }
    }

    impl FirstRunHost for Fake {
        fn draft(&self) -> Vec<String> {
            self.draft.borrow().clone()
        }

        fn answer(&self, answer: FirstAnswer) -> Result<Option<FirstStep>, String> {
            if let FirstAnswer::Draft(Some(goal)) = &answer {
                self.draft.borrow_mut().push(goal.clone());
                self.answers.borrow_mut().push(answer);
                return Ok(*self.step.borrow());
            }
            self.answers.borrow_mut().push(answer);
            let next = match *self.step.borrow() {
                Some(FirstStep::Goal) => Some(FirstStep::Kind),
                Some(FirstStep::Kind) => Some(FirstStep::Autonomy),
                _ => None,
            };
            *self.step.borrow_mut() = next;
            Ok(next)
        }
    }

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn text(lines: &[Line<'_>]) -> String {
        lines
            .iter()
            .map(|line| {
                line.spans
                    .iter()
                    .map(|span| span.content.as_ref())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn the_three_steps_go_from_the_goal_to_the_autonomy_and_end() {
        let host = Fake::new();
        let mut wizard = Wizard::new(FirstStep::Goal, host.draft());
        for c in "une API".chars() {
            wizard.key(key(KeyCode::Char(c)), &host);
        }
        assert!(matches!(wizard.key(key(KeyCode::Enter), &host), Flow::Stay));
        // The goal is in the draft, the step is the same, the draft is accepted with Enter.
        assert_eq!(wizard.step, FirstStep::Goal);
        assert!(text(&wizard.lines(&Theme::default())).contains("· une API"));
        wizard.key(key(KeyCode::Enter), &host);
        assert_eq!(wizard.step, FirstStep::Kind);
        wizard.key(key(KeyCode::Down), &host);
        wizard.key(key(KeyCode::Enter), &host);
        assert_eq!(wizard.step, FirstStep::Autonomy);
        assert_eq!(
            wizard.cursor, 1,
            "the default is to validate the deliveries"
        );
        assert!(matches!(wizard.key(key(KeyCode::Enter), &host), Flow::Over));
        assert_eq!(
            *host.answers.borrow(),
            vec![
                FirstAnswer::Draft(Some("une API".into())),
                FirstAnswer::Accept,
                FirstAnswer::Kind { greenfield: true },
                FirstAnswer::Autonomy(1),
            ]
        );
    }

    #[test]
    fn every_step_can_be_skipped_and_ctrl_c_leaves_the_step_where_it_is() {
        let host = Fake::new();
        let mut wizard = Wizard::new(FirstStep::Goal, Vec::new());
        wizard.key(key(KeyCode::Tab), &host);
        wizard.key(key(KeyCode::Tab), &host);
        assert_eq!(wizard.step, FirstStep::Autonomy);
        let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        assert!(matches!(wizard.key(ctrl_c, &host), Flow::Leave));
        assert!(matches!(wizard.key(key(KeyCode::Tab), &host), Flow::Over));
        assert_eq!(host.answers.borrow().len(), 3);
    }
}
