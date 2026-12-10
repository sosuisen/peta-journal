//! The transitions between the modes of the outline (ADR 119): what a trigger does to the mode
//! and to the items awaiting their save, as one pure function. `OutlineState` writes its mode
//! and its items awaiting their save only from what `transition` returns.
//!
//! A trigger is one act. The acts that are the same for the modes are one trigger, wherever
//! they come from: a press on the body of an item, the answer of a split and the keys given back
//! to an item all begin the edit of an item (`Trigger::Edit`). A trigger holds ids of items and
//! bools only, never a selection: `transition` finds the selected items from the context. So
//! the triggers of a page are finite, and a test can try them all.

use super::mode::Mode;
use super::selection::Selection;
use super::tree::{index_of, selection_group};
use crate::model::ItemRef;
use std::collections::HashSet;

/// What changes the mode, the selection or the items awaiting their save.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trigger {
    /// The edit of the item begins: a press on its body, the keys given back to it, the answer
    /// of a split or a merge, the arrow at the edge of the item before it, the window focused
    /// again. The item edited before awaits the end of its edit.
    Edit { item: String },
    /// The edit of the item is over: the answer to its save came, or it ended with nothing to
    /// save, or the item is gone.
    EditOver { item: String },
    /// The edit of the item that takes the keys ended, and its save went to the server.
    SaveStarted { item: String },
    /// An undo or a redo was replayed. The cursor goes back into the item `edit`; with None,
    /// the replay was of the selection, or had no cursor.
    Replayed { edit: Option<String> },
    /// Ctrl+Z or Ctrl+Shift+Z on the page in Read. It changes nothing: it is taken or not.
    /// The replay that follows is `Replayed`.
    PageUndo,
    /// ↓ or ↑ in Read selects the item of the row at the edge of what is seen.
    SeenRow { item: String },
    /// The page read selects the item that its URL names, but not while an item awaits its
    /// save.
    UrlItem { item: String },
    /// Esc, or Shift with an arrow at the edge of an item, starts a selection from its editor.
    StartFromEditor { item: String },
    /// A drag out of an item starts a selection that follows the mouse.
    StartDrag { item: String },
    /// The mouse entered the item during a drag.
    DragTo { item: String },
    /// The mouse button was released.
    DragEnd,
    /// ↑ (`down` false) or ↓ in Select moves the selection to the row before or after its
    /// cursor.
    StepSelection { down: bool },
    /// Shift+↑ (`down` false) or Shift+↓ grows or shrinks the selection.
    ExtendSelection { down: bool },
    /// Esc, or the end of a deletion of the selection, ends the selection. A press on the body
    /// of an item while items are selected ends it too, before the edit begins
    /// (`ops::outline_events::edit_requested`).
    EndSelection,
    /// A click outside the selection ends it, but not during a drag.
    ClickOutside,
    /// Another page opens, or the same one again.
    PageOpened,
    /// The journal of today may open the new day. It changes nothing: it is taken or not. The
    /// page that opens then is `PageOpened`.
    NewDay,
    /// The items are gone from the page.
    ItemsGone { ids: HashSet<String> },
    /// The item `old` has the id `new` now, as the server made it again (ADR 098).
    Renamed { old: String, new: String },
}

/// What a transition does to the items awaiting their save.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Saves {
    /// Nothing changes.
    Keep,
    /// The item that took the keys awaits its save now.
    Park(String),
    /// The items await their saves no longer.
    Release(Vec<String>),
    /// `park` took the keys and awaits the end of its edit now; `release` awaits it no longer.
    ParkAndRelease { park: String, release: String },
    /// No item awaits its save.
    ReleaseAll,
    /// The item awaiting its save under `old` awaits it under `new`.
    Rename { old: String, new: String },
}

