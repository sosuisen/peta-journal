//! Replaces the items of a page with the server's version after its markdown file changed
//! on disk, ported from `file-reload.service.ts`. A page is read again at once, also while
//! the user is editing: only the bodies typed and not saved yet stay as they are here
//! (ADR 069).

use crate::app::{done, log_error, run, Cmd, Event, Model};
use crate::effects::Api;
use crate::file_body::split_into_blocks;
use crate::model::{Item, ItemPosition, PageWithItems};
use crate::ops::edit::{
    cancel_save, keys_back_where_the_hold_started, record_typing, show_parsed, typed_body,
};
use crate::outline::transition::Trigger;
use crate::outline::tree::is_out_of_place;
use crux_core::Command;

/// Reloads one page of the outline. Pages that the outline does not show are ignored.
pub fn reload_page(model: &mut Model, page_id: &str) -> Cmd {
    if !model.state.items().iter().any(|i| i.page_id == page_id) {
        return done();
    }
    read_again(model, page_id)
}

/// Reads one page again right now, whatever the user is doing.
pub fn read_again(model: &Model, page_id: &str) -> Cmd {
    let (page_id, asked_at) = (page_id.to_string(), AskedAt::now(model));
    run(move |api| async move { replace_page(&api, &page_id, asked_at).await })
}

/// Reads the indices of a page again when one of the items does not sort between its
/// neighbours: the
/// server gave them new indices that this side does not have, and an undo places items by
/// their indices.
pub fn read_again_if_out_of_place(model: &Model, item_ids: &[String]) -> Cmd {
    let out_of_place = item_ids
        .iter()
        .filter(|id| is_out_of_place(model.state.items(), id))
        .find_map(|id| model.state.get_item_by_id(id));
    match out_of_place {
        Some(item) => read_indices_again(model, &item.page_id),
        None => done(),
    }
}

/// Reads the indices of the items of a page again. Only the indices are taken from the
/// answer: the item that was just made or moved is often being edited, and its typing is not
/// saved yet.
fn read_indices_again(model: &Model, page_id: &str) -> Cmd {
    let (page_id, asked_at) = (page_id.to_string(), AskedAt::now(model));
    run(move |api| async move {
        match api.get_page_by_id(&page_id).await {
            Ok(loaded) => api.send_event(Event::IndicesRead {
                page_id,
                loaded: Box::new(loaded),
                asked_at,
            }),
            Err(e) => log_error(format!("Failed to read the indices of {page_id}: {e}")),
        }
    })
}

/// The server answered a page read for its indices: each item shown takes its index from the
/// answer, and keeps its body and its place. An answer that a change made here has overtaken
/// is dropped: that change got its own answer, which is checked in its turn.
pub fn take_indices(
    model: &mut Model,
    page_id: &str,
    loaded: PageWithItems,
    asked_at: AskedAt,
) -> Cmd {
    if asked_at.is_overtaken(model) {
        return done();
    }
    for item in loaded.items.iter().filter(|i| i.page_id == page_id) {
        let idx = item.idx.clone();
        model
            .state
            .update_item(&item.id, move |held| held.idx = idx);
    }
    done()
}

/// When a page was asked for: the count of the changes made here until then.
///
/// The requests go to the server one at a time, so the answer can take a while, and the
/// user may undo in that time. The answer then holds the page as it was before the undo. On
/// 2026-11-18 such an answer put back, on the screen, a split that Ctrl+Z had just taken back.
// Crosses as the value it holds, as serde writes it and the generated types read it (#1209)
#[cfg_attr(feature = "facet_typegen", derive(facet::Facet), facet(transparent))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AskedAt(u64);

impl AskedAt {
    /// Now: after every change made so far. Take it when the request is made, after the
    /// change that the request follows is recorded.
    pub fn now(model: &Model) -> AskedAt {
        AskedAt(model.undo.revision())
    }

    /// True when a change was made here after the page was asked for.
    pub fn is_overtaken(self, model: &Model) -> bool {
        self != AskedAt::now(model)
    }
}

/// What follows a page read again, when a change made here overtook the reading: the user has
/// gone on, so the edit and the cursor stay where that change left them. The keys that waited
/// for the next editor go to the editor that has the focus now, in the order of the operation
/// that read the page, with its number in the view as every order has (ADR 087).
///
/// With no editor focused, the keys go back where the hold started, or go when that item is gone
/// too (ADR 104, 3a): an order to no item would put them into the first field of the page.
pub fn leave_the_edit(model: &mut Model) -> Cmd {
    let Some(focused) = model.state.input_item_id().map(str::to_string) else {
        return keys_back_where_the_hold_started(model);
    };
    let keys = model.key_relay.hand_over();
    if keys.is_empty() {
        // No keys to hand over: no answer would end the hold
        model.key_relay.release(None);
        return done();
    }
    let order = model.state.order_focus(Some(&focused));
    run(move |api| async move { api.focus_editor(Some(focused), keys, order).await })
}

