//! The life of an edit, ported from `item-edit.service.ts` and `auto-save.service.ts`:
//! what was typed and not yet saved, how it reaches the server, and when the blur of an
//! editor may end the edit.
//!
//! Typed text goes to the server in two ways. The auto-save sends it after a short pause;
//! a handler that needs the text saved now sends it itself and cancels the auto-save, so
//! the same text is never sent twice.

use crate::app::{done, log_error, run, Cmd, Event, Model, PendingSave};
use crate::effects::{Api, ApiResult, CloseOp, NoticeOp, TimerOp, TimerOutput};
use crate::model::Item;
use crate::ops::{blocks, draft};
use crux_core::Command;

/// How long typing may pause before the body is saved.
pub const AUTO_SAVE_MS: u32 = 300;

/// The longest wait before a new try of a save that failed (spike of #1696).
pub const RETRY_MAX_MS: u32 = 30_000;

/// How long the save of a body waits after `failures` failed saves in a row: twice as long
/// each time, up to `RETRY_MAX_MS`, so that a server that stays down gets one call in that
/// time for an item.
pub fn retry_wait_ms(failures: u32) -> u32 {
    let doubled = AUTO_SAVE_MS.saturating_mul(1 << failures.saturating_sub(1).min(16));
    doubled.min(RETRY_MAX_MS)
}

/// The item an edit of the shown item is saved to: a transclusion root edits its source item.
pub fn save_target_id(item: &Item) -> String {
    item.transclude_item_id
        .clone()
        .unwrap_or_else(|| item.id.clone())
}

/// The body of an item with what was typed into it and is not saved yet.
pub fn typed_body(model: &Model, item_id: &str) -> Option<String> {
    let item = model.state.get_item_by_id(item_id)?;
    Some(item.body.clone())
}

/// True while an editor is open. Dirty ids alone do not count: an editor that was closed
/// without a blur leaves its id behind while the auto-save finishes the save.
pub fn is_edit_in_progress(model: &Model) -> bool {
    !model.state.editing_item_ids().is_empty()
}

/// Records typed text: the state shows it at once and the auto-save sends it later. Text
/// typed into a transclusion root goes into its source item too, as the save does: the row
/// of the root shows the body of the source.
pub fn record_typing(model: &mut Model, item: &Item, new_body: &str) -> Cmd {
    let target = save_target_id(item);
    model.state.set_body(&item.id, new_body);
    if target != item.id {
        model.state.set_body(&target, new_body);
    }
    model.edits.dirty_item_ids.insert(item.id.clone());
    schedule_save(model, &target, new_body, AUTO_SAVE_MS, false)
}

/// The save of the text typed into the shown item failed: the item is dirty again, and its
/// body is saved again after a wait that grows with each failure. The user is told at the
/// first failure (spike of #1696, options a and b).
pub fn save_failed(model: &mut Model, item_id: &str) -> Cmd {
    let Some(item) = model.cloned_item(item_id) else {
        return done();
    };
    let target = save_target_id(&item);
    let failures = model.edits.failed_saves.entry(target.clone()).or_insert(0);
    *failures += 1;
    let failures = *failures;
    model.edits.dirty_item_ids.insert(item.id.clone());
    // Text typed since the failed save waits for its own save: that one carries it
    let typed_since = (model.edits.pending_saves.get(&target)).is_some_and(|p| !p.retry);
    let again = match typed_since {
        true => done(),
        false => schedule_save(model, &target, &item.body, retry_wait_ms(failures), true),
    };
    let tell = match failures {
        1 => Command::notify_shell(NoticeOp::NotSaved {
            item_id: item.id.clone(),
        })
        .into(),
        _ => done(),
    };
    Command::all([again, tell])
}

