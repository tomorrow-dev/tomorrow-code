//! What went wrong in a session and was mended without the person: a repaired request, a cut
//! stream sent again, a fallback model. The journal keeps each one for `tmrw doctor --session`.

use serde::{Deserialize, Serialize};

/// One incident of a session, as the journal keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Incident {
    /// The provider repaired the request before the API took it.
    Repair { what: String },
    /// The stream went silent and the request was sent again.
    Restart { reason: String },
    /// A fallback model answered in place of the session's.
    Fallback {
        from: String,
        to: String,
        reason: String,
    },
}

impl Incident {
    /// The kind, in one word: what the report groups by.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Repair { .. } => "repair",
            Self::Restart { .. } => "restart",
            Self::Fallback { .. } => "fallback",
        }
    }

    /// What happened, in one line.
    pub fn detail(&self) -> String {
        match self {
            Self::Repair { what } => what.clone(),
            Self::Restart { reason } => reason.clone(),
            Self::Fallback { from, to, reason } => format!("{from} -> {to} ({reason})"),
        }
    }
}
