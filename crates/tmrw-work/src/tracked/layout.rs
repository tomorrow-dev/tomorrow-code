//! What a tracked file held when it was read: its frontmatter, in file order, and its body. An
//! element is written back over it, so a key tmrw does not know and the order of the keys survive.

use super::frontmatter::Frontmatter;

/// The file as read. It is not part of what an element is: two elements are equal whatever the
/// extra keys their files carry.
#[derive(Debug, Clone, Default)]
pub struct Layout {
    front: Frontmatter,
    body: String,
}

impl Layout {
    pub(super) fn of(front: Frontmatter, body: String) -> Self {
        Self { front, body }
    }

    pub(super) fn front(&self) -> &Frontmatter {
        &self.front
    }

    pub(super) fn body(&self) -> &str {
        &self.body
    }
}

impl PartialEq for Layout {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for Layout {}
