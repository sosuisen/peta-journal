//! The keys pressed while the edit moves to another item are held by the core until the field
//! of that item takes the keyboard (ADR 087).

use crate::app::Event;
use crate::effects::UiOp;
use crate::harness::{item, Harness};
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

/// Items `a` and `b`, `a` edited. The field of an order to focus an editor takes the
/// keyboard only at `take_focus`.
fn harness() -> Harness {
    let mut h = Harness::with_items(vec![item("a", 1, "hello world"), item("b", 1, "body of b")]);
    h.model.state.add_editing_item("a");
    h.focus_takes_time = true;
    h
}

fn enter(h: &mut Harness, item_id: &str, cursor: usize) {
    let now = h.now_ms;
    h.send(Event::EnterPressed {
        item_id: item_id.into(),
        cursor,
        now_ms: now,
    });
}

/// The keys of each order to focus an editor, in order.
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

// エディタにフォーカスする指示を出したあとも、シェルが答えるまで、コアはキーを預かり続ける。
#[test]
fn the_core_holds_keys_until_the_shell_answers_the_order_to_focus_an_editor() {
    let mut h = harness();
    enter(&mut h, "a", 5);
    assert_eq!(replayed(&h), [(Some("inserted1".to_string()), vec![])]);
    assert!(h.view().outline.key_relay_holding);

    h.take_focus();

    assert!(!h.view().outline.key_relay_holding);
    assert_eq!(replayed(&h).len(), 1, "no keys, no second order");
}

// 答えまでに預かったキーは、同じ項目へのもう一度のフォーカスの指示で渡り、その指示の答えで預かるのは終わる。
#[test]
fn keys_held_before_the_answer_come_with_a_second_order_to_focus_the_same_editor() {
    let mut h = harness();
    enter(&mut h, "a", 5);
    h.send(Event::KeyHeld(key("x")));
    h.send(Event::KeyHeld(key("y")));

    h.take_focus();
    h.take_focus();

    assert_eq!(
        replayed(&h),
        [
            (Some("inserted1".to_string()), vec![]),
            (
                Some("inserted1".to_string()),
                vec!["x".to_string(), "y".to_string()]
            ),
        ]
    );
    assert!(!h.view().outline.key_relay_holding);
}

// キーを渡す注文の答えを待つ間も、コアは預かり続ける。その間のキーは、答えのあとの注文で渡る。注文より先に欄がキーボードを取り、キーが注文を追い越すシェルがあるためである。
#[test]
fn keys_held_while_the_order_that_carries_keys_waits_come_with_the_order_after_its_answer() {
    let mut h = harness();
    enter(&mut h, "a", 5);
    h.send(Event::KeyHeld(key("x")));
    h.take_focus();
    assert!(h.view().outline.key_relay_holding);

    h.send(Event::KeyHeld(key("y")));
    h.take_focus();
    assert!(h.view().outline.key_relay_holding);
    h.take_focus();

    assert!(!h.view().outline.key_relay_holding);
    assert_eq!(
        replayed(&h),
        [
            (Some("inserted1".to_string()), vec![]),
            (Some("inserted1".to_string()), vec!["x".to_string()]),
            (Some("inserted1".to_string()), vec!["y".to_string()]),
        ]
    );
}

// 答えを待つ間に次の移動が始まると、前の指示の答えでは預かるのをやめない。キーは、あとの指示の答えのあとで渡る。
#[test]
fn the_answer_to_an_order_that_a_later_move_overtook_does_not_end_the_hold() {
    let mut h = harness();
    enter(&mut h, "a", 5);
    // Joins b to inserted1: the edit moves again before the field of inserted1 took the keyboard
    h.send(Event::BackspaceAtStart {
        item_id: "b".into(),
    });
    h.send(Event::KeyHeld(key("x")));

    h.take_focus_of_the_oldest_order();
    assert!(h.view().outline.key_relay_holding);

    h.take_focus_of_the_oldest_order();
    assert_eq!(
        replayed(&h).last(),
        Some(&(Some("inserted1".to_string()), vec!["x".to_string()]))
    );
    h.take_focus();
    assert!(!h.view().outline.key_relay_holding);
}

// 預かりが終わったあとに預けたキーは、編集中の項目への注文で戻る。シェルは、預かりが終わったことを次の描き直しで知るためである（#1610）。
#[test]
fn a_key_held_after_the_hold_ended_comes_back_with_an_order_to_the_edited_item() {
    let mut h = harness();
    enter(&mut h, "a", 5);
    h.take_focus();

    h.send(Event::KeyHeld(key("x")));

    assert!(h.view().outline.key_relay_holding);
    assert_eq!(
        replayed(&h).last(),
        Some(&(Some("inserted1".to_string()), vec!["x".to_string()]))
    );
    h.take_focus();
    assert!(!h.view().outline.key_relay_holding);
}

// 編集中の項目がないときに預けたキーは、どこにも渡らず、コアは預からない。キーを受け取る欄がないためである。
#[test]
fn a_key_held_with_no_item_edited_goes_nowhere() {
    let mut h = harness();
    h.send(Event::EditFinished {
        item_id: "a".into(),
    });

    h.send(Event::KeyHeld(key("x")));

    assert!(!h.view().outline.key_relay_holding);
    assert!(replayed(&h).is_empty());
}

