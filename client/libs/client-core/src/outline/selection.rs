//! Multi-item selection, ported from `outline-selection.ts`: which items are selected, where
//! the selection starts, its cursor, and how it grows with Shift+Arrow or a mouse drag. The
//! outline state holds one while items are selected, and none otherwise, so a drag or the ends
//! of a selection never stay without it (ADR 119). The document-level listeners that the
//! Angular class installed belong to the shell, which forwards the keys as events while the
//! state reports selection mode.

use super::tree::{get_subtree, ids_of_range_with_subtrees, index_of, selection_start_index};
use crate::model::ItemRef;
use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selection {
    /// The item the selection started from.
    anchor: String,
    /// The cursor of the selection: the end that the arrows and the drag move.
    cursor: String,
    /// True while the mouse button is held after dragging out of an editor.
    dragging: bool,
    /// The selected items: from the anchor to the cursor, each with everything under it.
    selected: HashSet<String>,
}

impl Selection {
    /// A selection of `selected` that starts from `anchor`, which is its cursor too: a drag let
    /// go over its own item still has one for the keys (#1838). `dragging` when it follows the
    /// mouse until the button is released.
    pub(super) fn new(anchor: &str, selected: HashSet<String>, dragging: bool) -> Selection {
        Selection {
            anchor: anchor.to_string(),
            cursor: anchor.to_string(),
            dragging,
            selected,
        }
    }

    pub fn is_dragging(&self) -> bool {
        self.dragging
    }

    /// The cursor of the selection: the end that the arrows move.
    pub fn cursor(&self) -> &str {
        &self.cursor
    }

    /// The item the selection started from.
    #[cfg(test)]
    pub(super) fn anchor(&self) -> &str {
        &self.anchor
    }

    pub fn selected(&self) -> &HashSet<String> {
        &self.selected
    }

    #[cfg(test)]
    pub(super) fn set_selected(&mut self, ids: HashSet<String>) {
        self.selected = ids;
    }

    /// The mouse button was released: the selection stays, the drag ends.
    pub(super) fn end_drag(&mut self) {
        self.dragging = false;
    }

    /// Extends a drag selection from the anchor to the item the mouse entered. `visible` are
    /// the visible items, `items` the own ones.
    pub(super) fn extend_drag_to(&mut self, visible: &[ItemRef], items: &[ItemRef], item_id: &str) {
        let (Some(anchor_idx), Some(entered_idx)) =
            (index_of(visible, &self.anchor), index_of(visible, item_id))
        else {
            self.cursor = item_id.to_string();
            return;
        };
        // A selection from a child stays under its parent (ADR 049)
        let current_idx = entered_idx.min(last_under_parent(visible, anchor_idx));
        self.cursor = visible[current_idx].id.clone();
        let start = selection_start_index(visible, anchor_idx, current_idx);
        let end = anchor_idx.max(current_idx);
        self.select_range(visible, items, start, end);
    }

    pub(super) fn extend_up(&mut self, visible: &[ItemRef], items: &[ItemRef]) {
        let (Some(mut cursor_idx), Some(anchor_idx)) = (
            index_of(visible, &self.cursor),
            index_of(visible, &self.anchor),
        ) else {
            return;
        };
        if cursor_idx == 0 {
            return;
        }
        // When expanding upward, skip past items already in the selection
        if cursor_idx <= anchor_idx {
            while cursor_idx >= 1 && self.selected.contains(&visible[cursor_idx - 1].id) {
                cursor_idx -= 1;
            }
            if cursor_idx == 0 {
                return;
            }
        }
        self.cursor = visible[cursor_idx - 1].id.clone();
        self.select_from_anchor_to_cursor(visible, items);
    }

