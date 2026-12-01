//! A body of two top-level blocks or more is split into items when its edit ends (ADR 098).

use crate::app::Event;
use crate::harness::{batch_calls, item, typed, Harness};
use crate::model::{BatchOpInput, ItemPosition};
use crate::testing::item_with;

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

// 子があり開いている項目では、新しい項目は元の項目のすぐ下に、子の先頭として1つ深いレベルで順に入る。元の項目の子を奪わない。
#[test]
fn the_new_items_of_an_open_parent_go_first_among_its_children() {
    let mut h = Harness::with_items(vec![item("a", 1, ""), item("c", 2, "child")]);
    typed(&mut h, "a", "# H\npara\n- item");
    finish(&mut h, "a");
    assert_eq!(
        batch_calls(&h.api),
        [vec![
            update("a", "# H"),
            insert("$block2", "a", 2, "para"),
            insert("$block3", "$block2", 2, "- item"),
        ]]
    );
    assert_eq!(
        h.outline(),
        [
            "a:1=# H",
            "inserted1:2=para",
            "inserted2:2=- item",
            "c:2=child"
        ]
    );
}

// 子があり畳んでいる項目では、新しい項目は最後の子孫の下に、元の項目と同じレベルで入る。子の先頭では、隠れて見えなくなるためである。
#[test]
fn the_new_item_of_a_collapsed_parent_goes_after_its_last_descendant() {
    let mut h = Harness::with_items(vec![
        item_with("a", 1, |i| i.collapsed = true),
        item("c", 2, "child"),
        item("g", 3, "grandchild"),
        item("b", 1, "b"),
    ]);
    typed(&mut h, "a", "para\n- item");
    finish(&mut h, "a");
    assert_eq!(
        batch_calls(&h.api),
        [vec![
            update("a", "para"),
            insert("$block2", "g", 1, "- item")
        ]]
    );
    assert_eq!(
        h.outline(),
        [
            "a:1=para",
            "c:2=child",
            "g:3=grandchild",
            "inserted1:1=- item",
            "b:1=b"
        ]
    );
}
