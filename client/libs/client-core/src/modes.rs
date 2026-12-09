//! The mode of the outline (Read, Select, Input, `docs/edit-modes-web.md`), and the invariant
//! that the type of the mode does not keep by itself. The harness checks it after every
//! `update` (ADR 119, the first step). The outline state holds the mode as one value (the third
//! step), so no item takes the keys while items are selected, and no drag goes on without a
//! selection: those cannot be written. What is left to check is the items awaiting their save,
//! which are held apart from the mode.

use crate::app::Model;
use crate::outline::Mode;

/// A combination of the fields that the modes never make.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrokenInvariant {
    /// Items are selected while an item awaits its save. Every way into Select either ends
    /// those marks or waits until none is left, but one that is known (#1839): the item that
    /// the URL of a page or a journal names is selected when the page is read, in Read with an
    /// item awaiting its save as well (`screens::page::scroll_to_item`).
    AwaitingSaveWhileSelected,
}

/// The mode the outline is in. An item awaiting its save does not count: with no item that
/// takes the keys, it is Read.
pub fn shown_mode(model: &Model) -> &Mode {
    model.state.mode()
}

/// The invariants of the modes that the model breaks; none for a model that keeps them all.
pub fn broken_invariants(model: &Model) -> Vec<BrokenInvariant> {
    let selecting = model.state.item_selection_mode();
    let awaiting_while_selected = selecting && !model.state.awaiting_save().is_empty();
    awaiting_while_selected
        .then_some(BrokenInvariant::AwaitingSaveWhileSelected)
        .into_iter()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::plain_item;

    /// A model with the items `a`, its child `a1`, and `b`.
    fn model() -> Model {
        let mut model = Model::default();
        model.state.set_items(vec![
            plain_item("a", 1, ""),
            plain_item("a1", 2, ""),
            plain_item("b", 1, ""),
        ]);
        model
    }

    // 何も選ばず、何も編集していないモデルは、Readで、不変条件を破らない。
    #[test]
    fn a_model_with_nothing_selected_or_edited_is_read_and_keeps_the_invariants() {
        let model = model();

        assert_eq!(shown_mode(&model), &Mode::Read);
        assert_eq!(broken_invariants(&model), []);
    }

    // 項目を選んだモデルは、Selectで、不変条件を破らない。
    #[test]
    fn a_model_with_an_item_selected_is_select_and_keeps_the_invariants() {
        let mut model = model();
        model.state.select_subtree("a");

        assert!(matches!(shown_mode(&model), Mode::Select(_)));
        assert_eq!(broken_invariants(&model), []);
    }

    // 項目を編集しているモデルは、Inputで、不変条件を破らない。
    #[test]
    fn a_model_with_an_item_edited_is_input_and_keeps_the_invariants() {
        let mut model = model();
        model.state.add_editing_item("a");

        assert_eq!(
            shown_mode(&model),
            &Mode::Input {
                item_id: "a".into()
            }
        );
        assert_eq!(broken_invariants(&model), []);
    }

    // 保存待ちの項目だけがあるモデルは、Readで、不変条件を破らない。
    #[test]
    fn a_model_with_an_item_awaiting_its_save_only_is_read_and_keeps_the_invariants() {
        let mut model = model();
        model.state.add_editing_item("a");
        model.state.await_save("a");

        assert_eq!(shown_mode(&model), &Mode::Read);
        assert_eq!(broken_invariants(&model), []);
    }

    // ドラッグで選んでいるモデルは、不変条件を破らない。
    #[test]
    fn a_model_selecting_by_a_drag_keeps_the_invariants() {
        let mut model = model();
        model.state.start_drag("a");

        assert_eq!(broken_invariants(&model), []);
    }

    // 保存待ちの項目を残したまま、項目を選んだモデルは、選択中の保存待ちの不変条件を破る。
    #[test]
    fn a_model_selecting_items_while_an_item_awaits_its_save_breaks_an_invariant() {
        let mut model = model();
        model.state.add_editing_item("b");
        model.state.await_save("b");
        model.state.select_subtree("a");

        assert_eq!(
            broken_invariants(&model),
            [BrokenInvariant::AwaitingSaveWhileSelected]
        );
    }
}
