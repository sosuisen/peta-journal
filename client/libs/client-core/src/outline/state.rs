//! The items of the outline and what the user is doing with them, ported from
//! `outline-state.service.ts`. The visible list is recomputed after every change, so
//! the readers never pay for it.

use super::mode::Mode;
use super::selection::Selection;
use crate::model::ItemExt;
use crate::model::{Item, ItemPosition, ItemRef, TranscludedTrees};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, LazyLock};

/// The selected items while none are.
static NOTHING_SELECTED: LazyLock<HashSet<String>> = LazyLock::new(HashSet::new);

/// A heading of the page, for the table of contents.
#[cfg_attr(feature = "facet_typegen", derive(facet::Facet))]
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Heading {
    pub id: String,
    pub text: String,
    pub level: u8,
}

/// The cursor an editor should open with, set once and consumed by the first editor that opens.
#[cfg_attr(feature = "facet_typegen", derive(facet::Facet))]
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct FocusRequest {
    /// Grows with every request, so the shell knows which one it already applied.
    pub seq: u64,
    pub item_id: String,
    pub cursor: Option<usize>,
    /// The text the editor takes with the cursor, when the core rewrote the text of an editor
    /// that is no item, as the dialog of a text of an atlas (`ops::draft`). None for the
    /// editor of an item: its text is the body of its row.
    pub text: Option<String>,
}

/// An order to put the cursor into the editor of an item, as the shell is asked to with
/// `UiOp::FocusEditor`. A shell that draws from the view model alone finds the order here.
#[cfg_attr(feature = "facet_typegen", derive(facet::Facet))]
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct FocusOrder {
    /// Grows with every order, so the shell knows which one it already carried out.
    pub number: u64,
    /// The first editor on the page when None.
    pub item_id: Option<String>,
}

/// The ids of the own items, each with the place of the item among them. A row of the outline
/// finds its item here at once: looking through the items for it, row by row, took most of the
/// time of the view model on a long page (#937).
#[derive(Debug, Default)]
pub struct OwnItemIds(HashMap<String, usize>);

impl OwnItemIds {
    pub fn contains(&self, item_id: &str) -> bool {
        self.0.contains_key(item_id)
    }

    /// The place of the item among the own items.
    fn place(&self, item_id: &str) -> Option<usize> {
        self.0.get(item_id).copied()
    }
}

/// The ids in the order of the items. An id that is there twice has the place of the first,
/// as a search from the start finds.
impl<'a> FromIterator<&'a str> for OwnItemIds {
    fn from_iter<I: IntoIterator<Item = &'a str>>(ids: I) -> Self {
        let mut places = HashMap::new();
        for (place, id) in ids.into_iter().enumerate() {
            places.entry(id.to_string()).or_insert(place);
        }
        OwnItemIds(places)
    }
}

#[derive(Debug, Default)]
pub struct OutlineState {
    items: Vec<ItemRef>,
    own_item_ids: OwnItemIds,
    visible: Vec<ItemRef>,
    focused_item_id: Option<String>,
    /// Read, Select or Input (ADR 119).
    mode: Mode,
    /// The items whose edit ended, but whose save the server has not answered yet (ADR 119).
    /// They show as edited still: the core keeps what the server has not confirmed (ADR 104).
    awaiting_save: HashSet<String>,
    collapsed_item_ids: HashSet<String>,
    focus_request: Option<FocusRequest>,
    focus_seq: u64,
    /// The number of the focus request that focused the focused item.
    focused_seq: u64,
    focus_order: Option<FocusOrder>,
    transcluded_trees: HashMap<String, Vec<ItemRef>>,
}

impl OutlineState {
    // ---- Reading ----

    /// The own items: the items of the pages shown in the outline, in order.
    pub fn items(&self) -> &[ItemRef] {
        &self.items
    }

    /// The own items plus transcluded descendants, minus collapsed subtrees.
    pub fn visible_items(&self) -> &[ItemRef] {
        &self.visible
    }

    /// IDs of the items that belong to the pages shown in this outline. Transcluded
    /// descendants are shown too, but they belong to their source page and are not in this set.
    pub fn own_item_ids(&self) -> &OwnItemIds {
        &self.own_item_ids
    }

    pub fn transcluded_trees(&self) -> &HashMap<String, Vec<ItemRef>> {
        &self.transcluded_trees
    }