    pub(super) fn extend_down(&mut self, visible: &[ItemRef], items: &[ItemRef]) {
        let (Some(mut cursor_idx), Some(anchor_idx)) = (
            index_of(visible, &self.cursor),
            index_of(visible, &self.anchor),
        ) else {
            return;
        };
        if cursor_idx >= anchor_idx {
            // A selection from a child stays under its parent (ADR 049)
            let last = last_under_parent(visible, anchor_idx);
            // When expanding downward, skip past items already in the selection
            while cursor_idx < last && self.selected.contains(&visible[cursor_idx + 1].id) {
                cursor_idx += 1;
            }
            if cursor_idx >= last {
                return;
            }
        } else {
            // When shrinking from above, the cursor is an ancestor that was pulled in with its
            // subtree; step past the subtree, or the next selection would pull it in again
            let subtree_end = cursor_idx + get_subtree(visible, &visible[cursor_idx].id).len() - 1;
            cursor_idx = subtree_end.min(anchor_idx - 1);
        }
        self.cursor = visible[cursor_idx + 1].id.clone();
        self.select_from_anchor_to_cursor(visible, items);
    }

    fn select_from_anchor_to_cursor(&mut self, visible: &[ItemRef], items: &[ItemRef]) {
        let (Some(anchor_idx), Some(cursor_idx)) = (
            index_of(visible, &self.anchor),
            index_of(visible, &self.cursor),
        ) else {
            return;
        };
        let start = selection_start_index(visible, anchor_idx, cursor_idx);
        // When selecting upward into a subtree, the cursor moves to the ancestor that was
        // pulled in, so the next Shift+Up continues from the correct position
        if cursor_idx < anchor_idx && start < cursor_idx {
            self.cursor = visible[start].id.clone();
        }
        let end = anchor_idx.max(cursor_idx);
        self.select_range(visible, items, start, end);
    }

    /// Selects the items from start to end (inclusive) together with their subtrees.
    fn select_range(&mut self, visible: &[ItemRef], items: &[ItemRef], start: usize, end: usize) {
        self.selected = ids_of_range_with_subtrees(visible, items, start, end);
    }
}

/// The index of the last item that a selection from `items[idx]` can reach downward: the
/// last descendant of its parent, or the last item when it has no parent (ADR 049).
fn last_under_parent(items: &[ItemRef], idx: usize) -> usize {
    let level = items[idx].level;
    match items[..idx].iter().rposition(|item| item.level < level) {
        Some(parent) => parent + get_subtree(items, &items[parent].id).len() - 1,
        None => items.len() - 1,
    }
}

#[cfg(test)]
mod tests {
    use super::super::state::OutlineState;
    use crate::model::TranscludedTrees;
    use crate::ops::steps::take_on;
    use crate::outline::transition::Trigger;
    use crate::testing::{item_with, plain_item};

    fn state() -> OutlineState {
        let mut state = OutlineState::default();
        let _ = state.set_items(vec![
            plain_item("a", 1, ""),
            plain_item("b", 2, ""),
            plain_item("c", 2, ""),
            plain_item("d", 1, ""),
            plain_item("e", 1, ""),
        ]);
        state
    }

    fn selected(state: &OutlineState) -> Vec<String> {
        let mut ids: Vec<String> = state.selected_item_ids().iter().cloned().collect();
        ids.sort();
        ids
    }

    // エディタから始めた選択を上に伸ばすと上の項目がその部分木ごと含まれ、下に伸ばすと再び縮み、終了すると選択モードが解除される。
    #[test]
    fn shift_up_pulls_in_whole_subtrees() {
        let mut state = state();
        take_on(&mut state, Trigger::StartFromEditor { item: "d".into() });
        assert!(state.item_selection_mode());
        assert_eq!(selected(&state), ["d"]);
        take_on(&mut state, Trigger::ExtendSelection { down: false });
        assert_eq!(selected(&state), ["a", "b", "c", "d"]);
        take_on(&mut state, Trigger::ExtendSelection { down: true });
        assert_eq!(selected(&state), ["d"]);
        take_on(&mut state, Trigger::ExtendSelection { down: true });
        assert_eq!(selected(&state), ["d", "e"]);
        take_on(&mut state, Trigger::EndSelection);
        assert!(!state.item_selection_mode());
        assert!(state.selected_item_ids().is_empty());
    }