/// A new try of the save of an item went through: its failures are forgotten, and the user
/// is told (spike of #1696).
pub fn save_went_through(model: &mut Model, target: &str) -> Cmd {
    if model.edits.failed_saves.remove(target).is_none() {
        return done();
    }
    // The item stays dirty while its editor is open: the end of the edit saves it as ever
    if !model.state.is_editing(target) {
        model.edits.dirty_item_ids.remove(target);
    }
    Command::notify_shell(NoticeOp::SavedAfterAll {
        item_id: target.to_string(),
    })
    .into()
}

/// Marks an item as needing a save on the next edit end, e.g. after a paste changed its body.
pub fn mark_dirty(model: &mut Model, item_id: &str) {
    model.edits.dirty_item_ids.insert(item_id.to_string());
}

/// Schedules a debounced save of a body; replaces any pending save of the same item.
fn schedule_save(model: &mut Model, target_id: &str, body: &str, wait_ms: u32, retry: bool) -> Cmd {
    let timer_id = model.next_timer_id();
    let previous = model.edits.pending_saves.insert(
        target_id.to_string(),
        PendingSave {
            body: body.to_string(),
            timer_id,
            retry,
        },
    );
    let mut cmds = Vec::new();
    if let Some(prev) = previous {
        cmds.push(Command::notify_shell(TimerOp::Cancel { id: prev.timer_id }).into());
    }
    let target = target_id.to_string();
    cmds.push(run(move |api| async move {
        if api.sleep(timer_id, wait_ms).await != TimerOutput::Fired {
            return;
        }
        api.send_event(Event::AutoSaveFired { target, timer_id });
    }));
    Command::all(cmds)
}

/// The shell is about to close: the edits end, so what was typed is saved now, and the core
/// answers that the shell may close once the server has answered these saves and every call
/// sent before (#1418).
pub fn closing(model: &mut Model) -> Cmd {
    let may_close = close_once_no_call_waits(model);
    Command::all(save_what_was_typed(model)).then(may_close)
}

/// Ends the edits and sends the bodies that wait for the auto-save, without the wait.
fn save_what_was_typed(model: &mut Model) -> Vec<Cmd> {
    let mut editing: Vec<String> = model.state.editing_item_ids().iter().cloned().collect();
    editing.sort();
    let mut saves = editing
        .iter()
        .map(|id| finish_edit(model, id))
        .collect::<Vec<_>>();
    let mut waiting: Vec<(String, String)> = (model.edits.pending_saves.iter())
        .map(|(target, pending)| (target.clone(), pending.body.clone()))
        .collect();
    waiting.sort();
    for (target, body) in waiting {
        saves.push(cancel_save(model, &target));
        // The server refuses a body with a block that is not closed (ADR 050)
        let body = flatmarkdown::close_blocks(&body);
        let split = (model.cloned_item(&target)).and_then(|item| blocks::plan(model, &item, &body));
        saves.push(run(move |api| async move {
            let saved = match split {
                Some(split) => split.send(&api).await,
                None => api.update_body(&target, &body).await.map(|_| ()),
            };
            if let Err(e) = saved {
                log_error(format!("Failed to save item: {e}"));
            }
        }));
    }
    saves
}

/// Tells the shell that it may close (`Effect::Close`) when no call to the server waits for its
/// answer. When an answer came since this was made, the core looks again with a new
/// [`Event::Closing`] instead: an answer may send the next call through an event that is not
/// handled yet, as the upload of an image sends the paste of its link.
///
/// Why the core sets no limit of time: how long an app may stand still when it ends is for the
/// shell to say.
fn close_once_no_call_waits(model: &Model) -> Cmd {
    let calls = model.calls.clone();
    let answered = calls.answered_so_far();
    run(move |api| async move {
        calls.idle().await;
        if calls.answered_so_far() == answered {
            api.ctx().notify_shell(CloseOp);
        } else {
            api.send_event(Event::Closing);
        }
    })
}

