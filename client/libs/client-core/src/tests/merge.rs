use crate::app::Event;
use crate::effects::{ApiOutput, UiOp};
use crate::harness::{batch_calls, item, op_name, typed, update_calls, FakeApi, Harness};
use crate::model::{BatchOpInput, Batched, Item, ItemPosition, TranscludedTrees};
use crate::ops::merge::JoinKey;
use crate::outline::UndoOp;
use crate::testing::item_with;

/// The update of the body of the item that takes the text, as a join sends it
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

fn delete(id: &str) -> BatchOpInput {
    BatchOpInput::Delete { id: id.into() }
}

/// The move of the descendants of the item that goes, right before it on its page
fn move_after(ids: &[&str], above: &str) -> BatchOpInput {
    BatchOpInput::Move {
        ids: ids.iter().map(|id| id.to_string()).collect(),
        page_id: "page1".into(),
        position: ItemPosition::after(above),
    }
}

/// The joins that went to the server, as `(goes, into)`: the item a batch deletes, and the
/// item it updates
fn merge_calls(api: &FakeApi) -> Vec<(String, String)> {
    batch_calls(api)
        .iter()
        .filter_map(|ops| {
            let into = ops.iter().find_map(|op| match op {
                BatchOpInput::Update { id, .. } => Some(id.clone()),
                _ => None,
            })?;
            let goes = ops.iter().find_map(|op| match op {
                BatchOpInput::Delete { id } => Some(id.clone()),
                _ => None,
            })?;
            Some((goes, into))
        })
        .collect()
}

fn harness() -> Harness {
    Harness::with_items(vec![
        item("a", 1, "hello"),
        item("b", 1, " world"),
        item("c", 1, "!"),
    ])
}

// 行頭での Backspace でテキストが上の項目に連結され、その項目は削除されて上の項目の編集が続く。
// サーバーには、上の項目の本文の更新と、項目の削除を、1つのbatchで送る（ADR 098、ADR 102）。
#[test]
fn backspace_appends_the_text_to_the_item_above_deletes_the_item_and_keeps_editing_above() {
    let mut h = harness();
    h.send(Event::BackspaceAtStart {
        item_id: "b".into(),
    });
    assert_eq!(h.bodies(), ["a=hello world", "c=!"]);
    assert_eq!(
        batch_calls(&h.api),
        [vec![update("a", "hello world"), delete("b")]]
    );
    assert!(!h.api.called("UpdateItem"));
    assert!(!h.api.called("DeleteItems"));
    assert!(h.model.state.is_editing("a"));
    assert_eq!(h.focused_editor_requests(), [Some("a".to_string())]);
}

// 行頭での Backspace は結合位置にカーソルを戻す一つの Undo エントリとして記録される。
#[test]
fn backspace_records_one_undo_entry_that_puts_the_cursor_at_the_join() {
    let mut h = harness();
    h.send(Event::BackspaceAtStart {
        item_id: "b".into(),
    });
    let entry = h.model.undo.pop_undo().unwrap();
    assert_eq!(entry.label, "backspace");
    assert!(matches!(
        entry.ops.as_slice(),
        [UndoOp::Update { .. }, UndoOp::Delete { .. }]
    ));
    assert_eq!(entry.cursor_after.unwrap().position, "hello".len());
    assert!(h.model.undo.pop_undo().is_none());
}

/// The saves and merges that went to the server, in the order they went.
fn saves_and_merges(h: &Harness) -> Vec<&'static str> {
    h.api
        .calls
        .iter()
        .map(op_name)
        .filter(|name| matches!(*name, "UpdateItem" | "ApplyBatch"))
        .collect()
}

// 自動保存の前に行頭で Backspace を押すと、打ったばかりの文は結合の要求に入って届く。保存を別には送らず、その自動保存は取り消される。保存済みの上の項目の本文は送らない。
#[test]
fn backspace_sends_the_text_just_typed_in_the_merge_itself() {
    let mut h = harness();
    typed(&mut h, "b", " world?");
    h.send(Event::BackspaceAtStart {
        item_id: "b".into(),
    });
    assert_eq!(saves_and_merges(&h), ["ApplyBatch"]);
    assert_eq!(
        batch_calls(&h.api),
        [vec![update("a", "hello world?"), delete("b")]]
    );
    assert_eq!(h.bodies(), ["a=hello world?", "c=!"]);
    h.fire_timers();
    assert!(
        update_calls(&h.api).is_empty(),
        "the text is not sent twice"
    );
}

