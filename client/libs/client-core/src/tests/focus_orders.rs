//! Every order to focus an editor that the core gives (`UiOp::FocusEditor`) comes with a number
//! of its own in the view model (`focus_order`). A shell counts the orders it got against that
//! number, and carries out an order only when the count reaches it (ADR 087): an order without
//! a number would put the count one ahead for good.

use crate::app::{EditPlace, Event};
use crate::harness::{item, Harness};
use crate::model::DeferredKey;
use crate::ops::file_reload::AskedAt;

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

/// Items `a`, `b` and `c`, with `a` edited. The field of an order takes the keyboard only at
/// `take_focus`, so that keys are held meanwhile.
fn harness() -> Harness {
    let mut h = Harness::with_items(vec![
        item("a", 1, "hello world"),
        item("b", 1, "body of b"),
        item("c", 1, "body of c"),
    ]);
    h.send(Event::EditRequested {
        item_id: "a".into(),
        place: EditPlace::Unplaced,
    });
    h.focus_takes_time = true;
    h
}

fn enter(h: &mut Harness, item_id: &str) {
    let now_ms = h.now_ms;
    h.send(Event::EnterPressed {
        item_id: item_id.into(),
        cursor: 5,
        now_ms,
    });
}

/// The number of the last order in the view model, and how many orders were given.
fn numbers_and_orders(h: &Harness) -> (u64, u64) {
    let number = h.model.state.focus_order().map_or(0, |o| o.number);
    (number, h.focused_editor_requests().len() as u64)
}

/// Runs `act`, with a key typed after it, and the fields taking the keyboard: the number in the
/// view advanced once for each order the core gave. Returns how many orders it gave.
fn each_order_has_a_number(name: &str, h: &mut Harness, act: impl FnOnce(&mut Harness)) -> u64 {
    let (number, orders) = numbers_and_orders(h);
    act(h);
    h.send(Event::KeyHeld(key("x")));
    h.take_focus();
    h.take_focus();
    let (number_after, orders_after) = numbers_and_orders(h);
    assert_eq!(
        number_after - number,
        orders_after - orders,
        "{name}: the number in the view and the orders given"
    );
    orders_after - orders
}

// 分割、結合、移動、取り消し、やり直し、クリック、読み直しのどれでも、コアが入力欄にフォーカスする注文を出すたびに、viewの注文の番号が1つ進む。
#[test]
fn every_order_to_focus_an_editor_comes_with_a_number_of_its_own_in_the_view() {
    let mut h = harness();
    let given = each_order_has_a_number("split", &mut h, |h| enter(h, "a"));
    assert!(given > 0, "split gave an order");

    let mut h = harness();
    h.send(Event::EditRequested {
        item_id: "b".into(),
        place: EditPlace::Markdown(0),
    });
    let given = each_order_has_a_number("merge", &mut h, |h| {
        h.send(Event::BackspaceAtStart {
            item_id: "b".into(),
        })
    });
    assert!(given > 0, "merge gave an order");

    let mut h = harness();
    let given = each_order_has_a_number("move", &mut h, |h| {
        h.send(Event::MoveDown {
            item_id: "a".into(),
        })
    });
    assert!(given > 0, "move gave an order");

    let mut h = harness();
    enter(&mut h, "a");
    h.take_focus();
    let given = each_order_has_a_number("undo", &mut h, |h| h.send(Event::Undo));
    assert!(given > 0, "undo gave an order");
    let given = each_order_has_a_number("redo", &mut h, |h| h.send(Event::Redo));
    assert!(given > 0, "redo gave an order");

    let mut h = harness();
    let given = each_order_has_a_number("click", &mut h, |h| {
        h.send(Event::EditRequested {
            item_id: "c".into(),
            place: EditPlace::Unplaced,
        })
    });
    assert_eq!(given, 0, "a click gives no order");
}

// 移動のあとの読み直しの答えより先に、ここでの変更（Enter）が来ると、編集はその変更が置いた所に残る。そのとき預かっていたキーを渡す注文にも、viewの番号が付く。
#[test]
fn the_order_that_hands_the_keys_over_after_an_overtaken_reading_has_a_number() {
    let mut h = harness();
    let asked_before_the_split = AskedAt::now(&h.model);
    enter(&mut h, "a");
    h.send(Event::KeyHeld(key("x")));
    let (number, orders) = numbers_and_orders(&h);

    h.send(Event::MovePageReloaded {
        item_id: "a".into(),
        asked_at: asked_before_the_split,
    });

    let (number_after, orders_after) = numbers_and_orders(&h);
    assert_eq!(orders_after - orders, 1, "the keys go with an order");
    assert_eq!(number_after - number, 1);
}
