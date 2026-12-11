//! The mode of the outline, as `docs/edit-modes-web.md` names it: Read, Select or Input
//! (ADR 119). The outline state holds it as one value, so an item that takes the keys while
//! items are selected, or a drag without a selection, cannot be written.

use super::selection::Selection;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Mode {
    /// No item takes the keys, and none is selected.
    #[default]
    Read,
    /// One item or more are selected.
    Select(Selection),
    /// The item takes the keys. `entered` is the number of the time the Input mode was entered
    /// (ADR 120, 1): every step into the Input mode, or from one item of it to another, gives a
    /// new one, and every other step keeps it.
    Input { item_id: String, entered: u64 },
}

impl Mode {
    /// True for Read and Select, which the document calls page browsing.
    pub fn is_page_browsing(&self) -> bool {
        !matches!(self, Mode::Input { .. })
    }
}