    /// True for a transclusion whose source item is gone: it has nothing to show but its
    /// stored copy, and nothing to edit.
    pub fn is_broken_transclusion(&self, item_id: &str) -> bool {
        self.get_item_by_id(item_id)
            .and_then(|item| item.transclude_item_id.clone())
            .is_some_and(|source| {
                self.transcluded_trees
                    .get(&source)
                    .map(|t| t.is_empty())
                    .unwrap_or(true)
            })
    }

    pub fn focused_item_id(&self) -> Option<&str> {
        self.focused_item_id.as_deref()
    }

    /// The items shown as edited: the one that takes the keys, and those awaiting their save.
    pub fn editing_item_ids(&self) -> HashSet<String> {
        let input = self.input_item_id().map(str::to_string);
        input
            .into_iter()
            .chain(self.awaiting_save.iter().cloned())
            .collect()
    }

    /// True for the item that takes the keys, and for an item awaiting its save: both show as
    /// edited.
    pub fn is_editing(&self, item_id: &str) -> bool {
        self.input_item_id() == Some(item_id) || self.awaiting_save.contains(item_id)
    }

    /// True while an item takes the keys or awaits its save: the page waits for them.
    pub fn is_editing_any(&self) -> bool {
        self.input_item_id().is_some() || !self.awaiting_save.is_empty()
    }

    /// The item that takes the keys, while one is edited.
    pub fn input_item_id(&self) -> Option<&str> {
        match &self.mode {
            Mode::Input { item_id } => Some(item_id),
            _ => None,
        }
    }

    /// Read, Select or Input.
    pub fn mode(&self) -> &Mode {
        &self.mode
    }

    /// The selection, while items are selected.
    fn selection(&self) -> Option<&Selection> {
        match &self.mode {
            Mode::Select(selection) => Some(selection),
            _ => None,
        }
    }

    /// The selection, while items are selected, to change.
    fn selection_mut(&mut self) -> Option<&mut Selection> {
        match &mut self.mode {
            Mode::Select(selection) => Some(selection),
            _ => None,
        }
    }

    /// The items whose edit ended, but whose save the server has not answered yet.
    pub fn awaiting_save(&self) -> &HashSet<String> {
        &self.awaiting_save
    }

    pub fn selected_item_ids(&self) -> &HashSet<String> {
        self.selection()
            .map_or(&NOTHING_SELECTED, Selection::selected)
    }

    pub fn item_selection_mode(&self) -> bool {
        matches!(self.mode, Mode::Select(_))
    }

    /// True while items are selected by a drag that goes on.
    pub fn is_dragging(&self) -> bool {
        self.selection().is_some_and(Selection::is_dragging)
    }

    /// The cursor of the selection, the end that the arrows move, while items are selected.
    pub fn selection_cursor(&self) -> Option<&str> {
        self.selection().map(Selection::cursor)
    }

    pub fn focus_request(&self) -> Option<&FocusRequest> {
        self.focus_request.as_ref()
    }

    /// The number of the last focus request: a request made later has a greater one.
    pub fn focus_seq(&self) -> u64 {
        self.focus_seq
    }

    /// True when the item is focused, by a request made after the request `seq`: an edit of it
    /// began since.
    pub fn focused_after(&self, item_id: &str, seq: u64) -> bool {
        self.focused_item_id.as_deref() == Some(item_id) && self.focused_seq > seq
    }

    pub fn focus_order(&self) -> Option<&FocusOrder> {
        self.focus_order.as_ref()
    }

    pub fn is_collapsed(&self, item_id: &str) -> bool {
        self.collapsed_item_ids.contains(item_id)
    }

    pub fn is_own_item(&self, item_id: &str) -> bool {
        self.own_item_ids.contains(item_id)
    }

    /// Finds an item by its id, in the own items or the transcluded trees.
    pub fn get_item_by_id(&self, item_id: &str) -> Option<ItemRef> {
        if let Some(place) = self.own_item_ids.place(item_id) {
            return Some(self.items[place].clone());
        }
        self.transcluded_trees
            .values()
            .find_map(|tree| tree.iter().find(|b| b.id == item_id))
            .cloned()
    }

    /// The item as the visible list shows it (a transclusion root shows its source's body).
    pub fn get_visible_item(&self, item_id: &str) -> Option<ItemRef> {
        self.visible.iter().find(|b| b.id == item_id).cloned()
    }

