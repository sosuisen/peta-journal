//! Takes the steps between the modes of the outline (ADR 120, 3). This module is the one place
//! that calls `OutlineState::apply`: `apply` takes a key that only this module can make, so a
//! call from anywhere else does not compile.
//!
//! The step that `transition` returns holds its exit action and its entry action (ADR 120, 2).
//! This module carries out both: only it asks the shell to focus the editor of an item (ADR
//! 120, 4), and only it sends the save of the item that the Input mode leaves (ADR 120, 5).
//! Besides them, it sends one save more: that of an item whose text needs a save while it is
//! not the item of the Input mode (`Trigger::SaveLeft`).

use crate::app::{done, Cmd, Model};
use crate::model::Item;
use crate::ops::edit::{self, Refused};
use crate::outline::mode::Mode;
use crate::outline::transition::{Entry, Exit, Step, Trigger};
use crate::outline::OutlineState;
use crux_core::Command;

/// The key that `OutlineState::apply` takes. Only this module makes one.
pub struct StepKey(());

const KEY: StepKey = StepKey(());

/// Takes the step of `trigger`, with no cursor. Returns the command of its actions; nothing
/// when the step does not happen, and nothing changed.
pub fn take(model: &mut Model, trigger: Trigger) -> Cmd {
    take_at(model, trigger, None)
}

/// Takes the step of `trigger`, and carries out its entry action with the cursor `cursor`, in
/// characters of the Markdown of the item of the Input mode (ADR 120, 2: the cursor is in no
/// trigger and no step). Returns the command of its actions; nothing when the step does not
/// happen, and nothing changed.
pub fn take_at(model: &mut Model, trigger: Trigger, cursor: Option<usize>) -> Cmd {
    try_take_at(model, trigger, cursor).unwrap_or_else(done)
}

/// Takes the step of `trigger`, as `take` does. None when the step does not happen, and
/// nothing changed.
#[must_use]
pub fn try_take(model: &mut Model, trigger: Trigger) -> Option<Cmd> {
    try_take_at(model, trigger, None)
}

/// Takes the step of `trigger`, as `take_at` does. None when the step does not happen, and
/// nothing changed.
#[must_use]
fn try_take_at(model: &mut Model, trigger: Trigger, cursor: Option<usize>) -> Option<Cmd> {
    let unsaved = unsaved(model);
    let left = model.state.input_item_id().map(str::to_string);
    let saved_left = match &trigger {
        Trigger::SaveLeft { item } => Some(item.clone()),
        _ => None,
    };
    let refused = match &trigger {
        Trigger::EditEnded { .. } => Refused::Settles,
        _ => Refused::Waits,
    };
    let step = take_on_state(&mut model.state, trigger, unsaved, cursor)?;
    let exit = match left {
        Some(left) => exit(model, &step, &left, refused),
        None => done(),
    };
    let save_left = match saved_left {
        Some(item) => {
            let save = save_awaited(model, &item);
            edit::send_save(model, &item, save, Refused::Waits)
        }
        None => done(),
    };
    Some(Command::all([exit, save_left]))
}

/// Takes the step of `trigger` on the outline state, and carries out its entry action.
fn take_on_state(
    state: &mut OutlineState,
    trigger: Trigger,
    unsaved: bool,
    cursor: Option<usize>,
) -> Option<Step> {
    let step = state.apply(&KEY, trigger, unsaved)?;
    enter(state, &step, cursor);
    Some(step)
}

/// The entry action of `step` (ADR 120, 4). `Focus` asks for the focus of the editor of the
/// item entered, with no cursor when there is none. `Cursor` asks for the cursor only when
/// there is one: with none, nothing moves.
fn enter(state: &mut OutlineState, step: &Step, cursor: Option<usize>) {
    match (step.entry, cursor) {
        (Entry::Focus, _) | (Entry::Cursor, Some(_)) => state.ask_focus(&KEY, cursor),
        (Entry::None, _) | (Entry::Cursor, None) => {}
    }
}