/// The cursor of the last request to put the cursor in an editor, with its item.
fn cursor_asked(h: &Harness) -> Option<(String, Option<usize>)> {
    h.model
        .state
        .focus_request()
        .map(|request| (request.item_id.clone(), request.cursor))
}

// サーバーが分割を断ると、預かったキーは、Enterを押した項目の、押した所に返る（ADR 104、3a）。
#[test]
fn the_keys_held_for_a_split_the_server_refused_come_back_where_enter_was_pressed() {
    let mut h = harness();
    h.hold("ApplyBatch");
    h.api.fail_next("ApplyBatch", "offline");
    enter(&mut h, "a", 5);
    h.send(Event::KeyHeld(key("x")));

    h.release_held();

    assert_eq!(
        replayed(&h).last(),
        Some(&(Some("a".to_string()), vec!["x".to_string()]))
    );
    assert_eq!(cursor_asked(&h), Some(("a".to_string(), Some(5))));
    h.take_focus();
    assert!(!h.view().outline.key_relay_holding);
}

// サーバーが結合を断ると、預かったキーは、Backspaceを押した項目の先頭に返る（ADR 104、3a）。
#[test]
fn the_keys_held_for_a_join_the_server_refused_come_back_where_backspace_was_pressed() {
    let mut h = harness();
    h.model.state.add_editing_item("b");
    h.hold("ApplyBatch");
    h.api.fail_next("ApplyBatch", "offline");
    h.send(Event::BackspaceAtStart {
        item_id: "b".into(),
    });
    h.send(Event::KeyHeld(key("x")));

    h.release_held();

    assert_eq!(
        replayed(&h).last(),
        Some(&(Some("b".to_string()), vec!["x".to_string()]))
    );
    assert_eq!(cursor_asked(&h), Some(("b".to_string(), Some(0))));
}

// サーバーが移動を断ると、預かったキーは、動かそうとした項目に返る（ADR 104、3a）。
#[test]
fn the_keys_held_for_a_move_the_server_refused_come_back_to_the_item() {
    let mut h = harness();
    h.hold("MoveItems");
    h.api.fail_next("MoveItems", "offline");
    h.send(Event::MoveDown {
        item_id: "a".into(),
    });
    h.send(Event::KeyHeld(key("x")));

    h.release_held();

    assert_eq!(
        replayed(&h).last(),
        Some(&(Some("a".to_string()), vec!["x".to_string()]))
    );
}

// 結合の確認で「いいえ」を選ぶと、預かったキーは、Backspaceを押した項目の先頭に返る（ADR 104、3a）。
#[test]
fn the_keys_held_while_the_join_is_asked_come_back_at_a_no() {
    let mut h = harness();
    h.model.state.add_editing_item("b");
    h.confirm = false;
    h.api.answer_next(
        "TranscludedItems",
        Ok(crate::effects::ApiOutput::ItemIds(vec!["b".into()])),
    );
    h.hold("TranscludedItems");
    h.send(Event::BackspaceAtStart {
        item_id: "b".into(),
    });
    h.send(Event::KeyHeld(key("x")));

    h.release_held();

    assert_eq!(
        replayed(&h).last(),
        Some(&(Some("b".to_string()), vec!["x".to_string()]))
    );
    assert_eq!(cursor_asked(&h), Some(("b".to_string(), Some(0))));
}

// 結合した本文が閉じていないブロックで終わるときは、結合せず、預かったキーは、Backspaceを押した項目の先頭に返る（ADR 104、3a）。
#[test]
fn the_keys_held_for_a_join_into_an_unclosed_block_come_back_where_backspace_was_pressed() {
    let mut h = Harness::with_items(vec![item("a", 1, "```"), item("b", 1, "code")]);
    h.model.state.add_editing_item("b");
    h.focus_takes_time = true;
    h.hold("TranscludedItems");
    h.send(Event::BackspaceAtStart {
        item_id: "b".into(),
    });
    h.send(Event::KeyHeld(key("x")));

    h.release_held();

    assert_eq!(
        replayed(&h).last(),
        Some(&(Some("b".to_string()), vec!["x".to_string()]))
    );
    assert_eq!(cursor_asked(&h), Some(("b".to_string(), Some(0))));
}

// 預かっている間に、注文した入力欄の編集が終わると、預かったキーは、預かりを始めた項目に返る（ADR 104、3a）。
#[test]
fn the_keys_held_when_the_edit_of_the_ordered_item_ends_come_back_where_the_hold_started() {
    let mut h = harness();
    enter(&mut h, "a", 5);
    h.send(Event::KeyHeld(key("x")));

    h.send(Event::EditFinished {
        item_id: "inserted1".into(),
    });

    assert_eq!(
        replayed(&h).last(),
        Some(&(Some("a".to_string()), vec!["x".to_string()]))
    );
    h.take_focus();
    assert!(!h.view().outline.key_relay_holding);
}

