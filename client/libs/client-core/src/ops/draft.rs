//! The text of an editor that is no item: the dialog of a text of an atlas. The atlas is the
//! outline in another view, so the core rewrites what is typed there as it does in the editor
//! of an item (#1386). But that text is a draft: nothing of it is saved while it is typed. The
//! shell commits it with an event of the atlas, as `SetAtlasCardText`, or drops it.

use crate::app::Model;
use crate::ops::outline_events::closed_typing;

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