/// The exit action of `step` on the item `left`, the item of the Input mode before it (ADR
/// 120, 5). `Save` sends the text of the item that needs a save, with the number of the save
/// that it awaits now, if it does: `refused` says what a refusal of that save does to the
/// wait. `Discard` drops the typed text, unsaved. The list of the page names of the item
/// closes when the step leaves the Input mode.
fn exit(model: &mut Model, step: &Step, left: &str, refused: Refused) -> Cmd {
    let stays = matches!(&step.mode, Mode::Input { item_id, .. } if item_id == left);
    match step.exit {
        Exit::None => done(),
        Exit::Save => edit::exit_save(model, left, save_awaited(model, left), refused),
        Exit::Discard => edit::exit_discard(model, left, !stays),
    }
}

/// The number of the save that the item awaits, if it does.
fn save_awaited(model: &Model, item_id: &str) -> Option<u64> {
    model.state.awaiting_save().get(item_id).copied()
}

/// Moves the cursor to `cursor` in the item `item_id`, when it is the item of the Input mode
/// (`Trigger::Cursor`, ADR 120, 4). Nothing happens for another item: the cursor goes nowhere
/// but into the item edited.
pub fn move_cursor(model: &mut Model, item_id: &str, cursor: usize) -> Cmd {
    match model.state.input_item_id() == Some(item_id) {
        true => take_at(model, Trigger::Cursor, Some(cursor)),
        false => done(),
    }
}

/// Puts the cursor at `cursor` in the item `item_id`: it moves in the item of the Input mode,
/// and the edit of any other item begins there (ADR 120, 4). As for the answer to a paste,
/// which puts the cursor after the text pasted, in the item pasted into or in the last item
/// that the paste made.
pub fn place_cursor(model: &mut Model, item_id: &str, cursor: usize) -> Cmd {
    let trigger = match model.state.input_item_id() == Some(item_id) {
        true => Trigger::Cursor,
        false => Trigger::Edit {
            item: item_id.to_string(),
        },
    };
    take_at(model, trigger, Some(cursor))
}

/// True when `trigger` would take a step now. Nothing changes.
pub fn allows(model: &Model, trigger: &Trigger) -> bool {
    model.state.allows(trigger, unsaved(model))
}

/// `Context.unsaved`: true when the item of the Input mode has text that needs a save.
fn unsaved(model: &Model) -> bool {
    (model.state.input_item_id()).is_some_and(|item_id| edit::needs_save(model, item_id))
}

/// Replaces the items of the outline, and drops the edit marks of the items gone.
pub fn set_items(model: &mut Model, items: Vec<Item>) -> Cmd {
    let gone = model.state.set_items(items);
    take(model, gone)
}

/// Deletes the items from the outline, and takes the step of the items gone.
pub fn delete_items(model: &mut Model, item_ids: &[String]) -> Cmd {
    let gone = model.state.delete_items(item_ids);
    take(model, gone)
}

/// Gives the item the new id that the server gave it, and takes the step of the rename.
pub fn rename_item(model: &mut Model, old_id: &str, new_id: &str) -> Cmd {
    let renamed = model.state.rename_item(old_id, new_id);
    take(model, renamed)
}

/// Takes the step of `trigger` on an outline state of a test, with no model around it.
#[cfg(test)]
pub fn take_on(state: &mut OutlineState, trigger: Trigger) -> bool {
    take_on_state(state, trigger, false, None).is_some()
}

/// Takes the step of `trigger` on an outline state of a test, with the cursor `cursor`.
#[cfg(test)]
pub fn take_on_at(state: &mut OutlineState, trigger: Trigger, cursor: Option<usize>) -> bool {
    take_on_state(state, trigger, false, cursor).is_some()
}

/// Takes the step of `trigger` on an outline state of a test, while the item of the Input mode
/// has text to save.
#[cfg(test)]
pub fn take_on_unsaved(state: &mut OutlineState, trigger: Trigger) -> bool {
    take_on_state(state, trigger, true, None).is_some()
}
