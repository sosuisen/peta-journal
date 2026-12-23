//! The mode of the outline (Read, Select, Input, `docs/edit-modes-web.md`), and the invariant
//! that the type of the mode does not keep by itself. The harness checks it after every
//! `update` (ADR 119, the first step). The outline state holds the mode as one value (the third
//! step), so no item takes the keys while items are selected, and no drag goes on without a
//! selection: those cannot be written. What is left to check is the items awaiting their save,
//! which are held apart from the mode. Items may await their save in Select (ADR 120, 10).

use crate::app::Model;
use crate::outline::Mode;
use std::collections::HashMap;

/// A combination of the fields that the modes never make.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrokenInvariant {
    /// The item of the Input mode awaits its save. Every step into the Input mode takes its
    /// item out of the wait, and an item awaits its save only once it is left (ADR 120, 5).
    InputItemAwaitsSave,
}

/// The mode the outline is in. An item awaiting its save does not count: with no item that
/// takes the keys, it is Read.
pub fn shown_mode(model: &Model) -> &Mode {
    model.state.mode()
}

/// The invariants of the modes that the model breaks; none for a model that keeps them all.
pub fn broken_invariants(model: &Model) -> Vec<BrokenInvariant> {
    broken_invariants_of(model.state.mode(), model.state.awaiting_save())
}

/// The invariants of the modes that the mode `mode`, with the items `awaiting` awaiting their
/// save, breaks. The search of the states of the modes checks them too
/// (`outline::transition::tests::explore`).
pub fn broken_invariants_of(mode: &Mode, awaiting: &HashMap<String, u64>) -> Vec<BrokenInvariant> {
    let input_awaits =
        matches!(mode, Mode::Input { item_id, .. } if awaiting.contains_key(item_id));
    input_awaits
        .then_some(BrokenInvariant::InputItemAwaitsSave)
        .into_iter()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::steps::take;
    use crate::outline::transition::Trigger;
    use crate::testing::plain_item;

    /// A model with the items `a`, its child `a1`, and `b`.
    fn model() -> Model {
        let mut model = Model::default();
        let items = vec![
            plain_item("a", 1, ""),
            plain_item("a1", 2, ""),
            plain_item("b", 1, ""),
        ];
        let _ = crate::ops::steps::set_items(&mut model, items);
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
        let _ = take(&mut model, Trigger::UrlItem { item: "a".into() });

        assert!(matches!(shown_mode(&model), Mode::Select(_)));
        assert_eq!(broken_invariants(&model), []);
    }

    // 項目を編集しているモデルは、Inputで、不変条件を破らない。
    #[test]
    fn a_model_with_an_item_edited_is_input_and_keeps_the_invariants() {
        let mut model = model();
        let _ = take(&mut model, Trigger::Edit { item: "a".into() });

        assert_eq!(
            shown_mode(&model),
            &Mode::Input {
                item_id: "a".into(),
                entered: 1,
            }
        );
        assert_eq!(broken_invariants(&model), []);
    }

    // 保存待ちの項目だけがあるモデルは、Readで、不変条件を破らない。
    #[test]
    fn a_model_with_an_item_awaiting_its_save_only_is_read_and_keeps_the_invariants() {
        let mut model = model();
        let _ = take(&mut model, Trigger::Edit { item: "a".into() });
        crate::ops::edit::mark_dirty(&mut model, "a");
        let _ = take(&mut model, Trigger::EditEnded { item: "a".into() });

        assert_eq!(shown_mode(&model), &Mode::Read);
        assert_eq!(broken_invariants(&model), []);
    }

    // ドラッグで選んでいるモデルは、不変条件を破らない。
    #[test]
    fn a_model_selecting_by_a_drag_keeps_the_invariants() {
        let mut model = model();
        let _ = take(&mut model, Trigger::StartDrag { item: "a".into() });

        assert_eq!(broken_invariants(&model), []);
    }

    // 編集中の項目から選択を始め、その項目が保存待ちのまま選んでいるモデルは、不変条件を破らない（ADR 120、決定10）。
    #[test]
    fn a_model_selecting_items_while_the_item_left_awaits_its_save_keeps_the_invariants() {
        let mut model = model();
        let _ = take(&mut model, Trigger::Edit { item: "a".into() });
        crate::ops::edit::mark_dirty(&mut model, "a");
        let _ = take(&mut model, Trigger::StartFromEditor { item: "a".into() });

        assert!(matches!(shown_mode(&model), Mode::Select(_)));
        assert!(model.state.awaiting_save().contains_key("a"));
        assert_eq!(broken_invariants(&model), []);
    }

    // Inputの項目が保存待ちでもあるモデルは、不変条件を破る。どの遷移もこの形を作らないので、保存待ちの印をじかに付ける。
    #[test]
    fn a_model_whose_input_item_awaits_its_save_breaks_an_invariant() {
        let mut model = model();
        let _ = take(&mut model, Trigger::Edit { item: "a".into() });
        model.state.force_await_save("a");

        assert_eq!(
            broken_invariants(&model),
            [BrokenInvariant::InputItemAwaitsSave]
        );
    }
}
