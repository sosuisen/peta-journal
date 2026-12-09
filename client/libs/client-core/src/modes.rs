//! The mode of the outline (Read, Select, Input, `docs/edit-modes-web.md`) as the fields of the
//! model show it now, and the invariants those fields keep. The harness checks them after every
//! `update` (ADR 119, the first step). The later steps hold the mode as one type, and replace
//! this module.

use crate::app::Model;

/// The mode of the outline, as the fields of the model show it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShownMode {
    Read,
    Select,
    Input,
}

/// A combination of the fields that the modes never make.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrokenInvariant {
    /// Items are selected while an item is edited. The fields cannot tell an item that takes
    /// the keys from an item whose save is awaited: both are among the edited ones. So this
    /// also finds an item awaiting its save in Select.
    EditedWhileSelected,
    /// A drag goes on with nothing selected.
    DraggedWithoutSelection,
    /// Items are selected without the item the selection started from, or without its cursor.
    SelectedWithoutEnds,
}

/// The mode the fields of the model show. An item awaiting its save shows as Input: the
/// fields do not tell it from an item that takes the keys.
pub fn shown_mode(model: &Model) -> ShownMode {
    if model.state.item_selection_mode() {
        ShownMode::Select
    } else if model.state.editing_item_ids().is_empty() {
        ShownMode::Read
    } else {
        ShownMode::Input
    }
}

/// The invariants of the modes that the model breaks; none for a model that keeps them all.
pub fn broken_invariants(model: &Model) -> Vec<BrokenInvariant> {
    let selecting = model.state.item_selection_mode();
    let selection = &model.selection;
    let has_ends = selection.anchor_item_id().is_some() && selection.extent_item_id().is_some();
    [
        (
            selecting && !model.state.editing_item_ids().is_empty(),
            BrokenInvariant::EditedWhileSelected,
        ),
        (
            selection.is_dragging() && !selecting,
            BrokenInvariant::DraggedWithoutSelection,
        ),
        (selecting && !has_ends, BrokenInvariant::SelectedWithoutEnds),
    ]
    .into_iter()
    .filter_map(|(broken, invariant)| broken.then_some(invariant))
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

        assert_eq!(shown_mode(&model), ShownMode::Read);
        assert_eq!(broken_invariants(&model), []);
    }

    // 項目を選んだモデルは、Selectで、不変条件を破らない。
    #[test]
    fn a_model_with_an_item_selected_is_select_and_keeps_the_invariants() {
        let mut model = model();
        model.selection.select_subtree(&mut model.state, "a");

        assert_eq!(shown_mode(&model), ShownMode::Select);
        assert_eq!(broken_invariants(&model), []);
    }

    // 項目を編集しているモデルは、Inputで、不変条件を破らない。
    #[test]
    fn a_model_with_an_item_edited_is_input_and_keeps_the_invariants() {
        let mut model = model();
        model.state.add_editing_item("a");

        assert_eq!(shown_mode(&model), ShownMode::Input);
        assert_eq!(broken_invariants(&model), []);
    }

    // ドラッグで選んでいるモデルは、不変条件を破らない。
    #[test]
    fn a_model_selecting_by_a_drag_keeps_the_invariants() {
        let mut model = model();
        model.selection.start_drag(&mut model.state, "a");

        assert_eq!(broken_invariants(&model), []);
    }

    // 項目を選んだまま、別の項目を編集中にしたモデルは、選択中の編集の不変条件を破る。
    #[test]
    fn a_model_editing_an_item_while_items_are_selected_breaks_an_invariant() {
        let mut model = model();
        model.state.add_editing_item("b");
        model.selection.select_subtree(&mut model.state, "a");

        assert_eq!(
            broken_invariants(&model),
            [BrokenInvariant::EditedWhileSelected]
        );
    }

    // 選択が解けたのにドラッグが続くモデルは、ドラッグの不変条件を破る。
    #[test]
    fn a_model_dragging_with_nothing_selected_breaks_an_invariant() {
        let mut model = model();
        model.selection.start_drag(&mut model.state, "a");
        model.state.clear_selection();

        assert_eq!(
            broken_invariants(&model),
            [BrokenInvariant::DraggedWithoutSelection]
        );
    }

    // 始点と選択カーソルのない選択中のモデルは、選択の端の不変条件を破る。
    #[test]
    fn a_model_selecting_without_the_ends_of_the_selection_breaks_an_invariant() {
        let mut model = model();
        model.state.set_item_selection_mode(true);

        assert_eq!(
            broken_invariants(&model),
            [BrokenInvariant::SelectedWithoutEnds]
        );
    }
}
