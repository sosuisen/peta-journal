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
    /// The editor where the hold started, for the keys to go back to when the edit does not
    /// move after all (ADR 104, 3a).
    origin: Option<KeyTarget>,
    /// True once the edit started to move to another editor after the last order: the keys
    /// held are for the editor it moves to, and come with the order of that editor. The end of
    /// the hold leaves it as it is: it is read only at an answer, and the order of that answer
    /// set it anew.
    moved: bool,
    /// One rule (spike, (ウ)): how many of the keys held came before a click on another item.
    clicked: Option<usize>,
}

/// An editor that held keys go back to: the editor of the item, with the cursor where the core
/// puts it, or where it is when None.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyTarget {
    pub item_id: String,
    pub cursor: Option<usize>,
}

impl KeyTarget {
    pub fn new(item_id: &str, cursor: Option<usize>) -> KeyTarget {
        KeyTarget {
            item_id: item_id.to_string(),
            cursor,
        }
    }
}

impl KeyRelay {
    /// Starts holding keys until the next editor is focused, for an edit that moves away from
    /// `origin`. Keys already held stay.
    pub fn hold_until_focus(&mut self, origin: KeyTarget) {
        self.origin = Some(origin);
        self.held.get_or_insert_with(Vec::new);
        self.moved = true;
    }

    /// The editor where the hold started.
    pub fn origin(&self) -> Option<&KeyTarget> {
        self.origin.as_ref()
    }

    /// The item `old_id` where the hold started has the id `new_id` now, as the server made it
    /// again under a new id (ADR 098): the keys go back to it under that id.
    pub fn rename(&mut self, old_id: &str, new_id: &str) {
        if let Some(origin) = self.origin.as_mut().filter(|o| o.item_id == old_id) {
            origin.item_id = new_id.to_string();
        }
    }

    pub fn is_holding(&self) -> bool {
        self.held.is_some()
    }

    /// Keeps a key press for the next focused editor. A key that comes when the core holds
    /// none, such as one the shell held before it saw that the hold ended, is handed back to
    /// the editor of `edited` (ADR 104, 3a). Returns the editor to order, when the key is
    /// handed back.
    pub fn hold(&mut self, key: DeferredKey, edited: Option<KeyTarget>) -> Option<KeyTarget> {
        match &mut self.held {
            Some(held) => {
                held.push(key);
                None
            }
            None => self.hand_back(edited, vec![key]),
        }
    }

    /// Hands keys back to the editor of `target`, the one place where the core does (ADR 104,
    /// 3a). It holds them again, for the order to that editor to carry them, and the keys after
    /// them wait behind them. Returns the editor to order. With no target, the user
    /// types in no field any more: the keys go, and the log tells so. It is the only place where
    /// a held key goes.
    pub fn hand_back(
        &mut self,
        target: Option<KeyTarget>,
        keys: Vec<DeferredKey>,
    ) -> Option<KeyTarget> {
        let Some(target) = target else {
            crate::app::log_error(format!(
                "{} held keys went: no editor to hand them back to",
                keys.len()
            ));
            return None;
        };
        self.held.get_or_insert_with(Vec::new).extend(keys);
        Some(target)
    }

    /// Returns the keys for the order to focus the next editor: those held so far, up to and
    /// including the first key that types no character. Such a key, as Enter or Backspace, may
    /// move the edit to yet another editor when the shell plays it; the keys after it stay held,
    /// and come with the order of the editor they turn out to belong to. It goes on holding
    /// until the field of that editor takes the keyboard (ADR 087).
    pub fn hand_over(&mut self) -> Vec<DeferredKey> {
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

    /// One rule (spike, (ウ)): the user clicked another item while the core holds keys. The keys
    /// held so far are for the edit that moves; the keys after it, for the item clicked.
    pub fn mark_click(&mut self) {
        if let Some(held) = &self.held {
            self.clicked.get_or_insert(held.len());
        }
    }

    /// One rule (spike, (ウ)): as [`KeyRelay::hand_over`], but only the keys before the click.
    pub fn hand_over_before_click(&mut self) -> Vec<DeferredKey> {
        let Some(at) = self.clicked.take() else {
            return Vec::new();
        };
        self.moved = false;
        let Some(held) = &mut self.held else {
            return Vec::new();
        };
        let at = at.min(held.len());
        let end = held[..at]
            .iter()
            .position(|key| !key.is_typed_character())
            .map_or(at, |n| n + 1);
        if end < at {
            self.clicked = Some(at - end);
        }
        held.drain(..end).collect()
    }

    /// True when the edit started to move to another editor after the last order, as when the
    /// shell played the Enter of that order: the keys held are for the editor it moves to.
    pub fn moved_after_order(&self) -> bool {
        self.moved
    }

    /// Ends the hold. The keys held go back to `target` (`hand_back`), and the target is
    /// returned, for an order to its editor. None when no key was held, or none could go back.
    pub fn release(&mut self, target: Option<KeyTarget>) -> Option<KeyTarget> {
        self.origin = None;
        self.clicked = None;
        let keys = self.held.take().unwrap_or_default();
        if keys.is_empty() {
            return None;
        }
        self.hand_back(target, keys)
    }
}