/// The pause after typing ended: the body waiting for the item `target` is saved. Nothing
/// is saved when a later edit took the place of the wait `timer_id`, or the body was saved
/// another way.
///
/// Nor is a body saved that ends inside a block that is not closed (ADR 050), or that has two
/// top-level blocks or more (ADR 098). The item stays dirty, and the body is closed, or split
/// into items, and saved when the edit ends.
pub fn auto_save(model: &mut Model, target: String, timer_id: u64) -> Cmd {
    let pending = match model.edits.pending_saves.get(&target) {
        Some(p) if p.timer_id == timer_id => model.edits.pending_saves.remove(&target).unwrap(),
        _ => return done(),
    };
    if pending.retry {
        return save_again(model, target);
    }
    if flatmarkdown::has_unclosed_block(&pending.body)
        || crate::file_body::has_two_blocks_or_more(&pending.body)
    {
        return done();
    }
    run(move |api| async move {
        match api.update_body(&target, &pending.body).await {
            Ok(_) => api.send_event(Event::SaveWentThrough { target }),
            Err(e) => {
                log_error(format!("Auto-save failed: {e}"));
                api.send_event(Event::SaveFailed { item_id: target });
            }
        }
    })
}

/// A new try of a save that failed. It sends the body the item shows now, not the body of
/// the failed save: an undo or a page read again may have changed it since, and the old
/// text must not go over that. The edit of the item has ended, so an open block is closed
/// and a body of two blocks or more is split, as when the edit ends (spike of #1696).
fn save_again(model: &mut Model, target: String) -> Cmd {
    let Some(item) = model.cloned_item(&target) else {
        model.edits.failed_saves.remove(&target);
        return done();
    };
    let body = flatmarkdown::close_blocks(&left_text(model, &item));
    let split = blocks::plan(model, &item, &body);
    run(move |api| async move {
        let saved = match split {
            Some(split) => split.send(&api).await,
            None => api.update_body(&target, &body).await.map(|_| ()),
        };
        match saved {
            Ok(()) => api.send_event(Event::SaveWentThrough { target }),
            Err(e) => {
                log_error(format!("Failed to save item again: {e}"));
                api.send_event(Event::SaveFailed { item_id: target });
            }
        }
    })
}

/// Cancels a pending save without saving it.
pub fn cancel_save(model: &mut Model, target_id: &str) -> Cmd {
    match model.edits.pending_saves.remove(target_id) {
        Some(p) => Command::notify_shell(TimerOp::Cancel { id: p.timer_id }).into(),
        None => done(),
    }
}

/// Drops typed text that is still waiting for the auto-save, because it is saved another way.
pub fn discard_pending_edit(model: &mut Model, item: &Item) -> Cmd {
    model.edits.dirty_item_ids.remove(&item.id);
    cancel_save(model, &save_target_id(item))
}

/// The text typed into an item and not saved yet, for a request that carries it to the
/// server with what it does (ADR 011). Its auto-save is dropped, or it would overwrite what
/// the request wrote a moment later. A block left open is closed: the server refuses a body
/// that is not (ADR 050).
pub fn take_unsaved(model: &mut Model, item: &Item) -> (Option<String>, Cmd) {
    if !model.edits.dirty_item_ids.contains(&item.id) {
        return (None, done());
    }
    (
        typed_body(model, &item.id).map(|body| flatmarkdown::close_blocks(&body)),
        discard_pending_edit(model, item),
    )
}

/// Drops the pending edit of the focused item, e.g. before an undo replaces that item.
pub fn discard_pending_edit_of_focused_item(model: &mut Model) -> Cmd {
    let Some(focused_id) = model.state.focused_item_id().map(str::to_string) else {
        return done();
    };
    if !model.edits.dirty_item_ids.contains(&focused_id) {
        return done();
    }
    let target = model
        .state
        .get_item_by_id(&focused_id)
        .map(|i| save_target_id(&i))
        .unwrap_or(focused_id.clone());
    model.edits.dirty_item_ids.remove(&focused_id);
    cancel_save(model, &target)
}

