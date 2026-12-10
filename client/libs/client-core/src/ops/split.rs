//! What Enter does in an editor: splits the item at the cursor, or puts an empty item before
//! or after it. An empty last child is outdented instead. Inside an open block it adds a
//! line to the item.
//!
//! The core plans the split ([`split_plan`](crate::ops::split_plan)) and sends it in one
//! batch: the update of the item that keeps the text before the cursor, and the new items
//! (ADR 098). The server gives the new items their ids. Inside a transclusion the new item
//! can be on another page, so the page is read again after the answer.

use crate::app::{done, log_error, run, Cmd, Event, Model};
use crate::file_body::{body_and_cursor_in_file, has_two_blocks_or_more, split_into_blocks};
use crate::model::{BatchOpInput, Item, ItemPosition, ItemRef, TranscludedTrees};
use crate::ops::edit::keys_back_where_the_hold_started;
use crate::ops::edit::{
    discard_pending_edit, focus_editor, record_typing, show_parsed, typed_body,
};
use crate::ops::file_reload::{leave_the_edit, read_again_if_out_of_place, replace_page, AskedAt};
use crate::ops::level;
use crate::ops::outline_events::body_changed;
use crate::ops::split_plan::{self, SplitPlan, Transclusion};
use crate::outline::transition::Trigger;
use crate::outline::tree::{
    has_sibling_below, place_of_split_off_items, position_before, transclusion_context_of,
};
use crate::outline::CursorState;
use crate::outline::KeyTarget;
use crate::util::{char_len, split_at_char};
use crux_core::Command;
use std::collections::HashMap;
use std::sync::Arc;

/// The orders of the pages that transclusions show, by their source items.
type Trees = HashMap<String, Vec<ItemRef>>;

/// Handles Enter at a cursor position in an item.
pub fn handle_enter(model: &mut Model, item_id: &str, cursor: usize) -> Cmd {
    let Some(mut item) = model.cloned_item(item_id) else {
        return done();
    };
    let unsaved = model.edits.dirty_item_ids.contains(item_id);
    if let Some(typed) = typed_body(model, item_id).filter(|_| unsaved) {
        item.body = typed;
    }
    let (before, after) = split_at_char(&item.body, cursor);
    if flatmarkdown::has_unclosed_block(before) {
        // Not an edit that moves to another editor, so no keys are held
        let body = format!("{before}\n{after}");
        model
            .state
            .set_focused_item(item_id, Some(char_len(before) + 1));
        return body_changed(model, item_id, body);
    }
    // The next editor is focused after the next render; keys pressed before that are kept for it
    model
        .key_relay
        .hold_until_focus(KeyTarget::new(item_id, Some(cursor)));
    let discard = discard_pending_edit(model, &item);

    if item.body.is_empty()
        && item.level > 1
        && !has_sibling_below(model.state.visible_items(), &item.id)
    {
        // Empty last child: outdent instead of creating a new item
        let outdent = level::outdent(model, &item.id);
        let id = item.id.clone();
        let focus = focus_editor(model, Some(id));
        return Command::all([discard, outdent, focus]);
    }

    let pressed_at = cursor.min(char_len(&item.body));
    let (body, cursor) = without_the_newline_before(&item.body, pressed_at);
    // A block still open after the cursor is closed: the server refuses a body that is not
    // (ADR 050)
    let body = flatmarkdown::close_blocks(&body);
    // The body is cut in the form of the file, where a blank line is a line of a backslash
    let (body, cursor) = body_and_cursor_in_file(&body, cursor);
    let trees = model.state.transcluded_trees().clone();
    let split = match plan_enter(model, &item, &body, cursor, &trees) {
        Some(batch) => batch.send(item.id, pressed_at, unsaved),
        None => read_the_source(item, body, cursor, pressed_at, unsaved),
    };
    Command::all([discard, split])
}

/// The body to split and the cursor to split it at. At the start of a later line, the newline
/// before the cursor goes: kept, it would end the item above with an empty line (#927).
fn without_the_newline_before(body: &str, cursor: usize) -> (String, usize) {
    let (before, after) = split_at_char(body, cursor);
    match before.strip_suffix('\n') {
        Some(line) => (format!("{line}{after}"), cursor - 1),
        None => (body.to_string(), cursor),
    }
}