// 結合を確かめている間に結合の相手がなくなると、預かったキーは、Backspaceを押した項目の先頭に返る（ADR 104、3a）。
#[test]
fn the_keys_held_for_a_join_whose_other_item_went_come_back_where_backspace_was_pressed() {
    let mut h = harness();
    h.model.state.add_editing_item("b");
    h.hold("TranscludedItems");
    h.send(Event::BackspaceAtStart {
        item_id: "b".into(),
    });
    h.send(Event::KeyHeld(key("x")));
    // Another client deleted the item above while the core asked the server
    h.model.state.delete_item("a");

    h.release_held();

    assert_eq!(
        replayed(&h).last(),
        Some(&(Some("b".to_string()), vec!["x".to_string()]))
    );
    assert_eq!(cursor_asked(&h), Some(("b".to_string(), Some(0))));
}

// 預かっている間に、ファイルの読み直しで新しい項目の本文が変わっても、コアは入力欄を開き直さない。預かったキーは、Enterで始めた注文のとおりに渡る（ADR 104 決定1、#1614）。
#[test]
fn keys_held_across_a_reload_come_with_the_orders_of_the_split() {
    let mut h = harness();
    enter(&mut h, "a", 5);
    h.send(Event::KeyHeld(key("x")));
    h.api.answer_next(
        "GetPageById",
        Ok(crate::effects::ApiOutput::Page(
            crate::model::PageWithItems {
                items: vec![
                    item("a", 1, "hello"),
                    item("inserted1", 1, " world, changed"),
                    item("b", 1, "body of b"),
                ],
                ..Default::default()
            },
        )),
    );
    h.send(Event::Sse(crate::effects::SseEvent::Message(
        r#"{"type":"pagesUpdated","pageId":"page1","source":"file"}"#.into(),
    )));
    assert_eq!(h.bodies()[1], "inserted1= world, changed");
    assert_eq!(replayed(&h), [(Some("inserted1".to_string()), vec![])]);

    h.take_focus();
    h.take_focus();

    assert_eq!(
        replayed(&h),
        [
            (Some("inserted1".to_string()), vec![]),
            (Some("inserted1".to_string()), vec!["x".to_string()]),
        ]
    );
    assert!(!h.view().outline.key_relay_holding);
}

// シェルが番号を付けたキーをコアが処理し終えると、viewの`pressed`がその番号になる。シェルは、送ったキーの番号以上の`pressed`を見るまで、キーを預ける（ADR 104 決定3）。
#[test]
fn the_view_shows_the_number_of_the_last_press() {
    let mut h = harness();
    enter(&mut h, "a", 5);

    h.send(Event::Pressed { pressed: 3 });

    assert_eq!(h.view().outline.pressed, 3);
}

// 番号のないシェルでは、viewの`pressed`は0のままである。古い番号が後から届いても、`pressed`は下がらない。シェルは、送った番号以上かで比べるためである。
#[test]
fn the_number_of_the_press_starts_at_zero_and_never_goes_down() {
    let mut h = harness();
    assert_eq!(h.view().outline.pressed, 0);

    h.send(Event::Pressed { pressed: 5 });
    h.send(Event::Pressed { pressed: 4 });

    assert_eq!(h.view().outline.pressed, 5);
}

/// The item that the core edits, and the item of its last request to put the cursor.
fn edited(h: &Harness) -> (Option<String>, Option<String>) {
    (
        h.model.state.focused_item_id().map(str::to_string),
        h.model.state.focus_request().map(|r| r.item_id.clone()),
    )
}

// 分けたあと、答えの前に、新しい項目の名で上の矢印が届くと、コアは上の項目へ移る。そのあと届く`FocusEditor`の答えは、編集を新しい項目へ戻さない（#1575）。
#[test]
fn an_arrow_up_from_the_new_item_before_the_answer_goes_to_the_item_above() {
    let mut h = harness();
    enter(&mut h, "a", 5);

    h.send(Event::NavigateUp {
        item_id: "inserted1".into(),
        cursor: 0,
    });
    h.take_focus();

    let a = Some("a".to_string());
    assert_eq!(edited(&h), (a.clone(), a));
    assert!(!h.view().outline.key_relay_holding);
}

// 分けたあと、答えの前に、元の項目の名で上の矢印が届くと、コアは元の項目から移ろうとする。元の項目が最初の項目なら、どこへも移らず、編集は新しい項目に残る。利用者には、矢印が効かなかったように見える（#1575）。コアは、どの欄で押したかを、イベントの項目でしか知らない。
#[test]
fn an_arrow_up_from_the_old_item_before_the_answer_moves_from_the_old_item() {
    let mut h = harness();
    enter(&mut h, "a", 5);

    h.send(Event::NavigateUp {
        item_id: "a".into(),
        cursor: 0,
    });
    h.take_focus();

    let new = Some("inserted1".to_string());
    assert_eq!(edited(&h), (new.clone(), new));
}

// 預ける間に、シェルが上の矢印をキーとして預けると、コアは新しい項目への注文で返す。シェルはそのキーを新しい項目の欄に入れ、欄がもう一度コアに渡すので、上の項目へ移る（ADR 104 決定3、#1575）。
#[test]
fn an_arrow_up_held_before_the_answer_comes_back_to_the_new_item() {
    let mut h = harness();
    enter(&mut h, "a", 5);

    h.send(Event::KeyHeld(key("ArrowUp")));
    h.take_focus();

    assert_eq!(
        replayed(&h),
        [
            (Some("inserted1".to_string()), vec![]),
            (Some("inserted1".to_string()), vec!["ArrowUp".to_string()]),
        ]
    );
}

