//! The edit that ended as the app lost the focus, as when the user went to another window,
//! comes back when the app gets the focus again, with the cursor where it was (#1829). The
//! shell only tells what happened: an editor lost the focus, the app lost it, the app got it
//! again. The core decides which edit comes back (ADR 057, ADR 104).

use crate::app::{done, Cmd, EditPlace, Model};
use crate::ops::edit::{finish_edit, focus_editor};
use crate::ops::outline_events::edit_requested;
use crux_core::Command;

/// What the core knows of the focus of the app.
#[derive(Debug, Default)]
pub struct AppFocus {
    /// The app lost the focus and has not got it again.
    away: bool,
    /// The edit that ended as the app lost the focus, until the app gets the focus again.
    left: Option<LeftEdit>,
}

/// An edit that ended as the app lost the focus, and what was so then.
#[derive(Debug)]
struct LeftEdit {
    item_id: String,
    /// In characters of the Markdown (ADR 043).
    cursor: usize,
    /// The page the outline showed.
    page_id: Option<String>,
    /// The number of the last focus request: a request made since means that another edit
    /// began, or the core moved the edit.
    focus_seq: u64,
}

/// The editor of an item lost the focus, with the cursor `cursor` characters into it. The edit
/// ends as on `EditFinished`. When the app lost the focus too, the edit is kept to come back;
/// a blur inside the app forgets an edit kept before. The browser tells the blur of the editor
/// and that of the app in either order: `app_focused` is false when the app had already lost
/// the focus as the editor did.
pub fn editor_blurred(model: &mut Model, item_id: &str, cursor: usize, app_focused: bool) -> Cmd {
    let finished = finish_edit(model, item_id);
    model.app_focus.left = (model.app_focus.away || !app_focused).then(|| LeftEdit {
        item_id: item_id.to_string(),
        cursor,
        page_id: model.shown_page_id(),
        focus_seq: model.state.focus_seq(),
    });
    finished
}

/// The app lost the focus.
pub fn lost(model: &mut Model) -> Cmd {
    model.app_focus.away = true;
    done()
}

/// The app got the focus again: the edit that ended as it lost the focus comes back, once, while
/// its item is still on the page shown then and no other edit began since. The cursor goes
/// where it was, or to the end of a body that got shorter.
pub fn got(model: &mut Model) -> Cmd {
    model.app_focus.away = false;
    let Some(left) = model.app_focus.left.take() else {
        return done();
    };
    if model.shown_page_id() != left.page_id || model.state.focus_seq() != left.focus_seq {
        return done();
    }
    let Some(item) = model.current_item(&left.item_id) else {
        return done();
    };
    let cursor = left.cursor.min(item.body.chars().count());
    let edit = edit_requested(model, &left.item_id, EditPlace::Markdown(cursor));
    let focus = focus_editor(model, Some(left.item_id));
    Command::all([edit, focus])
}
