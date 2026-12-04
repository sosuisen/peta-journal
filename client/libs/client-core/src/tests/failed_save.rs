//! The save of the item that an edit leaves fails, or an undo runs while it is on its way: what
//! was typed must not be lost, and the server must hold what the item shows. The tests are
//! ignored until their issues are fixed.

use crate::app::{EditPlace, Event};
use crate::effects::ApiOp;
use crate::harness::{item, typed, update_calls, Harness};
use crate::model::BatchOpInput;

/// Two items, with "a" edited and typed into, as a click on it and a key would leave them.
fn typed_into_a() -> Harness {
    let mut h = Harness::with_items(vec![item("a", 1, "hello world"), item("b", 1, "body of b")]);
    click(&mut h, "a");
    typed(&mut h, "a", "hello world!");
    h
}

fn click(h: &mut Harness, item_id: &str) {
    h.send(Event::EditRequested {
        item_id: item_id.into(),
        place: EditPlace::Unplaced,
    });
}

/// True when the text typed into "a" was sent again after the failed save, or the user was told
/// that it was not saved: either way it is not lost without a word. The failed save is the first
/// send.
fn typed_text_is_kept_or_told(h: &Harness) -> bool {
    let sends = update_calls(&h.api)
        .into_iter()
        .filter(|(id, body)| id == "a" && body.as_deref() == Some("hello world!"))
        .count();
    sends > 1 || !h.notices.is_empty() || !h.alerts().is_empty()
}

// 打った項目aから下の矢印で出たときの保存が失敗すると、打った文は、もう一度保存されるか、利用者に知らされる。
#[test]
fn the_text_of_an_item_left_with_an_arrow_is_not_lost_when_its_save_fails() {
    let mut h = typed_into_a();
    h.api.fail_next("UpdateItem", "offline");
    h.send(Event::NavigateDown {
        item_id: "a".into(),
        cursor: 3,
    });
    h.fire_timers();
    assert!(typed_text_is_kept_or_told(&h));
}

// 打った項目aからbをクリックしたときの保存が失敗すると、打った文は、もう一度保存されるか、利用者に知らされる。
#[test]
fn the_text_of_an_item_left_with_a_click_is_not_lost_when_its_save_fails() {
    let mut h = typed_into_a();
    h.api.fail_next("UpdateItem", "offline");
    click(&mut h, "b");
    h.fire_timers();
    assert!(typed_text_is_kept_or_told(&h));
}

// 打った項目aの入力欄が外れたときの保存が失敗すると、打った文は、もう一度保存されるか、利用者に知らされる。
#[test]
fn the_text_of_an_item_whose_field_is_left_is_not_lost_when_its_save_fails() {
    let mut h = typed_into_a();
    h.api.fail_next("UpdateItem", "offline");
    h.send(Event::EditFinished {
        item_id: "a".into(),
    });
    h.fire_timers();
    assert!(typed_text_is_kept_or_told(&h));
}

// 打った項目aの自動保存が失敗すると、打った文は、もう一度保存されるか、利用者に知らされる。編集の終わりを待たない。
#[test]
fn the_text_of_an_item_is_not_left_unsaved_when_its_auto_save_fails() {
    let mut h = typed_into_a();
    h.api.fail_next("UpdateItem", "offline");
    h.fire_timers();
    h.fire_timers();
    assert!(typed_text_is_kept_or_told(&h));
}

// Enterの分割が失敗し、かけ直した自動保存も失敗すると、打った文は、さらにもう一度保存されるか、利用者に知らされる。
#[test]
fn the_text_typed_before_an_enter_is_not_lost_when_the_split_and_then_its_auto_save_fail() {
    let mut h = typed_into_a();
    h.api.fail_next("ApplyBatch", "offline");
    h.api.fail_next("UpdateItem", "offline");
    let now = h.now_ms;
    h.send(Event::EnterPressed {
        item_id: "a".into(),
        cursor: 5,
        now_ms: now,
    });
    h.fire_timers();
    h.fire_timers();
    assert!(typed_text_is_kept_or_told(&h));
}

/// The last body of "a" that the server took, by an update or in a batch.
fn body_the_server_holds(h: &Harness) -> Option<String> {
    h.api.calls.iter().fold(None, |held, op| match op {
        ApiOp::UpdateItem { item_id, body, .. } if item_id == "a" => body.clone().or(held),
        ApiOp::ApplyBatch { ops } => ops.iter().fold(held, |held, op| match op {
            BatchOpInput::Update { id, body, .. } if id == "a" => body.clone().or(held),
            _ => held,
        }),
        _ => held,
    })
}

// 打った項目aからbをクリックし、aの保存がサーバーに届く前に取り消すと、サーバーはaが見せている本文を持つ。
#[test]
#[ignore = "#1697: the save on its way reaches the server after the undo and overwrites it"]
fn an_undo_while_the_save_of_the_item_left_is_on_its_way_leaves_the_server_with_the_shown_body() {
    let mut h = typed_into_a();
    h.hold("UpdateItem");
    click(&mut h, "b");
    h.send(Event::Undo);
    h.release_held();
    h.fire_timers();
    let shown = h.model.state.get_item_by_id("a").map(|i| i.body.clone());
    assert_eq!(shown.as_deref(), Some("hello world"));
    assert_eq!(body_the_server_holds(&h), shown);
}
