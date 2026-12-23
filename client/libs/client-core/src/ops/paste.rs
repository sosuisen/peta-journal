//! Pastes into an item editor (ADR 098). The core cuts the text into items, joins the first
//! piece to the text before the cursor and the last piece to the text after it, and sends the
//! update of the item and the new items in one batch, which the server writes all or none
//! (ADR 011). An image is uploaded, and its link is pasted the same way.

use crate::app::{done, log_error, run, Cmd, Event, Model};
use crate::effects::{Api, ApiError, ApiResult};
use crate::model::{
    BatchOpInput, Item, ItemPosition, PasteCursor, PasteMode, Pasted, PropertyValue, Uploaded,
};
use crate::ops::blocks::{held_place_of, Names, Place};
use crate::ops::edit::{
    discard_pending_edit, focus_editor, mark_dirty, record_typing, save_target_id, show_parsed,
    typed_body,
};
use crate::ops::file_reload::{leave_the_edit, read_again_if_out_of_place, replace_page, AskedAt};
use crate::ops::paste_plan::{self, PastePlan};
use crate::outline::tree::{edit_context_of, place_of_split_off_items};
use crate::outline::CursorState;
use crate::util::char_len;
use crux_core::Command;
use std::collections::BTreeMap;

/// Pastes text into an item. Supports plain text, tree markdown, and flat markdown that was
/// copied from this app. A raw paste keeps the text in the item as it is typed.
pub fn paste_text(
    model: &mut Model,
    item_id: &str,
    text: String,
    _html: String,
    cursor: usize,
    raw: bool,
) -> Cmd {
    let (text, mode) = match &model.clipboard {
        _ if raw => (text, PasteMode::Raw),
        // Text copied from this app is pasted from the Flat Markdown stored with it
        Some((flat, tree)) if *tree == text => (flat.clone(), PasteMode::Flat),
        _ => (text, PasteMode::Auto),
    };
    request_paste(model, item_id, text, mode, cursor)
}

/// Sends a paste with the body the item has now.
fn request_paste(
    model: &mut Model,
    item_id: &str,
    text: String,
    mode: PasteMode,
    cursor: usize,
) -> Cmd {
    let Some(item) = model.cloned_item(item_id) else {
        return done();
    };
    // What was typed before the paste travels in the batch. Its auto-save is dropped, or it
    // would overwrite the pasted text a moment later
    let unsaved = model.edits.dirty_item_ids.contains(item_id);
    let body = match typed_body(model, item_id) {
        Some(typed) if unsaved => typed,
        _ => item.body.clone(),
    };
    let batch = PasteBatch::new(model, &item, paste_plan::plan(&body, cursor, &text, mode));
    let discard = discard_pending_edit(model, &item);
    let request = run(move |api| async move {
        match batch.send(&api).await {
            Ok(pasted) => api.send_event(Event::Pasted {
                item_id: item.id,
                cursor_before: cursor,
                pasted,
            }),
            Err(e) => {
                log_error(format!("Failed to process paste: {e}"));
                api.send_event(Event::PasteFailed {
                    item_id: item.id,
                    unsaved,
                });
            }
        }
    });
    Command::all([discard, request])
}

/// The batch of a paste, with what its answer needs.
struct PasteBatch {
    /// The item written: the source of a transclusion root, else the item pasted into.
    target_id: String,
    /// The names of the new items in the batch, in their order.
    names: Vec<String>,
    /// The piece the cursor goes into, and its place there.
    cursor_piece: usize,
    cursor: usize,
    ops: Vec<BatchOpInput>,
}

impl PasteBatch {
    /// The update of the item pasted into, `shown`, with the first piece, and the new items
    /// of the other pieces, where the items split off an item go (ADR 098). The level of a
    /// piece below the first one is added to the level of that place.
    fn new(model: &Model, shown: &Item, plan: PastePlan) -> PasteBatch {
        let target_id = save_target_id(shown);
        let place = held_place_of(model, &target_id)
            .unwrap_or_else(|| Place::right_below(&target_id, shown.level, &shown.page_id));
        let mut ops = Vec::new();
        let mut names = Vec::new();
        let mut new_names = Names::with_prefix("$paste");
        let mut above = place.after;
        for (i, piece) in plan.pieces.into_iter().enumerate() {
            if i == 0 {
                ops.push(BatchOpInput::Update {
                    id: target_id.clone(),
                    body: Some(piece.body),
                    level: None,
                    collapsed: None,
                    task: None,
                    properties: defined_only(model, piece.properties),
                    dropped_properties: Vec::new(),
                });
                continue;
            }
            let name = new_names.next();
            ops.push(BatchOpInput::Insert {
                name: Some(name.clone()),
                page_id: place.page_id.clone(),
                position: ItemPosition::after(above),
                level: place.level + piece.level,
                body: piece.body,
                transclude_item_id: None,
                properties: piece.properties,
            });
            above = name.clone();
            names.push(name);
        }
        PasteBatch {
            target_id,
            names,
            cursor_piece: plan.cursor_piece,
            cursor: plan.cursor,
            ops,
        }
    }