/// Reads the page of a transclusion whose source this page does not hold the order of, and
/// plans the split with what it shows then (ADR 098). A transclusion whose source is gone
/// is not split. Only a transclusion lacks an order: the items it shows come with theirs.
fn read_the_source(
    item: Item,
    body: String,
    cursor: usize,
    pressed_at: usize,
    unsaved: bool,
) -> Cmd {
    run(move |api| async move {
        match api.get_page_by_id(&item.page_id).await {
            Ok(page) => api.send_event(Event::SplitSourceRead {
                item_id: item.id,
                body,
                cursor,
                pressed_at,
                unsaved,
                trees: page.transcluded_trees,
            }),
            Err(e) => {
                log_error(format!("Failed to read the page to split an item: {e}"));
                api.send_event(Event::SplitFailed {
                    item_id: item.id,
                    unsaved,
                });
            }
        }
    })
}

/// Splits an item of a transclusion once its page was read: `trees` are what the page shows
/// through its transclusions.
pub fn split_with_source(
    model: &mut Model,
    item_id: &str,
    body: &str,
    cursor: usize,
    pressed_at: usize,
    unsaved: bool,
    trees: TranscludedTrees,
) -> Cmd {
    let trees: Trees = (trees.into_iter())
        .map(|(source, tree)| (source, tree.into_iter().map(Arc::new).collect()))
        .collect();
    let planned = model
        .cloned_item(item_id)
        .and_then(|item| plan_enter(model, &item, body, cursor, &trees));
    match planned {
        Some(batch) => batch.send(item_id.to_string(), pressed_at, unsaved),
        None => split_failed(model, item_id, unsaved),
    }
}

/// The batch of an Enter, with what its answer needs.
struct EnterBatch {
    /// The item that keeps the text before the cursor: the source of a transclusion root,
    /// else the item Enter was pressed in.
    written_id: String,
    ops: Vec<BatchOpInput>,
    /// The names of the new items in the batch, in their order.
    names: Vec<String>,
    /// The new item the edit moves to, by its place in `names`.
    focus: usize,
    /// Where each new item goes here, by the names of the batch. None inside a transclusion.
    places: Option<Vec<ItemPosition>>,
}

/// Plans the batch of an Enter in `item` at the character `cursor` of `body`. None when the
/// order of the page of a transclusion that the split needs is not in `trees`.
fn plan_enter(
    model: &Model,
    item: &Item,
    body: &str,
    cursor: usize,
    trees: &Trees,
) -> Option<EnterBatch> {
    let own = model.state.items();
    let shown = Arc::new(item.clone());
    let on_page_of = |page_id: &str| -> Vec<ItemRef> {
        (own.iter())
            .filter(|other| other.page_id == page_id)
            .cloned()
            .collect()
    };
    if model.state.is_own_item(&item.id) {
        let page = on_page_of(&item.page_id);
        let Some(source_id) = &item.transclude_item_id else {
            let plan = split_plan::plan(&page, &shown, body, cursor);
            let before = position_before(own, &item.id);
            return Some(assemble(plan, &shown, &page, Some(before)));
        };
        let tree = trees.get(source_id)?;
        let source = tree.first()?;
        let transclusion = Transclusion {
            root: &shown,
            root_page: &page,
            source,
            source_page: tree,
        };
        let plan = split_plan::plan_of_transclusion(&transclusion, body, cursor);
        return Some(assemble(plan, source, tree, None));
    }
    let context = transclusion_context_of(item, own, trees)?;
    let root = own.iter().find(|other| other.id == context.root_item_id)?;
    let tree = trees.get(root.transclude_item_id.as_deref()?)?;
    let root_page = on_page_of(&root.page_id);
    let transclusion = Transclusion {
        root,
        root_page: &root_page,
        source: tree.first()?,
        source_page: tree,
    };
    let plan = split_plan::plan_below(&transclusion, &shown, body, cursor)
        .unwrap_or_else(|| split_plan::plan(tree, &shown, body, cursor));
    Some(assemble(plan, &shown, tree, None))
}