/// The one batch of a join that went to the server
fn merge_request(h: &Harness) -> Vec<BatchOpInput> {
    let batches = batch_calls(&h.api);
    assert_eq!(batches.len(), 1, "{batches:?}");
    batches[0].clone()
}

// 行頭での Backspace の前に上の項目へ打って、まだ保存していない文も、結合の要求に入って届く。
#[test]
fn backspace_sends_the_text_just_typed_in_the_item_above_in_the_merge() {
    let mut h = harness();
    typed(&mut h, "a", "hello?");
    h.send(Event::BackspaceAtStart {
        item_id: "b".into(),
    });
    assert_eq!(saves_and_merges(&h), ["ApplyBatch"]);
    assert_eq!(
        merge_request(&h),
        [update("a", "hello? world"), delete("b")]
    );
    h.fire_timers();
    assert!(
        update_calls(&h.api).is_empty(),
        "the text is not sent twice"
    );
}

// 自動保存の前に行末で Delete を押すと、打ったばかりの文は結合の要求に入って届く。
// 結合の後に自動保存が届いて、取り込んだ文字を上書きすることもない。
#[test]
fn delete_sends_the_text_just_typed_in_the_merge_and_saves_nothing_after_it() {
    let mut h = harness();
    typed(&mut h, "a", "hello?");
    h.send(Event::DeleteAtEnd {
        item_id: "a".into(),
    });
    assert_eq!(saves_and_merges(&h), ["ApplyBatch"]);
    assert_eq!(
        merge_request(&h),
        [update("a", "hello? world"), delete("b")]
    );
    assert_eq!(h.bodies(), ["a=hello? world", "c=!"]);
    h.fire_timers();
    assert!(
        update_calls(&h.api).is_empty(),
        "the merged text is not overwritten"
    );
}

// 行末での Delete で取り込む下の項目に打って、まだ保存していない文も、結合の要求に入って届く。
#[test]
fn delete_sends_the_text_just_typed_in_the_item_below_in_the_merge() {
    let mut h = harness();
    typed(&mut h, "b", " world?");
    h.send(Event::DeleteAtEnd {
        item_id: "a".into(),
    });
    assert_eq!(saves_and_merges(&h), ["ApplyBatch"]);
    assert_eq!(
        merge_request(&h),
        [update("a", "hello world?"), delete("b")]
    );
}

// サーバーが結合を断ると、画面は変わらず、元の項目の編集が続く。ページは読み直さない。キーの保留は終わる。
#[test]
fn a_merge_the_server_refuses_changes_nothing_on_screen_and_stops_holding_keys() {
    let mut h = harness();
    h.edit_item("b");
    h.api
        .fail_next("ApplyBatch", "A transclusion cannot be merged");
    h.send(Event::BackspaceAtStart {
        item_id: "b".into(),
    });
    assert_eq!(h.bodies(), ["a=hello", "b= world", "c=!"]);
    assert!(h.model.state.is_editing("b"));
    assert!(!h.api.called("GetPageById"));
    assert!(!h.model.key_relay.is_holding());
    assert!(h.model.undo.pop_undo().is_none());
}

// サーバーが結合を断ると、その理由が出る。理由がなければ既定の文が出る。
#[test]
fn a_refused_merge_shows_the_reason_or_a_default_message() {
    let mut h = harness();
    h.api
        .fail_next("ApplyBatch", "A transclusion cannot be merged");
    h.send(Event::BackspaceAtStart {
        item_id: "b".into(),
    });
    h.api.fail_next("ApplyBatch", "");
    h.send(Event::DeleteAtEnd {
        item_id: "a".into(),
    });
    assert_eq!(
        h.alerts(),
        ["A transclusion cannot be merged", "Failed to merge items"]
    );
}

// 結合に失敗すると、要求に入っていた未保存の入力は、もう一度自動保存にかけられる。先に打って出た項目の文は、出たときに保存に出ている（ADR 120、決定5）。
#[test]
fn after_a_failed_merge_the_text_typed_and_not_saved_yet_is_auto_saved_again() {
    let mut h = harness();
    typed(&mut h, "a", "hello?");
    typed(&mut h, "b", " world?");
    h.api.fail_next("ApplyBatch", "offline");
    h.send(Event::BackspaceAtStart {
        item_id: "b".into(),
    });
    assert_eq!(update_calls(&h.api), [("a".into(), Some("hello?".into()))]);
    h.fire_timers();
    let mut saved = update_calls(&h.api);
    saved.sort();
    assert_eq!(
        saved,
        [
            ("a".to_string(), Some("hello?".to_string())),
            ("b".to_string(), Some(" world?".to_string()))
        ]
    );
}