impl Saves {
    /// Changes the items awaiting their save as `self` says.
    pub(super) fn apply_to(self, awaiting: &mut HashSet<String>) {
        match self {
            Saves::Keep => {}
            Saves::Park(id) => {
                awaiting.insert(id);
            }
            Saves::Release(ids) => {
                for id in ids {
                    awaiting.remove(&id);
                }
            }
            Saves::ParkAndRelease { park, release } => {
                awaiting.remove(&release);
                awaiting.insert(park);
            }
            Saves::ReleaseAll => awaiting.clear(),
            Saves::Rename { old, new } => {
                if awaiting.remove(&old) {
                    awaiting.insert(new);
                }
            }
        }
    }
}

/// The result of a transition: the mode after it, and what it does to the items awaiting their
/// save.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub mode: Mode,
    pub saves: Saves,
}

/// What `transition` reads besides the mode. It writes none of it.
#[derive(Debug, Clone, Copy)]
pub struct Context<'a> {
    /// The items of the rows seen, for the range of a selection and the rows next to an item.
    pub rows: &'a [ItemRef],
    /// The own items of the page, for the items under an item that a selection takes with it
    /// (ADR 049).
    pub items: &'a [ItemRef],
    /// True while an item awaits its save.
    pub awaiting_save: bool,
}

/// The step that `trigger` takes from `mode`, or None when it does not happen: the mode has
/// no such step, or a guard holds it back. A step can leave the mode as it is.
pub fn transition(mode: &Mode, trigger: &Trigger, context: &Context) -> Option<Step> {
    use Trigger::*;
    let step = |mode: Mode, saves: Saves| Some(Step { mode, saves });
    let input = |item: &str| Mode::Input {
        item_id: item.to_string(),
    };
    let select = |item: &str, dragging: bool| {
        let ids = selection_group(context.rows, context.items, item);
        Mode::Select(Selection::new(item, ids, dragging))
    };
    // A selection made anew keeps a drag that goes on
    let dragging = matches!(mode, Mode::Select(s) if s.is_dragging());
    let changed = |selection: &Selection, change: &dyn Fn(&mut Selection)| {
        let mut selection = selection.clone();
        change(&mut selection);
        step(Mode::Select(selection), Saves::Keep)
    };
    match (mode, trigger) {
        (Mode::Input { item_id: before }, Edit { item }) if before != item => step(
            input(item),
            Saves::ParkAndRelease {
                park: before.clone(),
                release: item.clone(),
            },
        ),
        (_, Edit { item }) => step(input(item), Saves::Release(vec![item.clone()])),
        (Mode::Input { item_id }, EditOver { item }) if item_id == item => {
            step(Mode::Read, Saves::Release(vec![item.clone()]))
        }
        (_, EditOver { item }) => step(mode.clone(), Saves::Release(vec![item.clone()])),
        (Mode::Input { item_id }, SaveStarted { item }) if item_id == item => {
            step(Mode::Read, Saves::Park(item.clone()))
        }
        (_, Replayed { edit: Some(item) }) => step(input(item), Saves::ReleaseAll),
        // The selection stays, so that the user can go on with it
        (Mode::Select(_), Replayed { edit: None }) => step(mode.clone(), Saves::ReleaseAll),
        (_, Replayed { edit: None }) => step(Mode::Read, Saves::ReleaseAll),
        (Mode::Read, PageUndo) if !context.awaiting_save => step(Mode::Read, Saves::Keep),
        // An item that the user began to edit while the page loaded stays edited (#1839)
        (Mode::Input { .. }, SeenRow { .. } | UrlItem { .. }) => None,
        // Nor is the item of the URL selected while an item awaits its save, and the selection
        // does not wait for the answer to the save (#1853)
        (_, SeenRow { item } | UrlItem { item }) if !context.awaiting_save => {
            step(select(item, dragging), Saves::Keep)
        }
        (_, StartFromEditor { item }) => step(select(item, dragging), Saves::ReleaseAll),
        (_, StartDrag { item }) => step(select(item, true), Saves::ReleaseAll),
        (Mode::Select(s), DragTo { item }) if s.is_dragging() => {
            changed(s, &|s| s.extend_drag_to(context.rows, context.items, item))
        }
        (Mode::Select(s), DragEnd) => changed(s, &|s| s.end_drag()),
        (Mode::Select(s), ExtendSelection { down: false }) => {
            changed(s, &|s| s.extend_up(context.rows, context.items))
        }
        (Mode::Select(s), ExtendSelection { down: true }) => {
            changed(s, &|s| s.extend_down(context.rows, context.items))
        }
        // A move is no extension, so it is not kept under the parent (ADR 049)
        (Mode::Select(s), StepSelection { down }) => {
            let item = row_next_to(context.rows, s.cursor(), *down)?;
            step(select(item, dragging), Saves::Keep)
        }
        (Mode::Select(_), EndSelection) => step(Mode::Read, Saves::Keep),
        (Mode::Select(s), ClickOutside) if !s.is_dragging() => step(Mode::Read, Saves::Keep),
        (_, PageOpened) => step(Mode::Read, Saves::ReleaseAll),
        // Opening a page closes the editor, and the text typed would be cut short
        (Mode::Read | Mode::Select(_), NewDay) if !context.awaiting_save => {
            step(mode.clone(), Saves::Keep)
        }
        (Mode::Input { item_id }, ItemsGone { ids }) if ids.contains(item_id) => {
            step(Mode::Read, Saves::Release(ids.iter().cloned().collect()))
        }
        (_, ItemsGone { ids }) => step(mode.clone(), Saves::Release(ids.iter().cloned().collect())),
        // The ends of a selection keep the old id (ADR 119, what the decision leaves out)
        (Mode::Input { item_id }, Renamed { old, new }) if item_id == old => step(
            input(new),
            Saves::Rename {
                old: old.clone(),
                new: new.clone(),
            },
        ),
        (_, Renamed { old, new }) => step(
            mode.clone(),
            Saves::Rename {
                old: old.clone(),
                new: new.clone(),
            },
        ),
        _ => None,
    }
}

