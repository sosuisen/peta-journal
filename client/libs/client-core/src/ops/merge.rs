//! Joins two neighbouring items into one: Backspace at the start of an item pulls it into the
//! item above, Delete at the end pulls the item below into it. A transclusion is never merged,
//! and the days of a journal are not merged into each other. An item that other items
//! transclude is merged away only after the user says OK, as a deletion of it would be.
//!
//! The core joins the two texts and sends one batch, with the text that was typed and not
//! saved yet (ADR 011, ADR 098): the update of the item that takes the text, the move of the
//! descendants of the item that goes, right before it at their levels, and its delete
//! (ADR 102). A joined body of two blocks or more is split into items. The screen changes when
//! the answer is there.

use crate::app::Event;
use crate::app::{done, run, Cmd, EditPlace, Model};
use crate::effects::{Api, ApiError, ApiResult};
use crate::file_body::moved_cursor;
use crate::model::ItemExt;
use crate::model::{BatchOpInput, Item, ItemPosition, ItemRef};
use crate::ops::action::confirm_deleting_transcluded;
use crate::ops::blocks::{held_place_of, Names, Place};
use crate::ops::edit::keys_back_where_the_hold_started;
use crate::ops::edit::{record_typing, show_parsed, take_unsaved, typed_body};
use crate::ops::file_reload::{read_again_if_out_of_place, reload_shown_page};
use crate::ops::outline_events::edit_requested;
use crate::ops::paste_plan::locate;
use crate::outline::tree::{get_subtree, index_of, position_before};
use crate::outline::CursorState;
use crate::outline::KeyTarget;
use crate::util::char_len;
use crux_core::Command;

/// The key that joins two items. It says which of the two has the editor: Backspace is
/// pressed in the item that goes away, Delete in the item that takes the text.
#[cfg_attr(feature = "facet_typegen", derive(facet::Facet), repr(C))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub enum JoinKey {
    Backspace,
    Delete,
}

impl JoinKey {
    /// The item that goes away and the item that takes its text, for the key pressed in the
    /// editor of `item_id`: None when the two are not joined.
    fn join(self, model: &Model, item_id: &str) -> Option<(Item, Item)> {
        let (goes, into) = match self {
            JoinKey::Backspace => previous_join(model, item_id),
            JoinKey::Delete => next_join(model, item_id).map(|(item, next)| (next, item)),
        }?;
        // The text a transclusion shows is the text of another item: it is not joined, and
        // nothing is joined into it. The server refuses both
        let transclusion = goes.transclude_item_id.is_some() || into.transclude_item_id.is_some();
        (!transclusion).then_some((goes, into))
    }
}

/// The item Backspace at its start joins into the one above, and that item: None when the
/// two are not joined.
fn previous_join(model: &Model, item_id: &str) -> Option<(Item, Item)> {
    let item = model.cloned_item(item_id)?;
    let items = model.state.visible_items();
    let idx = index_of(items, &item.id)?;
    if idx == 0 {
        return None;
    }
    let prev: Item = (*items[idx - 1]).clone();
    // In journal daily pages, prevent merging across page boundaries
    if item.is_daily_journal_item() && prev.page_id != item.page_id {
        return None;
    }
    Some((item, prev))
}

/// The item Delete at its end takes in, and the item below it: None when the two are not
/// joined. Same limit as Backspace: journal days are not merged.
fn next_join(model: &Model, item_id: &str) -> Option<(Item, Item)> {
    let item = model.cloned_item(item_id)?;
    let items = model.state.visible_items();
    let idx = index_of(items, &item.id)?;
    let next: Item = (**items.get(idx + 1)?).clone();
    if item.is_daily_journal_item() && next.page_id != item.page_id {
        return None;
    }
    Some((item, next))
}

/// Backspace at the start: the item's text goes to the end of the item above, which gets
/// the editor, and the item is deleted.
pub fn merge_into_previous(model: &mut Model, item_id: &str) -> Cmd {
    ask(model, JoinKey::Backspace, item_id)
}

/// Delete at the end: the text of the item below is appended to this item, and the item
/// below is deleted.
pub fn merge_next_into(model: &mut Model, item_id: &str) -> Cmd {
    ask(model, JoinKey::Delete, item_id)
}