    /// Checks whether the item has any immediate children (next item at a deeper level).
    pub fn has_children(&self, item_id: &str) -> bool {
        if let Some(idx) = self.own_item_ids.place(item_id) {
            let item = &self.items[idx];
            if let Some(source_id) = &item.transclude_item_id {
                if self
                    .transcluded_trees
                    .get(source_id)
                    .map(|t| t.len() > 1)
                    .unwrap_or(false)
                {
                    return true;
                }
            }
            return self
                .items
                .get(idx + 1)
                .map(|next| next.level > item.level)
                .unwrap_or(false);
        }
        for tree in self.transcluded_trees.values() {
            if let Some(idx) = tree.iter().position(|t| t.id == item_id) {
                return tree
                    .get(idx + 1)
                    .map(|next| next.level > tree[idx].level)
                    .unwrap_or(false);
            }
        }
        false
    }

    /// All descendant items of the given own item.
    pub fn get_children(&self, item_id: &str) -> Vec<ItemRef> {
        let Some(idx) = self.items.iter().position(|b| b.id == item_id) else {
            return Vec::new();
        };
        let parent_level = self.items[idx].level;
        self.items[idx + 1..]
            .iter()
            .take_while(|b| b.level > parent_level)
            .cloned()
            .collect()
    }

    /// The ids of an item and of everything under it, as a selection takes them.
    pub fn selection_group(&self, item_id: &str) -> HashSet<String> {
        super::tree::selection_group(&self.visible, &self.items, item_id)
    }

    /// The item and all its descendants as a group.
    pub fn get_item_with_children(&self, item_id: &str) -> Vec<ItemRef> {
        let Some(item) = self.get_item_by_id(item_id) else {
            return Vec::new();
        };
        let mut group = vec![item];
        group.extend(self.get_children(item_id));
        group
    }

    /// The headings of the own items, for the table of contents.
    pub fn headings(&self) -> Vec<Heading> {
        self.items
            .iter()
            .filter(|item| item.has_type("heading"))
            .map(|item| {
                let level =
                    flatmarkdown_ast::heading_level(&crate::asts::parse(&item.body)).unwrap_or(1);
                let text = item.body.trim_start_matches('#').trim_start().to_string();
                Heading {
                    id: item.id.clone(),
                    text,
                    level,
                }
            })
            .collect()
    }

    // ---- Items ----

    /// Replaces all items and rebuilds the collapsed set from their collapsed flags.
    /// An edit mark on an item that is not among them is dropped: nothing shown could end
    /// that edit, and a mark left behind holds back every later reload.
    pub fn set_items(&mut self, items: Vec<Item>) {
        self.items = items.into_iter().map(Arc::new).collect();
        self.collapsed_item_ids = self
            .items
            .iter()
            .filter(|b| b.collapsed)
            .map(|b| b.id.clone())
            .collect();
        let shown = |id: &str| self.items.iter().any(|i| i.id == id);
        if self.input_item_id().is_some_and(|id| !shown(id)) {
            self.mode = Mode::Read;
        }
        let items = &self.items;
        self.awaiting_save
            .retain(|id| items.iter().any(|i| i.id == *id));
        self.refresh();
    }

    /// Replaces all items, keeping the collapsed set as it is; for lists built from the
    /// current items (a page reloaded in place, journals appended).
    pub fn set_item_refs(&mut self, items: Vec<ItemRef>) {
        self.items = items;
        self.refresh();
    }

    pub fn add_item(&mut self, item: Item, position: &ItemPosition) {
        self.add_items(vec![item], position);
    }

    pub fn add_items(&mut self, items: Vec<Item>, position: &ItemPosition) {
        let idx = self.resolve_insertion_index(&self.items, position);
        let refs: Vec<ItemRef> = items.into_iter().map(Arc::new).collect();
        self.items.splice(idx..idx, refs);
        self.refresh();
    }

    /// Changes an item in place, in the own items or in a transcluded tree.
    pub fn update_item(&mut self, item_id: &str, change: impl FnOnce(&mut Item)) -> bool {
        if let Some(slot) = self.items.iter_mut().find(|b| b.id == item_id) {
            let mut item = (**slot).clone();
            change(&mut item);
            *slot = Arc::new(item);
            self.refresh();
            return true;
        }
        for tree in self.transcluded_trees.values_mut() {
            if let Some(slot) = tree.iter_mut().find(|b| b.id == item_id) {
                let mut item = (**slot).clone();
                change(&mut item);
                *slot = Arc::new(item);
                self.refresh();
                return true;
            }
        }
        false
    }