/// Replaces the items of one page with the server's version right now, in place, so the
/// other pages of a journal stay where they are. The transcluded trees are merged for the
/// same reason.
pub async fn replace_page(api: &Api<Event>, page_id: &str, asked_at: AskedAt) {
    match api.get_page_by_id(page_id).await {
        Ok(result) => {
            api.send_event(Event::PageReplaced {
                page_id: page_id.to_string(),
                loaded: Box::new(result),
                asked_at,
            });
        }
        Err(e) => log_error(format!("Failed to reload page {page_id}: {e}")),
    }
}

/// The server answered a page that is read again: its items take the place of the shown
/// ones, and its transcluded trees are merged.
///
/// An answer that a change made here has overtaken is not shown: the screen has the change
/// and the answer does not. The page is read once more, and that request waits behind the
/// request of the change, so its answer has the change.
pub fn show_replaced_page(
    model: &mut Model,
    page_id: &str,
    loaded: PageWithItems,
    asked_at: AskedAt,
) -> Cmd {
    if asked_at.is_overtaken(model) {
        return read_again(model, page_id);
    }
    let ids_before: Vec<String> = model.state.items().iter().map(|i| i.id.clone()).collect();
    let mut items = loaded.items;
    keep_typed_bodies(model, &mut items);
    let made_again = make_lost_typing_again(model, page_id, &mut items);
    replace_page_items(model, page_id, items);
    model
        .state
        .merge_transcluded_trees(loaded.transcluded_trees);
    if let Some(focus) = end_lost_edits(model, &ids_before) {
        return Command::all([made_again, focus]);
    }
    made_again
}

/// Puts back, among the items read again, the items of the page that have unsaved typing
/// and that the server does not have any more, and asks the server to make them as new items.
/// Each goes after the item before it here, or first when that one went too. The server does
/// not take a save of an item it does not have, and an item that another device deleted is
/// not brought back under its id (ADR 098).
///
/// The item keeps its id here until the server gives the new one, and nothing is saved to it
/// meanwhile. A body of two blocks or more is made with its first block: the item keeps the
/// typed text, and the end of its edit splits it, as for any item.
fn make_lost_typing_again(model: &mut Model, page_id: &str, items: &mut Vec<Item>) -> Cmd {
    let shown: Vec<Item> = model
        .state
        .items()
        .iter()
        .filter(|i| i.page_id == page_id)
        .map(|i| (**i).clone())
        .collect();
    let mut cmds = Vec::new();
    for (at, lost) in shown.iter().enumerate() {
        if !model.edits.dirty_item_ids.contains(&lost.id) || items.iter().any(|i| i.id == lost.id) {
            continue;
        }
        let before = shown[..at]
            .iter()
            .rev()
            .find_map(|b| items.iter().position(|i| i.id == b.id));
        let (index, position) = match before {
            Some(b) => (b + 1, ItemPosition::after(items[b].id.clone())),
            None => (0, ItemPosition::First),
        };
        items.insert(index, lost.clone());
        // The body goes with the making
        cmds.push(cancel_save(model, &lost.id));
        let page_item_ids = items.iter().map(|i| i.id.clone());
        model.calls.hold_page(page_id, page_item_ids, &lost.id);
        let sent = first_block(&flatmarkdown::close_blocks(&lost.body));
        let (page, item) = (page_id.to_string(), lost.clone());
        cmds.push(run(move |api| async move {
            let made = (api.unheld())
                .create_item(&page, position, item.level, &sent)
                .await;
            if let Err(e) = &made {
                log_error(format!("Failed to make {} again: {e}", item.id));
            }
            api.send_event(Event::LostTypingMade {
                lost_id: item.id,
                made: made.ok().map(Box::new),
            });
        }));
    }
    Command::all(cmds)
}