/// Schedules the auto-save of the typed text of `unsaved` again: a request that was to
/// carry it did not reach the server.
pub fn auto_save_again(model: &mut Model, unsaved: Option<&str>) -> Cmd {
    let typed = unsaved.and_then(|id| Some((model.cloned_item(id)?, typed_body(model, id)?)));
    match typed {
        Some((item, typed)) => record_typing(model, &item, &typed),
        None => done(),
    }
}

/// Takes what the server found in a body it was sent: the types and the properties. The body
/// stays: text typed while the answer was on its way must not go.
pub fn show_parsed(model: &mut Model, answer: &Item) {
    model.state.update_item(&answer.id, |i| {
        i.types = answer.types.clone();
        i.properties = answer.properties.clone();
    });
}

/// Saves a body to the server and shows the server's rendering of it. A block that is not
/// closed is closed first, as the edit of the body ends (ADR 050).
pub async fn save_body(api: &Api<Event>, item_id: &str, body: &str) -> ApiResult<Item> {
    let normalized = flatmarkdown::close_blocks(body);
    api.send_event(Event::BodyShown {
        item_id: item_id.to_string(),
        body: normalized.clone(),
    });
    let updated = api.update_body(item_id, &normalized).await?;
    api.send_event(Event::BodySaved {
        sent: normalized,
        item: Box::new(updated.clone()),
    });
    Ok(updated)
}

/// A body is on its way to the server: the item shows it as it is sent.
pub fn show_body(model: &mut Model, item_id: &str, body: String) -> Cmd {
    model.state.update_item(item_id, |i| i.body = body);
    done()
}

/// The server saved a body: the item shows the body and what the server parsed from it.
/// An item that no longer shows the body that was sent keeps what it shows: an undo, for
/// one, changed it while the answer was on its way, and wrote its own body after this one.
pub fn show_saved_body(model: &mut Model, sent: &str, saved: &Item) -> Cmd {
    if model
        .state
        .get_item_by_id(&saved.id)
        .is_some_and(|held| held.body != sent)
    {
        return done();
    }
    model
        .state
        .update_item(&saved.id, |i| i.body = saved.body.clone());
    show_parsed(model, saved);
    done()
}

/// What was typed into the shown item, as the edit leaves it. The state holds the typed body:
/// the copy of `item` may be the visible one, and a transclusion root shows the body of its
/// source there.
fn left_text(model: &Model, item: &Item) -> String {
    match model.state.get_item_by_id(&item.id) {
        Some(held) => without_blank_end(&held.body),
        None => without_blank_end(&item.body),
    }
}

/// The body without the lines of only blanks at its end. The file keeps the blank lines at
/// the start and in the middle as lines of one backslash (ADR 070), but one at the end would
/// show as a `\` in other Markdown viewers. Only when the edit ends: while typing, a line just
/// begun at the end would go.
fn without_blank_end(body: &str) -> String {
    let lines: Vec<&str> = body.lines().collect();
    let end = lines
        .iter()
        .rposition(|line| !line.trim().is_empty())
        .map_or(0, |i| i + 1);
    lines[..end].join("\n")
}

/// Saves a body of the shown item. When the item is a transclusion root, the AST and types
/// returned for the source are copied back to the shown item.
async fn save_shown_body(api: &Api<Event>, item: &Item, body: &str) -> ApiResult<Item> {
    let target_id = save_target_id(item);
    let updated = save_body(api, &target_id, body).await?;
    if target_id != item.id {
        api.send_event(Event::RootParsed {
            root_id: item.id.clone(),
            source: Box::new(updated.clone()),
        });
    }
    Ok(updated)
}

