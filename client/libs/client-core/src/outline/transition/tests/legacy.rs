//! A copy of how the methods of `OutlineState` and their callers changed the mode before
//! `transition` (main 5660ec4d1), for the test that `transition` does the same. Each trigger
//! runs what its callers ran: the guard of the caller, then the method.

use super::super::Trigger;
use crate::model::ItemRef;
use crate::outline::mode::Mode;
use crate::outline::selection::Selection;
use crate::outline::tree::{index_of, selection_group};
use std::collections::HashSet;

/// The mode, the items awaiting their save, and the page they are read with.
pub struct Legacy<'a> {
    pub mode: Mode,
    pub awaiting_save: HashSet<String>,
    pub rows: &'a [ItemRef],
    pub items: &'a [ItemRef],
}

impl Legacy<'_> {
    /// Runs the trigger as the code did. True when the caller went on: false only for a guard
    /// that held it back.
    pub fn run(&mut self, trigger: &Trigger) -> bool {
        match trigger {
            Trigger::Edit { item } => self.add_editing_item(item),
            Trigger::EditOver { item } => self.remove_editing_item(item),
            Trigger::SaveStarted { item } => self.await_save(item),
            // undo_replay::restore_cursor
            Trigger::Replayed { edit } => {
                self.remove_all_editing_items();
                if let Some(item) = edit {
                    self.add_editing_item(item);
                }
            }
            // outline_events::selection_key, for Undo and Redo outside Select
            Trigger::PageUndo => return !self.item_selection_mode() && !self.is_editing_any(),
            // outline_events::select_item
            Trigger::SeenRow { item } => {
                if self.is_editing_any() {
                    return false;
                }
                self.select_subtree(item);
            }
            // screens::page::scroll_to_item
            Trigger::UrlItem { item } => {
                if !self.mode.is_page_browsing() {
                    return false;
                }
                self.select_subtree(item);
            }
            Trigger::StartFromEditor { item } => {
                self.remove_all_editing_items();
                self.select_subtree(item);
            }
            Trigger::StartDrag { item } => {
                self.remove_all_editing_items();
                let ids = selection_group(self.rows, self.items, item);
                self.select(Selection::new(item, ids, true));
            }
            Trigger::DragTo { item } => {
                if let Mode::Select(selection) = &mut self.mode {
                    if selection.is_dragging() {
                        selection.extend_drag_to(self.rows, self.items, item);
                    }
                }
            }
            Trigger::DragEnd => {
                if let Mode::Select(selection) = &mut self.mode {
                    selection.end_drag();
                }
            }
            Trigger::ExtendSelection { down } => {
                if let Mode::Select(selection) = &mut self.mode {
                    if *down {
                        selection.extend_down(self.rows, self.items);
                    } else {
                        selection.extend_up(self.rows, self.items);
                    }
                }
            }
            Trigger::StepSelection { down } => self.step_selection(*down),
            Trigger::EndSelection => self.clear_selection(),
            // app.rs, SelectionClickOutside
            Trigger::ClickOutside => {
                let dragging = matches!(&self.mode, Mode::Select(s) if s.is_dragging());
                if self.item_selection_mode() && !dragging {
                    self.clear_selection();
                }
            }
            // screens::route::open
            Trigger::PageOpened => {
                self.remove_all_editing_items();
                self.clear_selection();
            }
            // screens::day::seen
            Trigger::NewDay => return !self.is_editing_any(),
            // OutlineState::delete_items, and set_items with the ids it no longer has
            Trigger::ItemsGone { ids } => {
                if self.input_item_id().is_some_and(|id| ids.contains(id)) {
                    self.mode = Mode::Read;
                }
                self.awaiting_save.retain(|id| !ids.contains(id));
            }
            // OutlineState::rename_item
            Trigger::Renamed { old, new } => {
                if let Mode::Input { item_id } = &mut self.mode {
                    if item_id == old {
                        *item_id = new.to_string();
                    }
                }
                if self.awaiting_save.remove(old) {
                    self.awaiting_save.insert(new.to_string());
                }
            }
        }
        true
    }

    fn input_item_id(&self) -> Option<&str> {
        match &self.mode {
            Mode::Input { item_id } => Some(item_id),
            _ => None,
        }
    }

    fn is_editing_any(&self) -> bool {
        self.input_item_id().is_some() || !self.awaiting_save.is_empty()
    }

    fn item_selection_mode(&self) -> bool {
        matches!(self.mode, Mode::Select(_))
    }

    fn add_editing_item(&mut self, item_id: &str) {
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

    fn remove_editing_item(&mut self, item_id: &str) {
        if self.input_item_id() == Some(item_id) {
            self.mode = Mode::Read;
        }
        self.awaiting_save.remove(item_id);
    }

    fn remove_all_editing_items(&mut self) {
        if self.input_item_id().is_some() {
            self.mode = Mode::Read;
        }
        self.awaiting_save.clear();
    }

    fn await_save(&mut self, item_id: &str) {
        if self.input_item_id() == Some(item_id) {
            self.mode = Mode::Read;
            self.awaiting_save.insert(item_id.to_string());
        }
    }

    fn select_subtree(&mut self, item_id: &str) {
        let ids = selection_group(self.rows, self.items, item_id);
        let dragging = matches!(&self.mode, Mode::Select(s) if s.is_dragging());
        self.select(Selection::new(item_id, ids, dragging));
    }

    fn step_selection(&mut self, down: bool) {
        let cursor = match &self.mode {
            Mode::Select(selection) => Some(selection.cursor()),
            _ => None,
        };
        let Some(idx) = cursor.and_then(|id| index_of(self.rows, id)) else {
            return;
        };
        let target = if down {
            Some(idx + 1)
        } else {
            idx.checked_sub(1)
        };
        let Some(item) = target.and_then(|t| self.rows.get(t)) else {
            return;
        };
        let item_id = item.id.clone();
        self.select_subtree(&item_id);
    }

    fn clear_selection(&mut self) {
        if self.item_selection_mode() {
            self.mode = Mode::Read;
        }
    }

    fn select(&mut self, selection: Selection) {
        if let Mode::Input { item_id } = std::mem::replace(&mut self.mode, Mode::Select(selection))
        {
            self.awaiting_save.insert(item_id);
        }
    }
}