// 注文のキーは、文字を打たない最初のキーまでである。そのキーは、Enterのように、編集をさらに別の欄へ移すことがある。あとのキーは、どの欄のものかが決まるまで、コアが預かり続ける。
#[test]
fn the_keys_of_an_order_end_at_the_first_key_that_types_no_character() {
    let mut h = harness();
    enter(&mut h, "a", 5);
    h.send(Event::KeyHeld(key("x")));
    h.send(Event::KeyHeld(DeferredKey {
        key: "Enter".into(),
        code: "Enter".into(),
        ..key("x")
    }));
    h.send(Event::KeyHeld(key("y")));

    h.take_focus_of_the_oldest_order();

    assert_eq!(
        replayed(&h).last(),
        Some(&(
            Some("inserted1".to_string()),
            vec!["x".to_string(), "Enter".to_string()]
        ))
    );
    assert!(h.view().outline.key_relay_holding);
}

// シェルが注文のEnterを押して編集が次の項目へ移り始めたら、その注文の答えでは、預かったキーを同じ欄へ渡さない。キーは、次の項目の注文で渡る。2回続けて押したEnterのあとに打った文字が、2つ目ではなく1つ目の新しい項目に入っていた（outliner-reactのe2e、two quick Enters）。
#[test]
fn the_keys_held_when_a_played_key_moves_the_edit_on_come_with_the_order_of_the_next_editor() {
    let mut h = harness();
    enter(&mut h, "a", 5);
    h.send(Event::KeyHeld(DeferredKey {
        key: "Enter".into(),
        code: "Enter".into(),
        ..key("x")
    }));
    h.send(Event::KeyHeld(key("y")));
    h.take_focus_of_the_oldest_order();
    assert_eq!(
        replayed(&h).last(),
        Some(&(Some("inserted1".to_string()), vec!["Enter".to_string()]))
    );
    // The shell plays the Enter into inserted1 before it answers; the server takes a while
    h.hold("ApplyBatch");
    enter(&mut h, "inserted1", 0);

    h.take_focus_of_the_oldest_order();
    assert!(h.view().outline.key_relay_holding);
    assert_eq!(replayed(&h).len(), 2, "no order carries y to inserted1");

    h.release_held();
    assert_eq!(
        replayed(&h).last(),
        Some(&(Some("inserted2".to_string()), vec!["y".to_string()]))
    );
    h.take_focus();
    assert!(!h.view().outline.key_relay_holding);
}

// 預かり中に別の項目をクリックし、キーがその項目への注文で返ったあとに、前の注文の答えが遅れて届いても、その答えはキーを前の項目へ渡さない。コアは、どの注文の答えかを見分ける（ADR 087）。
#[test]
fn a_late_answer_to_an_order_before_a_click_sends_no_key_to_the_item_of_that_order() {
    let mut h = harness();
    enter(&mut h, "a", 5);
    h.send(Event::KeyHeld(key("p")));
    // The user clicks b; the field of inserted1 never took the keyboard and loses the edit
    h.send(Event::EditRequested {
        item_id: "b".into(),
        place: crate::app::EditPlace::Unplaced,
    });
    h.send(Event::EditFinished {
        item_id: "inserted1".into(),
    });
    let b = Some("b".to_string());
    assert_eq!(
        replayed(&h).last(),
        Some(&(b.clone(), vec!["p".to_string()]))
    );
    h.send(Event::KeyHeld(key("q")));

    // The shell answers the order to inserted1 as well, after the order to b
    h.take_focus_of_the_oldest_order();

    assert!(
        replayed(&h)
            .iter()
            .skip(1)
            .all(|(item_id, _)| *item_id == b),
        "no order after the click goes to inserted1: {:?}",
        replayed(&h)
    );
    h.take_focus();
    assert_eq!(
        replayed(&h).last(),
        Some(&(b.clone(), vec!["q".to_string()]))
    );
    assert_eq!(h.model.state.focused_item_id(), Some("b"));
}

/// Items `a` and `b`, with the hold of an Enter in `a` given back to `b` by a click on `b`
/// before the field of the new item took the keyboard: the order to the new item still waits
/// for its answer, and `q` is held after the order that gives `p` back to `b`.
fn harness_with_an_order_before_a_click() -> Harness {
    let mut h = harness();
    enter(&mut h, "a", 5);
    h.send(Event::KeyHeld(key("p")));
    h.send(Event::EditRequested {
        item_id: "b".into(),
        place: crate::app::EditPlace::Unplaced,
    });
    h.send(Event::EditFinished {
        item_id: "inserted1".into(),
    });
    h.send(Event::KeyHeld(key("q")));
    h
}

// クリックのあとの注文の答えが先に届き、前の注文の答えがそのあとに届いても、キーはクリックした項目に渡り、前の項目には渡らない。答えの順に頼らない（ADR 087）。
#[test]
fn a_late_answer_after_the_answer_to_the_order_after_a_click_sends_no_key_to_its_item() {
    let mut h = harness_with_an_order_before_a_click();

    h.take_focus_of_the_newest_order();
    h.take_focus_of_the_oldest_order();
    h.take_focus();

    let b = Some("b".to_string());
    assert!(
        replayed(&h)
            .iter()
            .skip(1)
            .all(|(item_id, _)| *item_id == b),
        "no order after the click goes to inserted1: {:?}",
        replayed(&h)
    );
    assert_eq!(replayed(&h).last(), Some(&(b, vec!["q".to_string()])));
    assert!(!h.view().outline.key_relay_holding);
}