/// Asks whether the item that goes away may go, which takes a dialog when other items
/// transclude it.
fn ask(model: &mut Model, key: JoinKey, item_id: &str) -> Cmd {
    let Some((goes, _)) = key.join(model, item_id) else {
        return done();
    };
    // The editor of the joined item is focused when the server has answered; keys pressed
    // before that are kept for it
    let cursor = match key {
        JoinKey::Backspace => 0,
        JoinKey::Delete => model
            .current_item(item_id)
            .map_or(0, |item| char_len(&item.body)),
    };
    model
        .key_relay
        .hold_until_focus(KeyTarget::new(item_id, Some(cursor)));
    let item_id = item_id.to_string();
    run(move |api| async move {
        let agreed = confirm_deleting_transcluded(&api, vec![goes.id]).await;
        api.send_event(Event::MergeAnswered {
            key,
            item_id,
            agreed,
        });
    })
}

/// Sends the join once the user agrees. The join is looked at again: the page may have
/// changed while the user was asked. A No puts the cursor back where the key was pressed,
/// as the dialog took the focus. A joined body that ends inside a block is not joined: the
/// closing marks would take the text after them into the block (ADR 050).
pub fn merge_answered(model: &mut Model, key: JoinKey, item_id: &str, agreed: bool) -> Cmd {
    let Some((goes, into)) = key.join(model, item_id) else {
        return keys_back_where_the_hold_started(model);
    };
    if !agreed {
        let cursor = match key {
            JoinKey::Backspace => 0,
            JoinKey::Delete => char_len(&into.body),
        };
        let edit = edit_requested(model, item_id, EditPlace::Markdown(cursor));
        return Command::all([edit, keys_back_where_the_hold_started(model)]);
    }
    // The items hold the text typed into them, also the text not saved yet
    let joined = format!("{}{}", into.body, goes.body);
    if flatmarkdown::has_unclosed_block(&joined) {
        let back = keys_back_where_the_hold_started(model);
        return Command::all([back, run(|api| async move { api.alert(UNCLOSED_BLOCK) })]);
    }
    let batch = JoinBatch::new(model, &goes, &into, &joined, char_len(&into.body));
    let (carried_goes, discard_goes) = take_unsaved(model, &goes);
    let (carried_into, discard_into) = take_unsaved(model, &into);
    let request = run(move |api| async move {
        match batch.send(&api, key, goes.id.clone()).await {
            Ok(merged) => api.send_event(merged),
            Err(e) => {
                api.alert(e.message_or("Failed to merge items"));
                let carried = [(goes.id, carried_goes), (into.id, carried_into)];
                api.send_event(Event::MergeFailed {
                    unsaved: carried
                        .into_iter()
                        .filter_map(|(id, body)| body.map(|_| id))
                        .collect(),
                });
            }
        }
    });
    Command::all([discard_goes, discard_into, request])
}

/// Why a join that would leave a block open is not made. The server says the same of such a
/// body.
const UNCLOSED_BLOCK: &str =
    "Markdownのブロック要素は、開始記号と閉じる記号が揃わない限り、保存できません。";

/// The batch of a join (ADR 098, ADR 102), with what its answer needs: the update of the item
/// that takes the text, the move of the descendants of the item that goes right before it at
/// their levels, the delete of that item, and the new items of the later blocks of the joined
/// body.
struct JoinBatch {
    into_id: String,
    descendant_ids: Vec<String>,
    /// The names of the new items, in their order.
    names: Vec<String>,
    /// The item the first new item goes after here. None inside a transclusion.
    after: Option<String>,
    /// The block where the two texts meet, and the place there.
    focus: usize,
    cursor: usize,
    ops: Vec<BatchOpInput>,
}

