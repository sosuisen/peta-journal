//! Takes the steps between the modes of the outline (ADR 120, 3). This module is the one place
//! that calls `OutlineState::apply`: `apply` takes a key that only this module can make, so a
//! call from anywhere else does not compile.
//!
//! The step that `transition` returns holds its exit action and its entry action (ADR 120, 2).
//! This module carries out the entry action (ADR 120, 4): only it asks the shell to focus the
//! editor of an item. It does not carry out the exit action yet: the handlers of the events
//! still save themselves, as before; the fourth step of ADR 120 moves it here.

use crate::app::Model;
use crate::model::Item;
use crate::outline::transition::{Entry, Step, Trigger};
use crate::outline::OutlineState;

/// The key that `OutlineState::apply` takes. Only this module makes one.
pub struct StepKey(());

const KEY: StepKey = StepKey(());

/// Takes the step of `trigger`, with no cursor. Returns the step taken; None when it does not
/// happen, and nothing changed.
pub fn take(model: &mut Model, trigger: Trigger) -> Option<Step> {
    take_at(model, trigger, None)
}

/// Takes the step of `trigger`, and carries out its entry action with the cursor `cursor`, in
/// characters of the Markdown of the item of the Input mode (ADR 120, 2: the cursor is in no
/// trigger and no step). Returns the step taken; None when it does not happen, and nothing
/// changed.
pub fn take_at(model: &mut Model, trigger: Trigger, cursor: Option<usize>) -> Option<Step> {
    let unsaved = unsaved(model);
    take_on_state(&mut model.state, trigger, unsaved, cursor)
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

/// Moves the cursor to `cursor` in the item `item_id`, when it is the item of the Input mode
/// (`Trigger::Cursor`, ADR 120, 4). Nothing happens for another item: the cursor goes nowhere
/// but into the item edited.
pub fn move_cursor(model: &mut Model, item_id: &str, cursor: usize) {
    if model.state.input_item_id() == Some(item_id) {
        take_at(model, Trigger::Cursor, Some(cursor));
    }
}

/// Asks the shell to focus the editor of the item, at `cursor`, whether or not it is the item
/// of the Input mode. PROVISIONAL(ADR 120, paste): the answer to a paste puts the cursor into
/// the last item pasted, and leaves the Input mode where it is. The fourth step of ADR 120
/// makes that answer a step that moves the Input mode, and this goes.
pub fn focus_off_input(model: &mut Model, item_id: &str, cursor: usize) {
    model.state.ask_focus_on(&KEY, item_id, Some(cursor));
}

/// True when `trigger` would take a step now. Nothing changes.
pub fn allows(model: &Model, trigger: &Trigger) -> bool {
    model.state.allows(trigger, unsaved(model))
}

/// `Context.unsaved`: true when the item of the Input mode has text that needs a save.
fn unsaved(model: &Model) -> bool {
    (model.state.input_item_id())
        .is_some_and(|item_id| crate::ops::edit::needs_save(model, item_id))
}

/// Replaces the items of the outline, and drops the edit marks of the items gone.
pub fn set_items(model: &mut Model, items: Vec<Item>) {
    let gone = model.state.set_items(items);
    take(model, gone);
}

/// Deletes the items from the outline, and takes the step of the items gone.
pub fn delete_items(model: &mut Model, item_ids: &[String]) {
    let gone = model.state.delete_items(item_ids);
    take(model, gone);
}

/// Gives the item the new id that the server gave it, and takes the step of the rename.
pub fn rename_item(model: &mut Model, old_id: &str, new_id: &str) {
    let renamed = model.state.rename_item(old_id, new_id);
    take(model, renamed);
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