// 結合の失敗が、編集が項目を出たあとに届くと、要求に入っていた未保存の入力は、自動保存を待たずにその場で保存に出る（ADR 120、決定5、T34）。
#[test]
fn a_merge_that_fails_after_the_edit_left_saves_the_typed_text_at_once() {
    let mut h = harness();
    typed(&mut h, "b", " world?");
    h.api.fail_next("ApplyBatch", "offline");
    h.hold("ApplyBatch");
    h.send(Event::BackspaceAtStart {
        item_id: "b".into(),
    });
    let input = h.model.state.input_item_id().map(str::to_string);
    if let Some(item_id) = input {
        h.send(Event::EditFinished { item_id });
    }
    assert!(update_calls(&h.api).is_empty());

    h.release_held();

    assert_eq!(update_calls(&h.api), [("b".into(), Some(" world?".into()))]);
    assert!(h.pending_timer_ids().is_empty());
}

// 保存済みの本文での結合が失敗しても、何も保存されない。
#[test]
fn a_failed_merge_saves_nothing_when_no_item_had_unsaved_text() {
    let mut h = harness();
    h.api.fail_next("ApplyBatch", "offline");
    h.send(Event::DeleteAtEnd {
        item_id: "a".into(),
    });
    h.fire_timers();
    assert!(update_calls(&h.api).is_empty());
}

// 答えが届くと、つないだ項目が編集され、カーソルは2つの文のつなぎ目に置かれる。キーの保留は、そのフォーカスで終わる。Backspace でも Delete でも同じである。
#[test]
fn the_joined_item_is_edited_with_the_cursor_where_the_texts_meet() {
    for key in [
        Event::BackspaceAtStart {
            item_id: "b".into(),
        },
        Event::DeleteAtEnd {
            item_id: "a".into(),
        },
    ] {
        let mut h = harness();
        h.send(key);
        assert!(h.model.state.is_editing("a"));
        assert!(!h.model.state.is_editing("b"));
        assert_eq!(h.focused_editor_requests(), [Some("a".to_string())]);
        assert_eq!(focus(&h), ("a".into(), Some("hello".len())));
        assert!(!h.model.key_relay.is_holding());
    }
}

// つないだ項目は、サーバーが保存した本文で表示される。
#[test]
fn the_joined_item_shows_the_body_the_server_stored() {
    let mut h = harness();
    h.api
        .answer_next("ApplyBatch", joined("a", "hello world, stored"));
    h.send(Event::BackspaceAtStart {
        item_id: "b".into(),
    });
    assert_eq!(h.bodies(), ["a=hello world, stored", "c=!"]);
}

// 答えが届いたときに2つの項目がもう画面に無ければ、何も表示しない。待っている間に別のページへ移った場合である。キーの保留は終わる。
#[test]
fn the_answer_to_a_merge_of_items_no_longer_shown_changes_nothing() {
    let mut h = Harness::with_items(vec![item("x", 1, "other page")]);
    h.model
        .key_relay
        .hold_until_focus(crate::outline::KeyTarget::new("a", None));
    h.send(Event::Merged {
        key: JoinKey::Backspace,
        item_id: "b".into(),
        merged: Box::new(joined_item("a", "hello world")),
        moved: Vec::new(),
        made: Vec::new(),
        after: None,
        focus: 0,
        cursor: 5,
    });
    assert_eq!(h.bodies(), ["x=other page"]);
    assert!(h.focused_editor_requests().is_empty());
    assert!(!h.model.key_relay.is_holding());
    assert!(h.model.undo.pop_undo().is_none());
}

// 確認を待つ間にページが変わって、もうつなぐ相手がなければ、要求は送らない。キーの保留は終わる。
#[test]
fn a_join_that_is_gone_when_the_user_has_answered_sends_nothing() {
    let mut h = Harness::with_items(vec![item("x", 1, "alone")]);
    h.model
        .key_relay
        .hold_until_focus(crate::outline::KeyTarget::new("a", None));
    h.send(Event::MergeAnswered {
        key: JoinKey::Delete,
        item_id: "x".into(),
        agreed: true,
    });
    assert!(h.api.calls.is_empty());
    assert!(!h.model.key_relay.is_holding());
}

/// The item as a fake server returns it after joining: parsed from the joined text.
fn joined_item(id: &str, body: &str) -> Item {
    item_with(id, 1, |i| {
        i.body = body.into();
        i.types = vec!["heading".into()];
        i.properties = [("tags".to_string(), ["joined"].into())].into();
    })
}

