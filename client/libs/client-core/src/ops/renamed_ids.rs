//! The one entry point where an event that names an item takes the new id of an item that a
//! page read again had lost (ADR 098, #1612). A shell, or a command made before the new id
//! came, may still name the old id; no handler sees it.

use crate::app::Event;
use std::collections::HashMap;

/// `event` with each item id it names read through `renamed`, old id → new id.
pub fn read_renamed(mut event: Event, renamed: &HashMap<String, String>) -> Event {
    if renamed.is_empty() {
        return event;
    }
    for id in item_ids(&mut event) {
        if let Some(new_id) = renamed.get(id.as_str()) {
            id.clone_from(new_id);
        }
    }
    event
}

/// The item ids that `event` names, from a shell or from a command that ends an edit.
fn item_ids(event: &mut Event) -> Vec<&mut String> {
    use Event::*;
    match event {
        EditRequested { item_id, .. }
        | BodyChanged { item_id, .. }
        | Typed { item_id, .. }
        | EditFinished { item_id }
        | EditorBlurred { item_id, .. }
        | EnterPressed { item_id, .. }
        | BackspaceAtStart { item_id, .. }
        | DeleteAtEnd { item_id, .. }
        | NavigateUp { item_id, .. }
        | NavigateDown { item_id, .. }
        | Indent { item_id, .. }
        | Outdent { item_id, .. }
        | MoveUp { item_id, .. }
        | MoveDown { item_id, .. }
        | TaskCycle { item_id, .. }
        | CollapseToggle { item_id, .. }
        | SetCollapsed { item_id, .. }
        | ZoomStep { item_id, .. }
        | ResetZoom { item_id, .. }
        | PasteText { item_id, .. }
        | PasteImage { item_id, .. }
        | DragBeyondBounds { item_id, .. }
        | ItemMouseEnter { item_id, .. }
        | WikiQuery { item_id, .. }
        | OpenLinkAt { item_id, .. }
        | ShiftSelect { item_id, .. }
        | SelectItem { item_id }
        | DeleteItem { item_id, .. }
        | PasteAsTransclusion { item_id, .. }
        | RemoveTransclusion { item_id, .. }
        | SendToStash { item_id, .. }
        | ScrollToItemRequested { item_id, .. }
        | EditorFocused {
            item_id: Some(item_id),
            ..
        }
        | EditorClosed { item_id, .. } => vec![item_id],
        EditorSwitched { from_id, to_id, .. } => vec![from_id, to_id],
        _ => Vec::new(),
    }
}
