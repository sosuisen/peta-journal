//! The save that ends the edit of an item answers late: the editor of the item closes then,
//! unless an edit of the item began again while the save was on its way.

use crate::app::{EditPlace, Event};
use crate::harness::{item, typed, Harness};

/// Two items, with "a" edited and typed into, as a click on it and a key would leave them.
fn typed_into_a() -> Harness {
    let mut h = Harness::with_items(vec![item("a", 1, "hello"), item("b", 1, "body of b")]);
    click(&mut h, "a");
    typed(&mut h, "a", "hello!");
    h
}

fn click(h: &mut Harness, item_id: &str) {
    h.send(Event::EditRequested {
        item_id: item_id.into(),
        place: EditPlace::Unplaced,
    });
}

/// The item whose editor the view asks the shell to focus.
fn asked_to_edit(h: &Harness) -> Option<String> {
    h.view().outline.focus_request.map(|r| r.item_id)
}

// 打った項目aからbをクリックし、aの保存が返る前にaをクリックし直すと、保存が返ったあともaは編集中のままである。遅れて届く保存の答えは、そのあとに始まった編集を終えない。
#[test]
fn an_item_clicked_again_before_its_save_returns_stays_edited() {
    let mut h = typed_into_a();
    h.hold("UpdateItem");
    click(&mut h, "b");
    click(&mut h, "a");
    h.release_held();
    assert_eq!(asked_to_edit(&h).as_deref(), Some("a"));
    assert!(h.model.state.is_editing("a"));
    assert!(!h.model.state.is_editing("b"));
}