/// The server answered the making of the typed item `lost_id` with the new item `made`: the
/// item here takes its id, in its place, with its typing, its marks, its focus, the hold of keys
/// that began in it and its undo history. The calls held for its page take the new id and go
/// (ADR 104). When the server refused it, the item stays as it is, the held calls that name it
/// are dropped, and the next reading of the page makes it again.
pub fn take_made_item(model: &mut Model, lost_id: &str, made: Option<Item>) -> Cmd {
    model
        .calls
        .settle(lost_id, made.as_ref().map(|m| m.id.as_str()));
    let Some(made) = made else {
        return done();
    };
    let typed_meanwhile = model.edits.pending_saves.contains_key(lost_id);
    let cancel = cancel_save(model, lost_id);
    let renamed = crate::ops::steps::rename_item(model, lost_id, &made.id);
    model.key_relay.rename(lost_id, &made.id);
    (model.edits.renamed).insert(lost_id.to_string(), made.id.clone());
    if let Some(told) = model.edits.told.remove(lost_id) {
        model.edits.told.insert(made.id.clone(), told);
    }
    let idx = made.idx.clone();
    model.state.update_item(&made.id, move |i| i.idx = idx);
    show_parsed(model, &made);
    if model.edits.dirty_item_ids.remove(lost_id) {
        model.edits.dirty_item_ids.insert(made.id.clone());
    }
    model.undo.rename(lost_id, &made.id);
    model.undo_syncs.rename(lost_id, &made.id);
    if !typed_meanwhile {
        return Command::all([renamed, cancel]);
    }
    Command::all([renamed, cancel, save_typed_after(model, &made.id)])
}

/// Saves by the auto-save what was typed into the item `id` while it waited for its new id,
/// which was to be saved to the old id. A save sent meanwhile waited, and took the new id.
fn save_typed_after(model: &mut Model, id: &str) -> Cmd {
    let Some(item) = model.cloned_item(id) else {
        return done();
    };
    let typed = item.body.clone();
    record_typing(model, &item, &typed)
}

/// Ends the edits of the items that the page read again does not have any more. When the
/// item of the Input mode went, the item before it is edited.
fn end_lost_edits(model: &mut Model, ids_before: &[String]) -> Option<Cmd> {
    let edited = model.state.input_item_id().map(str::to_string);
    let lost: Vec<String> = model
        .state
        .editing_item_ids()
        .iter()
        .filter(|id| model.state.get_item_by_id(id).is_none())
        .cloned()
        .collect();
    let gone: Vec<Cmd> = (lost.iter())
        .map(|id| {
            let ids = std::collections::HashSet::from([id.clone()]);
            crate::ops::steps::take(model, Trigger::ItemsGone { ids })
        })
        .collect();
    let gone = Command::all(gone);
    let Some(focused) = edited.filter(|focused| lost.contains(focused)) else {
        return Some(gone);
    };
    let before = (ids_before.iter().position(|id| *id == focused)).and_then(|at| {
        ids_before[..at]
            .iter()
            .rev()
            .find_map(|id| model.state.get_item_by_id(id))
    });
    let Some(before) = before else {
        return Some(gone);
    };
    let open = open_editor_at(model, &before.id, before.body.chars().count());
    Some(Command::all([gone, open]))
}

/// Puts the cursor into the editor of an item, `cursor` characters into its body.
fn open_editor_at(model: &mut Model, id: &str, cursor: usize) -> Cmd {
    let edit = Trigger::Edit {
        item: id.to_string(),
    };
    let step = crate::ops::steps::take_at(model, edit, Some(cursor));
    let order = model.state.order_focus(Some(id));
    let (id, keys) = (id.to_string(), model.key_relay.hand_over());
    let focus = run(move |api| async move { api.focus_editor(Some(id), keys, order).await });
    Command::all([step, focus])
}

/// The first top-level block of a body, or the body when it has none.
fn first_block(body: &str) -> String {
    split_into_blocks(body)
        .into_iter()
        .next()
        .unwrap_or_else(|| body.to_string())
}

/// Gives the items read again the bodies typed here and not saved yet: the save that follows
/// writes them over the server's version (ADR 069).
fn keep_typed_bodies(model: &Model, items: &mut [Item]) {
    for item in items.iter_mut() {
        if model.edits.dirty_item_ids.contains(&item.id) {
            if let Some(typed) = typed_body(model, &item.id) {
                item.body = typed;
            }
        }
    }
}

/// Puts the given items in place of the items of one page. The items of the other pages keep
/// their places. A page with no items shown gets them at the end.
pub fn replace_page_items(m: &mut Model, page_id: &str, page_items: Vec<Item>) {
    let items = m.state.items();
    let first = items.iter().position(|i| i.page_id == page_id);
    let mut next = Vec::with_capacity(items.len() + page_items.len());
    match first {
        None => next.extend(items.iter().cloned()),
        Some(first) => next.extend(items[..first].iter().cloned()),
    }
    next.extend(page_items.into_iter().map(std::sync::Arc::new));
    if let Some(first) = first {
        next.extend(
            items[first..]
                .iter()
                .filter(|i| i.page_id != page_id)
                .cloned(),
        );
    }
    m.state.set_item_refs(next);
}

/// Replaces all items with the server's version of the shown page, e.g. after a
/// transclusion changed.
pub fn reload_shown_page(model: &Model) -> Cmd {
    match model.shown_page_id() {
        Some(page_id) => read_again(model, &page_id),
        None => done(),
    }
}
