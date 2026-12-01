//! The text of an editor that is no item: the dialog of a text of an atlas. The atlas is the
//! outline in another view, so the core rewrites what is typed there as it does in the editor
//! of an item (#1386). But that text is a draft: nothing of it is saved while it is typed. The
//! shell commits it with an event of the atlas, as `SetAtlasCardText`, or drops it.

use crate::app::Model;
use crate::ops::outline_events::closed_typing;

/// The user typed into the editor `editor_id`, which is no item, with the cursor at `cursor`.
/// An opening just typed gets its closing, and the editor is asked to take the closed text.
pub fn typed(model: &mut Model, editor_id: &str, body: &str, cursor: usize) {
    if let Some(closed) = closed_typing("", body, cursor) {
        model.state.ask_editor(editor_id, closed, cursor);
    }
}
