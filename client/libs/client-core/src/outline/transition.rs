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
    /// The edit of the item ended: its editor lost the keyboard, or the edit moved to another
    /// item. The item of the Input mode goes to Read, and awaits its save when it has text to
    /// save (`Context.unsaved`). Another item awaits its save no more (ADR 120, the second step;
    /// the fourth step leaves it as it is).
    EditEnded { item: String },
    /// The server answered the save of the item (`Event::EditorClosed`): it awaits its save no
    /// more.
    Saved { item: String },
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
    /// Only the cursor moves, in the item of the Input mode (ADR 120, 4): Enter in a block that
    /// is not closed, and a name picked in the list of the page names. It names no item: it is
    /// always for the item of the Input mode, and does not happen in Read and in Select.
    Cursor,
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

/// The result of a transition: the mode after it, what it does to the items awaiting their
/// save, and what it does to the item of the Input mode it leaves and to the one it is in after
/// (ADR 120, 2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub mode: Mode,
    pub saves: Saves,
    /// What a step that leaves the Input mode does to the item it leaves.
    pub exit: Exit,
    /// What a step into the Input mode, or within it, does to the item of the Input mode.
    pub entry: Entry,
}

/// What a step does to the item of the Input mode that it leaves: the exit action (ADR 120, 2
/// and 5). A step leaves the Input mode when it ends in Read or in Select, or when the item
/// of the Input mode changes; not when the server gave the item a new id (`Renamed`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Exit {
    /// The step does not leave the Input mode.
    None,
    /// The text that needs a save goes to the server.
    Save,
    /// The typed text goes, unsaved.
    Discard,
}

/// What a step does to the item of the Input mode after it: the entry action (ADR 120, 2 and
/// 4). A step enters the Input mode when it starts in Read or in Select, or when the item of
/// the Input mode changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Entry {
    /// Nothing.
    None,
    /// The editor of the item entered is asked to take the keyboard.
    Focus,
    /// Only the cursor moves, in the item of the Input mode.
    Cursor,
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
    /// True when the item of the Input mode has text that needs a save: typed and not saved,
    /// or a body that the save closes or splits (ADR 120, 5).
    pub unsaved: bool,
    /// The number that a step into the Input mode gives the Input mode (`Mode::Input.entered`,
    /// ADR 120, 1). `transition` is a pure function, so the outline state counts the numbers.
    pub next_entered: u64,
}