impl JoinBatch {
    /// The join of `goes` into `into`, whose body is `joined` now, the two texts meeting at the
    /// character `meet`.
    fn new(model: &Model, goes: &Item, into: &Item, joined: &str, meet: usize) -> JoinBatch {
        let file = flatmarkdown::body_to_file(joined);
        let mut blocks = flatmarkdown::split_into_blocks(&file);
        if blocks.is_empty() {
            blocks.push(String::new());
        }
        let (focus, at) = locate(&file, &blocks, moved_cursor(joined, &file, meet));
        let bodies: Vec<String> = (blocks.iter())
            .map(|block| flatmarkdown::body_from_file(block))
            .collect();
        let cursor = moved_cursor(&blocks[focus], &bodies[focus], at);
        let mut ops = vec![BatchOpInput::Update {
            id: into.id.clone(),
            body: Some(bodies[0].clone()),
            level: None,
            collapsed: None,
            task: None,
            properties: Default::default(),
            dropped_properties: Vec::new(),
        }];
        let held = held_order_of(model, &goes.id).unwrap_or_default();
        let descendant_ids: Vec<String> = (get_subtree(&held, &goes.id).iter().skip(1))
            .map(|descendant| descendant.id.clone())
            .collect();
        if !descendant_ids.is_empty() {
            let on_page: Vec<ItemRef> = (held.iter())
                .filter(|i| i.page_id == goes.page_id)
                .cloned()
                .collect();
            ops.push(BatchOpInput::Move {
                ids: descendant_ids.clone(),
                page_id: goes.page_id.clone(),
                position: position_before(&on_page, &goes.id),
            });
        }
        ops.push(BatchOpInput::Delete {
            id: goes.id.clone(),
        });
        let place = held_place_of(model, &into.id)
            .unwrap_or_else(|| Place::right_below(&into.id, into.level, &into.page_id));
        let after = (model.state.is_own_item(&into.id)).then(|| place.after.clone());
        let mut names = Vec::new();
        let mut new_names = Names::with_prefix("$merge");
        let mut above = place.after;
        for body in bodies.into_iter().skip(1) {
            let name = new_names.next();
            ops.push(BatchOpInput::Insert {
                name: Some(name.clone()),
                page_id: place.page_id.clone(),
                position: ItemPosition::after(above),
                level: place.level,
                body,
                transclude_item_id: None,
                properties: Default::default(),
            });
            above = name.clone();
            names.push(name);
        }
        JoinBatch {
            into_id: into.id.clone(),
            descendant_ids,
            names,
            after,
            focus,
            cursor,
            ops,
        }
    }

    /// Sends the batch. The answer is the event that shows it.
    async fn send(self, api: &Api<Event>, key: JoinKey, goes_id: String) -> ApiResult<Event> {
        let batched = api.apply_batch(self.ops).await?;
        let find = |id: &str| {
            let found = batched.items.iter().find(|item| item.id == id);
            found
                .cloned()
                .ok_or_else(|| ApiError(format!("The batch did not answer the item {id}")))
        };
        let merged = find(&self.into_id)?;
        let moved = (self.descendant_ids.iter())
            .filter_map(|id| find(id).ok())
            .collect();
        let made = (self.names.iter())
            .filter_map(|name| batched.names.get(name))
            .map(|id| find(id))
            .collect::<ApiResult<Vec<Item>>>()?;
        Ok(Event::Merged {
            key,
            item_id: goes_id,
            merged: Box::new(merged),
            moved,
            made,
            after: self.after,
            focus: self.focus,
            cursor: self.cursor,
        })
    }
}

/// The order held here of the items around `item_id`: the own items, or the tree of the
/// transclusion that shows it.
fn held_order_of(model: &Model, item_id: &str) -> Option<Vec<ItemRef>> {
    if model.state.is_own_item(item_id) {
        return Some(model.state.items().to_vec());
    }
    (model.state.transcluded_trees().values())
        .find(|tree| tree.iter().any(|i| i.id == item_id))
        .cloned()
}

/// What the server wrote for a join.
pub struct Joined {
    pub merged: Item,
    /// The descendants of the item that went, at their new places.
    pub moved: Vec<Item>,
    /// The new items of the later blocks of the joined body, in their order.
    pub made: Vec<Item>,
    /// The item the first new item goes after here. None inside a transclusion.
    pub after: Option<String>,
    /// The block where the two texts meet: 0 for the joined item, else a new item.
    pub focus: usize,
    pub cursor: usize,
}

