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
    model.state.apply(&KEY, trigger)
}

/// True when `trigger` would take a step now. Nothing changes.
pub fn allows(model: &Model, trigger: &Trigger) -> bool {
    model.state.allows(trigger)
}

/// Replaces the items of the outline, and drops the edit marks of the items gone.
pub fn set_items(model: &mut Model, items: Vec<Item>) {
    let gone = model.state.set_items(items);
    take(model, gone);
}

/// Takes the step of `trigger` on an outline state of a test, with no model around it.
#[cfg(test)]
pub fn take_on(state: &mut crate::outline::OutlineState, trigger: Trigger) -> bool {
    state.apply(&KEY, trigger).is_some()
}