/// Saves the text left in the shown item as its edit ends: split into items when it has two
/// top-level blocks or more (ADR 098), else as the body of the item.
async fn save_left_text(
    api: &Api<Event>,
    item: &Item,
    body: &str,
    split: Option<blocks::BlockSplit>,
) -> ApiResult<()> {
    match split {
        Some(split) => split.send(api).await,
        None => save_shown_body(api, item, body).await.map(|_| ()),
    }
}

/// The server saved the source of a transclusion root: the root takes the types that the
/// server found in it.
pub fn show_root_parsed(model: &mut Model, root_id: &str, source: Item) -> Cmd {
    model.state.update_item(root_id, |i| {
        i.types = source.types;
    });
    done()
}

/// The typed text of an item that is to be saved right away, taken out of the auto-save.
/// None when nothing was typed into the item: a clean item is left alone.
pub struct DirtyEdit {
    item: Item,
    body: String,
    /// The split of a body of two blocks or more into items (ADR 098).
    split: Option<blocks::BlockSplit>,
}

/// Takes the typed text of an item for a save right away, with the command that drops its
/// auto-save.
pub fn take_dirty(model: &mut Model, item: &Item) -> Option<(DirtyEdit, Cmd)> {
    if !model.edits.dirty_item_ids.contains(&item.id) {
        return None;
    }
    let discard = discard_pending_edit(model, item);
    let body = left_text(model, item);
    let edit = DirtyEdit {
        item: item.clone(),
        split: blocks::plan(model, item, &body),
        body,
    };
    Some((edit, discard))
}

impl DirtyEdit {
    /// Saves the typed text and closes the editor of the item. The editor stays open when
    /// the save fails.
    pub async fn save(self, api: &Api<Event>) {
        let saved = save_left_text(api, &self.item, &self.body, self.split).await;
        match saved {
            Ok(()) => close_editor(api, self.item.id),
            Err(e) => {
                log_error(format!("Failed to save item: {e}"));
                api.send_event(Event::SaveFailed {
                    item_id: self.item.id,
                });
            }
        }
    }
}

/// Ends the edit of an item when its editor loses focus: saves typed text, or a body
/// with a block that is still open, and switches the item to view mode. Does nothing while
/// a handover runs or when another handler already ended the edit.
pub fn finish_edit(model: &mut Model, item_id: &str) -> Cmd {
    // No field takes the keyboard for the item of the order now. Without this, the keys held
    // after the order would come with an order of their own, which no field answers (#1219)
    let ordered = model
        .state
        .focus_order()
        .and_then(|order| order.item_id.as_deref());
    if ordered == Some(item_id) {
        model.key_relay.release();
    }
    if !model.state.is_editing(item_id) {
        // The editor that ends may be one that is no item: its draft goes, with its page names
        return match draft::ended(model, item_id) {
            true => close_wiki_of(model, item_id),
            false => done(),
        };
    }
    if model.edits.edit_handovers > 0 {
        return done();
    }
    let Some(item) = model.cloned_item(item_id) else {
        // An item no longer shown has nothing to save, but its mark would hold back every
        // later reload
        model.state.remove_editing_item(item_id);
        return done();
    };
    let close_wiki = close_wiki_of(model, item_id);
    if model.edits.dirty_item_ids.contains(item_id) {
        let discard = discard_pending_edit(model, &item);
        let save = save_and_close(model, item);
        return Command::all([close_wiki, discard, save]);
    }
    Command::all([close_wiki, end_clean_edit(model, item)])
}

/// Ends the edit of an item that the edit left for another one, as `finish_edit` does, also
/// while a handover runs (ADR 057). Typed text is saved in a handover of its own: the blur of
/// the editor, which a shell may send after, does not end the edit again meanwhile.
pub fn leave(model: &mut Model, item_id: &str) -> Cmd {
    let Some(item) = model.cloned_item(item_id) else {
        model.state.remove_editing_item(item_id);
        return done();
    };
    let close_wiki = close_wiki_of(model, item_id);
    let Some((edit, discard)) = take_dirty(model, &item) else {
        if !model.state.is_editing(item_id) {
            return close_wiki;
        }
        return Command::all([close_wiki, end_clean_edit(model, item)]);
    };
    begin_handover(model);
    let save = run(move |api| async move {
        edit.save(&api).await;
        api.send_event(Event::HandoverEnded);
    });
    Command::all([close_wiki, discard, save])
}

