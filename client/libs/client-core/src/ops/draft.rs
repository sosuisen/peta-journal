//! The text of an editor that is no item: the dialog of a text of an atlas. The atlas is the
//! outline in another view, so the core rewrites what is typed there as it does in the editor
//! of an item (#1386). But that text is a draft: nothing of it is saved while it is typed. The
//! shell commits it with an event of the atlas, as `SetAtlasCardText`, or drops it.

use crate::app::Model;
use crate::ops::outline_events::closed_typing;
use crate::ops::wiki::picked_at;

/// The text of the editor that is no item, as the core has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Draft {
    /// The name the shell gives the editor, which no item has
    pub editor_id: String,
    pub text: String,
}

/// The text the editor `editor_id` has now, when the core keeps it.
fn text_of<'a>(model: &'a Model, editor_id: &str) -> Option<&'a str> {
    let draft = model.draft.as_ref()?;
    (draft.editor_id == editor_id).then_some(draft.text.as_str())
}

fn keep(model: &mut Model, editor_id: &str, text: String) {
    model.draft = Some(Draft {
        editor_id: editor_id.to_string(),
        text,
    });
}

/// The text of the editor `editor_id`, which is no item, is `body` now: the draft is that text.
pub fn changed(model: &mut Model, editor_id: &str, body: String) {
    keep(model, editor_id, body);
}

/// The user typed into the editor `editor_id`, which is no item, with the cursor at `cursor`.
/// An opening just typed gets its closing, and the editor is asked to take the closed text.
/// Not when the text got shorter than the draft, as in the editor of an item.
pub fn typed(model: &mut Model, editor_id: &str, body: String, cursor: usize) {
    let before = text_of(model, editor_id).unwrap_or_default();
    match closed_typing(before, &body, cursor) {
        Some(closed) => {
            model.state.ask_editor(editor_id, closed.clone(), cursor);
            keep(model, editor_id, closed);
        }
        None => keep(model, editor_id, body),
    }
}

/// The user picked the page name `title` for the editor `editor_id`, which is no item, with
/// the cursor at `cursor`. The name goes into the link of the draft that the cursor is in, and
/// the editor is asked to take the text, with the cursor after the name. Nothing happens
/// without a draft, or with the cursor in no link.
pub fn picked(model: &mut Model, editor_id: &str, cursor: usize, title: &str) {
    let picked = text_of(model, editor_id).and_then(|text| picked_at(text, cursor, title));
    if let Some((text, after)) = picked {
        model.state.ask_editor(editor_id, text.clone(), after);
        keep(model, editor_id, text);
    }
}

/// The edit in the editor `editor_id` ended: its draft is dropped, whether the shell committed
/// the text or not. False when the core keeps no draft of that editor.
pub fn ended(model: &mut Model, editor_id: &str) -> bool {
    let kept = text_of(model, editor_id).is_some();
    if kept {
        model.draft = None;
    }
    kept
}