/// The answer of the server to the batch of a join that wrote only the joined item
fn joined(id: &str, body: &str) -> crate::effects::ApiResult<ApiOutput> {
    batched(vec![joined_item(id, body)])
}

fn batched(items: Vec<Item>) -> crate::effects::ApiResult<ApiOutput> {
    Ok(ApiOutput::Batched(Box::new(Batched {
        items,
        created: Vec::new(),
        names: Default::default(),
    })))
}

/// What the view of an item renders and styles itself from: its body, which the core parses,
/// and what the server found in it.
fn shown_parse(
    h: &Harness,
    item_id: &str,
) -> (String, Vec<String>, Option<crate::model::PropertyValue>) {
    let rows = h.view().outline.rows;
    let row = rows.iter().find(|r| r.item.id == item_id).unwrap();
    (
        row.item.body.clone(),
        row.item.types.clone(),
        row.item.properties.get("tags").cloned(),
    )
}

// 行頭での Backspace の直後に下の項目へ移動しても、上の項目は結合後の内容で表示される。
#[test]
fn the_item_above_shows_the_joined_text_after_backspace_and_moving_away() {
    let mut h = harness();
    h.api.answer_next("ApplyBatch", joined("a", "hello world"));
    h.send(Event::BackspaceAtStart {
        item_id: "b".into(),
    });
    h.send(Event::NavigateDown {
        item_id: "a".into(),
        cursor: 0,
    });
    assert!(!h.model.state.is_editing("a"));
    assert_eq!(
        shown_parse(&h, "a"),
        (
            "hello world".to_string(),
            vec!["heading".to_string()],
            Some(["joined"].into())
        )
    );
}

// 行末での Delete の直後に下の項目へ移動しても、取り込んだ項目は結合後の内容で表示される。
#[test]
fn the_item_shows_the_joined_text_after_delete_and_moving_away() {
    let mut h = harness();
    h.api.answer_next("ApplyBatch", joined("a", "hello world"));
    h.send(Event::DeleteAtEnd {
        item_id: "a".into(),
    });
    h.send(Event::NavigateDown {
        item_id: "a".into(),
        cursor: 0,
    });
    assert!(!h.model.state.is_editing("a"));
    assert_eq!(shown_parse(&h, "a").0, "hello world");
}

// 先頭の項目では行頭での Backspace が何もしない。
#[test]
fn backspace_does_nothing_for_the_first_item() {
    let mut h = harness();
    h.send(Event::BackspaceAtStart {
        item_id: "a".into(),
    });
    assert_eq!(h.bodies().len(), 3);
    assert!(h.api.calls.is_empty());
}

// トランスクルージョン項目は行頭での Backspace で結合されて消えることがない。
#[test]
fn backspace_does_not_merge_a_transclusion_item_away() {
    let mut h = Harness::with_items(vec![
        item("a", 1, "a"),
        item_with("t", 1, |i| i.transclude_item_id = Some("src".into())),
    ]);
    h.send(Event::BackspaceAtStart {
        item_id: "t".into(),
    });
    assert_eq!(h.items_ids(), ["a", "t"]);
}

// ジャーナルの日の先頭項目は行頭での Backspace で上の日に結合されない。
#[test]
fn backspace_does_not_merge_the_first_item_of_a_journal_day_into_the_day_above() {
    let day = |id: &str, page: &str, name: &str| {
        item_with(id, 1, |i| {
            i.page_id = page.into();
            i.name = name.into();
            i.item_type = "journal".into();
            i.body = id.into();
        })
    };
    let mut h = Harness::with_items(vec![
        day("x", "p1", "2026-02-10"),
        day("y", "p2", "2026-02-09"),
    ]);
    h.send(Event::BackspaceAtStart {
        item_id: "y".into(),
    });
    assert_eq!(h.items_ids(), ["x", "y"]);
}

// 行末での Delete で下の項目が連結されて削除され、結合位置にカーソルを戻す Undo が記録される。
// サーバーには、この項目の本文の更新と、下の項目の削除を、1つのbatchで送る。
#[test]
fn delete_appends_the_item_below_and_deletes_it() {
    let mut h = harness();
    h.send(Event::DeleteAtEnd {
        item_id: "a".into(),
    });
    assert_eq!(h.bodies(), ["a=hello world", "c=!"]);
    assert_eq!(
        batch_calls(&h.api),
        [vec![update("a", "hello world"), delete("b")]]
    );
    assert!(!h.api.called("UpdateItem"));
    assert!(!h.api.called("DeleteItems"));
    let entry = h.model.undo.pop_undo().unwrap();
    assert_eq!(entry.label, "delete");
    assert_eq!(entry.cursor_after.unwrap().position, "hello".len());
}

