//! Spike of #1696, options a and b: a save of typed text that failed is tried again after a
//! wait that grows, and the user is told once that the text is not saved yet, and once that
//! it is saved after all.

use crate::app::{EditPlace, Event};
use crate::effects::{NoticeOp, TimerOp};
use crate::harness::{item, typed, update_calls, Harness};
use crate::ops::edit::RETRY_MAX_MS;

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

fn arrow_down_from_a(h: &mut Harness) {
    h.send(Event::NavigateDown {
        item_id: "a".into(),
        cursor: 3,
    });
}

/// The bodies of "a" that were sent to the server, in their order.
fn bodies_sent_for_a(h: &Harness) -> Vec<String> {
    update_calls(&h.api)
        .into_iter()
        .filter(|(id, _)| id == "a")
        .filter_map(|(_, body)| body)
        .collect()
}

/// The waits of the timers that run now, in milliseconds.
fn waits(h: &Harness) -> Vec<u32> {
    h.timers
        .iter()
        .filter_map(|t| match t.operation {
            TimerOp::Start { ms, .. } => Some(ms),
            _ => None,
        })
        .collect()
}

fn not_saved() -> NoticeOp {
    NoticeOp::NotSaved {
        item_id: "a".into(),
    }
}

fn saved_after_all() -> NoticeOp {
    NoticeOp::SavedAfterAll {
        item_id: "a".into(),
    }
}

// サーバーがしばらく止まって戻ると、打った文は、戻ったあとの試みで保存される。利用者は、最初の失敗で1回、保存できたときに1回、知らされる。
#[test]
fn the_typed_text_is_saved_once_the_server_is_back_and_the_user_is_told_twice() {
    let mut h = typed_into_a();
    for _ in 0..3 {
        h.api.fail_next("UpdateItem", "offline");
    }
    arrow_down_from_a(&mut h);

    for _ in 0..3 {
        h.fire_timers();
    }

    assert_eq!(bodies_sent_for_a(&h), ["hello world!"; 4]);
    assert_eq!(h.notices, [not_saved(), saved_after_all()]);
    assert!(waits(&h).is_empty());
    assert!(h.model.edits.failed_saves.is_empty());
    assert!(!h.model.edits.dirty_item_ids.contains("a"));
}

// サーバーが止まったままなら、待ちは倍々に伸びて30秒で止まる。待っているタイマーはいつも1つで、利用者に知らせるのは最初の1回だけ。
#[test]
fn while_the_server_stays_down_the_wait_doubles_up_to_thirty_seconds_and_one_timer_runs() {
    let mut h = typed_into_a();
    for _ in 0..10 {
        h.api.fail_next("UpdateItem", "offline");
    }
    arrow_down_from_a(&mut h);

    let mut seen = Vec::new();
    for _ in 0..9 {
        seen.push(waits(&h));
        h.fire_timers();
    }

    let expected: Vec<Vec<u32>> = [300, 600, 1_200, 2_400, 4_800, 9_600, 19_200, 30_000, 30_000]
        .map(|ms| vec![ms])
        .to_vec();
    assert_eq!(seen, expected);
    assert_eq!(RETRY_MAX_MS, 30_000);
    assert_eq!(h.notices, [not_saved()]);
    assert!(h.model.edits.dirty_item_ids.contains("a"));
}

// クリックで出たときの失敗も、入力欄が外れたときの失敗も、同じく試し直す。
#[test]
fn a_failed_save_on_a_click_and_on_a_blur_is_tried_again_too() {
    for leave in [
        Event::EditRequested {
            item_id: "b".into(),
            place: EditPlace::Unplaced,
        },
        Event::EditFinished {
            item_id: "a".into(),
        },
    ] {
        let mut h = typed_into_a();
        h.api.fail_next("UpdateItem", "offline");
        h.send(leave);

        h.fire_timers();

        assert_eq!(bodies_sent_for_a(&h), ["hello world!"; 2]);
        assert_eq!(h.notices, [not_saved(), saved_after_all()]);
    }
}

// 待っている間に同じ項目にまた打つと、古い文の試し直しはやめ、新しい文を1回だけ保存する。
#[test]
fn text_typed_again_while_a_new_try_waits_is_saved_once_and_the_old_text_is_not_sent_again() {
    let mut h = typed_into_a();
    h.api.fail_next("UpdateItem", "offline");
    arrow_down_from_a(&mut h);
    click(&mut h, "a");
    typed(&mut h, "a", "hello world!!");

    assert_eq!(waits(&h), [300]);
    h.fire_timers();

    assert_eq!(bodies_sent_for_a(&h), ["hello world!", "hello world!!"]);
    assert_eq!(h.notices, [not_saved(), saved_after_all()]);
}

// 待っている間に項目の本文が変わると（取り消し、ページの読み直し）、試し直しは、今見えている本文を送る。古い文で上書きしない。
#[test]
fn a_new_try_sends_the_body_the_item_shows_by_then() {
    let mut h = typed_into_a();
    h.api.fail_next("UpdateItem", "offline");
    arrow_down_from_a(&mut h);
    h.model.state.set_body("a", "hello");

    h.fire_timers();

    assert_eq!(bodies_sent_for_a(&h), ["hello world!", "hello"]);
}

// 自動保存の失敗も、同じく試し直す。mainでは、記録するだけで、編集が終わるまで保存されない。
#[test]
fn a_failed_auto_save_is_tried_again() {
    let mut h = typed_into_a();
    h.api.fail_next("UpdateItem", "offline");

    h.fire_timers();
    h.fire_timers();

    assert_eq!(bodies_sent_for_a(&h), ["hello world!"; 2]);
    assert_eq!(h.notices, [not_saved(), saved_after_all()]);
    // The editor is still open: the end of the edit saves the item as ever
    assert!(h.model.edits.dirty_item_ids.contains("a"));
}

// 限界：サーバーが断った保存（400）も、届かなかった保存と同じく試し直す。`ApiError`は文だけを持ち、断られたのか届かなかったのかを言わないからである。
#[test]
fn a_refused_save_is_tried_again_like_one_that_did_not_arrive() {
    let mut h = typed_into_a();
    for _ in 0..3 {
        h.api
            .fail_next("UpdateItem", "The body has two blocks or more");
    }
    arrow_down_from_a(&mut h);

    h.fire_timers();
    h.fire_timers();

    assert_eq!(bodies_sent_for_a(&h).len(), 3);
    assert_eq!(waits(&h), [1_200]);
}