/// The item of the row before (`down` false) or after the row of `item`, if there is one.
fn row_next_to<'a>(rows: &'a [ItemRef], item: &str, down: bool) -> Option<&'a str> {
    let idx = index_of(rows, item)?;
    let next = if down { idx + 1 } else { idx.checked_sub(1)? };
    rows.get(next).map(|row| row.id.as_str())
}

/// The kind of a mode, without what it holds.
#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModeKind {
    Read,
    Select,
    Input,
}

/// When a transition happens, besides its mode and its trigger.
#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Guard {
    /// Whether an item awaits its save or not.
    Always,
    /// Only while no item awaits its save.
    NoSaveAwaited,
}

/// A row of the table of the transitions: the transition `number` takes the mode `from`, on
/// the trigger named `trigger`, to the mode `to`, and does to the items awaiting their save
/// what the variant of `Saves` named `saves` does. A number has a row for each mode it starts
/// from.
#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Transition {
    pub number: &'static str,
    pub from: ModeKind,
    pub trigger: &'static str,
    pub guard: Guard,
    pub to: ModeKind,
    pub saves: &'static str,
}

#[cfg(test)]
const fn row(
    number: &'static str,
    from: ModeKind,
    trigger: &'static str,
    guard: Guard,
    to: ModeKind,
    saves: &'static str,
) -> Transition {
    Transition {
        number,
        from,
        trigger,
        guard,
        to,
        saves,
    }
}

