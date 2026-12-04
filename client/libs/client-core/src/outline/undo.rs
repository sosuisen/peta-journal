//! The undo and redo stacks, ported from `undo.service.ts`.

use crate::model::Item;

#[derive(Debug, Clone, PartialEq)]
#[allow(clippy::large_enum_variant)]
pub enum UndoOp {
    Update { before: Item, after: Item },
    Create { item: Item },
    Delete { item: Item },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CursorState {
    pub item_id: String,
    pub position: usize,
}

impl CursorState {
    pub fn new(item_id: impl Into<String>, position: usize) -> CursorState {
        CursorState {
            item_id: item_id.into(),
            position,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct UndoEntry {
    pub ops: Vec<UndoOp>,
    pub cursor_before: Option<CursorState>,
    pub cursor_after: Option<CursorState>,
    pub timestamp_ms: u64,
    pub label: String,
}

const MAX_STACK_SIZE: usize = 100;
const BODY_GROUP_INTERVAL_MS: u64 = 500;

#[derive(Debug, Default)]
pub struct UndoStacks {
    undo_stack: Vec<UndoEntry>,
    redo_stack: Vec<UndoEntry>,
    pending_ops: Vec<UndoOp>,
    pending_label: String,
    pending_cursor_before: Option<CursorState>,
    pending: bool,
    /// Counts the changes made here: every entry recorded, undone or redone. A page that
    /// was asked for at another count is older than what the screen shows.
    revision: u64,
}

impl UndoStacks {
    pub fn begin(&mut self, label: &str, cursor_before: Option<CursorState>) {
        self.pending_ops.clear();
        self.pending_label = label.to_string();
        self.pending_cursor_before = cursor_before;
        self.pending = true;
    }

    /// Records one entry that changes an item, in one step.
    pub fn record_update(&mut self, label: &str, before: &Item, after: &Item, now_ms: u64) {
        self.record_updates(label, [(before, after)], now_ms);
    }

    /// Records one entry that changes several items, in one step.
    pub fn record_updates<'a>(
        &mut self,
        label: &str,
        changes: impl IntoIterator<Item = (&'a Item, &'a Item)>,
        now_ms: u64,
    ) {
        self.begin(label, None);
        for (before, after) in changes {
            self.push_update(before, after);
        }
        self.commit(None, now_ms);
    }

    pub fn push_update(&mut self, before: &Item, after: &Item) {
        self.pending_ops.push(UndoOp::Update {
            before: before.clone(),
            after: after.clone(),
        });
    }

    pub fn push_create(&mut self, item: &Item) {
        self.pending_ops.push(UndoOp::Create { item: item.clone() });
    }

    pub fn push_delete(&mut self, item: &Item) {
        self.pending_ops.push(UndoOp::Delete { item: item.clone() });
    }

    /// Closes the entry begun with `begin`. Body edits of the same item within half a
    /// second are merged into one entry.
    pub fn commit(&mut self, cursor_after: Option<CursorState>, now_ms: u64) {
        if !self.pending || self.pending_ops.is_empty() {
            self.pending = false;
            return;
        }

        if self.pending_label == "body" {
            if let Some(top) = self.undo_stack.last_mut() {
                let same_item = match (top.ops.as_slice(), self.pending_ops.as_slice()) {
                    ([UndoOp::Update { after, .. }], [UndoOp::Update { before, .. }]) => {
                        after.id == before.id
                    }
                    _ => false,
                };
                if top.label == "body"
                    && now_ms.saturating_sub(top.timestamp_ms) < BODY_GROUP_INTERVAL_MS
                    && same_item
                {
                    if let (
                        Some(UndoOp::Update {
                            after: top_after, ..
                        }),
                        Some(UndoOp::Update {
                            after: new_after, ..
                        }),
                    ) = (top.ops.first_mut(), self.pending_ops.pop())
                    {
                        *top_after = new_after;
                    }
                    top.cursor_after = cursor_after;
                    top.timestamp_ms = now_ms;
                    self.pending_ops.clear();
                    self.pending = false;
                    self.redo_stack.clear();
                    self.revision += 1;
                    return;
                }
            }
        }

        let entry = UndoEntry {
            ops: std::mem::take(&mut self.pending_ops),
            cursor_before: self.pending_cursor_before.take(),
            cursor_after,
            timestamp_ms: now_ms,
            label: std::mem::take(&mut self.pending_label),
        };
        self.push_capped(entry, true);
        self.redo_stack.clear();
        self.pending = false;
        self.revision += 1;
    }

    /// The count of the changes made here. See [`UndoStacks::revision`] of the field.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn abort(&mut self) {
        self.pending_ops.clear();
        self.pending = false;
    }

    pub fn is_pending(&self) -> bool {
        self.pending
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn pop_undo(&mut self) -> Option<UndoEntry> {
        let entry = self.undo_stack.pop();
        self.revision += u64::from(entry.is_some());
        entry
    }

    pub fn pop_redo(&mut self) -> Option<UndoEntry> {
        let entry = self.redo_stack.pop();
        self.revision += u64::from(entry.is_some());
        entry
    }

    pub fn push_redo(&mut self, entry: UndoEntry) {
        self.push_capped(entry, false);
    }

    pub fn push_undo(&mut self, entry: UndoEntry) {
        self.push_capped(entry, true);
    }

    /// Takes the entries of typing at the top of the undo stack that changed an item whose id
    /// `is_typed` holds, and gives the item as it was before the first of them and after the
    /// last. None when no such entry is at the top. The entry that takes them in moves the
    /// revision on when it is committed.
    pub fn take_typing(&mut self, is_typed: impl Fn(&str) -> bool) -> Option<(Item, Item)> {
        let mut typed: Option<(Item, Item)> = None;
        while let Some(top) = self.undo_stack.last() {
            let [UndoOp::Update { before, after }] = top.ops.as_slice() else {
                break;
            };
            if top.label != "body" || !is_typed(&after.id) {
                break;
            }
            let after = typed.take().map_or(after.clone(), |(_, last)| last);
            typed = Some((before.clone(), after));
            self.undo_stack.pop();
        }
        typed
    }

    /// Calls `f` on every item that the recorded entries hold, in both stacks.
    pub fn for_each_item(&mut self, mut f: impl FnMut(&mut Item)) {
        let entries = self.undo_stack.iter_mut().chain(self.redo_stack.iter_mut());
        for op in entries.flat_map(|entry| entry.ops.iter_mut()) {
            match op {
                UndoOp::Update { before, after } => {
                    f(before);
                    f(after);
                }
                UndoOp::Create { item } | UndoOp::Delete { item } => f(item),
            }
        }
    }

    /// Points the entries of both stacks at the item `new` instead of the item `old_id`, as
    /// the server gave the item a new id (ADR 098): the item that an entry makes or deletes
    /// becomes `new`, and the updates and the cursors of the item take its id.
    pub fn repoint(&mut self, old_id: &str, new: &Item) {
        self.rename(old_id, &new.id);
        let entries = self.undo_stack.iter_mut().chain(self.redo_stack.iter_mut());
        for op in entries.flat_map(|entry| entry.ops.iter_mut()) {
            if let UndoOp::Create { item } | UndoOp::Delete { item } = op {
                if item.id == new.id {
                    *item = new.clone();
                }
            }
        }
    }

    /// Gives the id `new_id` to the item `old_id` wherever the entries of both stacks name it:
    /// in the items they hold and in their cursors. The items keep what they hold else, as the
    /// server made the item again under a new id (ADR 098).
    pub fn rename(&mut self, old_id: &str, new_id: &str) {
        self.for_each_item(|item| {
            if item.id == old_id {
                item.id = new_id.to_string();
            }
        });
        let entries = self.undo_stack.iter_mut().chain(self.redo_stack.iter_mut());
        let cursors = entries.flat_map(|e| [&mut e.cursor_before, &mut e.cursor_after]);
        for cursor in cursors.flatten().filter(|c| c.item_id == old_id) {
            cursor.item_id = new_id.to_string();
        }
    }

    /// Takes the making and the deleting of the item `id` out of the entries of both stacks:
    /// the server did not make it.
    pub fn forget(&mut self, id: &str) {
        let entries = self.undo_stack.iter_mut().chain(self.redo_stack.iter_mut());
        for entry in entries {
            entry.ops.retain(|op| {
                !matches!(op, UndoOp::Create { item } | UndoOp::Delete { item } if item.id == id)
            });
        }
    }

    pub fn clear(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.pending_ops.clear();
        self.pending = false;
    }

    fn push_capped(&mut self, entry: UndoEntry, undo: bool) {
        let stack = if undo {
            &mut self.undo_stack
        } else {
            &mut self.redo_stack
        };
        stack.push(entry);
        if stack.len() > MAX_STACK_SIZE {
            stack.remove(0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::plain_item;

    // 付け替えは、その項目の作成を新しい項目に替え、その項目の更新とカーソルのidを付け替える。ほかの項目には触れない。
    #[test]
    fn a_repoint_puts_the_new_item_in_place_of_the_old_id_only() {
        let mut undo = UndoStacks::default();
        undo.begin("x", Some(CursorState::new("$n", 1)));
        undo.push_create(&plain_item("$n", 1, "new"));
        undo.push_create(&plain_item("c", 1, "c"));
        undo.push_update(&plain_item("$n", 1, "a"), &plain_item("b", 1, "b"));
        undo.commit(Some(CursorState::new("c", 2)), 0);
        let new = plain_item("n", 2, "made");
        let mut updated = plain_item("$n", 1, "a");
        updated.id = "n".into();

        undo.repoint("$n", &new);

        let entry = undo.pop_undo().unwrap();
        assert_eq!(
            entry.ops,
            [
                UndoOp::Create { item: new },
                UndoOp::Create {
                    item: plain_item("c", 1, "c")
                },
                UndoOp::Update {
                    before: updated,
                    after: plain_item("b", 1, "b"),
                },
            ]
        );
        assert_eq!(entry.cursor_before, Some(CursorState::new("n", 1)));
        assert_eq!(entry.cursor_after, Some(CursorState::new("c", 2)));
    }

    // idの付け替えは、両方の履歴の、その項目の記録とカーソルのidだけを変える。記録の本文はそのままで、ほかの項目には触れない。
    #[test]
    fn a_rename_changes_the_id_of_the_item_only() {
        let mut undo = UndoStacks::default();
        undo.begin("x", Some(CursorState::new("old", 1)));
        undo.push_delete(&plain_item("old", 1, "deleted"));
        undo.push_update(&plain_item("old", 1, "a"), &plain_item("c", 1, "c"));
        undo.commit(Some(CursorState::new("c", 2)), 0);
        undo.begin("y", None);
        undo.push_create(&plain_item("old", 2, "made"));
        undo.commit(Some(CursorState::new("old", 4)), 1000);
        let redone = undo.pop_undo().unwrap();
        undo.push_redo(redone);

        undo.rename("old", "new");

        let renamed = |id: &str, level: i32, body: &str| {
            let mut item = plain_item("old", level, body);
            item.id = id.into();
            item
        };
        let redo = undo.pop_redo().unwrap();
        assert_eq!(
            redo.ops,
            [UndoOp::Create {
                item: renamed("new", 2, "made")
            }]
        );
        assert_eq!(redo.cursor_after, Some(CursorState::new("new", 4)));
        let entry = undo.pop_undo().unwrap();
        assert_eq!(
            entry.ops,
            [
                UndoOp::Delete {
                    item: renamed("new", 1, "deleted")
                },
                UndoOp::Update {
                    before: renamed("new", 1, "a"),
                    after: plain_item("c", 1, "c"),
                },
            ]
        );
        assert_eq!(entry.cursor_before, Some(CursorState::new("new", 1)));
        assert_eq!(entry.cursor_after, Some(CursorState::new("c", 2)));
    }

    // 取り込むのは、上に積まれた、打った項目の本文の記録だけである。ほかの項目の記録と、本文でない記録で止まる。
    #[test]
    fn taking_the_typing_stops_at_an_entry_of_another_item_or_kind() {
        let mut undo = UndoStacks::default();
        let a = |body: &str| plain_item("a", 1, body);
        undo.record_update("move", &a(""), &a(""), 0);
        undo.record_update("body", &plain_item("b", 1, ""), &plain_item("b", 1, "b"), 0);
        undo.record_update("body", &a(""), &a("x"), 1000);
        undo.record_update("body", &a("x"), &a("xy"), 2000);

        assert_eq!(undo.take_typing(|id| id == "a"), Some((a(""), a("xy"))));
        assert_eq!(undo.take_typing(|id| id == "a"), None);
        assert_eq!(undo.pop_undo().unwrap().label, "body");
        assert_eq!(undo.take_typing(|id| id == "a"), None);
        assert_eq!(undo.pop_undo().unwrap().label, "move");
    }

    // 忘れるのは、その項目の作成と削除だけである。
    #[test]
    fn forgetting_an_item_keeps_the_ops_of_the_others() {
        let mut undo = UndoStacks::default();
        undo.begin("x", None);
        undo.push_delete(&plain_item("b", 1, "b"));
        undo.push_delete(&plain_item("$n", 1, "new"));
        undo.commit(None, 0);

        undo.forget("$n");

        let ops = undo.pop_undo().unwrap().ops;
        assert_eq!(
            ops,
            [UndoOp::Delete {
                item: plain_item("b", 1, "b")
            }]
        );
    }

    // 同じ項目への本文編集が短い間隔で続くと、一つの undo エントリにまとめられる。
    #[test]
    fn groups_quick_body_edits() {
        let mut undo = UndoStacks::default();
        let a0 = plain_item("a", 1, "");
        let a1 = plain_item("a", 1, "h");
        let a2 = plain_item("a", 1, "hi");
        undo.begin("body", None);
        undo.push_update(&a0, &a1);
        undo.commit(None, 1000);
        undo.begin("body", None);
        undo.push_update(&a1, &a2);
        undo.commit(None, 1200);
        let entry = undo.pop_undo().unwrap();
        assert!(undo.pop_undo().is_none());
        match &entry.ops[0] {
            UndoOp::Update { before, after } => {
                assert_eq!(before.body, "");
                assert_eq!(after.body, "hi");
            }
            _ => panic!(),
        }
    }

    // 変更の数は、記録、取り消し、やり直しのたびに進む。まとめられた本文の編集でも進む。何も記録しない確定と、空のスタックの取り消しでは進まない。
    #[test]
    fn the_revision_moves_on_with_every_entry_recorded_undone_or_redone() {
        let mut undo = UndoStacks::default();
        let a0 = plain_item("a", 1, "");
        let a1 = plain_item("a", 1, "h");
        let a2 = plain_item("a", 1, "hi");
        assert_eq!(undo.revision(), 0);

        undo.begin("body", None);
        undo.commit(None, 1000);
        assert!(undo.pop_undo().is_none());
        assert!(undo.pop_redo().is_none());
        assert_eq!(undo.revision(), 0);

        undo.record_update("body", &a0, &a1, 1000);
        assert_eq!(undo.revision(), 1);
        undo.record_update("body", &a1, &a2, 1200);
        assert_eq!(undo.revision(), 2);

        let entry = undo.pop_undo().unwrap();
        assert_eq!(undo.revision(), 3);
        undo.push_redo(entry);
        assert_eq!(undo.revision(), 3);
        undo.pop_redo().unwrap();
        assert_eq!(undo.revision(), 4);
    }

    // 本文編集の間隔が結合の間隔を超えると、別々の undo エントリになる。
    #[test]
    fn separate_entries_after_the_interval() {
        let mut undo = UndoStacks::default();
        let a0 = plain_item("a", 1, "");
        let a1 = plain_item("a", 1, "h");
        undo.begin("body", None);
        undo.push_update(&a0, &a1);
        undo.commit(None, 1000);
        undo.begin("body", None);
        undo.push_update(&a1, &a0);
        undo.commit(None, 2000);
        assert!(undo.pop_undo().is_some());
        assert!(undo.pop_undo().is_some());
        assert!(!undo.can_undo());
    }

    // 操作のないコミットは undo スタックに積まれず、保留状態も残らない。
    #[test]
    fn empty_commit_is_dropped() {
        let mut undo = UndoStacks::default();
        undo.begin("x", None);
        undo.commit(None, 0);
        assert!(!undo.can_undo());
        assert!(!undo.is_pending());
    }
}