/// The batch of a split as `plan` says, for the item `written` of the page `on_page`.
/// `before_here` is where an empty item above an own item goes here: right before it, also
/// when it is the first of its page in a journal that shows more pages. None inside a
/// transclusion, whose page is read again.
///
/// Each part of a body of two blocks or more is split into items again (ADR 098): the item
/// keeps the first block of the text before the cursor, and the later blocks are new items
/// at the place of the items split off it. When the new item goes right below the item, they
/// go right above the new item.
fn assemble(
    plan: SplitPlan,
    written: &ItemRef,
    on_page: &[ItemRef],
    before_here: Option<ItemPosition>,
) -> EnterBatch {
    let mut kept = blocks_of(&flatmarkdown::body_from_file(&plan.body)).into_iter();
    let first = kept.next().unwrap_or_default();
    let kept: Vec<String> = kept.collect();
    let rest = blocks_of(&flatmarkdown::body_from_file(&plan.new_body));
    let at_plan = |bodies: Vec<String>| Group {
        bodies,
        page_id: plan.page_id.clone(),
        position: plan.position.clone(),
        level: plan.level,
    };
    let (after, level) = place_of_split_off_items(on_page, &written.id)
        .unwrap_or_else(|| (written.id.clone(), written.level));
    let at_kept = Group {
        bodies: kept.clone(),
        page_id: written.page_id.clone(),
        position: ItemPosition::after(after),
        level,
    };
    let (groups, focus) = if plan.above {
        (vec![at_plan(vec![String::new()]), at_kept], (0, 0))
    } else if plan.page_id == written.page_id {
        let focus = (0, kept.len());
        (vec![at_plan([kept, rest].concat())], focus)
    } else {
        (vec![at_kept, at_plan(rest)], (1, 0))
    };
    let mut batch = batch_of(written, first, groups, focus);
    batch.places = before_here.map(|before| {
        (batch.ops.iter())
            .filter_map(|op| match op {
                BatchOpInput::Insert { position, .. } => Some(position.clone()),
                _ => None,
            })
            .enumerate()
            .map(|(n, position)| match n {
                0 if plan.above => before.clone(),
                _ => position,
            })
            .collect()
    });
    batch
}

/// New items that follow one another from a place.
struct Group {
    bodies: Vec<String>,
    page_id: String,
    position: ItemPosition,
    level: i32,
}

/// The blocks of a part of a body, each a new body. A part of one block or none is one body.
fn blocks_of(body: &str) -> Vec<String> {
    if has_two_blocks_or_more(body) {
        split_into_blocks(body)
    } else {
        vec![body.to_string()]
    }
}

/// The batch that writes `first` to `written` and inserts the groups of new items. The edit
/// moves to the item `focus`, as (group, place in it).
fn batch_of(
    written: &ItemRef,
    first: String,
    groups: Vec<Group>,
    focus: (usize, usize),
) -> EnterBatch {
    let mut ops = vec![BatchOpInput::Update {
        id: written.id.clone(),
        body: Some(first),
        level: None,
        collapsed: None,
        task: None,
        properties: Default::default(),
        dropped_properties: Vec::new(),
    }];
    let mut names: Vec<String> = Vec::new();
    let mut focus_at = 0;
    for (n, group) in groups.into_iter().enumerate() {
        let mut position = group.position;
        for (m, body) in group.bodies.into_iter().enumerate() {
            let name = format!("$split{}", names.len() + 1);
            if (n, m) == focus {
                focus_at = names.len();
            }
            ops.push(BatchOpInput::Insert {
                name: Some(name.clone()),
                page_id: group.page_id.clone(),
                position,
                level: group.level,
                body,
                transclude_item_id: None,
                properties: Default::default(),
            });
            position = ItemPosition::after(name.clone());
            names.push(name);
        }
    }
    EnterBatch {
        written_id: written.id.clone(),
        ops,
        names,
        focus: focus_at,
        places: None,
    }
}