/// Every transition that `transition` takes, numbered. The state diagram of
/// `docs/edit-modes-web.md` names its arrows by these numbers (ADR 119). A test tries every
/// trigger of a page on every mode, and finds each step here. Only the tests read it.
#[cfg(test)]
pub const TRANSITIONS: &[Transition] = {
    use Guard::*;
    use ModeKind::*;
    &[
        // The edit of an item begins
        row("T01", Read, "Edit", Always, Input, "Release"),
        row("T02", Select, "Edit", Always, Input, "Release"),
        // The item edited before awaits the end of its edit
        row("T03", Input, "Edit", Always, Input, "ParkAndRelease"),
        // The item edited already
        row("T04", Input, "Edit", Always, Input, "Release"),
        // The edit of the item that takes the keys is over
        row("T05", Input, "EditOver", Always, Read, "Release"),
        // The edit of an item awaiting its save is over
        row("T06", Read, "EditOver", Always, Read, "Release"),
        row("T06", Select, "EditOver", Always, Select, "Release"),
        row("T06", Input, "EditOver", Always, Input, "Release"),
        row("T07", Input, "SaveStarted", Always, Read, "Park"),
        // An undo or a redo puts the cursor back into an item
        row("T08", Read, "Replayed", Always, Input, "ReleaseAll"),
        row("T08", Select, "Replayed", Always, Input, "ReleaseAll"),
        row("T08", Input, "Replayed", Always, Input, "ReleaseAll"),
        // An undo or a redo of the selection, or with no cursor
        row("T09", Read, "Replayed", Always, Read, "ReleaseAll"),
        row("T09", Input, "Replayed", Always, Read, "ReleaseAll"),
        row("T10", Select, "Replayed", Always, Select, "ReleaseAll"),
        row("T11", Read, "PageUndo", NoSaveAwaited, Read, "Keep"),
        row("T12", Read, "SeenRow", NoSaveAwaited, Select, "Keep"),
        row("T13", Select, "SeenRow", NoSaveAwaited, Select, "Keep"),
        row("T14", Read, "UrlItem", NoSaveAwaited, Select, "Keep"),
        row("T15", Select, "UrlItem", NoSaveAwaited, Select, "Keep"),
        row("T16", Read, "StartFromEditor", Always, Select, "ReleaseAll"),
        row(
            "T16",
            Input,
            "StartFromEditor",
            Always,
            Select,
            "ReleaseAll",
        ),
        // A drag that goes on keeps going
        row(
            "T17",
            Select,
            "StartFromEditor",
            Always,
            Select,
            "ReleaseAll",
        ),
        row("T18", Read, "StartDrag", Always, Select, "ReleaseAll"),
        row("T18", Select, "StartDrag", Always, Select, "ReleaseAll"),
        row("T18", Input, "StartDrag", Always, Select, "ReleaseAll"),
        row("T19", Select, "DragTo", Always, Select, "Keep"),
        row("T20", Select, "DragEnd", Always, Select, "Keep"),
        row("T21", Select, "StepSelection", Always, Select, "Keep"),
        row("T22", Select, "ExtendSelection", Always, Select, "Keep"),
        row("T23", Select, "EndSelection", Always, Read, "Keep"),
        row("T24", Select, "ClickOutside", Always, Read, "Keep"),
        row("T25", Read, "PageOpened", Always, Read, "ReleaseAll"),
        row("T25", Select, "PageOpened", Always, Read, "ReleaseAll"),
        row("T25", Input, "PageOpened", Always, Read, "ReleaseAll"),
        // The page that opens then is T25
        row("T26", Read, "NewDay", NoSaveAwaited, Read, "Keep"),
        row("T26", Select, "NewDay", NoSaveAwaited, Select, "Keep"),
        // The item that takes the keys is gone
        row("T27", Input, "ItemsGone", Always, Read, "Release"),
        row("T28", Read, "ItemsGone", Always, Read, "Release"),
        row("T28", Select, "ItemsGone", Always, Select, "Release"),
        row("T28", Input, "ItemsGone", Always, Input, "Release"),
        row("T29", Read, "Renamed", Always, Read, "Rename"),
        row("T29", Select, "Renamed", Always, Select, "Rename"),
        row("T29", Input, "Renamed", Always, Input, "Rename"),
    ]
};

#[cfg(test)]
mod tests;