    /// Sets the body of every copy of an item: the own item, and the one in a transcluded tree
    /// when the page also shows it as a transclusion.
    pub fn set_body(&mut self, item_id: &str, body: &str) {
        let trees = self.transcluded_trees.values_mut().flatten();
        for slot in self.items.iter_mut().chain(trees) {
            if slot.id == item_id {
                let mut item = (**slot).clone();
                item.body = body.to_string();
                *slot = Arc::new(item);
            }
        }
        self.refresh();
    }

    /// Replaces an item with the given one, keeping its place.
    pub fn replace_item(&mut self, item: &Item) -> bool {
        let new = item.clone();
        self.update_item(&item.id, move |slot| *slot = new)
    }

    pub fn delete_item(&mut self, item_id: &str) {
        if self.items.iter().any(|b| b.id == item_id) {
            self.items.retain(|b| b.id != item_id);
        } else {
            for tree in self.transcluded_trees.values_mut() {
                if tree.iter().any(|b| b.id == item_id) {
                    tree.retain(|b| b.id != item_id);
                    break;
                }
            }
        }
        self.refresh();
    }

    pub fn delete_items(&mut self, item_ids: &[String]) {
        let ids: HashSet<&String> = item_ids.iter().collect();
        self.items.retain(|b| !ids.contains(&b.id));
        // An item of a source page that a transclusion shows is deleted on its page
        for tree in self.transcluded_trees.values_mut() {
            tree.retain(|b| !ids.contains(&b.id));
        }
        if self
            .input_item_id()
            .is_some_and(|id| ids.iter().any(|gone| *gone == id))
        {
            self.mode = Mode::Read;
        }
        self.awaiting_save.retain(|id| !ids.contains(id));
        self.refresh();
    }

    /// Atomically removes old items and inserts new items at the target position.
    pub fn replace_items(
        &mut self,
        old_ids: &[String],
        new_items: Vec<Item>,
        position: &ItemPosition,
    ) {
        let ids: HashSet<&String> = old_ids.iter().collect();
        let mut filtered: Vec<ItemRef> = self
            .items
            .iter()
            .filter(|b| !ids.contains(&b.id))
            .cloned()
            .collect();
        let idx = self.resolve_insertion_index(&filtered, position);
        filtered.splice(idx..idx, new_items.into_iter().map(Arc::new));
        self.items = filtered;
        self.refresh();
    }

    /// Gives the item `old_id` the id `new_id`, with its edit mark and its focus, as the server
    /// made it again under a new id (ADR 098). It keeps its place and its body.
    pub fn rename_item(&mut self, old_id: &str, new_id: &str) {
        let trees = self.transcluded_trees.values_mut().flatten();
        for slot in self.items.iter_mut().chain(trees) {
            if slot.id == old_id {
                let mut item = (**slot).clone();
                item.id = new_id.to_string();
                *slot = Arc::new(item);
            }
        }
        if let Mode::Input { item_id } = &mut self.mode {
            if item_id == old_id {
                *item_id = new_id.to_string();
            }
        }
        if self.awaiting_save.remove(old_id) {
            self.awaiting_save.insert(new_id.to_string());
        }
        if self.focused_item_id.as_deref() == Some(old_id) {
            self.focused_item_id = Some(new_id.to_string());
        }
        if let Some(request) = self.focus_request.as_mut().filter(|r| r.item_id == old_id) {
            request.item_id = new_id.to_string();
        }
        let order = self.focus_order.as_mut();
        if let Some(order) = order.filter(|o| o.item_id.as_deref() == Some(old_id)) {
            order.item_id = Some(new_id.to_string());
        }
        self.refresh();
    }

    // ---- Transclusion ----

    /// Replaces the transcluded trees with the given ones.
    pub fn set_transcluded_trees(&mut self, trees: TranscludedTrees) {
        self.transcluded_trees.clear();
        self.merge_transcluded_trees(trees);
    }

