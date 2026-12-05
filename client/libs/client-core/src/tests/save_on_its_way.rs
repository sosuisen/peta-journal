//! Spike of #1697: what the server holds and what the item shows when an operation runs while
//! the save of the text typed before it is on its way. Each order runs twice: with the requests
//! one at a time in the order the core made them, as every shell sends them
//! (`policy::InOrder`), and with a later request overtaking the held save, which no shell
//! does.

use crate::app::{EditPlace, Event};
use crate::effects::ApiOp;
use crate::harness::{item, typed, Harness};
use crate::model::BatchOpInput;

#[derive(Clone, Copy)]
enum Order {
    AsTheShellsSend,
    Overtaking,
}

fn begin(order: Order) -> Harness {
    let mut h = Harness::with_items(vec![item("a", 1, "hello world"), item("b", 1, "body of b")]);
    click(&mut h, "a");
    typed(&mut h, "a", "hello world!");
    match order {
        Order::AsTheShellsSend => h.hold_in_order("UpdateItem"),
        Order::Overtaking => h.hold("UpdateItem"),
    }
    h
}

fn click(h: &mut Harness, item_id: &str) {
    h.send(Event::EditRequested {
        item_id: item_id.into(),
        place: EditPlace::Unplaced,
    });
}

/// The last body of `id` that the server took.
fn held_by_the_server(h: &Harness, id: &str) -> Option<String> {
    h.api.calls.iter().fold(None, |held, op| match op {
        ApiOp::UpdateItem { item_id, body, .. } if item_id == id => body.clone().or(held),
        ApiOp::MoveItems { item_ids, body, .. } if item_ids.first().is_some_and(|i| i == id) => {
            body.clone().or(held)
        }
        ApiOp::ApplyBatch { ops } => ops.iter().fold(held, |held, op| match op {
            BatchOpInput::Update { id: i, body, .. } if i == id => body.clone().or(held),
            _ => held,
        }),
        _ => held,
    })
}

fn shown(h: &Harness, id: &str) -> Option<String> {
    h.model.state.get_item_by_id(id).map(|i| i.body.clone())
}

fn end(h: &mut Harness) -> (Option<String>, Option<String>) {
    h.release_held();
    h.fire_timers();
    h.fire_timers();
    (shown(h, "a"), held_by_the_server(h, "a"))
}

/// "a" is left with a click while its save is held.
fn left(order: Order) -> Harness {
    let mut h = begin(order);
    click(&mut h, "b");
    h
}

/// The auto-save of "a" is held, and more is typed into "a" after it left.
fn typed_on(order: Order) -> Harness {
    let mut h = begin(order);
    h.fire_timers();
    h.now_ms += 1_000;
    typed(&mut h, "a", "hello world!?");
    h
}

fn undo(order: Order) -> (Option<String>, Option<String>) {
    let mut h = left(order);
    h.send(Event::Undo);
    end(&mut h)
}

fn undo_of_typing_whose_auto_save_is_on_its_way(order: Order) -> (Option<String>, Option<String>) {
    let mut h = begin(order);
    h.fire_timers();
    h.send(Event::Undo);
    end(&mut h)
}

fn two_undos(order: Order) -> (Option<String>, Option<String>) {
    let mut h = typed_on(order);
    h.send(Event::Undo);
    h.send(Event::Undo);
    end(&mut h)
}

fn undo_and_redo(order: Order) -> (Option<String>, Option<String>) {
    let mut h = typed_on(order);
    h.send(Event::Undo);
    h.send(Event::Redo);
    end(&mut h)
}

fn enter(order: Order) -> (Option<String>, Option<String>) {
    let mut h = typed_on(order);
    let now = h.now_ms;
    h.send(Event::EnterPressed {
        item_id: "a".into(),
        cursor: 5,
        now_ms: now,
    });
    end(&mut h)
}

fn move_down(order: Order) -> (Option<String>, Option<String>) {
    let mut h = typed_on(order);
    h.send(Event::MoveDown {
        item_id: "a".into(),
    });
    end(&mut h)
}

fn merge_into_the_item_above(order: Order) -> (Option<String>, Option<String>) {
    let mut h = Harness::with_items(vec![item("z", 1, "above"), item("a", 1, "hello world")]);
    click(&mut h, "a");
    typed(&mut h, "a", "hello world!");
    match order {
        Order::AsTheShellsSend => h.hold_in_order("UpdateItem"),
        Order::Overtaking => h.hold("UpdateItem"),
    }
    h.fire_timers();
    h.now_ms += 1_000;
    typed(&mut h, "a", "hello world!?");
    h.send(Event::BackspaceAtStart {
        item_id: "a".into(),
    });
    h.release_held();
    h.fire_timers();
    (shown(&h, "z"), held_by_the_server(&h, "z"))
}

fn paste(order: Order) -> (Option<String>, Option<String>) {
    let mut h = typed_on(order);
    h.send(Event::PasteText {
        item_id: "a".into(),
        text: "pasted".into(),
        html: String::new(),
        cursor: 0,
        raw: true,
    });
    end(&mut h)
}

type Run = fn(Order) -> (Option<String>, Option<String>);

/// Every order, with the body the item shows at its end.
const ORDERS: [(&str, Run, &str); 8] = [
    ("undo after a click", undo, "hello world"),
    (
        "undo of typing",
        undo_of_typing_whose_auto_save_is_on_its_way,
        "hello world",
    ),
    ("two undos", two_undos, "hello world"),
    ("undo and redo", undo_and_redo, "hello world!?"),
    ("enter", enter, "hello"),
    ("move down", move_down, "hello world!?"),
    ("merge", merge_into_the_item_above, "abovehello world!?"),
    ("paste", paste, "pastedhello world!?"),
];

// 保存がサーバーに届く前に、取り消し、やり直し、Enter、移動、結合、貼り付けをしても、要求がコアの作った順に1つずつ届けば、サーバーは項目が見せている本文を持つ。
#[test]
fn the_server_holds_the_shown_body_when_the_requests_go_in_the_order_the_core_made_them() {
    for (name, run, body) in ORDERS {
        let (shown, server) = run(Order::AsTheShellsSend);
        assert_eq!(shown.as_deref(), Some(body), "{name}");
        assert_eq!(server, shown, "{name}");
    }
}

// あとの要求が、待っている保存を追い越すと、結合のほかは、サーバーが古い本文を持つ。だからシェルは要求を順に送る（policy::InOrder）。
#[test]
fn the_server_holds_older_text_when_a_later_request_overtakes_the_held_save() {
    for (name, run, body) in ORDERS {
        let (shown, server) = run(Order::Overtaking);
        assert_eq!(shown.as_deref(), Some(body), "{name}");
        match name {
            // The late save names an item that the merge deleted
            "merge" => assert_eq!(server, shown, "{name}"),
            _ => assert_eq!(server.as_deref(), Some("hello world!"), "{name}"),
        }
    }
}
