//! A key typed right after an arrow leaves an item the user typed in. The core saves the item
//! before the edit moves, and the save takes time (ADR 087, ADR 104 decision 3).

use crate::app::Event;
use crate::effects::UiOp;
use crate::harness::{item, typed, Harness};
use crate::model::DeferredKey;

fn key(k: &str) -> DeferredKey {
    DeferredKey {
        key: k.into(),
        code: format!("Key{}", k.to_uppercase()),
        shift_key: false,
        ctrl_key: false,
        alt_key: false,
        meta_key: false,
    }
}

/// Items `a` and `b`, `a` edited with the cursor at its end. With `typed_in`, the user typed into `a`, so the arrow saves
/// it first; the save waits until `release_held`. The field of an order to focus an editor
/// takes the keyboard only at `take_focus`.
fn harness(typed_in: bool) -> Harness {
    let mut h = Harness::with_items(vec![item("a", 1, "hello world"), item("b", 1, "body of b")]);
    // As a click on `a` does (`edit_requested`)
    h.model.state.add_editing_item("a");
    h.model.state.set_focused_item("a", Some(11));
    h.focus_takes_time = true;
    if typed_in {
        typed(&mut h, "a", "hello world!");
        h.hold("UpdateItem");
    }
    h
}

/// The user presses the down arrow at the end of `a`, as a shell that numbers its presses
/// tells it: the event of the key, then the number (`press_numbered`).
fn arrow_down(h: &mut Harness) {
    h.send(Event::NavigateDown {
        item_id: "a".into(),
        cursor: 12,
    });
    h.send(Event::Pressed { pressed: 1 });
}

/// The items of the orders to focus an editor with the keys each gives back.
fn replayed(h: &Harness) -> Vec<(Option<String>, Vec<String>)> {
    h.ui.iter()
        .filter_map(|op| match op {
            UiOp::FocusEditor {
                item_id,
                replay_keys,
            } => Some((
                item_id.clone(),
                replay_keys.iter().map(|k| k.key.clone()).collect(),
            )),
            _ => None,
        })
        .collect()
}

/// Whether the view tells a shell that follows ADR 104 decision 3 where the next key goes:
/// to the core, while it holds keys, or to the field of `b`, which the view asks to edit.
/// Neither leaves the key in the field of `a`.
fn the_view_keeps_the_next_key_from_a(h: &Harness) -> bool {
    let outline = h.view().outline;
    let to_b = outline.focus_request.map(|r| r.item_id) == Some("b".into());
    outline.key_relay_holding || to_b
}

// 打っていない項目から下の矢印で出ると、矢印を受けた描き直しが、次のキーを下の項目に向ける。
#[test]
fn the_view_after_an_arrow_from_an_untyped_item_sends_the_next_key_to_the_item_below() {
    let mut h = harness(false);

    arrow_down(&mut h);

    assert_eq!(h.view().outline.pressed, 1);
    assert!(the_view_keeps_the_next_key_from_a(&h));
}

// 打った項目から下の矢印で出ると、保存を待つ間も、矢印を受けた描き直しが、次のキーを元の項目の入力欄に入れさせない。
#[test]
#[ignore = "the hole of #1670: the view takes the arrow before the edit moves"]
fn the_view_after_an_arrow_from_a_typed_item_keeps_the_next_key_from_the_old_item() {
    let mut h = harness(true);

    arrow_down(&mut h);

    assert_eq!(h.view().outline.pressed, 1);
    assert!(the_view_keeps_the_next_key_from_a(&h));
}

// 打っていない項目から下の矢印で出て、描き直しの前に打ったキーは、下の項目に返る。
#[test]
fn a_key_held_after_an_arrow_from_an_untyped_item_goes_back_to_the_item_below() {
    let mut h = harness(false);
    arrow_down(&mut h);

    h.send(Event::KeyHeld(key("x")));
    h.take_focus();

    assert_eq!(
        replayed(&h),
        [(Some("b".to_string()), vec!["x".to_string()])]
    );
}

// 打った項目から下の矢印で出て、保存を待つ間に預けたキーは、保存のあとで下の項目に返る。
#[test]
#[ignore = "the hole of #1670: the key goes back to the item the edit has not left yet"]
fn a_key_held_after_an_arrow_from_a_typed_item_goes_back_to_the_item_below() {
    let mut h = harness(true);
    arrow_down(&mut h);

    h.send(Event::KeyHeld(key("x")));
    h.release_held();
    h.take_focus();

    let to_b: Vec<_> = replayed(&h)
        .into_iter()
        .filter(|(_, keys)| !keys.is_empty())
        .collect();
    assert_eq!(to_b, [(Some("b".to_string()), vec!["x".to_string()])]);
}
