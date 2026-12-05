//! An arrow that leaves an item the user typed in, and the keys typed right after it (#1670).
//! The core saves the item that is left, and the save takes time.

use crate::app::Event;
use crate::harness::{item, typed, update_calls, Harness};

/// Items `a`, `b` and `c`, `a` edited with the cursor at its end, as a click on `a` leaves it
/// (`edit_requested`). With `typed_in`, the user typed into `a`, so the arrow saves it; the
/// save waits until `release_held`.
fn harness(typed_in: bool) -> Harness {
    let mut h = Harness::with_items(vec![
        item("a", 1, "hello world"),
        item("b", 1, "body of b"),
        item("c", 1, "body of c"),
    ]);
    h.model.state.add_editing_item("a");
    h.model.state.set_focused_item("a", Some(11));
    if typed_in {
        typed(&mut h, "a", "hello world!");
        h.hold("UpdateItem");
    }
    h
}

/// The user presses the down arrow on the last line of the item the view edits, as every
/// shell sends it: to the item of its field.
fn arrow_down(h: &mut Harness) {
    let item_id = edited(h);
    h.send(Event::NavigateDown { item_id, cursor: 3 });
}

/// The item whose field the view asks the shell to edit: the one the next letter goes into.
fn edited(h: &Harness) -> String {
    let request = h
        .view()
        .outline
        .focus_request
        .expect("the view edits an item");
    request.item_id
}

/// The user types `x` at the start of the field the view edits, as the shell tells it.
fn types_x(h: &mut Harness) {
    let item_id = edited(h);
    let body = h
        .model
        .state
        .get_item_by_id(&item_id)
        .map(|item| item.body.clone())
        .unwrap();
    typed(h, &item_id, &format!("x{body}"));
}

// 打っていない項目から下の矢印で出ると、描き直しは下の項目を編集させ、すぐに打った文字は下の項目に入る。
#[test]
fn a_letter_typed_right_after_an_arrow_from_an_untyped_item_goes_to_the_item_below() {
    let mut h = harness(false);

    arrow_down(&mut h);
    types_x(&mut h);

    assert_eq!(edited(&h), "b");
    assert!(h.model.state.is_editing("b"));
    assert!(!h.model.state.is_editing("a"));
    assert_eq!(update_calls(&h.api), []);
}

// 打った項目から下の矢印で出ると、保存を待つ間も、描き直しは下の項目を編集させる。すぐに打った文字は下の項目に入る。
#[test]
fn a_letter_typed_right_after_an_arrow_from_a_typed_item_goes_to_the_item_below() {
    let mut h = harness(true);

    arrow_down(&mut h);
    types_x(&mut h);

    assert_eq!(edited(&h), "b");
    assert!(h.model.state.is_editing("b"));
    assert!(!h.model.state.is_editing("a"));
}

// 打った項目から下の矢印で出ると、その項目に打った本文が保存される。あとで打った文字は混ざらない。
#[test]
fn the_text_typed_into_the_item_left_with_an_arrow_is_saved() {
    let mut h = harness(true);
    arrow_down(&mut h);
    types_x(&mut h);

    h.release_held();
    h.fire_timers();

    let saves_of_a: Vec<_> = update_calls(&h.api)
        .into_iter()
        .filter(|(id, _)| id == "a")
        .collect();
    assert_eq!(saves_of_a, [("a".into(), Some("hello world!".into()))]);
}

// 打った項目から下の矢印をすばやく2回押すと、保存を待つ間も、編集は2つ下の項目へ移る。
#[test]
fn two_quick_arrows_from_a_typed_item_move_the_edit_two_items_down() {
    let mut h = harness(true);

    arrow_down(&mut h);
    arrow_down(&mut h);
    h.release_held();

    assert_eq!(edited(&h), "c");
    assert!(h.model.state.is_editing("c"));
    assert!(!h.model.state.is_editing("b"));
    assert!(!h.model.state.is_editing("a"));
}

// 打った項目から矢印で出て、その保存を待つ間に、下の項目の入力欄が外れると、下の項目の編集は終わる。
#[test]
fn the_edit_of_the_item_below_ends_when_its_field_is_left_while_the_item_above_is_saved() {
    let mut h = harness(true);
    arrow_down(&mut h);

    h.send(Event::EditFinished {
        item_id: "b".into(),
    });

    assert!(!h.model.state.is_editing("b"));
}