// 前の注文に、シェルが答えないままでも、クリックのあとの注文の答えで、キーはクリックした項目に渡り、預かりは終わる。後の注文に置き換えられた注文に答えないシェルがあっても、預かりは残らない。
#[test]
fn the_hold_ends_at_the_answers_to_the_orders_after_a_click_when_an_older_order_is_never_answered()
{
    let mut h = harness_with_an_order_before_a_click();

    h.take_focus_of_the_newest_order();
    h.take_focus_of_the_newest_order();

    assert_eq!(
        replayed(&h).last(),
        Some(&(Some("b".to_string()), vec!["q".to_string()]))
    );
    assert!(!h.view().outline.key_relay_holding);
}

/// Items `p`, `a` and `b`, `a` edited, whose split or join waits for the server.
fn harness_with_an_item_above() -> Harness {
    let mut h = Harness::with_items(vec![
        item("p", 1, "above"),
        item("a", 1, "hello world"),
        item("b", 1, "body of b"),
    ]);
    h.model.state.add_editing_item("a");
    h.model.state.set_focused_item("a", None);
    h.focus_takes_time = true;
    h.hold("ApplyBatch");
    h
}

/// The page is read again, and the server has `items` only.
fn read_again(h: &mut Harness, items: Vec<crate::model::Item>) {
    h.api.answer_next(
        "GetPageById",
        Ok(crate::effects::ApiOutput::Page(
            crate::model::PageWithItems {
                items,
                ..Default::default()
            },
        )),
    );
    h.send(Event::Sse(crate::effects::SseEvent::Message(
        r#"{"type":"pagesUpdated","pageId":"page1","source":"file"}"#.into(),
    )));
}

// 分割を待つ間に、読み直しで分けた項目が消え、上の項目が開かれると、そのあとに預けたキーは、分割の答えが届いたときに、上の項目に返る（ADR 104、3a）。
#[test]
fn keys_held_for_a_split_of_an_item_a_reload_removed_go_back_to_the_item_edited_now() {
    let mut h = harness_with_an_item_above();
    enter(&mut h, "a", 5);
    read_again(
        &mut h,
        vec![item("p", 1, "above"), item("b", 1, "body of b")],
    );
    assert_eq!(h.model.state.focused_item_id(), Some("p"));
    h.send(Event::KeyHeld(key("x")));

    h.release_held();
    h.take_focus();

    assert_eq!(
        replayed(&h).last(),
        Some(&(Some("p".to_string()), vec!["x".to_string()]))
    );
    h.take_focus();
    assert!(!h.view().outline.key_relay_holding);
}

// 結合を待つ間に、読み直しでBackspaceを押した項目が消え、上の項目が開かれると、そのあとに預けたキーは、結合の答えが届いたときに、上の項目に返る（ADR 104、3a）。
#[test]
fn keys_held_for_a_join_of_an_item_a_reload_removed_go_back_to_the_item_edited_now() {
    let mut h = harness_with_an_item_above();
    h.model.state.add_editing_item("b");
    h.model.state.set_focused_item("b", None);
    h.send(Event::BackspaceAtStart {
        item_id: "b".into(),
    });
    read_again(
        &mut h,
        vec![item("p", 1, "above"), item("a", 1, "hello world")],
    );
    assert_eq!(h.model.state.focused_item_id(), Some("a"));
    h.send(Event::KeyHeld(key("x")));

    h.release_held();
    h.take_focus();

    assert_eq!(
        replayed(&h).last(),
        Some(&(Some("a".to_string()), vec!["x".to_string()]))
    );
    h.take_focus();
    assert!(!h.view().outline.key_relay_holding);
}

// トランスクルージョンの中の分割で、読み直しの答えが届いたときに、分けた項目も作った項目もなければ、預けたキーは、今編集している項目に返る（ADR 104、3a）。
#[test]
fn keys_held_for_a_split_whose_items_are_gone_when_the_page_is_read_go_back_to_the_item_edited_now()
{
    let mut h = harness_with_an_item_above();
    enter(&mut h, "a", 5);
    read_again(
        &mut h,
        vec![item("p", 1, "above"), item("b", 1, "body of b")],
    );
    h.send(Event::KeyHeld(key("x")));

    let asked_at = crate::ops::file_reload::AskedAt::now(&h.model);
    h.send(Event::SplitPageReloaded {
        item_id: "a".into(),
        created_id: "made".into(),
        asked_at,
    });
    h.take_focus();

    assert_eq!(
        replayed(&h).last(),
        Some(&(Some("p".to_string()), vec!["x".to_string()]))
    );
}