// 最後の項目では行末での Delete が何もしない。
#[test]
fn delete_does_nothing_for_the_last_item() {
    let mut h = harness();
    h.send(Event::DeleteAtEnd {
        item_id: "c".into(),
    });
    assert_eq!(h.bodies().len(), 3);
}

// 下の項目がトランスクルージョンなら、行末での Delete はそれを取り込まない。
#[test]
fn delete_does_not_merge_a_transclusion_item_below_away() {
    let mut h = Harness::with_items(vec![
        item("a", 1, "a"),
        item_with("t", 1, |i| i.transclude_item_id = Some("src".into())),
    ]);
    h.send(Event::DeleteAtEnd {
        item_id: "a".into(),
    });
    assert_eq!(h.items_ids(), ["a", "t"]);
    assert!(h.api.calls.is_empty());
}

// トランスクルージョンは、文を受け取る側にもならない。その下の項目の行頭での Backspace も、トランスクルージョンの行末での Delete も、サーバーに何も送らない。サーバーは、どちらの結合も断る。
#[test]
fn nothing_is_joined_into_a_transclusion_and_nothing_is_sent() {
    let keys = [
        (
            "Backspace",
            Event::BackspaceAtStart {
                item_id: "b".into(),
            },
        ),
        (
            "Delete",
            Event::DeleteAtEnd {
                item_id: "t".into(),
            },
        ),
    ];
    for (name, key) in keys {
        let mut h = Harness::with_items(vec![
            item_with("t", 1, |i| i.transclude_item_id = Some("src".into())),
            item("b", 1, "b"),
        ]);
        h.send(key);
        assert_eq!(h.items_ids(), ["t", "b"]);
        assert!(h.api.calls.is_empty(), "{name}: {:?}", h.api.calls);
        assert!(!h.model.key_relay.is_holding());
    }
}

// ジャーナルの日の最後の項目は、行末での Delete で下の日の項目を取り込まない。
#[test]
fn delete_does_not_merge_the_first_item_of_the_journal_day_below() {
    let day = |id: &str, page: &str, name: &str| {
        item_with(id, 1, |i| {
            i.page_id = page.into();
            i.name = name.into();
            i.item_type = "journal".into();
            i.body = id.into();
        })
    };
    let mut h = Harness::with_items(vec![
        day("x", "p1", "2026-02-10"),
        day("y", "p2", "2026-02-09"),
    ]);
    h.send(Event::DeleteAtEnd {
        item_id: "x".into(),
    });
    assert_eq!(h.items_ids(), ["x", "y"]);
    assert!(h.api.calls.is_empty());
}

/// A1, A2, A3 in this order, with A2 transcluded by an item on another page.
fn with_a2_transcluded(confirm: bool) -> Harness {
    let mut h = Harness::with_items(vec![
        item("a1", 1, "one"),
        item("a2", 1, "two"),
        item("a3", 1, "three"),
    ]);
    h.confirm = confirm;
    h.api.answer_next(
        "TranscludedItems",
        Ok(ApiOutput::ItemIds(vec!["a2".into()])),
    );
    h
}

fn asked(h: &Harness) -> bool {
    h.ui.iter()
        .any(|op| matches!(op, UiOp::ConfirmDestructive(m) if m.contains("transcluded")))
}

fn focus(h: &Harness) -> (String, Option<usize>) {
    let request = h.model.state.focus_request().expect("a focus request");
    (request.item_id.clone(), request.cursor)
}

// 他の項目からトランスクルードされている A2 の先頭で Backspace を押すと、確認の後に A1 へ結合される。
#[test]
fn backspace_at_the_start_of_a_transcluded_item_joins_it_after_an_ok() {
    let mut h = with_a2_transcluded(true);
    h.send(Event::BackspaceAtStart {
        item_id: "a2".into(),
    });

    assert!(asked(&h));
    assert_eq!(h.bodies(), ["a1=onetwo", "a3=three"]);
    assert_eq!(merge_calls(&h.api), [("a2".into(), "a1".into())]);
}