/// Closes the wiki link popup when it belongs to the item.
fn close_wiki_of(model: &mut Model, item_id: &str) -> Cmd {
    match model.wiki.item_id.as_deref() == Some(item_id) {
        true => crate::ops::wiki::close(model),
        false => done(),
    }
}

/// Ends the edit of an item without typed text: a body with a block that is still open is
/// saved closed, a body of two top-level blocks or more is split into items, and the item is
/// no longer marked as edited. Such a body was saved before the server refused it (ADR 098):
/// it is not migrated, but split when its edit ends, so that it agrees with how the `.md` of
/// its page reads on every device (#1454).
fn end_clean_edit(model: &mut Model, item: Item) -> Cmd {
    if flatmarkdown::has_unclosed_block(&item.body)
        || crate::file_body::has_two_blocks_or_more(&item.body)
    {
        return save_and_close(model, item);
    }
    model.state.remove_editing_item(&item.id);
    done()
}

/// Saves the typed text of an item whose edit has ended, and drops its auto-save.
pub fn save_ended_edit(model: &mut Model, item: Item) -> Cmd {
    let discard = discard_pending_edit(model, &item);
    Command::all([discard, save_and_close(model, item)])
}

/// Saves the shown item and closes its editor, whether or not the save went through.
fn save_and_close(model: &Model, item: Item) -> Cmd {
    let body = left_text(model, &item);
    let split = blocks::plan(model, &item, &body);
    run(move |api| async move {
        if let Err(e) = save_left_text(&api, &item, &body, split).await {
            log_error(format!("Failed to save item: {e}"));
            api.send_event(Event::SaveFailed {
                item_id: item.id.clone(),
            });
        }
        close_editor(&api, item.id);
    })
}

/// Switches an item to view mode from inside an async command.
pub fn close_editor(api: &Api<Event>, item_id: String) {
    api.send_event(Event::EditorClosed { item_id });
}

/// Keeps the blur of an editor from ending an edit while a handler that saves the item and
/// decides which item is edited next is running. The handler sends
/// [`Event::HandoverEnded`] when it is done.
pub fn begin_handover(model: &mut Model) {
    model.edits.edit_handovers += 1;
}

/// A handover ended: the blur of an editor ends an edit again, once no other one runs.
pub fn end_handover(model: &mut Model) -> Cmd {
    model.edits.edit_handovers = model.edits.edit_handovers.saturating_sub(1);
    done()
}

/// The field of an ordered editor took the keyboard. The keys held since the order go to the
/// same editor with an order of their own, and the core holds on until that order is answered
/// too: the field may have taken the keyboard before the order reached the shell, and a key
/// typed into it before the next order would overtake them. The core stops holding at an answer
/// with no keys held since its order (ADR 087).
pub fn editor_focused(model: &mut Model, item_id: Option<String>) -> Cmd {
    if !model.key_relay.answered() {
        return done();
    }
    let keys = model.key_relay.hand_over();
    if keys.is_empty() {
        model.key_relay.release();
        return done();
    }
    model.state.order_focus(item_id.as_deref());
    run(move |api| async move { api.focus_editor(item_id, keys).await })
}

/// Focuses the editor of an item once the next render is done, playing the keys that were
/// held for it; the first editor on the page when None.
pub fn focus_editor(model: &mut Model, item_id: Option<String>) -> Cmd {
    model.state.order_focus(item_id.as_deref());
    let keys = model.key_relay.hand_over();
    run(move |api| async move { api.focus_editor(item_id, keys).await })
}