// 移動を待つ間に、読み直しで動かす項目が消え、上の項目が開かれると、そのあとに預けたキーは、移動の答えが届いたときに、上の項目に返る（ADR 104、3a）。
#[test]
fn keys_held_for_a_move_of_an_item_a_reload_removed_go_back_to_the_item_edited_now() {
    let mut h = harness_with_an_item_above();
    h.hold("MoveItems");
    h.send(Event::MoveDown {
        item_id: "a".into(),
    });
    read_again(
        &mut h,
        vec![item("p", 1, "above"), item("b", 1, "body of b")],
    );
    assert_eq!(h.model.state.focused_item_id(), Some("p"));
    h.send(Event::KeyHeld(key("x")));

    h.release_held();
    h.take_focus();

    assert_eq!(
        replayed(&h).last(),
        Some(&(Some("p".to_string()), vec!["x".to_string()]))
    );
}

// トランスクルージョンの中の移動の答えが届いたときに、その項目がもう画面になくても、ほかの項目を編集していれば、預けたキーはその項目に返る（ADR 104、3a）。
#[test]
fn keys_held_for_a_move_inside_a_transclusion_no_longer_shown_go_back_to_the_item_edited_now() {
    let mut h = Harness::with_items(vec![item("o", 1, "other page")]);
    h.model.state.add_editing_item("o");
    h.model.state.set_focused_item("o", None);
    h.model
        .key_relay
        .hold_until_focus(crate::outline::KeyTarget::new("c2", None));
    h.model.move_in_progress = true;
    h.send(Event::KeyHeld(key("x")));

    h.send(Event::MovedInTransclusion {
        item_id: "c2".into(),
        moved: vec![item("c2", 2, "")],
    });

    assert_eq!(
        replayed(&h).last(),
        Some(&(Some("o".to_string()), vec!["x".to_string()]))
    );
    assert!(!h.model.move_in_progress);
}

/// Items `a` and `b`, none edited, with the core holding `x` for a move of `origin`, and the
/// page read for that move overtaken by a change made here: the answer of the reading leaves
/// the edit where it is, and there is none.
fn harness_holding_with_nothing_edited(
    origin: &str,
) -> (Harness, crate::ops::file_reload::AskedAt) {
    let mut h = Harness::with_items(vec![item("a", 1, "hello world"), item("b", 1, "body of b")]);
    h.focus_takes_time = true;
    h.model
        .key_relay
        .hold_until_focus(crate::outline::KeyTarget::new(origin, Some(2)));
    h.send(Event::KeyHeld(key("x")));
    let asked_at = crate::ops::file_reload::AskedAt::now(&h.model);
    let before = item("b", 1, "body of b");
    h.model.undo.begin("body", None);
    h.model.undo.push_update(&before, &item("b", 1, "changed"));
    h.model.undo.commit(None, h.now_ms);
    (h, asked_at)
}

// 読み直しを追い越されたとき、編集している項目がなければ、預かったキーは、ページの最初の欄ではなく、預かりを始めた項目に返る（ADR 104、3a）。
#[test]
fn keys_held_when_an_overtaken_reading_finds_no_edit_go_back_where_the_hold_started() {
    let (mut h, asked_at) = harness_holding_with_nothing_edited("a");

    h.send(Event::MovePageReloaded {
        item_id: "a".into(),
        asked_at,
    });

    assert_eq!(
        replayed(&h).last(),
        Some(&(Some("a".to_string()), vec!["x".to_string()]))
    );
    assert_eq!(cursor_asked(&h), Some(("a".to_string(), Some(2))));
}

// 読み直しを追い越されたとき、編集している項目がなく、預かりを始めた項目も消えていれば、預かったキーは捨てられ、どの欄にも入らない（ADR 104、3a）。
#[test]
fn keys_held_when_an_overtaken_reading_finds_no_edit_and_no_origin_go_nowhere() {
    let (mut h, asked_at) = harness_holding_with_nothing_edited("gone");

    h.send(Event::MovePageReloaded {
        item_id: "gone".into(),
        asked_at,
    });

    assert!(replayed(&h).is_empty(), "{:?}", replayed(&h));
    assert!(!h.view().outline.key_relay_holding);
}

// 新しいidを待つ項目でEnterを押し、預かり中にその項目が新しいidになったあとで、サーバーが分割を断ると、預かったキーは、その項目の、Enterを押した所に返る（ADR 104、3a、ADR 098）。
#[test]
fn keys_held_for_a_refused_split_of_an_item_given_a_new_id_come_back_where_enter_was_pressed() {
    let mut h = Harness::with_items(vec![item("a", 1, "a"), item("b", 1, ""), item("c", 1, "c")]);
    crate::harness::typed(&mut h, "b", "typed here");
    h.model.state.set_focused_item("b", Some(4));
    h.focus_takes_time = true;
    h.hold("CreateItem");
    read_again(&mut h, vec![item("a", 1, "a"), item("c", 1, "c")]);
    enter(&mut h, "b", 3);
    h.send(Event::KeyHeld(key("x")));
    h.api.fail_next("ApplyBatch", "offline");

    h.release_held();

    assert_eq!(h.items_ids(), ["a", "new1", "c"]);
    assert_eq!(
        replayed(&h).last(),
        Some(&(Some("new1".to_string()), vec!["x".to_string()]))
    );
    assert_eq!(cursor_asked(&h), Some(("new1".to_string(), Some(3))));
}