/// Shows what the server wrote for a join, records it as one undo entry, and edits the item
/// where the two texts meet. The new items of the later blocks of a joined item inside a
/// transclusion are on the source page: the page is read again.
pub fn show_merged(model: &mut Model, key: JoinKey, item_id: &str, joined: Joined) -> Cmd {
    let Joined {
        merged,
        moved,
        made,
        after,
        focus,
        cursor,
    } = joined;
    let (Some(gone), Some(before)) = (
        model.state.get_item_by_id(item_id),
        model.state.get_item_by_id(&merged.id),
    ) else {
        // The join is not shown, and no editor of it takes the keyboard (ADR 104, 3a)
        return keys_back_where_the_hold_started(model);
    };
    let went = crate::ops::edit::the_item_the_keys_go_to(model, &[item_id, &merged.id], "");
    let keys = if went.as_deref() == Some("") {
        model.key_relay.hand_over()
    } else {
        Vec::new()
    };
    let meet = char_len(&before.body);
    model
        .state
        .update_item(&merged.id, |i| i.body = merged.body.clone());
    show_parsed(model, &merged);

    let (label, cursor_before) = match key {
        JoinKey::Backspace => ("backspace", CursorState::new(item_id, 0)),
        JoinKey::Delete => ("delete", CursorState::new(&merged.id, meet)),
    };
    model.undo.begin(label, Some(cursor_before));
    if let Some(after) = model.state.get_item_by_id(&merged.id) {
        model.undo.push_update(&before, &after);
    }
    // The descendants of the item that went stay where they are shown, at new indexes
    for descendant in &moved {
        let Some(old) = model.state.get_item_by_id(&descendant.id) else {
            continue;
        };
        model
            .state
            .update_item(&descendant.id, |i| i.idx = descendant.idx.clone());
        if let Some(new) = model.state.get_item_by_id(&descendant.id) {
            model.undo.push_update(&old, &new);
        }
    }
    model.state.delete_item(item_id);
    model.undo.push_delete(&gone);
    let made_ids: Vec<String> = made.iter().map(|item| item.id.clone()).collect();
    if let Some(mut above) = after.clone() {
        for new in &made {
            model
                .state
                .add_item(new.clone(), &ItemPosition::after(above));
            above = new.id.clone();
        }
    }
    for new in &made {
        model.undo.push_create(new);
    }
    // A new item inside a transclusion is not shown until the page is read again
    let shown_new = focus.checked_sub(1).and_then(|n| made_ids.get(n));
    let (focused, cursor) = match shown_new {
        Some(id) if after.is_some() => (id.clone(), cursor),
        None => (merged.id.clone(), cursor),
        Some(_) => (merged.id.clone(), char_len(&merged.body)),
    };
    model
        .undo
        .commit(Some(CursorState::new(&focused, cursor)), model.clock_ms);

    let read = match (&after, made.is_empty()) {
        (_, true) => done(),
        (Some(_), false) => read_again_if_out_of_place(model, &made_ids),
        (None, false) => reload_shown_page(model),
    };
    if went.as_deref() != Some("") {
        model.state.remove_editing_item(item_id);
        let keys = crate::ops::edit::keys_to_where_the_user_went(model, &focused, went);
        return Command::all([keys, read]);
    }
    model.state.add_editing_item(&focused);
    model.state.remove_editing_item(item_id);
    model.state.set_focused_item(&focused, Some(cursor));
    let order = model.state.order_focus(Some(&focused));
    let focus = run(move |api| async move { api.focus_editor(Some(focused), keys, order).await });
    Command::all([focus, read])
}

/// Ends the wait for the editor after a join that did not reach the server, and schedules
/// the auto-save of the typed text the join was to carry.
pub fn merge_failed(model: &mut Model, unsaved: &[String]) -> Cmd {
    let back = keys_back_where_the_hold_started(model);
    let saves: Vec<Cmd> = unsaved
        .iter()
        .filter_map(|id| Some((model.cloned_item(id)?, typed_body(model, id)?)))
        .collect::<Vec<_>>()
        .into_iter()
        .map(|(item, typed)| record_typing(model, &item, &typed))
        .collect();
    Command::all(std::iter::once(back).chain(saves))
}