    /// Sends the batch. The answer is the item written, then the new items in their order,
    /// and where the cursor goes.
    async fn send(self, api: &Api<Event>) -> ApiResult<Pasted> {
        let batched = api.apply_batch(self.ops).await?;
        let mut ids = vec![self.target_id];
        for name in &self.names {
            let id = (batched.names.get(name))
                .ok_or_else(|| ApiError(format!("The batch made no item named {name}")))?;
            ids.push(id.clone());
        }
        let items = (ids.iter())
            .map(|id| {
                let found = batched.items.iter().find(|item| &item.id == id);
                found
                    .cloned()
                    .ok_or_else(|| ApiError(format!("The batch did not answer the item {id}")))
            })
            .collect::<ApiResult<Vec<Item>>>()?;
        let item_id = ids.swap_remove(self.cursor_piece);
        Ok(Pasted {
            items,
            cursor: PasteCursor {
                item_id,
                position: self.cursor,
            },
        })
    }
}

/// The properties of the first piece that its update can write: an update writes only a
/// defined key, while a new item gives a key it does not know a provisional definition.
fn defined_only(
    model: &Model,
    properties: BTreeMap<String, PropertyValue>,
) -> BTreeMap<String, PropertyValue> {
    let definitions = &model.config.property_definitions;
    properties
        .into_iter()
        .filter(|(key, _)| definitions.iter().any(|d| &d.key == key))
        .collect()
}

/// Schedules the auto-save of the typed text a failed paste was to carry, as it did not reach
/// the server.
pub fn paste_failed(model: &mut Model, item_id: &str, unsaved: bool) -> Cmd {
    match (model.cloned_item(item_id), typed_body(model, item_id)) {
        (Some(item), Some(typed)) if unsaved => record_typing(model, &item, &typed),
        _ => done(),
    }
}

/// Shows what the server wrote for a paste, records it as one undo entry, and puts the cursor
/// right after the pasted text. The new items go where the items split off an item go
/// (ADR 098).
pub fn show_pasted(model: &mut Model, item_id: &str, cursor_before: usize, pasted: Pasted) -> Cmd {
    let (Some(pasted_into), Some((first, created))) =
        (model.cloned_item(item_id), pasted.items.split_first())
    else {
        return done();
    };
    // Inside a transclusion the items made belong to the source page. This page shows them
    // only when they are below the source item, so the server's version of it is read again
    let in_transclusion = edit_context_of(
        &pasted_into,
        model.state.own_item_ids(),
        model.state.transcluded_trees(),
    )
    .in_transclusion;
    model
        .undo
        .begin("paste", Some(CursorState::new(item_id, cursor_before)));
    // The item written to is the source item when a transclusion root was pasted into. The
    // undo entry holds that item, so that an undo sends the old body to it. The root shows
    // the body of its source, and keeps a copy of it
    let before = model.state.get_item_by_id(&first.id);
    for id in [first.id.as_str(), item_id] {
        model.state.update_item(id, |i| i.body = first.body.clone());
    }
    show_parsed(model, first);
    mark_dirty(model, item_id);
    if let (Some(before), Some(after)) = (before, model.state.get_item_by_id(&first.id)) {
        model.undo.push_update(&before, &after);
    }
    let mut previous_id = place_of_split_off_items(model.state.items(), item_id)
        .map_or_else(|| item_id.to_string(), |(after, _)| after);
    for new_item in created {
        if !in_transclusion {
            model
                .state
                .add_items(vec![new_item.clone()], &ItemPosition::after(previous_id));
        }
        let shown = model
            .state
            .get_item_by_id(&new_item.id)
            .map_or_else(|| new_item.clone(), |i| (*i).clone());
        model.undo.push_create(&shown);
        previous_id = new_item.id.clone();
    }
    model.undo.commit(None, model.clock_ms);

    let mut cursor = pasted.cursor;
    if cursor.item_id == first.id {
        // The server names the item written to; on screen that is the item pasted into
        cursor.item_id = item_id.to_string();
    }
    let fallback = PasteCursor {
        item_id: item_id.to_string(),
        position: char_len(&first.body),
    };
    if !in_transclusion {
        let ids: Vec<String> = created.iter().map(|item| item.id.clone()).collect();
        let reread = read_again_if_out_of_place(model, &ids);
        return Command::all([place_cursor(model, cursor, fallback), reread]);
    }
    let shown_page_id = model.shown_page_id();
    let asked_at = AskedAt::now(model);
    run(move |api| async move {
        if let Some(page_id) = shown_page_id {
            replace_page(&api, &page_id, asked_at).await;
        }
        api.send_event(Event::PastedPageReloaded {
            cursor,
            fallback,
            asked_at,
        });
    })
}