    /// Adds trees to the ones already held, e.g. when another page is appended to a journal.
    pub fn merge_transcluded_trees(&mut self, trees: TranscludedTrees) {
        for (source_id, items) in trees {
            for item in &items {
                if item.collapsed {
                    self.collapsed_item_ids.insert(item.id.clone());
                } else {
                    self.collapsed_item_ids.remove(&item.id);
                }
            }
            self.transcluded_trees
                .insert(source_id, items.into_iter().map(Arc::new).collect());
        }
        self.refresh();
    }

    // ---- Editing, focus, selection ----

    /// Marks an item as edited: it takes the keys. A selection ends then: an item is either
    /// edited or selected, never both, or the keys of the selection would reach the editor
    /// (#1838). The item that took the keys before keeps its mark until its edit ends, as it
    /// awaits its save.
    pub fn add_editing_item(&mut self, item_id: &str) {
        self.awaiting_save.remove(item_id);
        let input = Mode::Input {
            item_id: item_id.to_string(),
        };
        if let Mode::Input { item_id: before } = std::mem::replace(&mut self.mode, input) {
            if before != item_id {
                self.awaiting_save.insert(before);
            }
        }
    }

    /// The edit of the item is over, and so is the wait for its save.
    pub fn remove_editing_item(&mut self, item_id: &str) {
        if self.input_item_id() == Some(item_id) {
            self.mode = Mode::Read;
        }
        self.awaiting_save.remove(item_id);
    }

    /// No item is edited, and no save is awaited.
    pub fn remove_all_editing_items(&mut self) {
        if self.input_item_id().is_some() {
            self.mode = Mode::Read;
        }
        self.awaiting_save.clear();
    }

    /// The edit of the item ended, and its save went to the server: it no longer takes the
    /// keys, but keeps its mark until the answer. Nothing changes for an item that does not
    /// take the keys.
    pub fn await_save(&mut self, item_id: &str) {
        if self.input_item_id() == Some(item_id) {
            self.mode = Mode::Read;
            self.awaiting_save.insert(item_id.to_string());
        }
    }

    /// Focuses an item and records the cursor the next editor of it opens with.
    pub fn set_focused_item(&mut self, item_id: &str, cursor: Option<usize>) {
        self.focused_item_id = Some(item_id.to_string());
        self.focus_seq += 1;
        self.focused_seq = self.focus_seq;
        self.focus_request = Some(FocusRequest {
            seq: self.focus_seq,
            item_id: item_id.to_string(),
            cursor,
            text: None,
        });
    }

    /// Asks the editor `editor_id`, which is no item, to take `text` with the cursor at
    /// `cursor`. No item is focused by it: the outline stays as it is.
    pub fn ask_editor(&mut self, editor_id: &str, text: String, cursor: usize) {
        self.focus_seq += 1;
        self.focus_request = Some(FocusRequest {
            seq: self.focus_seq,
            item_id: editor_id.to_string(),
            cursor: Some(cursor),
            text: Some(text),
        });
    }

    /// Counts an order to focus the editor of an item. Goes with every `UiOp::FocusEditor`.
    /// Returns the number of the order, which its answer carries back to the core.
    pub fn order_focus(&mut self, item_id: Option<&str>) -> u64 {
        let number = self.focus_order.as_ref().map_or(0, |order| order.number) + 1;
        self.focus_order = Some(FocusOrder {
            number,
            item_id: item_id.map(str::to_string),
        });
        number
    }

    /// Shows the children of an item hidden or shown.
    pub fn set_collapsed(&mut self, item_id: &str, collapsed: bool) {
        if collapsed {
            self.collapsed_item_ids.insert(item_id.to_string());
        } else {
            self.collapsed_item_ids.remove(item_id);
        }
        self.refresh();
    }

    /// Selects an item together with its subtree, e.g. the item the page was opened on. A drag
    /// that goes on keeps going, from the item.
    pub fn select_subtree(&mut self, item_id: &str) {
        let ids = self.selection_group(item_id);
        let dragging = self.is_dragging();
        self.select(Selection::new(item_id, ids, dragging));
    }

    /// Starts a keyboard selection from an editor: the item with everything under it, as a
    /// selected item always comes with its descendants.
    pub fn start_from_editor(&mut self, item_id: &str) {
        self.remove_all_editing_items();
        self.select_subtree(item_id);
    }

