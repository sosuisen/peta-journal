//! A body of two top-level blocks or more is split into items when its edit ends (ADR 098).

use crate::app::Event;
use crate::harness::{batch_calls, item, typed, Harness};
use crate::model::{BatchOpInput, ItemPosition};

/// The update of the body of an item, as the split sends it for the first block.
fn update(id: &str, body: &str) -> BatchOpInput {
    BatchOpInput::Update {
        id: id.into(),
        body: Some(body.into()),
        level: None,
        collapsed: None,
        task: None,
        properties: Default::default(),
        dropped_properties: Vec::new(),
    }
}

/// The insert of a new item that a later block of a body becomes.
fn insert(name: &str, after: &str, level: i32, body: &str) -> BatchOpInput {
    BatchOpInput::Insert {
        name: Some(name.into()),
        page_id: "page1".into(),
        position: ItemPosition::after(after),
        level,
        body: body.into(),
        transclude_item_id: None,
        properties: Default::default(),
    }
}

fn finish(h: &mut Harness, item_id: &str) {
    h.send(Event::EditFinished {
        item_id: item_id.into(),
    });
}

// 編集を終えると、2つのブロックの本文は1つのbatchで送られる。1つ目のブロックは元の項目に残り、2つ目は元の項目のすぐ下の同じレベルの新しい項目になる。答えのidで手元に並び、エディタは閉じる。
#[test]
fn the_end_of_an_edit_splits_a_body_of_two_blocks_into_two_items_in_one_batch() {
    let mut h = Harness::with_items(vec![item("a", 1, ""), item("b", 1, "b")]);
    typed(&mut h, "a", "para\n- item");
    finish(&mut h, "a");
    assert_eq!(
        batch_calls(&h.api),
        [vec![
            update("a", "para"),
            insert("$block2", "a", 1, "- item")
        ]]
    );
    assert_eq!(h.api.calls.len(), 1, "one request does it all");
    assert_eq!(h.outline(), ["a:1=para", "inserted1:1=- item", "b:1=b"]);
    assert!(!h.model.state.is_editing("a"));
}