/// The step that `trigger` takes from `mode`, or None when it does not happen: the mode has
/// no such step, or a guard holds it back. A step can leave the mode as it is.
pub fn transition(mode: &Mode, trigger: &Trigger, context: &Context) -> Option<Step> {
    use Trigger::*;
    let step = |mode: Mode, saves: Saves, exit: Exit, entry: Entry| {
        Some(Step {
            mode,
            saves,
            exit,
            entry,
        })
    };
    // A step that keeps the Input mode as it is, or that neither leaves nor enters it
    let stay = |mode: Mode, saves: Saves| step(mode, saves, Exit::None, Entry::None);
    // A step that keeps the Input mode, and moves the cursor in its item
    let cursor = |mode: Mode, saves: Saves| step(mode, saves, Exit::None, Entry::Cursor);
    // A step out of the mode `mode`, into a mode that is no Input
    let out = |saves: Saves, to: Mode| match mode {
        Mode::Input { .. } => step(to, saves, Exit::Save, Entry::None),
        _ => stay(to, saves),
    };
    // The Input mode entered now
    let input = |item: &str| Mode::Input {
        item_id: item.to_string(),
        entered: context.next_entered,
    };
    // The Input mode on `item`, entered at the time `entered`
    let kept = |item: &str, entered: &u64| Mode::Input {
        item_id: item.to_string(),
        entered: *entered,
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
        stay(Mode::Select(selection), Saves::Keep)
    };
    match (mode, trigger) {
        // PROVISIONAL(ADR 120, D1): the item left awaits its save whether or not it has text to
        // save; ADR 120, 5 parks it only with `Context.unsaved`
        (
            Mode::Input {
                item_id: before, ..
            },
            Edit { item },
        ) if before != item => step(
            input(item),
            Saves::ParkAndRelease {
                park: before.clone(),
                release: item.clone(),
            },
            Exit::Save,
            Entry::Focus,
        ),
        // The item of the Input mode is edited again, as by a press on its body: the cursor
        // goes where it was pressed
        (Mode::Input { entered, .. }, Edit { item }) => {
            cursor(kept(item, entered), Saves::Release(vec![item.clone()]))
        }
        (_, Edit { item }) => step(
            input(item),
            Saves::Release(vec![item.clone()]),
            Exit::None,
            Entry::Focus,
        ),
        (Mode::Input { item_id, .. }, EditEnded { item }) if item_id == item => {
            let saves = match context.unsaved {
                true => Saves::Park(item.clone()),
                false => Saves::Release(vec![item.clone()]),
            };
            step(Mode::Read, saves, Exit::Save, Entry::None)
        }
        // PROVISIONAL(ADR 120, D6): the end of the edit of another item takes it out of the
        // items awaiting their saves, as the end of its edit did before; the fourth step of
        // ADR 120 leaves it there
        (_, EditEnded { item }) => stay(mode.clone(), Saves::Release(vec![item.clone()])),
        // PROVISIONAL(ADR 120, D5): the answer to the save ends the edit of the item, as the end
        // of its edit did before; ADR 120, 6 says that it changes no mode
        (Mode::Input { item_id, .. }, Saved { item }) if item_id == item => step(
            Mode::Read,
            Saves::Release(vec![item.clone()]),
            Exit::Save,
            Entry::None,
        ),
        (_, Saved { item }) => stay(mode.clone(), Saves::Release(vec![item.clone()])),
        // The cursor goes back into the item of the Input mode: it stays (ADR 120, 1).
        // PROVISIONAL(ADR 120, D3): `Exit::Discard` when the replay writes the item (ADR 120, 9);
        // the trigger does not tell that yet. The fourth step adds this exception of ADR 120, 9
        // (a discard without leaving the Input mode) to `broken_action_rules` of the tests
        (Mode::Input { item_id, entered }, Replayed { edit: Some(item) }) if item_id == item => {
            cursor(kept(item, entered), Saves::ReleaseAll)
        }
        // PROVISIONAL(ADR 120, D2): `Exit::Discard` when the replay writes the item left (ADR
        // 120, 9), and the item left awaits its save with `Context.unsaved` (ADR 120, 5)
        (Mode::Input { .. }, Replayed { edit: Some(item) }) => {
            step(input(item), Saves::ReleaseAll, Exit::Save, Entry::Focus)
        }
        (_, Replayed { edit: Some(item) }) => {
            step(input(item), Saves::ReleaseAll, Exit::None, Entry::Focus)
        }
        // The selection stays, so that the user can go on with it
        (Mode::Select(_), Replayed { edit: None }) => stay(mode.clone(), Saves::ReleaseAll),
        // PROVISIONAL(ADR 120, D2), from Input
        (_, Replayed { edit: None }) => out(Saves::ReleaseAll, Mode::Read),
        (Mode::Read, PageUndo) if !context.awaiting_save => stay(Mode::Read, Saves::Keep),
        // An item that the user began to edit while the page loaded stays edited (#1839)
        (Mode::Input { .. }, SeenRow { .. } | UrlItem { .. }) => None,
        // Nor is the item of the URL selected while an item awaits its save, and the selection
        // does not wait for the answer to the save (#1853)
        (_, SeenRow { item } | UrlItem { item }) if !context.awaiting_save => {
            stay(select(item, dragging), Saves::Keep)
        }
        // PROVISIONAL(ADR 120, D4), from Input: the item left awaits its save with
        // `Context.unsaved` (ADR 120, 10)
        (_, StartFromEditor { item }) => out(Saves::ReleaseAll, select(item, dragging)),
        (_, StartDrag { item }) => out(Saves::ReleaseAll, select(item, true)),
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
            stay(select(item, dragging), Saves::Keep)
        }
        (Mode::Select(_), EndSelection) => stay(Mode::Read, Saves::Keep),
        (Mode::Select(s), ClickOutside) if !s.is_dragging() => stay(Mode::Read, Saves::Keep),
        // The save of the exit goes, but the item left does not await it: the items of the
        // page before await their saves no longer (ADR 120, 5)
        (_, PageOpened) => out(Saves::ReleaseAll, Mode::Read),
        // Opening a page closes the editor, and the text typed would be cut short
        (Mode::Read | Mode::Select(_), NewDay) if !context.awaiting_save => {
            stay(mode.clone(), Saves::Keep)
        }
        (Mode::Input { .. }, Cursor) => cursor(mode.clone(), Saves::Keep),
        (Mode::Input { item_id, .. }, ItemsGone { ids }) if ids.contains(item_id) => step(
            Mode::Read,
            Saves::Release(ids.iter().cloned().collect()),
            Exit::Discard,
            Entry::None,
        ),
        (_, ItemsGone { ids }) => stay(mode.clone(), Saves::Release(ids.iter().cloned().collect())),
        // The ends of a selection keep the old id (ADR 119, what the decision leaves out). The
        // item of the Input mode under a new id is the same: no exit, no entry (ADR 120, 1)
        (Mode::Input { item_id, entered }, Renamed { old, new }) if item_id == old => stay(
            kept(new, entered),
            Saves::Rename {
                old: old.clone(),
                new: new.clone(),
            },
        ),
        (_, Renamed { old, new }) => stay(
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
/// the trigger named `trigger`, to the mode `to`, does to the items awaiting their save what
/// the variant of `Saves` named `saves` does, and returns the actions `exit` and `entry`. A
/// number has a row for each mode it starts from.
#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Transition {
    pub number: &'static str,
    pub from: ModeKind,
    pub trigger: &'static str,
    pub guard: Guard,
    pub to: ModeKind,
    pub saves: &'static str,
    pub exit: Exit,
    pub entry: Entry,
}

#[cfg(test)]
impl Transition {
    /// The row with the exit action `exit` and the entry action `entry`.
    const fn acts(self, exit: Exit, entry: Entry) -> Transition {
        Transition {
            exit,
            entry,
            ..self
        }
    }
}

/// A row that neither leaves nor enters the Input mode, until `acts` says otherwise.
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
        exit: Exit::None,
        entry: Entry::None,
    }
}