impl EnterBatch {
    /// Sends the batch of an Enter in the item `item_id`. The undo puts the cursor back at
    /// `pressed_at`, where Enter was pressed.
    fn send(self, item_id: String, pressed_at: usize, unsaved: bool) -> Cmd {
        run(move |api| async move {
            let batched = match api.apply_batch(self.ops).await {
                Ok(batched) => batched,
                Err(e) => {
                    log_error(format!("Failed to split item: {e}"));
                    api.send_event(Event::SplitFailed { item_id, unsaved });
                    return;
                }
            };
            let id_of = |name: &str| batched.names.get(name).cloned().unwrap_or(name.into());
            let found = |id: &str| batched.items.iter().find(|item| item.id == id).cloned();
            let made: Vec<Item> = self.names.iter().filter_map(|n| found(&id_of(n))).collect();
            let places = self.places.map(|places| {
                (places.into_iter())
                    .map(|place| match place {
                        ItemPosition::After(above) => ItemPosition::After(id_of(&above)),
                        other => other,
                    })
                    .collect()
            });
            let Some(written) = found(&self.written_id) else {
                log_error(format!("The split did not write item {}", self.written_id));
                api.send_event(Event::SplitFailed { item_id, unsaved });
                return;
            };
            api.send_event(Event::SplitDone {
                item_id,
                cursor_before: pressed_at,
                written: Box::new(written),
                made,
                focus_id: id_of(&self.names[self.focus]),
                places,
            });
        })
    }
}

/// The triggers of an edit that moves from the item `from` to the item `to`: the edit of `to`
/// begins, and that of `from` is over.
pub fn edit_moved(to: &str, from: &str) -> (Trigger, Trigger) {
    let edit = Trigger::Edit {
        item: to.to_string(),
    };
    let over = Trigger::EditEnded {
        item: from.to_string(),
    };
    (edit, over)
}

/// Shows what the server wrote for a split, records it as one undo entry, and moves the edit
/// to the new item `focus_id`. `places` say where the new items go here.
pub fn show_split(
    model: &mut Model,
    item_id: &str,
    cursor_before: usize,
    written: Item,
    made: Vec<Item>,
    focus_id: &str,
    places: Option<Vec<ItemPosition>>,
) -> Cmd {
    if let Some(host_page_id) = host_page_of_transclusion(model, item_id) {
        let focus_id = focus_id.to_string();
        return show_split_in_transclusion(
            model,
            item_id,
            cursor_before,
            written,
            made,
            focus_id,
            host_page_id,
        );
    }
    let (Some(before), Some(places)) = (model.state.get_item_by_id(item_id), places) else {
        // The split is not shown, and no editor of it takes the keyboard (ADR 104, 3a)
        return keys_back_where_the_hold_started(model);
    };
    let keys = model.key_relay.hand_over();
    model
        .state
        .update_item(item_id, |i| i.body = written.body.clone());
    show_parsed(model, &written);
    for (new, place) in made.iter().zip(&places) {
        model.state.add_item(new.clone(), place);
    }

    model
        .undo
        .begin("enter", Some(CursorState::new(item_id, cursor_before)));
    if before.body != written.body {
        if let Some(after) = model.state.get_item_by_id(item_id) {
            model.undo.push_update(&before, &after);
        }
    }
    for new in &made {
        model.undo.push_create(new);
    }
    model
        .undo
        .commit(Some(CursorState::new(focus_id, 0)), model.clock_ms);

    let (edit, over) = edit_moved(focus_id, item_id);
    crate::ops::steps::take(model, edit);
    crate::ops::steps::take(model, over);
    // The caret stays where the text was cut
    model.state.set_focused_item(focus_id, Some(0));
    let order = model.state.order_focus(Some(focus_id));
    let ids: Vec<String> = made.iter().map(|new| new.id.clone()).collect();
    let reread = read_again_if_out_of_place(model, &ids);
    let target = focus_id.to_string();
    let focus = run(move |api| async move { api.focus_editor(Some(target), keys, order).await });
    Command::all([focus, reread])
}