/// [`place_cursor`] after the page was read again. When a change made here, such as an undo,
/// overtook the reading, the cursor stays where that change left it.
pub fn place_cursor_at(
    model: &mut Model,
    cursor: PasteCursor,
    fallback: PasteCursor,
    asked_at: AskedAt,
) -> Cmd {
    if asked_at.is_overtaken(model) {
        return leave_the_edit(model);
    }
    place_cursor(model, cursor, fallback)
}

/// Puts the cursor right after the pasted text and focuses that editor. An item made beside
/// the source item of a transclusion is not on this page: the cursor then goes to `fallback`.
pub fn place_cursor(model: &mut Model, cursor: PasteCursor, fallback: PasteCursor) -> Cmd {
    let cursor = match model.state.get_visible_item(&cursor.item_id) {
        Some(_) => cursor,
        None => fallback,
    };
    crate::ops::steps::focus_off_input(model, &cursor.item_id, cursor.position);
    focus_editor(model, Some(cursor.item_id))
}

/// An image on its way to the server, and where its link goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageUpload {
    item_id: String,
    /// Where the cursor was when the image was pasted: the upload is known by it
    pasted_at: usize,
    /// Where the link goes: where the cursor is after what was typed since
    cursor: usize,
}

/// Uploads a pasted image. Its link is pasted once the server has the image.
pub fn paste_image(model: &mut Model, item_id: &str, file: u64, cursor: usize) -> Cmd {
    model.image_uploads.push(ImageUpload {
        item_id: item_id.to_string(),
        pasted_at: cursor,
        cursor,
    });
    let item_id = item_id.to_string();
    run(move |api| async move {
        match api.upload_asset(file).await {
            Ok(image) => api.send_event(Event::ImageUploaded {
                item_id,
                image,
                cursor,
            }),
            Err(e) => {
                log_error(format!("Failed to paste image: {e}"));
                api.send_event(Event::ImageUploadFailed { item_id, cursor });
            }
        }
    })
}

/// Text typed into an item whose image is on its way moves the place of its link to the
/// cursor: the link goes where the user is, not into the middle of what they typed.
pub fn follow_the_cursor(model: &mut Model, item_id: &str, cursor: usize) {
    for upload in model.image_uploads.iter_mut() {
        if upload.item_id == item_id {
            upload.cursor = cursor;
        }
    }
}

/// Where the link of the image pasted at `pasted_at` goes, and forgets the upload.
pub fn take_upload_cursor(model: &mut Model, item_id: &str, pasted_at: usize) -> usize {
    let found = model
        .image_uploads
        .iter()
        .position(|u| u.item_id == item_id && u.pasted_at == pasted_at);
    match found {
        Some(at) => model.image_uploads.remove(at).cursor,
        None => pasted_at,
    }
}

/// Puts a link to an uploaded file at the cursor of the body the item has now, as a raw
/// paste: the update of the item goes in one batch. Text typed while the file was on its
/// way is kept.
///
/// The link shows the name the file came with, and points to the name the server saved it
/// under. See ADR-022. An image is drawn in the item; any other file is a link to open.
pub fn link_image(model: &mut Model, item_id: &str, image: &Uploaded, cursor: usize) -> Cmd {
    let cursor = take_upload_cursor(model, item_id, cursor);
    let drawn = if is_image(&image.file_name) { "!" } else { "" };
    let markdown = format!(
        "{drawn}[{}](../assets/{})",
        escape_link_text(&image.original_name),
        image.file_name
    );
    request_paste(model, item_id, markdown, PasteMode::Raw, cursor)
}

/// The extensions of the images that a browser draws, in lower case.
const IMAGES: [&str; 10] = [
    "png", "jpg", "jpeg", "gif", "webp", "svg", "bmp", "avif", "apng", "ico",
];

/// True for the name of a file that is an image, by its extension in any case.
fn is_image(file_name: &str) -> bool {
    file_name
        .rsplit_once('.')
        .is_some_and(|(_, extension)| IMAGES.contains(&extension.to_lowercase().as_str()))
}

/// `text` as the text of a Markdown link: a `]` in a file name would end the link early.
fn escape_link_text(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for c in text.chars() {
        if matches!(c, '[' | ']' | '\\') {
            escaped.push('\\');
        }
        escaped.push(c);
    }
    escaped
}
