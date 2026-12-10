//! Takes the steps between the modes of the outline (ADR 120, 3). This module is the one place
//! that calls `OutlineState::apply`: `apply` takes a key that only this module can make, so a
//! call from anywhere else does not compile.
//!
//! The step that `transition` returns holds its exit action and its entry action (ADR 120, 2).
//! This module does not carry them out yet: the handlers of the events still save and ask for
//! the focus themselves, as before. The third and the fourth step of ADR 120 move the entry
//! and the exit actions here.

use crate::app::Model;
use crate::model::Item;
use crate::outline::transition::{Step, Trigger};

/// The key that `OutlineState::apply` takes. Only this module makes one.
pub struct StepKey(());

const KEY: StepKey = StepKey(());

/// Takes the step of `trigger`. Returns the step taken; None when it does not happen, and
/// nothing changed.
pub fn take(model: &mut Model, trigger: Trigger) -> Option<Step> {
    let unsaved = unsaved(model);
    model.state.apply(&KEY, trigger, unsaved)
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
pub fn take_on(state: &mut crate::outline::OutlineState, trigger: Trigger) -> bool {
    state.apply(&KEY, trigger, false).is_some()
}

/// Takes the step of `trigger` on an outline state of a test, while the item of the Input mode
/// has text to save.
#[cfg(test)]
pub fn take_on_unsaved(state: &mut crate::outline::OutlineState, trigger: Trigger) -> bool {
    state.apply(&KEY, trigger, true).is_some()
}