    /// Starts a mouse-drag selection from an editor: the item and its children are selected,
    /// and the selection follows the mouse until the button is released.
    pub fn start_drag(&mut self, item_id: &str) {
        self.remove_all_editing_items();
        let ids = self.selection_group(item_id);
        self.select(Selection::new(item_id, ids, true));
    }

    /// Extends a drag selection from where it started to the item the mouse entered. Nothing
    /// happens without a drag.
    pub fn extend_drag_to(&mut self, item_id: &str) {
        if let Mode::Select(selection) = &mut self.mode {
            if selection.is_dragging() {
                selection.extend_drag_to(&self.visible, &self.items, item_id);
            }
        }
    }

    /// The mouse button was released: the selection stays, the drag ends.
    pub fn end_drag(&mut self) {
        if let Some(selection) = self.selection_mut() {
            selection.end_drag();
        }
    }

    /// Moves the cursor of the selection one row up, and selects from where it started to it.
    pub fn extend_selection_up(&mut self) {
        if let Mode::Select(selection) = &mut self.mode {
            selection.extend_up(&self.visible, &self.items);
        }
    }

    /// Moves the cursor of the selection one row down, and selects from where it started to it.
    pub fn extend_selection_down(&mut self) {
        if let Mode::Select(selection) = &mut self.mode {
            selection.extend_down(&self.visible, &self.items);
        }
    }

    /// Moves the selection, shrunk to one item with its subtree, to the row above (`down`
    /// false) or below its cursor. The item becomes where the selection starts as well.
    /// Nothing happens on the first row going up or the last going down. A move is no
    /// extension, so it is not kept under the parent (ADR 049).
    pub fn step_selection(&mut self, down: bool) {
        let Some(idx) = self
            .selection_cursor()
            .and_then(|id| super::tree::index_of(&self.visible, id))
        else {
            return;
        };
        let target = if down {
            Some(idx + 1)
        } else {
            idx.checked_sub(1)
        };
        let Some(item) = target.and_then(|t| self.visible.get(t)) else {
            return;
        };
        let item_id = item.id.clone();
        self.select_subtree(&item_id);
    }

    /// Replaces the selected items, and keeps where the selection starts and its cursor.
    /// Nothing happens while none are selected.
    #[cfg(test)]
    pub fn set_selected_item_ids(&mut self, ids: HashSet<String>) {
        if let Some(selection) = self.selection_mut() {
            selection.set_selected(ids);
        }
    }

    /// Ends the selection, and a drag with it.
    pub fn clear_selection(&mut self) {
        if self.item_selection_mode() {
            self.mode = Mode::Read;
        }
    }

    /// Selects as `selection` says. An item that took the keys keeps its mark, as an item
    /// awaiting its save does: its editor still ends its edit when it loses the focus, and
    /// saves what was typed.
    fn select(&mut self, selection: Selection) {
        if let Mode::Input { item_id } = std::mem::replace(&mut self.mode, Mode::Select(selection))
        {
            self.awaiting_save.insert(item_id);
        }
    }

    // ---- Internals ----

    fn resolve_insertion_index(&self, items: &[ItemRef], position: &ItemPosition) -> usize {
        match position {
            ItemPosition::First => 0,
            ItemPosition::Last => items.len(),
            ItemPosition::After(after_id) => items
                .iter()
                .position(|b| &b.id == after_id)
                .map(|i| i + 1)
                .unwrap_or(items.len()),
        }
    }

    /// Recomputes the own-id set and the visible list.
    fn refresh(&mut self) {
        self.own_item_ids = self.items.iter().map(|b| b.id.as_str()).collect();
        self.visible = compute_visible(
            &self.items,
            &self.collapsed_item_ids,
            &self.transcluded_trees,
        );
    }
}