/// Every transition that `transition` takes, numbered. The state diagram of
/// `docs/edit-modes-web.md` names its arrows by these numbers (ADR 119). A test tries every
/// trigger of a page on every mode, and finds each step here. Only the tests read it.
///
/// A row marked PROVISIONAL keeps what the code does now, where ADR 120 says otherwise or can
/// be read in two ways. The mark names the question (D1 and on) of the pull request of the
/// second step of ADR 120 (#1856).
#[cfg(test)]
pub const TRANSITIONS: &[Transition] = {
    use Entry::{Cursor, Focus};
    use Exit::{Discard, Save};
    use Guard::*;
    use ModeKind::*;
    &[
        // The edit of an item begins
        row("T01", Read, "Edit", Always, Input, "Release").acts(Exit::None, Focus),
        row("T02", Select, "Edit", Always, Input, "Release").acts(Exit::None, Focus),
        // The item edited before awaits the end of its edit. PROVISIONAL(D1)
        row("T03", Input, "Edit", Always, Input, "ParkAndRelease").acts(Save, Focus),
        // The item edited already: the cursor goes where it was pressed
        row("T04", Input, "Edit", Always, Input, "Release").acts(Exit::None, Cursor),
        // The edit of the item that takes the keys ended, with nothing to save
        row("T05", Input, "EditEnded", Always, Read, "Release").acts(Save, Entry::None),
        // The edit of an item awaiting its save ended. PROVISIONAL(D6)
        row("T06", Read, "EditEnded", Always, Read, "Release"),
        row("T06", Select, "EditEnded", Always, Select, "Release"),
        row("T06", Input, "EditEnded", Always, Input, "Release"),
        // The edit of the item that takes the keys ended, and its save goes to the server
        row("T07", Input, "EditEnded", Always, Read, "Park").acts(Save, Entry::None),
        // An undo or a redo puts the cursor back into an item. PROVISIONAL(D2) from Input
        row("T08", Read, "Replayed", Always, Input, "ReleaseAll").acts(Exit::None, Focus),
        row("T08", Select, "Replayed", Always, Input, "ReleaseAll").acts(Exit::None, Focus),
        row("T08", Input, "Replayed", Always, Input, "ReleaseAll").acts(Save, Focus),
        // An undo or a redo of the selection, or with no cursor. PROVISIONAL(D2) from Input
        row("T09", Read, "Replayed", Always, Read, "ReleaseAll"),
        row("T09", Input, "Replayed", Always, Read, "ReleaseAll").acts(Save, Entry::None),
        row("T10", Select, "Replayed", Always, Select, "ReleaseAll"),
        row("T11", Read, "PageUndo", NoSaveAwaited, Read, "Keep"),
        row("T12", Read, "SeenRow", NoSaveAwaited, Select, "Keep"),
        row("T13", Select, "SeenRow", NoSaveAwaited, Select, "Keep"),
        row("T14", Read, "UrlItem", NoSaveAwaited, Select, "Keep"),
        row("T15", Select, "UrlItem", NoSaveAwaited, Select, "Keep"),
        // PROVISIONAL(D4) from Input
        row("T16", Read, "StartFromEditor", Always, Select, "ReleaseAll"),
        row(
            "T16",
            Input,
            "StartFromEditor",
            Always,
            Select,
            "ReleaseAll",
        )
        .acts(Save, Entry::None),
        // A drag that goes on keeps going
        row(
            "T17",
            Select,
            "StartFromEditor",
            Always,
            Select,
            "ReleaseAll",
        ),
        // PROVISIONAL(D4) from Input
        row("T18", Read, "StartDrag", Always, Select, "ReleaseAll"),
        row("T18", Select, "StartDrag", Always, Select, "ReleaseAll"),
        row("T18", Input, "StartDrag", Always, Select, "ReleaseAll").acts(Save, Entry::None),
        row("T19", Select, "DragTo", Always, Select, "Keep"),
        row("T20", Select, "DragEnd", Always, Select, "Keep"),
        row("T21", Select, "StepSelection", Always, Select, "Keep"),
        row("T22", Select, "ExtendSelection", Always, Select, "Keep"),
        row("T23", Select, "EndSelection", Always, Read, "Keep"),
        row("T24", Select, "ClickOutside", Always, Read, "Keep"),
        row("T25", Read, "PageOpened", Always, Read, "ReleaseAll"),
        row("T25", Select, "PageOpened", Always, Read, "ReleaseAll"),
        row("T25", Input, "PageOpened", Always, Read, "ReleaseAll").acts(Save, Entry::None),
        // The page that opens then is T25
        row("T26", Read, "NewDay", NoSaveAwaited, Read, "Keep"),
        row("T26", Select, "NewDay", NoSaveAwaited, Select, "Keep"),
        // The item that takes the keys is gone
        row("T27", Input, "ItemsGone", Always, Read, "Release").acts(Discard, Entry::None),
        row("T28", Read, "ItemsGone", Always, Read, "Release"),
        row("T28", Select, "ItemsGone", Always, Select, "Release"),
        row("T28", Input, "ItemsGone", Always, Input, "Release"),
        row("T29", Read, "Renamed", Always, Read, "Rename"),
        row("T29", Select, "Renamed", Always, Select, "Rename"),
        row("T29", Input, "Renamed", Always, Input, "Rename"),
        // An undo or a redo puts the cursor back into the item of the Input mode: the cursor
        // moves in it. PROVISIONAL(D3): the fourth step adds the discard without leaving the
        // Input mode (ADR 120, 9) to `broken_action_rules` of the tests
        row("T30", Input, "Replayed", Always, Input, "ReleaseAll").acts(Exit::None, Cursor),
        // The answer to the save of the item that takes the keys. PROVISIONAL(D5)
        row("T31", Input, "Saved", Always, Read, "Release").acts(Save, Entry::None),
        // The answer to the save of an item awaiting it
        row("T32", Read, "Saved", Always, Read, "Release"),
        row("T32", Select, "Saved", Always, Select, "Release"),
        row("T32", Input, "Saved", Always, Input, "Release"),
        // Only the cursor moves, in the item of the Input mode
        row("T33", Input, "Cursor", Always, Input, "Keep").acts(Exit::None, Cursor),
    ]
};

#[cfg(test)]
mod tests;