    // ドラッグ選択は開始項目の部分木から始まり、マウスが入った項目まで広がる。ボタンを離した後はマウスが動いても選択が変わらない。
    #[test]
    fn drag_selection_follows_the_mouse() {
        let mut state = state();
        take_on(&mut state, Trigger::StartDrag { item: "a".into() });
        assert_eq!(selected(&state), ["a", "b", "c"]);
        take_on(&mut state, Trigger::DragTo { item: "e".into() });
        assert_eq!(selected(&state), ["a", "b", "c", "d", "e"]);
        take_on(&mut state, Trigger::DragEnd);
        take_on(&mut state, Trigger::DragTo { item: "a".into() });
        assert_eq!(selected(&state).len(), 5);
    }

    // 子の項目から始めた選択は、Shift+Downで親の子孫の終わりまで広がり、そこで止まる。別の木へは広がらない。
    #[test]
    fn shift_down_from_a_child_stops_at_the_end_of_its_parent() {
        let mut state = state();
        take_on(&mut state, Trigger::StartFromEditor { item: "b".into() });
        take_on(&mut state, Trigger::ExtendSelection { down: true });
        assert_eq!(selected(&state), ["b", "c"]);
        take_on(&mut state, Trigger::ExtendSelection { down: true });
        assert_eq!(selected(&state), ["b", "c"]);
    }

    // 一番上の項目の木がページの最後まで続くとき、その項目から始めた選択は、Shift+Downでそれ以上広がらない。
    #[test]
    fn shift_down_does_nothing_when_the_tree_of_a_top_item_reaches_the_end() {
        let mut state = OutlineState::default();
        let _ = state.set_items(vec![plain_item("a", 1, ""), plain_item("b", 2, "")]);
        take_on(&mut state, Trigger::StartFromEditor { item: "a".into() });
        take_on(&mut state, Trigger::ExtendSelection { down: true });
        assert_eq!(selected(&state), ["a", "b"]);
    }

    // 孫の項目から始めた選択は、Shift+Downで親の兄弟へ広がらない。
    #[test]
    fn shift_down_from_a_grandchild_stays_under_its_parent() {
        let mut state = OutlineState::default();
        let _ = state.set_items(vec![
            plain_item("a", 1, ""),
            plain_item("b", 2, ""),
            plain_item("g", 3, ""),
            plain_item("c", 2, ""),
        ]);
        take_on(&mut state, Trigger::StartFromEditor { item: "g".into() });
        take_on(&mut state, Trigger::ExtendSelection { down: true });
        assert_eq!(selected(&state), ["g"]);
    }

    // 子の項目から始めたドラッグは、マウスが親の外へ出ても、親の子孫の終わりで止まる。
    #[test]
    fn a_drag_from_a_child_stops_at_the_end_of_its_parent() {
        let mut state = state();
        take_on(&mut state, Trigger::StartDrag { item: "b".into() });
        take_on(&mut state, Trigger::DragTo { item: "e".into() });
        assert_eq!(selected(&state), ["b", "c"]);
    }

    // エディタから始めた選択も、その項目の子孫をすべて含む。
    #[test]
    fn a_selection_from_an_editor_takes_the_children_too() {
        let mut state = state();
        take_on(&mut state, Trigger::StartFromEditor { item: "a".into() });
        assert_eq!(selected(&state), ["a", "b", "c"]);
    }

    /// `a` with its child `b`, then `x` and `d`.
    fn state_with_a_child_above() -> OutlineState {
        let mut state = OutlineState::default();
        let _ = state.set_items(vec![
            plain_item("a", 1, ""),
            plain_item("b", 2, ""),
            plain_item("x", 1, ""),
            plain_item("d", 1, ""),
        ]);
        state
    }

