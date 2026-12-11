//! A column and a page of `GET /api/backlog`, for the board that shows the newest items of each
//! column first and loads the rest as the person scrolls.

use std::cmp::Reverse;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::Deserialize;
use tmrw_web_types::{Backlog, BacklogColumn, BacklogCounts, BacklogItem};

/// The most items a page holds.
const MAX_LIMIT: usize = 200;

/// The query of `GET /api/backlog`: the project, then the column and the page when asked.
#[derive(Deserialize)]
pub(crate) struct BacklogQuery {
    /// The project; every project without it.
    p: Option<String>,
    status: Option<BacklogColumn>,
    /// The items of a page, at most [`MAX_LIMIT`]; every item without it.
    limit: Option<usize>,
    /// Where the page starts, as `next_cursor` gave it.
    cursor: Option<String>,
}

impl BacklogQuery {
    pub(crate) fn project(&self) -> Option<String> {
        self.p.clone().filter(|p| !p.is_empty())
    }

    /// The page asked; `None` when the cursor is not one `next_cursor` gave.
    pub(crate) fn page(&self) -> Option<Page> {
        let after = match &self.cursor {
            Some(cursor) => Some(Cursor::decode(cursor)?),
            None => None,
        };
        Some(Page {
            column: self.status,
            limit: self.limit.map(|limit| limit.clamp(1, MAX_LIMIT)),
            after,
        })
    }
}

/// A column of the backlog and a page of it, newest change first.
pub(crate) struct Page {
    column: Option<BacklogColumn>,
    limit: Option<usize>,
    after: Option<Cursor>,
}

impl Page {
    /// Keeps the items of the page, and counts the column and each column of the board. With no
    /// column, limit or cursor, every item stays, in the order of its rank.
    pub(crate) fn cut(&self, mut backlog: Backlog) -> Backlog {
        let mut counts = BacklogCounts::default();
        for item in &backlog.items {
            counts.add(item);
        }
        backlog.counts = counts;
        if let Some(column) = self.column {
            backlog.items.retain(|item| item.status.column() == column);
        }
        backlog.total = u32::try_from(backlog.items.len()).unwrap_or(u32::MAX);
        if self.column.is_none() && self.limit.is_none() && self.after.is_none() {
            return backlog;
        }
        backlog.items.sort_by(|a, b| key(a).cmp(&key(b)));
        if let Some(after) = &self.after {
            let start = backlog
                .items
                .partition_point(|item| key(item) <= after.key());
            backlog.items.drain(..start);
        }
        if let Some(limit) = self.limit
            && backlog.items.len() > limit
        {
            backlog.items.truncate(limit);
            backlog.next_cursor = backlog.items.last().map(Cursor::encode);
        }
        backlog
    }
}

/// The order of the pages: last change first, then the project and the id, so that it is total.
fn key(item: &BacklogItem) -> (Reverse<i64>, &str, &str) {
    (Reverse(item.updated_at), &item.project, &item.id)
}

/// The key of the last item of a page; the next page starts right after it.
struct Cursor {
    updated_at: i64,
    project: String,
    id: String,
}

impl Cursor {
    fn encode(item: &BacklogItem) -> String {
        URL_SAFE_NO_PAD.encode(format!(
            "{}\n{}\n{}",
            item.updated_at, item.id, item.project
        ))
    }

    fn decode(cursor: &str) -> Option<Self> {
        let text = String::from_utf8(URL_SAFE_NO_PAD.decode(cursor).ok()?).ok()?;
        let mut parts = text.splitn(3, '\n');
        Some(Self {
            updated_at: parts.next()?.parse().ok()?,
            id: parts.next()?.to_owned(),
            project: parts.next()?.to_owned(),
        })
    }

    fn key(&self) -> (Reverse<i64>, &str, &str) {
        (Reverse(self.updated_at), &self.project, &self.id)
    }
}