// 確認でキャンセルすると A2 は残り、カーソルは A2 の先頭に戻る。キーの保留は終わる。
#[test]
fn a_cancel_to_backspace_keeps_the_transcluded_item_and_the_cursor_at_its_start() {
    let mut h = with_a2_transcluded(false);
    h.send(Event::BackspaceAtStart {
        item_id: "a2".into(),
    });

    assert!(asked(&h));
    assert_eq!(h.bodies(), ["a1=one", "a2=two", "a3=three"]);
    assert!(merge_calls(&h.api).is_empty());
    assert_eq!(focus(&h), ("a2".into(), Some(0)));
    assert!(!h.model.key_relay.is_holding());
}

// A1 の末尾で Delete を押すと、トランスクルードされている A2 を取り込む前に確認する。キャンセルなら A1 の末尾に戻る。
#[test]
fn delete_at_the_end_asks_before_taking_in_a_transcluded_item_below() {
    let mut h = with_a2_transcluded(false);
    h.send(Event::DeleteAtEnd {
        item_id: "a1".into(),
    });

    assert!(asked(&h));
    assert_eq!(h.bodies(), ["a1=one", "a2=two", "a3=three"]);
    assert!(merge_calls(&h.api).is_empty());
    assert_eq!(focus(&h), ("a1".into(), Some(3)));
}

// 確認で OK なら、A1 の末尾での Delete は A2 を取り込む。
#[test]
fn delete_at_the_end_takes_in_a_transcluded_item_below_after_an_ok() {
    let mut h = with_a2_transcluded(true);
    h.send(Event::DeleteAtEnd {
        item_id: "a1".into(),
    });

    assert!(asked(&h));
    assert_eq!(h.bodies(), ["a1=onetwo", "a3=three"]);
    assert_eq!(merge_calls(&h.api), [("a2".into(), "a1".into())]);
}

// 消える項目がトランスクルードされていなければ、確認なしに結合される。
#[test]
fn a_join_of_an_item_nothing_transcludes_asks_nothing() {
    let mut h = harness();
    h.confirm = false;
    h.send(Event::DeleteAtEnd {
        item_id: "a".into(),
    });

    assert!(h.api.called("TranscludedItems"));
    assert!(!asked(&h));
    assert_eq!(h.bodies(), ["a=hello world", "c=!"]);
}

// 結合しない場面では、サーバーに尋ねもしない。
#[test]
fn no_question_goes_to_the_server_where_nothing_is_joined() {
    let mut h = harness();
    h.send(Event::BackspaceAtStart {
        item_id: "a".into(),
    });
    h.send(Event::DeleteAtEnd {
        item_id: "c".into(),
    });

    assert!(!h.api.called("TranscludedItems"));
}

/// a, then b with its child b1 and its grandchild b2, and c. b1 is collapsed: b2 is hidden.
fn with_descendants() -> Harness {
    Harness::with_items(vec![
        item("a", 1, "up"),
        item("b", 1, "down"),
        item_with("b1", 2, |i| {
            i.body = "child".into();
            i.collapsed = true;
        }),
        item("b2", 3, "grandchild"),
        item("c", 1, "next"),
    ])
}

// 子を持つ項目を行頭の Backspace で上に結合すると、batchは「上の項目の更新、子孫の移動、項目の削除」になる。子孫は、隠れた孫も含めて、消える項目のすぐ前へレベルを変えずに移る（ADR 102）。
#[test]
fn backspace_on_an_item_with_descendants_moves_them_right_before_it_and_then_deletes_it() {
    let mut h = with_descendants();
    h.send(Event::BackspaceAtStart {
        item_id: "b".into(),
    });
    assert_eq!(
        batch_calls(&h.api),
        [vec![
            update("a", "updown"),
            move_after(&["b1", "b2"], "a"),
            delete("b")
        ]]
    );
    assert_eq!(
        h.outline(),
        ["a:1=updown", "b1:2=child", "b2:3=grandchild", "c:1=next"]
    );
}

// 行末の Delete で、子を持つ下の項目を取り込むときも、子孫を下の項目のすぐ前へ移してから、下の項目を消す。
#[test]
fn delete_taking_in_an_item_with_descendants_moves_them_right_before_it_and_then_deletes_it() {
    let mut h = with_descendants();
    h.send(Event::DeleteAtEnd {
        item_id: "a".into(),
    });
    assert_eq!(
        batch_calls(&h.api),
        [vec![
            update("a", "updown"),
            move_after(&["b1", "b2"], "a"),
            delete("b")
        ]]
    );
    assert_eq!(
        h.outline(),
        ["a:1=updown", "b1:2=child", "b2:3=grandchild", "c:1=next"]
    );
}