/// A key that types no character, as the shell holds it: `ArrowUp`, `Enter`.
fn named(k: &str) -> DeferredKey {
    DeferredKey {
        key: k.into(),
        code: k.into(),
        ..key("x")
    }
}

/// Enter in `a`, then `keys` held before the field of the new item took the keyboard: the
/// first order is answered, and the second one carries the keys up to the first named key.
fn held_after_enter(keys: &[DeferredKey]) -> Harness {
    let mut h = harness();
    enter(&mut h, "a", 5);
    for k in keys {
        h.send(Event::KeyHeld(k.clone()));
    }
    h.take_focus_of_the_oldest_order();
    h
}

// 預かり中に上の矢印と「x」を打つと、シェルが矢印を新しい項目の欄で押し、編集が上の項目へ移る。「x」はその上の項目に入り、編集は新しい項目へ戻らない（ADR 104 決定3、#1636）。
#[test]
fn a_key_held_after_an_arrow_up_goes_to_the_item_the_arrow_moved_to() {
    let mut h = held_after_enter(&[named("ArrowUp"), key("x")]);
    assert_eq!(
        replayed(&h).last(),
        Some(&(Some("inserted1".to_string()), vec!["ArrowUp".to_string()]))
    );
    // The shell presses the arrow in the field of inserted1, then answers
    h.send(Event::NavigateUp {
        item_id: "inserted1".into(),
        cursor: 0,
    });

    h.take_focus();
    h.take_focus();

    let a = Some("a".to_string());
    assert_eq!(
        replayed(&h).last(),
        Some(&(a.clone(), vec!["x".to_string()]))
    );
    assert_eq!(edited(&h), (a.clone(), a));
}

// 預かり中にShift+上の矢印と「x」を打つと、シェルがShift+矢印を新しい項目の欄で押し、項目の選択に移る。編集している項目はなくなるので、「x」はどの欄にも渡らず、コアは選択の画面から編集へ引き戻さない（ADR 104、3a「選択の画面に移ったとき」）。捨てたことは、ログに残る。
#[test]
fn a_key_held_after_a_shift_arrow_goes_nowhere_once_the_items_are_selected() {
    let mut h = held_after_enter(&[
        DeferredKey {
            shift_key: true,
            ..named("ArrowUp")
        },
        key("x"),
    ]);
    // The shell presses Shift+ArrowUp in the field of inserted1, then answers
    h.send(Event::ShiftSelect {
        item_id: "inserted1".into(),
    });
    h.take_focus();
    h.take_focus();

    assert!(h.model.state.item_selection_mode());
    assert!(h.model.state.editing_item_ids().is_empty());
    assert!(
        replayed(&h)
            .iter()
            .all(|(_, keys)| !keys.contains(&"x".to_string())),
        "{:?}",
        replayed(&h)
    );
    assert!(!h.view().outline.key_relay_holding);
    assert!(
        crate::app::take_logged()
            .iter()
            .any(|line| line.contains("held keys went")),
        "the log tells that the keys went"
    );
}

// ---- One rule, scope (イ): the keys held go to the item the user is in now ----

/// Items `a`, `b` and `c`, `a` edited with the cursor at 5. The field of an order takes the
/// keyboard only at `take_focus`.
fn three_items() -> Harness {
    let mut h = Harness::with_items(vec![
        item("a", 1, "hello world"),
        item("b", 1, "body of b"),
        item("c", 1, "body of c"),
    ]);
    h.model.state.add_editing_item("a");
    h.model.state.set_focused_item("a", Some(5));
    h.focus_takes_time = true;
    h
}

/// The user clicks the item `to`, leaving the field of `from`.
fn click(h: &mut Harness, from: &str, to: &str) {
    h.send(Event::EditRequested {
        item_id: to.into(),
        place: crate::app::EditPlace::Markdown(1),
    });
    h.send(Event::EditFinished {
        item_id: from.into(),
    });
}

fn held(h: &mut Harness, keys: &[&str]) {
    for k in keys {
        let k = if k.len() == 1 { key(k) } else { named(k) };
        h.send(Event::KeyHeld(k));
    }
}

fn keys(list: &[&str]) -> Vec<String> {
    list.iter().map(|k| k.to_string()).collect()
}

// 分割の答えの前に「x」を打ち、項目bをクリックして「y」を打つと、分割が成功したあと、xとyはbへの注文で渡る（範囲イ）。
#[test]
fn keys_held_before_a_split_succeeds_go_to_the_item_clicked_in_the_meantime() {
    let mut h = three_items();
    h.hold("ApplyBatch");
    enter(&mut h, "a", 5);
    held(&mut h, &["x"]);
    click(&mut h, "a", "b");
    held(&mut h, &["y"]);

    h.release_held();

    assert_eq!(
        replayed(&h).last(),
        Some(&(Some("b".to_string()), keys(&["x", "y"])))
    );
}

// 分割の答えの前に項目bをクリックすると、分割が成功したあとも、編集はbに残る（範囲イ）。
#[test]
fn the_edit_stays_in_the_item_clicked_before_a_split_succeeds() {
    let mut h = three_items();
    h.hold("ApplyBatch");
    enter(&mut h, "a", 5);
    held(&mut h, &["x"]);
    click(&mut h, "a", "b");

    h.release_held();
    h.take_focus();

    assert_eq!(h.model.state.focused_item_id(), Some("b"));
    assert!(!h.view().outline.key_relay_holding);
}

