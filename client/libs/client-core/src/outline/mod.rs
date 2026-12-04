pub mod selection;
pub mod state;
pub mod tree;
pub mod undo;

pub use selection::Selection;
pub use state::{FocusOrder, FocusRequest, Heading, OutlineState};
pub use undo::{CursorState, UndoEntry, UndoOp, UndoStacks};

use crate::model::DeferredKey;

/// Carries key presses from one editor to the next. Enter shows the next item at once, but
/// its editor gets the focus only after the next render; keys pressed in between would go
/// to the old editor (a Tab would indent the old item). While the relay holds, the shell
/// hands the old editor's keys here instead, and plays them in the editor it focuses.
#[derive(Debug, Default)]
pub struct KeyRelay {
    held: Option<Vec<DeferredKey>>,
    /// The orders to focus an editor that the shell has not answered yet.
    unanswered: usize,
    /// True once the edit started to move to another editor after the last order: the keys
    /// held are for the editor it moves to, and come with the order of that editor. The end of
    /// the hold leaves it as it is: it is read only at an answer, and the order of that answer
    /// set it anew.
    moved: bool,
}

impl KeyRelay {
    /// Starts holding keys until the next editor is focused. Keys already held stay.
    pub fn hold_until_focus(&mut self) {
        self.held.get_or_insert_with(Vec::new);
        self.moved = true;
    }

    pub fn is_holding(&self) -> bool {
        self.held.is_some()
    }

    /// Keeps a key press for the next focused editor; does nothing when not holding.
    pub fn hold(&mut self, key: DeferredKey) {
        if let Some(held) = &mut self.held {
            held.push(key);
        }
    }

    /// Returns the keys for the order to focus the next editor: those held so far, up to and
    /// including the first key that types no character. Such a key, as Enter or Backspace, may
    /// move the edit to yet another editor when the shell plays it; the keys after it stay held,
    /// and come with the order of the editor they turn out to belong to. It goes on holding
    /// until the field of that editor takes the keyboard (ADR 087).
    pub fn hand_over(&mut self) -> Vec<DeferredKey> {
        self.unanswered += 1;
        self.moved = false;
        let Some(held) = &mut self.held else {
            return Vec::new();
        };
        let end = held
            .iter()
            .position(|key| !key.is_typed_character())
            .map_or(held.len(), |at| at + 1);
        held.drain(..end).collect()
    }

    /// True when the edit started to move to another editor after the last order, as when the
    /// shell played the Enter of that order: the keys held are for the editor it moves to.
    pub fn moved_after_order(&self) -> bool {
        self.moved
    }

    /// The shell answered an order to focus an editor. True when no later order waits for its
    /// answer: the keys are for the editor of the last order only.
    pub fn answered(&mut self) -> bool {
        self.unanswered = self.unanswered.saturating_sub(1);
        self.unanswered == 0
    }

    /// Stops holding and returns the keys in the order they were pressed.
    pub fn release(&mut self) -> Vec<DeferredKey> {
        self.unanswered = 0;
        self.held.take().unwrap_or_default()
    }
}