    // 上に伸ばして親を取り込んだ選択をShift+Downで縮めると、選択カーソルは親の木の次の行へ移り、始点までの項目が選ばれる。
    #[test]
    fn shift_down_after_pulling_in_a_parent_steps_past_its_tree() {
        let mut state = state_with_a_child_above();
        take_on(&mut state, Trigger::StartFromEditor { item: "d".into() });
        take_on(&mut state, Trigger::ExtendSelection { down: false });
        take_on(&mut state, Trigger::ExtendSelection { down: false });
        assert_eq!(selected(&state), ["a", "b", "d", "x"]);

        take_on(&mut state, Trigger::ExtendSelection { down: true });

        assert_eq!(selected(&state), ["d", "x"]);
    }

    // 子の項目から始めた選択を、Shift+Upで親へ伸ばしてからShift+Downで縮めると、始めた子だけに戻る。
    #[test]
    fn shift_down_after_shift_up_from_a_child_goes_back_to_the_child() {
        let mut state = state();
        take_on(&mut state, Trigger::StartFromEditor { item: "b".into() });
        take_on(&mut state, Trigger::ExtendSelection { down: false });
        assert_eq!(selected(&state), ["a", "b", "c"]);

        take_on(&mut state, Trigger::ExtendSelection { down: true });

        assert_eq!(selected(&state), ["b"]);
    }

    // ドラッグで子の行まで選び、その上の親も選ばれているとき、Shift+Upは何もしない。選択カーソルも動かない。
    #[test]
    fn shift_up_does_nothing_when_everything_above_is_selected_by_a_drag() {
        let mut state = state_with_a_child_above();
        take_on(&mut state, Trigger::StartDrag { item: "d".into() });
        take_on(&mut state, Trigger::DragTo { item: "b".into() });
        take_on(&mut state, Trigger::DragEnd);
        assert_eq!(selected(&state), ["a", "b", "d", "x"]);

        take_on(&mut state, Trigger::ExtendSelection { down: false });

        assert_eq!(selected(&state), ["a", "b", "d", "x"]);
        assert_eq!(state.selection_cursor(), Some("b"));
    }

    /// "t" transcludes "src", which shows its child "c" under "t". "t" also has its own
    /// child "own", which is collapsed and so hidden, with its child "hidden".
    fn state_with_transclusion() -> OutlineState {
        let mut state = OutlineState::default();
        let _ = state.set_items(vec![
            plain_item("x", 1, ""),
            item_with("t", 1, |i| i.transclude_item_id = Some("src".into())),
            item_with("own", 2, |i| i.collapsed = true),
            plain_item("hidden", 3, ""),
            plain_item("y", 1, ""),
        ]);
        let mut trees = TranscludedTrees::new();
        trees.insert(
            "src".into(),
            vec![plain_item("src", 1, ""), plain_item("c", 2, "")],
        );
        state.set_transcluded_trees(trees);
        state
    }

    // トランスクルージョンを選ぶと、その下に見える項目と、折りたたまれた自分の子も選ばれる。
    // エディタから始めても、範囲を広げても、ドラッグでも同じである。
    #[test]
    fn selecting_a_transclusion_takes_everything_under_it() {
        let under_t = ["c", "hidden", "own", "t"];

        let mut state = state_with_transclusion();
        take_on(&mut state, Trigger::StartFromEditor { item: "t".into() });
        assert_eq!(selected(&state), under_t);

        let mut state = state_with_transclusion();
        take_on(&mut state, Trigger::StartFromEditor { item: "x".into() });
        take_on(&mut state, Trigger::ExtendSelection { down: true });
        assert_eq!(selected(&state), ["c", "hidden", "own", "t", "x"]);
        take_on(&mut state, Trigger::ExtendSelection { down: true });
        assert_eq!(selected(&state), ["c", "hidden", "own", "t", "x", "y"]);

        let mut state = state_with_transclusion();
        take_on(&mut state, Trigger::StartDrag { item: "t".into() });
        assert_eq!(selected(&state), under_t);
    }
}