// 消える項目が開いた親の最初の子なら、その子孫は親のすぐ後ろへ移る。消える項目の直前の項目が親だからである。
#[test]
fn the_descendants_of_a_first_child_go_right_after_its_parent() {
    let mut h = Harness::with_items(vec![
        item("p", 1, "parent"),
        item("b", 2, "first"),
        item("b1", 3, "deep"),
        item("s", 2, "second"),
    ]);
    h.send(Event::BackspaceAtStart {
        item_id: "b".into(),
    });
    assert_eq!(
        batch_calls(&h.api),
        [vec![
            update("p", "parentfirst"),
            move_after(&["b1"], "p"),
            delete("b")
        ]]
    );
    assert_eq!(h.outline(), ["p:1=parentfirst", "b1:3=deep", "s:2=second"]);
}

/// What the server answers to the batch of a join of b into a: the joined item, and b's
/// descendants at the indexes right after a
fn moved_below_a() -> crate::effects::ApiResult<ApiOutput> {
    batched(vec![
        item("a", 1, "updown"),
        item_with("b1", 2, |i| {
            i.body = "child".into();
            i.collapsed = true;
            i.idx = "a1".into();
        }),
        item_with("b2", 3, |i| {
            i.body = "grandchild".into();
            i.idx = "a2".into();
        }),
    ])
}

// 結合の Undo の記録には、子孫の移動も入る。Undo で消えた項目が戻り、子孫はその下に戻る。
#[test]
fn an_undo_of_a_join_puts_the_descendants_back_below_the_item_that_came_back() {
    let mut h = with_descendants();
    h.api.answer_next("ApplyBatch", moved_below_a());
    h.send(Event::BackspaceAtStart {
        item_id: "b".into(),
    });

    h.send(Event::Undo);

    assert_eq!(
        h.outline(),
        [
            "a:1=up",
            "b:1=down",
            "b1:2=child",
            "b2:3=grandchild",
            "c:1=next"
        ]
    );
    let undo = batch_calls(&h.api).pop().unwrap();
    assert!(
        undo.iter()
            .any(|op| matches!(op, BatchOpInput::Move { ids, position, .. }
                if ids == &["b1", "b2"] && position == &ItemPosition::after("b"))),
        "{undo:?}"
    );
}

// 子を持つ項目の結合の Redo は、子孫を移してから項目を消す。子孫が残る項目の削除をサーバーが断らないためである（ADR 102）。
#[test]
fn a_redo_of_a_join_moves_the_descendants_before_it_deletes_the_item() {
    let mut h = with_descendants();
    h.api.answer_next("ApplyBatch", moved_below_a());
    h.send(Event::BackspaceAtStart {
        item_id: "b".into(),
    });
    h.send(Event::Undo);
    h.send(Event::Redo);

    let redo = batch_calls(&h.api).pop().unwrap();
    let moved = redo
        .iter()
        .position(|op| matches!(op, BatchOpInput::Move { ids, .. } if ids == &["b1", "b2"]));
    let deleted = redo.iter().position(|op| op == &delete("b"));
    assert!(
        matches!((moved, deleted), (Some(m), Some(d)) if m < d),
        "{redo:?}"
    );
    assert_eq!(
        h.outline(),
        ["a:1=updown", "b1:2=child", "b2:3=grandchild", "c:1=next"]
    );
}

// つないだ本文が2つのブロックになると、上の項目は最初のブロックを持ち、後ろのブロックは新しい項目になる。新しい項目は、項目から分けた項目の置き場所（上の項目のすぐ下）に入る（ADR 098）。
#[test]
fn a_joined_body_of_two_blocks_is_split_into_items() {
    let mut h = Harness::with_items(vec![item("a", 1, "para"), item("b", 1, "\n# Head")]);
    h.send(Event::BackspaceAtStart {
        item_id: "b".into(),
    });
    assert_eq!(
        batch_calls(&h.api),
        [vec![
            update("a", "para"),
            delete("b"),
            BatchOpInput::Insert {
                name: Some("$merge2".into()),
                page_id: "page1".into(),
                position: ItemPosition::after("a"),
                level: 1,
                body: "# Head".into(),
                transclude_item_id: None,
                properties: Default::default(),
            }
        ]]
    );
    assert_eq!(h.bodies(), ["a=para", "inserted1=# Head"]);
    assert_eq!(focus(&h), ("a".into(), Some(4)));
}