/// The visible items: collapsed subtrees are skipped, a transclusion root shows the body,
/// types, properties and AST of its source, and the source's descendants follow it with
/// their levels mapped under the root.
fn compute_visible(
    items: &[ItemRef],
    collapsed: &HashSet<String>,
    trees: &HashMap<String, Vec<ItemRef>>,
) -> Vec<ItemRef> {
    let mut result = Vec::with_capacity(items.len());
    let mut skip_level: Option<i32> = None;

    for item in items {
        if let Some(level) = skip_level {
            if item.level > level {
                continue;
            }
        }
        skip_level = None;

        let tree = item
            .transclude_item_id
            .as_ref()
            .and_then(|id| trees.get(id));
        match tree.and_then(|t| t.first()) {
            Some(source_root) => {
                let mut shown = (**item).clone();
                shown.body = source_root.body.clone();
                shown.types = source_root.types.clone();
                shown.properties = source_root.properties.clone();
                result.push(Arc::new(shown));
            }
            None => result.push(item.clone()),
        }

        if let Some(tree) = tree {
            if !collapsed.contains(&item.id) {
                if let Some(source_root) = tree.first() {
                    let mut t_skip: Option<i32> = None;
                    for desc in &tree[1..] {
                        let mapped_level = item.level + (desc.level - source_root.level);
                        if let Some(level) = t_skip {
                            if mapped_level > level {
                                continue;
                            }
                        }
                        t_skip = None;
                        let is_collapsed = collapsed.contains(&desc.id);
                        let mut shown = (**desc).clone();
                        shown.level = mapped_level;
                        shown.collapsed = is_collapsed;
                        result.push(Arc::new(shown));
                        if is_collapsed {
                            t_skip = Some(mapped_level);
                        }
                    }
                }
            }
        }

        if collapsed.contains(&item.id) {
            skip_level = Some(item.level);
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{item_with, plain_item};

    // idの付け替えは、項目の並びと本文を保ち、編集中の印、フォーカス、カーソルの頼み、エディタを開く指示、トランスクルージョンの木の写しを新しいidに移す。ほかの項目には触れない。
    #[test]
    fn a_rename_moves_the_item_and_its_marks_to_the_new_id() {
        let mut state = OutlineState::default();
        state.set_items(vec![plain_item("a", 1, "a"), plain_item("old", 2, "typed")]);
        let mut trees = TranscludedTrees::new();
        trees.insert("old".into(), vec![plain_item("old", 1, "typed")]);
        state.set_transcluded_trees(trees);
        state.add_editing_item("old");
        state.add_editing_item("a");
        state.set_focused_item("old", Some(3));
        state.order_focus(Some("old"));

        state.rename_item("old", "new");

        let ids: Vec<(&str, &str)> = (state.items().iter())
            .map(|i| (i.id.as_str(), i.body.as_str()))
            .collect();
        assert_eq!(ids, [("a", "a"), ("new", "typed")]);
        assert_eq!(state.transcluded_trees()["old"][0].id, "new");
        assert!(state.is_editing("new") && state.is_editing("a") && !state.is_editing("old"));
        assert_eq!(state.focused_item_id(), Some("new"));
        let request = state.focus_request().unwrap();
        assert_eq!((request.item_id.as_str(), request.cursor), ("new", Some(3)));
        assert_eq!(state.focus_order().unwrap().item_id.as_deref(), Some("new"));
    }

    // 項目の並びを替えると、新しい並びにない項目の保存待ちの印は消え、並びに残る項目の印は残る。
    #[test]
    fn new_items_drop_the_marks_of_the_saves_awaited_for_items_gone_only() {
        let mut state = OutlineState::default();
        state.set_items(vec![plain_item("a", 1, ""), plain_item("b", 1, "")]);
        state.add_editing_item("a");
        state.add_editing_item("b");
        state.await_save("b");

        state.set_items(vec![plain_item("b", 1, "")]);

        assert_eq!(state.awaiting_save(), &HashSet::from(["b".to_string()]));
    }

    // 項目を消すと、消した項目の保存待ちの印は消え、ほかの項目の印は残る。
    #[test]
    fn deleted_items_lose_the_marks_of_their_saves_awaited_and_others_keep_theirs() {
        let mut state = OutlineState::default();
        state.set_items(vec![plain_item("a", 1, ""), plain_item("b", 1, "")]);
        state.add_editing_item("a");
        state.add_editing_item("b");
        state.await_save("b");

        state.delete_items(&["a".to_string()]);

        assert_eq!(state.awaiting_save(), &HashSet::from(["b".to_string()]));
    }

    // ほかの項目にフォーカスがあるときは、付け替えてもフォーカスとエディタを開く指示はそのままである。
    #[test]
    fn a_rename_leaves_the_focus_on_another_item() {
        let mut state = OutlineState::default();
        state.set_items(vec![plain_item("a", 1, "a"), plain_item("old", 1, "")]);
        state.set_focused_item("a", Some(1));
        state.order_focus(Some("a"));

        state.rename_item("old", "new");

        assert_eq!(state.focused_item_id(), Some("a"));
        assert_eq!(state.focus_request().unwrap().item_id, "a");
        assert_eq!(state.focus_order().unwrap().item_id.as_deref(), Some("a"));
    }

    // 折りたたまれた項目の子孫は visible_items に現れず、折りたたみを切り替えると再び表示される。
    #[test]
    fn collapsed_subtrees_are_hidden() {
        let mut state = OutlineState::default();
        state.set_items(vec![
            item_with("a", 1, |i| i.collapsed = true),
            plain_item("b", 2, ""),
            plain_item("c", 3, ""),
            plain_item("d", 1, ""),
        ]);
        let shown: Vec<&str> = state
            .visible_items()
            .iter()
            .map(|b| b.id.as_str())
            .collect();
        assert_eq!(shown, ["a", "d"]);
        assert!(state.has_children("a"));
        assert!(!state.has_children("d"));
        state.set_collapsed("a", false);
        assert_eq!(state.visible_items().len(), 4);
    }

    // トランスクルードされた項目は元の木の本文と子孫を自分のレベルに合わせて表示し、その子孫は他ページの項目として更新と削除ができる。
    #[test]
    fn transclusions_show_the_source_tree() {
        let mut state = OutlineState::default();
        state.set_items(vec![
            item_with("root", 2, |i| i.transclude_item_id = Some("src".into())),
            plain_item("after", 1, ""),
        ]);
        let mut trees = TranscludedTrees::new();
        trees.insert(
            "src".into(),
            vec![
                plain_item("src", 1, "source body"),
                plain_item("child", 2, "child"),
                plain_item("grand", 3, ""),
            ],
        );
        state.set_transcluded_trees(trees);
        let shown: Vec<(String, i32, String)> = state
            .visible_items()
            .iter()
            .map(|b| (b.id.clone(), b.level, b.body.clone()))
            .collect();
        assert_eq!(shown[0], ("root".to_string(), 2, "source body".to_string()));
        assert_eq!(shown[1], ("child".to_string(), 3, "child".to_string()));
        assert_eq!(shown[2].1, 4);
        assert_eq!(shown[3].0, "after");
        assert!(state.has_children("root"));
        assert!(state.has_children("child"));
        assert!(!state.is_own_item("child"));
        assert!(state.get_item_by_id("child").is_some());
        state.update_item("child", |i| i.body = "changed".into());
        assert_eq!(state.visible_items()[1].body, "changed");
        state.delete_item("grand");
        assert_eq!(state.visible_items().len(), 3);
    }

    // add_item と replace_items は after・First・Last の各位置に項目を置き、replace_items は古い項目を取り除いてから挿入する。
    #[test]
    fn insertion_positions() {
        let mut state = OutlineState::default();
        state.set_items(vec![plain_item("a", 1, ""), plain_item("b", 1, "")]);
        state.add_item(plain_item("x", 1, ""), &ItemPosition::after("a"));
        state.add_item(plain_item("y", 1, ""), &ItemPosition::First);
        state.add_item(plain_item("z", 1, ""), &ItemPosition::Last);
        let ids: Vec<&str> = state.items().iter().map(|b| b.id.as_str()).collect();
        assert_eq!(ids, ["y", "a", "x", "b", "z"]);
        state.replace_items(
            &["a".into(), "x".into()],
            vec![plain_item("a", 1, ""), plain_item("x", 2, "")],
            &ItemPosition::after("z"),
        );
        let ids: Vec<&str> = state.items().iter().map(|b| b.id.as_str()).collect();
        assert_eq!(ids, ["y", "b", "z", "a", "x"]);
        assert_eq!(state.get_item_with_children("a").len(), 2);
    }

    // フォーカス要求は set_focused_item のたびに増える連番を持ち、フォーカス中の項目 ID が更新される。
    #[test]
    fn focus_requests_are_numbered() {
        let mut state = OutlineState::default();
        state.set_focused_item("a", Some(3));
        let first = state.focus_request().unwrap().seq;
        state.set_focused_item("b", None);
        assert!(state.focus_request().unwrap().seq > first);
        assert_eq!(state.focused_item_id(), Some("b"));
    }
}