// 結合の答えの前に「x」を打ち、項目cをクリックすると、結合が成功したあと、xはcへの注文で渡る（範囲イ）。
#[test]
fn keys_held_before_a_join_succeeds_go_to_the_item_clicked_in_the_meantime() {
    let mut h = three_items();
    h.model.state.add_editing_item("b");
    h.model.state.set_focused_item("b", Some(0));
    h.hold("ApplyBatch");
    h.send(Event::BackspaceAtStart {
        item_id: "b".into(),
    });
    held(&mut h, &["x"]);
    click(&mut h, "b", "c");

    h.release_held();

    assert_eq!(
        replayed(&h).last(),
        Some(&(Some("c".to_string()), keys(&["x"])))
    );
}

// 移動の答えの前に「x」を打ち、項目cをクリックすると、移動が成功したあと、xはcへの注文で渡る（範囲イ）。
#[test]
fn keys_held_before_a_move_succeeds_go_to_the_item_clicked_in_the_meantime() {
    let mut h = three_items();
    h.hold("MoveItems");
    h.send(Event::MoveDown {
        item_id: "a".into(),
    });
    held(&mut h, &["x"]);
    click(&mut h, "a", "c");

    h.release_held();

    assert_eq!(
        replayed(&h).last(),
        Some(&(Some("c".to_string()), keys(&["x"])))
    );
}

// 分割の答えの前に「x」、左の矢印、「w」を打ってから項目bをクリックすると、分割が成功したあと、最初の注文はbへ、xと左の矢印を渡す。矢印のあとのキーは、次の注文を待つ（範囲イ）。
#[test]
fn keys_and_an_arrow_held_before_a_click_go_to_the_item_clicked_up_to_the_arrow() {
    let mut h = three_items();
    h.hold("ApplyBatch");
    enter(&mut h, "a", 5);
    held(&mut h, &["x", "ArrowLeft", "w"]);
    click(&mut h, "a", "b");

    h.release_held();

    assert_eq!(
        replayed(&h).last(),
        Some(&(Some("b".to_string()), keys(&["x", "ArrowLeft"])))
    );
}

// 分割の答えの前に項目bをクリックし、さらに項目cをクリックすると、分割が成功したあと、預かったキーは、最後にクリックしたcへの注文で渡る（範囲イ）。
#[test]
fn keys_held_before_a_split_succeeds_go_to_the_item_clicked_last() {
    let mut h = three_items();
    h.hold("ApplyBatch");
    enter(&mut h, "a", 5);
    held(&mut h, &["x"]);
    click(&mut h, "a", "b");
    held(&mut h, &["y"]);
    click(&mut h, "b", "c");

    h.release_held();

    assert_eq!(
        replayed(&h).last(),
        Some(&(Some("c".to_string()), keys(&["x", "y"])))
    );
}

// 分割の答えの前に項目bをクリックし、そのあとサーバーが分割を断ると、預かったキーは、預かりを始めたaでなく、bへの注文で渡る（範囲イ）。
#[test]
fn keys_held_before_a_refused_split_go_to_the_item_clicked_in_the_meantime() {
    let mut h = three_items();
    h.hold("ApplyBatch");
    h.api.fail_next("ApplyBatch", "offline");
    enter(&mut h, "a", 5);
    held(&mut h, &["x"]);
    click(&mut h, "a", "b");
    held(&mut h, &["y"]);

    h.release_held();

    assert_eq!(
        replayed(&h).last(),
        Some(&(Some("b".to_string()), keys(&["x", "y"])))
    );
}

// 項目を選んでいる間に、預けたキーが届くと、コアはどの欄にも返さない。捨てたことは、ログに残る（ADR 104 3a「選択の画面に移ったとき」）。
#[test]
fn a_key_held_while_items_are_selected_goes_nowhere_and_the_log_tells_so() {
    let mut h = held_after_enter(&[DeferredKey {
        shift_key: true,
        ..named("ArrowUp")
    }]);
    h.send(Event::ShiftSelect {
        item_id: "inserted1".into(),
    });
    h.take_focus();
    let orders = replayed(&h).len();
    crate::app::take_logged();

    h.send(Event::KeyHeld(key("x")));

    assert_eq!(replayed(&h).len(), orders);
    assert!(h.model.state.editing_item_ids().is_empty());
    assert!(
        crate::app::take_logged()
            .iter()
            .any(|line| line.contains("held keys went")),
        "the log tells that the key went"
    );
}

// 分割の答えの前に「x」を打ち、項目の外をクリックすると、答えの時点で編集中の項目も選択もないので、xは分割でできた項目への注文で渡る（範囲イ）。
#[test]
fn keys_held_before_a_split_go_to_the_new_item_when_the_user_clicked_outside_the_items() {
    let mut h = three_items();
    h.hold("ApplyBatch");
    enter(&mut h, "a", 5);
    held(&mut h, &["x"]);
    h.send(Event::EditFinished {
        item_id: "a".into(),
    });

    h.release_held();

    assert_eq!(
        replayed(&h).last(),
        Some(&(Some("inserted1".to_string()), keys(&["x"])))
    );
}
