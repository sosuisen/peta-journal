//! The text of an editor that is no item, as the dialog of a text of an atlas: the core keeps it
//! as a draft and rewrites it as it does the body of an item, and saves nothing of it.

use crate::app::Event;
use crate::harness::Harness;

/// The name the dialog goes by, which no item has.
const DIALOG: &str = "atlas-dialog";

fn typed(h: &mut Harness, body: &str, cursor: usize) {
    let now_ms = h.now_ms;
    h.send(Event::Typed {
        item_id: DIALOG.into(),
        body: body.into(),
        cursor,
        now_ms,
    });
}

/// What the core asks the editor to take: whose editor, the text, and the cursor in it.
fn asked(h: &Harness) -> Option<(String, Option<String>, Option<usize>)> {
    let request = h.view().outline.focus_request?;
    Some((request.item_id, request.text, request.cursor))
}

// 項目でない編集欄に打った開き括弧は、coreが閉じる。coreは、閉じた文と、打った所のカーソルを、その編集欄に求める。何も保存しない。
#[test]
fn an_opening_typed_into_an_editor_that_is_no_item_is_closed_and_the_editor_is_asked_to_take_it() {
    let mut h = Harness::with_items(vec![]);
    typed(&mut h, "see [[", 6);

    assert_eq!(
        asked(&h),
        Some((DIALOG.into(), Some("see [[]]".into()), Some(6)))
    );
    assert!(h.api.calls.is_empty());
    assert!(h.pending_timer_ids().is_empty());
}