/// Ends the wait for the next editor after a split that did not reach the server, and
/// schedules the auto-save of the typed text the split was to carry.
pub fn split_failed(model: &mut Model, item_id: &str, unsaved: bool) -> Cmd {
    let back = keys_back_where_the_hold_started(model);
    let save = match (model.cloned_item(item_id), typed_body(model, item_id)) {
        (Some(item), Some(typed)) if unsaved => record_typing(model, &item, &typed),
        _ => done(),
    };
    Command::all([back, save])
}

/// The page that shows the item through a transclusion: the page of the transclusion.
/// None for an item outside a transclusion, and for an item that is not shown any more.
pub fn host_page_of_transclusion(model: &Model, item_id: &str) -> Option<String> {
    let item = model.current_item(item_id)?;
    if model.state.is_own_item(item_id) {
        return item
            .transclude_item_id
            .as_ref()
            .map(|_| item.page_id.clone());
    }
    let ctx = transclusion_context_of(&item, model.state.items(), model.state.transcluded_trees())?;
    let root = model.state.get_item_by_id(&ctx.root_item_id)?;
    Some(root.page_id.clone())
}

/// Records a split inside a transclusion as one undo entry, and reads the page of the
/// transclusion again. The new items are on the source page, or below the transclusion on
/// its own page: the server's version of the page says whether and where they are shown.
fn show_split_in_transclusion(
    model: &mut Model,
    item_id: &str,
    cursor_before: usize,
    written: Item,
    made: Vec<Item>,
    focus_id: String,
    host_page_id: String,
) -> Cmd {
    // The item written to is the source item when a transclusion was split. The undo entry
    // holds that item, so that an undo sends the old body to it. The transclusion shows the
    // body of its source, and keeps a copy of it
    let before = model.state.get_item_by_id(&written.id);
    for id in [written.id.as_str(), item_id] {
        model
            .state
            .update_item(id, |i| i.body = written.body.clone());
    }
    show_parsed(model, &written);
    model
        .undo
        .begin("enter", Some(CursorState::new(item_id, cursor_before)));
    if let (Some(before), Some(after)) = (before, model.state.get_item_by_id(&written.id)) {
        if before.body != after.body {
            model.undo.push_update(&before, &after);
        }
    }
    for new in &made {
        model.undo.push_create(new);
    }
    model
        .undo
        .commit(Some(CursorState::new(&focus_id, 0)), model.clock_ms);

    let item_id = item_id.to_string();
    let asked_at = AskedAt::now(model);
    run(move |api| async move {
        replace_page(&api, &host_page_id, asked_at).await;
        api.send_event(Event::SplitPageReloaded {
            item_id,
            created_id: focus_id,
            asked_at,
        });
    })
}

/// Moves the edit to the item a split inside a transclusion made, once the page is read
/// again. An item made beside the source item of a transclusion is not on this page: the
/// edit then stays in the item that was split, at the end of the text it keeps.
///
/// An undo may have taken the split back while the page was read. The edit then stays where
/// the undo put it.
pub fn focus_after_split(
    model: &mut Model,
    item_id: &str,
    created_id: &str,
    asked_at: AskedAt,
) -> Cmd {
    if asked_at.is_overtaken(model) {
        return leave_the_edit(model);
    }
    let (target, cursor) = if model.state.get_visible_item(created_id).is_some() {
        (created_id.to_string(), 0)
    } else if let Some(item) = model.current_item(item_id) {
        (item_id.to_string(), char_len(&item.body))
    } else {
        // Neither item of the split is here: no editor of it takes the keyboard (ADR 104, 3a)
        return keys_back_where_the_hold_started(model);
    };
    let keys = model.key_relay.hand_over();
    let (edit, over) = edit_moved(&target, item_id);
    crate::ops::steps::take(model, edit);
    if target != item_id {
        crate::ops::steps::take(model, over);
    }
    model.state.set_focused_item(&target, Some(cursor));
    let order = model.state.order_focus(Some(&target));
    run(move |api| async move { api.focus_editor(Some(target), keys, order).await })
}
