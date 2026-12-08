//! What the screen shows once after an update: « New in X.Y.Z » and a few lines of what changed.

use tmrw_config::Lang;

/// The news of the running version, which the host keeps and remembers having shown.
pub trait ReleaseNotes: Send + Sync {
    /// The title and the lines of what is new since the last version the person saw; `None` on a
    /// first launch or when nothing is new.
    fn unseen(&self, lang: Lang) -> Option<String>;

    /// Notes that the news was shown, or that there was none: it is not offered again.
    fn mark_seen(&self);
}

impl std::fmt::Debug for dyn ReleaseNotes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ReleaseNotes")
    }
}
