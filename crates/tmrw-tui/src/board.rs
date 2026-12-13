//! The screen of `/board`: the six columns of the backlog, as on the web (spec 5 § 6). Ideas, To
//! frame, To do (ready and todo), Doing (doing and blocked), To review and Done; an empty column
//! folds. A row « Yours » above the columns gathers the cards that need the person (to review or
//! blocked). The arrows move the cursor, `]` moves the card a column on, `[` a column back, Esc
//! closes.

use tmrw_config::Lang;

/// A card of the backlog as the host gives it: `status` is the item's status (`proposed`,
/// `framing`, `ready`, `todo`, `doing`, `blocked`, `test` or `done`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub id: String,
    pub title: String,
    pub status: String,
}

impl Card {
    fn column(&self) -> Option<Column> {
        Some(match self.status.as_str() {
            "proposed" => Column::Ideas,
            "framing" => Column::Framing,
            "ready" | "todo" => Column::Todo,
            "doing" | "blocked" => Column::Doing,
            "test" => Column::Review,
            "done" => Column::Done,
            _ => return None,
        })
    }

    /// Whether the card waits for the person.
    pub fn yours(&self) -> bool {
        matches!(self.status.as_str(), "test" | "blocked")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Column {
    Ideas,
    Framing,
    Todo,
    Doing,
    Review,
    Done,
}

impl Column {
    const ALL: [Self; 6] = [
        Self::Ideas,
        Self::Framing,
        Self::Todo,
        Self::Doing,
        Self::Review,
        Self::Done,
    ];

    pub fn title(self, lang: Lang) -> &'static str {
        let french = lang != Lang::En;
        match (self, french) {
            (Self::Ideas, true) => "Idées",
            (Self::Ideas, false) => "Ideas",
            (Self::Framing, true) => "À cadrer",
            (Self::Framing, false) => "To frame",
            (Self::Todo, true) => "À faire",
            (Self::Todo, false) => "To do",
            (Self::Doing, true) => "En cours",
            (Self::Doing, false) => "Doing",
            (Self::Review, true) => "À relire",
            (Self::Review, false) => "To review",
            (Self::Done, true) => "Fini",
            (Self::Done, false) => "Done",
        }
    }

    /// The status a card takes when it lands in this column.
    pub fn status(self) -> &'static str {
        match self {
            Self::Ideas => "proposed",
            Self::Framing => "framing",
            Self::Todo => "todo",
            Self::Doing => "doing",
            Self::Review => "test",
            Self::Done => "done",
        }
    }

    fn index(self) -> usize {
        Self::ALL.iter().position(|c| *c == self).unwrap_or(0)
    }

    fn step(self, forward: bool) -> Option<Self> {
        let at = self.index();
        let to = if forward { at + 1 } else { at.checked_sub(1)? };
        Self::ALL.get(to).copied()
    }
}

/// The board, its cards and the cursor.
#[derive(Debug)]
pub struct Board {
    cards: Vec<Card>,
    /// The index of the shown column the cursor is in, and the row in it.
    at: (usize, usize),
}

impl Board {
    pub fn new(cards: Vec<Card>) -> Self {
        Self { cards, at: (0, 0) }
    }

    /// New cards from the host; the cursor stays on the card `id` when it is still there.
    pub fn refresh(&mut self, cards: Vec<Card>, id: Option<&str>) {
        self.cards = cards;
        if let Some(id) = id {
            for (c, column) in self.columns().iter().enumerate() {
                if let Some(r) = self.cards_in(*column).iter().position(|card| card.id == id) {
                    self.at = (c, r);
                    return;
                }
            }
        }
        self.clamp();
    }

    /// The columns that hold a card, in order: the empty ones fold.
    pub fn columns(&self) -> Vec<Column> {
        Column::ALL
            .into_iter()
            .filter(|column| !self.cards_in(*column).is_empty())
            .collect()
    }

    pub fn cards_in(&self, column: Column) -> Vec<&Card> {
        self.cards
            .iter()
            .filter(|card| card.column() == Some(column))
            .collect()
    }

    pub fn yours(&self) -> Vec<&Card> {
        self.cards.iter().filter(|card| card.yours()).collect()
    }

    /// The card under the cursor.
    pub fn selected(&self) -> Option<&Card> {
        let column = *self.columns().get(self.at.0)?;
        self.cards_in(column).get(self.at.1).copied()
    }

    pub fn left(&mut self) {
        self.at.0 = self.at.0.saturating_sub(1);
        self.clamp();
    }

    pub fn right(&mut self) {
        self.at.0 += 1;
        self.clamp();
    }

    pub fn up(&mut self) {
        self.at.1 = self.at.1.saturating_sub(1);
    }

    pub fn down(&mut self) {
        self.at.1 += 1;
        self.clamp();
    }

    /// The selected card and the status it takes a column on (`forward`) or back; `None` at an
    /// end of the board.
    pub fn moved(&self, forward: bool) -> Option<(String, &'static str)> {
        let card = self.selected()?;
        let to = card.column()?.step(forward)?;
        Some((card.id.clone(), to.status()))
    }

    fn clamp(&mut self) {
        let columns = self.columns();
        if columns.is_empty() {
            self.at = (0, 0);
            return;
        }
        self.at.0 = self.at.0.min(columns.len() - 1);
        let rows = self.cards_in(columns[self.at.0]).len();
        self.at.1 = self.at.1.min(rows.saturating_sub(1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(id: &str, status: &str) -> Card {
        Card {
            id: id.to_owned(),
            title: id.to_owned(),
            status: status.to_owned(),
        }
    }

    #[test]
    fn empty_columns_fold_and_brackets_move_a_column() {
        let mut board = Board::new(vec![
            card("a", "ready"),
            card("b", "blocked"),
            card("c", "test"),
        ]);
        assert_eq!(
            board.columns(),
            vec![Column::Todo, Column::Doing, Column::Review]
        );
        assert_eq!(board.moved(true), Some(("a".to_owned(), "doing")));
        assert_eq!(board.moved(false), Some(("a".to_owned(), "framing")));
        assert_eq!(board.yours().len(), 2);
        board.right();
        board.right();
        board.right();
        assert_eq!(board.selected().map(|c| c.id.as_str()), Some("c"));
        board.refresh(vec![card("a", "doing"), card("c", "done")], Some("a"));
        assert_eq!(board.selected().map(|c| c.id.as_str()), Some("a"));
        board.refresh(vec![card("z", "done")], None);
        assert_eq!(board.moved(true), None);
    }
}