// つなぎ目が後ろのブロックにあれば、カーソルはそのブロックの新しい項目に置かれる。
#[test]
fn the_cursor_goes_to_the_new_item_when_the_texts_meet_in_a_later_block() {
    let mut h = Harness::with_items(vec![item("a", 1, "para\n"), item("b", 1, "# Head")]);
    h.send(Event::BackspaceAtStart {
        item_id: "b".into(),
    });
    assert_eq!(h.bodies(), ["a=para", "inserted1=# Head"]);
    assert_eq!(focus(&h), ("inserted1".into(), Some(0)));
}

// 結合の Undo で、後ろのブロックから作った項目は消え、2つの項目は元の本文に戻る。
#[test]
fn an_undo_of_a_join_split_into_items_takes_the_new_items_back() {
    let mut h = Harness::with_items(vec![item("a", 1, "para"), item("b", 1, "\n# Head")]);
    h.send(Event::BackspaceAtStart {
        item_id: "b".into(),
    });
    h.send(Event::Undo);
    assert_eq!(h.bodies(), ["a=para", "b=\n# Head"]);
}

// 結合した本文が閉じていないブロックで終われば、結合はせず、理由を知らせる。サーバーには何も送らず、2つの項目はそのまま残る。閉じる記号を足すと、後ろの本文がブロックの中身になってしまう（ADR 050）。
#[test]
fn a_join_that_leaves_a_block_unclosed_is_not_made_and_the_user_is_told() {
    let mut h = Harness::with_items(vec![item("a", 1, "```\ncode\n```"), item("b", 1, "after")]);
    h.send(Event::BackspaceAtStart {
        item_id: "b".into(),
    });
    assert!(!h.api.called("ApplyBatch"));
    assert_eq!(h.bodies(), ["a=```\ncode\n```", "b=after"]);
    assert_eq!(h.alerts().len(), 1);
    assert!(!h.model.key_relay.is_holding());
    assert!(h.model.undo.pop_undo().is_none());
}

// 閉じていないブロックで結合しないとき、打ったばかりでまだ保存していない文は、そのまま自動保存される。
#[test]
fn a_join_not_made_for_an_unclosed_block_keeps_the_auto_save_of_the_typed_text() {
    let mut h = Harness::with_items(vec![item("a", 1, "```\ncode\n```"), item("b", 1, "after")]);
    typed(&mut h, "b", "after?");
    h.send(Event::BackspaceAtStart {
        item_id: "b".into(),
    });
    h.fire_timers();
    assert_eq!(
        update_calls(&h.api),
        [("b".to_string(), Some("after?".to_string()))]
    );
}

/// An item of the source page "src" that a transclusion shows
fn on_source(id: &str, level: i32, body: &str) -> Item {
    item_with(id, level, |i| {
        i.page_id = "src".into();
        i.body = body.into();
    })
}

// トランスクルージョンが見せている項目どうしの結合も、子孫を元のページで消える項目のすぐ前へ移す。つないだ本文の後ろのブロックは元のページの項目になり、ページを読み直す。つなぎ目がその新しい項目にあっても、まだ画面にないので、カーソルはつないだ項目の末尾に置く。
#[test]
fn a_join_inside_a_transclusion_moves_the_descendants_on_the_source_page_and_reads_it_again() {
    let root = item_with("root", 1, |i| {
        i.transclude_item_id = Some("s".into());
        i.body = "shown".into();
    });
    let mut h = Harness::with_items(vec![root]);
    let mut trees = TranscludedTrees::new();
    trees.insert(
        "s".into(),
        vec![
            on_source("s", 1, "shown"),
            on_source("c1", 2, "para\n"),
            on_source("c2", 2, "# Head"),
            on_source("g", 3, "deep"),
        ],
    );
    // Another transclusion of the page: its tree does not hold the items joined
    trees.insert("a".into(), vec![on_source("a", 1, "another")]);
    h.model.state.set_transcluded_trees(trees);

    h.send(Event::BackspaceAtStart {
        item_id: "c2".into(),
    });

    assert_eq!(
        batch_calls(&h.api)[0],
        [
            update("c1", "para"),
            BatchOpInput::Move {
                ids: vec!["g".into()],
                page_id: "src".into(),
                position: ItemPosition::after("c1"),
            },
            delete("c2"),
            BatchOpInput::Insert {
                name: Some("$merge2".into()),
                page_id: "src".into(),
                position: ItemPosition::after("c1"),
                level: 2,
                body: "# Head".into(),
                transclude_item_id: None,
                properties: Default::default(),
            }
        ]
    );
    assert_eq!(focus(&h), ("c1".into(), Some(4)));
    assert!(h.api.called("GetPageById"));
}
