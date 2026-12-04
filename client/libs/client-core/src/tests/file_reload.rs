//! Reloading the shown page when its Markdown file changes on disk.

use crate::app::Event;
use crate::effects::ApiOp;
use crate::harness::op_name;
use crate::harness::{batch_calls, create_calls, item, typed, update_calls, Harness};
use crate::model::PageWithItems;
use crate::model::{BatchOpInput, ItemPosition};
use crate::ops::file_reload::AskedAt;
use crate::rest::ClientId;

/// The server tells that the Markdown file of the shown page changed on disk.
fn file_changed(h: &mut Harness) {
    h.send(Event::Sse(crate::effects::SseEvent::Message(
        r#"{"type":"pagesUpdated","pageId":"page1","source":"file"}"#.into(),
    )));
}

/// The next reading of the page answers with these items, as the server has them now.
fn server_has(h: &mut Harness, items: Vec<crate::model::Item>) {
    h.api.answer_next(
        "GetPageById",
        Ok(crate::effects::ApiOutput::Page(PageWithItems {
            items,
            ..Default::default()
        })),
    );
}

// 編集中でも、ファイルの変更の知らせでページはすぐに読み直され、ほかの項目はサーバーの版になる。カーソルはほぼいつもどこかの項目にあるので、編集の終わりを待つと変更が出ない（#731）。
#[test]
fn a_file_change_while_editing_shows_the_other_items_as_the_server_has_them() {
    let mut h = Harness::with_items(vec![item("a", 1, ""), item("b", 1, "old")]);
    h.model.state.add_editing_item("a");
    server_has(
        &mut h,
        vec![item("a", 1, ""), item("b", 1, "from the file")],
    );

    file_changed(&mut h);

    assert_eq!(h.bodies(), ["a=", "b=from the file"]);
}

// 打っていない編集中の項目は、サーバーの版の本文になり、カーソルは本文の長さに収まる。
#[test]
fn an_edited_item_not_typed_into_takes_the_server_body_and_the_cursor_stays_inside_it() {
    let mut h = Harness::with_items(vec![item("a", 1, "0123456789")]);
    h.model.state.add_editing_item("a");
    h.model.state.set_focused_item("a", Some(10));
    server_has(&mut h, vec![item("a", 1, "abc")]);

    file_changed(&mut h);

    assert_eq!(h.bodies(), ["a=abc"]);
    assert_eq!(h.focus_cursor(), Some(3));
    assert_eq!(h.focused_editor_requests(), [Some("a".to_string())]);
}

// 打っていない編集中の項目の本文が変わっても、カーソルが新しい本文の中にあれば、同じ位置に残る。
#[test]
fn the_cursor_inside_the_new_body_stays_where_it_was() {
    let mut h = Harness::with_items(vec![item("a", 1, "0123456789")]);
    h.model.state.add_editing_item("a");
    h.model.state.set_focused_item("a", Some(1));
    server_has(&mut h, vec![item("a", 1, "abc")]);

    file_changed(&mut h);

    assert_eq!(h.focus_cursor(), Some(1));
}

// 打っていない編集中の項目の本文が読み直しで変わっても、コアは入力欄を開き直さない。本文は行で届き、シェルが番号で比べて入力欄を書き換える。カーソルはシェルのまま（ADR 104 決定1、#1614）。
#[test]
fn a_changed_body_of_an_untouched_edit_comes_as_a_row_and_no_order() {
    let mut h = Harness::with_items(vec![item("a", 1, "0123456789")]);
    h.model.state.add_editing_item("a");
    h.model.state.set_focused_item("a", Some(1));
    let before = h.model.state.focus_request().cloned();
    server_has(&mut h, vec![item("a", 1, "abc")]);

    file_changed(&mut h);

    assert_eq!(h.bodies(), ["a=abc"]);
    assert_eq!(h.focused_editor_requests(), Vec::<Option<String>>::new());
    assert_eq!(h.model.state.focus_request().cloned(), before);
}

// 打っている編集中の項目は、読み直しでも手元の本文を残す。
#[test]
fn an_edited_item_typed_into_keeps_its_typed_body() {
    let mut h = Harness::with_items(vec![item("a", 1, ""), item("b", 1, "old")]);
    typed(&mut h, "a", "typed here");
    server_has(
        &mut h,
        vec![item("a", 1, "from the file"), item("b", 1, "from the file")],
    );

    file_changed(&mut h);

    assert_eq!(h.bodies(), ["a=typed here", "b=from the file"]);
}

// 編集を閉じたが保存していない打ちかけの項目も、読み直しで手元の本文を残す。
#[test]
fn an_item_left_with_unsaved_typing_keeps_its_typed_body() {
    let mut h = Harness::with_items(vec![item("a", 1, "")]);
    typed(&mut h, "a", "typed here");
    h.model.state.remove_editing_item("a");
    server_has(&mut h, vec![item("a", 1, "from the file")]);

    file_changed(&mut h);

    assert_eq!(h.bodies(), ["a=typed here"]);
}

// 打っていない編集中の項目がサーバーの版で消えていたら、画面から消え、編集の印が外れ、前の項目にフォーカスが移る。
#[test]
fn an_edited_item_not_typed_into_that_the_server_lost_goes_and_the_focus_moves_up() {
    let mut h = Harness::with_items(vec![item("a", 1, "a"), item("b", 1, "b")]);
    h.model.state.add_editing_item("b");
    h.model.state.set_focused_item("b", Some(1));
    server_has(&mut h, vec![item("a", 1, "a")]);

    file_changed(&mut h);

    assert_eq!(h.bodies(), ["a=a"]);
    assert!(!h.model.state.is_editing("b"));
    assert_eq!(h.model.state.focused_item_id(), Some("a"));
}

// 打っている編集中の項目がサーバーの版で消えていたら、idを渡さずに、手元の並びの前の項目の後に新しい項目として作られる。別の端末が消した項目を、同じidで生き返らせない（ADR 098）。
#[test]
fn an_edited_item_typed_into_that_the_server_lost_is_made_as_a_new_item_after_the_item_before_it() {
    let mut h = lost_while_typed("typed here");

    file_changed(&mut h);

    assert_eq!(
        create_calls(&h.api),
        [(
            "page1".to_string(),
            "after:a".to_string(),
            2,
            "typed here".to_string(),
        )]
    );
}

// 新しいidが返ると、項目はそのidになり、同じ場所に残る。打ちかけの文、編集中の印、フォーカス、カーソルの位置は変わらない。
#[test]
fn the_new_item_takes_the_new_id_in_the_same_place_with_the_typing_and_the_cursor() {
    let mut h = lost_while_typed("typed here");

    file_changed(&mut h);

    assert_eq!(h.outline(), ["a:1=a", "new1:2=typed here", "c:1=c"]);
    assert!(h.model.state.is_editing("new1"));
    assert!(!h.model.state.is_editing("b"));
    assert_eq!(h.model.state.focused_item_id(), Some("new1"));
    let request = h.model.state.focus_request().unwrap();
    assert_eq!(
        (request.item_id.as_str(), request.cursor),
        ("new1", Some(4))
    );
}

// 新しいidが返ったあとに打った文は、新しいidに保存される。未保存の印も新しいidに移る。
#[test]
fn the_typing_after_the_new_id_came_is_saved_to_the_new_id() {
    let mut h = lost_while_typed("typed here");
    file_changed(&mut h);

    typed(&mut h, "new1", "typed here and more");
    h.fire_timers();

    assert_eq!(
        update_calls(&h.api),
        [("new1".to_string(), Some("typed here and more".to_string()))]
    );
    assert!(h.model.edits.dirty_item_ids.contains("new1"));
    assert!(!h.model.edits.dirty_item_ids.contains("b"));
}

// 作成の答えを待つ間に打った文は、古いidへは保存されない。答えが来てから、新しいidへ保存される。
#[test]
fn the_typing_while_the_new_item_is_made_is_saved_to_the_new_id_after_the_answer() {
    let mut h = lost_while_typed("typed here");
    h.hold("CreateItem");
    file_changed(&mut h);

    typed(&mut h, "b", "typed here and more");
    h.fire_timers();
    assert!(update_calls(&h.api).is_empty());

    h.release_held();
    h.fire_timers();
    assert_eq!(
        update_calls(&h.api),
        [("new1".to_string(), Some("typed here and more".to_string()))]
    );
    assert_eq!(
        h.outline(),
        ["a:1=a", "new1:2=typed here and more", "c:1=c"]
    );
}

// 作成の答えを待つ間に編集を終えても、古いidへは保存されない。答えが来てから、新しいidへ保存され、編集が閉じる。
#[test]
fn an_edit_ended_while_the_new_item_is_made_is_saved_to_the_new_id_after_the_answer() {
    let mut h = lost_while_typed("typed here");
    h.hold("CreateItem");
    file_changed(&mut h);
    typed(&mut h, "b", "typed here and more");

    h.send(Event::EditFinished {
        item_id: "b".into(),
    });
    assert!(update_calls(&h.api).is_empty());

    h.release_held();
    assert_eq!(
        update_calls(&h.api),
        [("new1".to_string(), Some("typed here and more".to_string()))]
    );
    assert!(!h.model.state.is_editing("new1"));
}

// 作成の答えを待つ間に矢印で次の項目へ移っても、古いidへは保存されない。答えが来てから、新しいidへ保存され、次の項目の編集に移る。保存は、ほかの道と同じく答えを待つ（ADR 104）。
#[test]
fn an_arrow_out_of_the_item_while_it_is_made_saves_to_the_new_id_after_the_answer() {
    let mut h = lost_while_typed("typed here");
    h.hold("CreateItem");
    file_changed(&mut h);
    typed(&mut h, "b", "typed here and more");

    h.send(Event::NavigateDown {
        item_id: "b".into(),
        cursor: 0,
    });
    assert!(update_calls(&h.api).is_empty());

    h.release_held();
    assert_eq!(
        update_calls(&h.api),
        [("new1".to_string(), Some("typed here and more".to_string()))]
    );
    assert!(h.model.state.is_editing("c"));
}

// 作成の答えを待つ間にアプリを閉じても、古いidへは保存されない。答えが来てから、新しいidへ保存される。
#[test]
fn closing_while_the_new_item_is_made_saves_to_the_new_id_after_the_answer() {
    let mut h = lost_while_typed("typed here");
    h.hold("CreateItem");
    file_changed(&mut h);
    typed(&mut h, "b", "typed here and more");

    h.send(Event::Closing);
    assert!(update_calls(&h.api).is_empty());

    h.release_held();
    assert_eq!(
        update_calls(&h.api),
        [("new1".to_string(), Some("typed here and more".to_string()))]
    );
}

// 作成の答えを待つ間にアプリを閉じると、閉じてよいと伝えるのは、待たせた保存が新しいidで送られ、その答えが来たあとである（#1418、ADR 104）。
#[test]
fn closing_while_the_new_item_is_made_may_close_after_the_held_save_is_answered() {
    let mut h = lost_while_typed("typed here");
    h.hold("CreateItem");
    file_changed(&mut h);
    typed(&mut h, "b", "typed here and more");

    h.send(Event::Closing);
    assert_eq!(h.closes, 0);

    h.release_held();
    assert_eq!(h.closes, 1);
}

// サーバーが作成を断ったら、項目は古いidのまま、打ちかけの文と編集を残す。次の読み直しで、もう一度新しい項目として作られる。
#[test]
fn a_refused_make_keeps_the_typing_and_the_next_reload_makes_it_again() {
    let mut h = lost_while_typed("typed here");
    h.api.fail_next("CreateItem", "refused");

    file_changed(&mut h);
    assert_eq!(h.outline(), ["a:1=a", "b:2=typed here", "c:1=c"]);
    assert!(h.model.state.is_editing("b"));

    server_has(&mut h, vec![item("a", 1, "a"), item("c", 1, "c")]);
    file_changed(&mut h);
    assert_eq!(create_calls(&h.api).len(), 2);
    assert_eq!(h.outline(), ["a:1=a", "new1:2=typed here", "c:1=c"]);
}

// 作成の答えを待つ間に項目の字下げを変えても、古いidへは送られない。答えが来てから、新しいidで送られる（#1545）。
#[test]
fn a_change_of_level_while_the_new_item_is_made_goes_to_the_new_id_after_the_answer() {
    let mut h = lost_while_typed("typed here");
    h.hold("CreateItem");
    file_changed(&mut h);

    h.send(Event::Outdent {
        item_id: "b".into(),
    });
    assert!(!h.api.called("ShiftItemLevels"));

    h.release_held();
    let shifted: Vec<&ApiOp> = h.api.calls_named("ShiftItemLevels");
    assert!(
        matches!(shifted[..], [ApiOp::ShiftItemLevels { ref item_ids, .. }] if item_ids == &["new1".to_string()])
    );
}

// 作成の答えを待つ間にページを読み直すことになっても、読み直しは答えを待ち、待たせたほかの要求のあとに送られる。読み直しが先に届くと、古い本文が返るためである（ADR 104）。
#[test]
fn a_reload_while_the_new_item_is_made_waits_behind_the_requests_held_before_it() {
    let mut h = lost_while_typed("typed here");
    h.hold("CreateItem");
    file_changed(&mut h);
    let reads = h.api.calls_named("GetPageById").len();

    h.send(Event::Outdent {
        item_id: "b".into(),
    });
    file_changed(&mut h);
    assert_eq!(h.api.calls_named("GetPageById").len(), reads);

    h.release_held();
    assert_eq!(
        calls_after_the_make(&h)[..2],
        ["ShiftItemLevels", "GetPageById"]
    );
}

// サーバーが作成を断ったら、待たせた要求のうち、その項目のidを含むものは捨て、ほかの要求は順に送る（ADR 104）。
#[test]
fn a_refused_make_drops_the_held_requests_with_the_item_and_sends_the_others() {
    let mut h = lost_while_typed("typed here");
    h.hold("CreateItem");
    h.api.fail_next("CreateItem", "refused");
    file_changed(&mut h);

    h.send(Event::Outdent {
        item_id: "b".into(),
    });
    file_changed(&mut h);
    h.release_held();

    assert!(!h.api.called("ShiftItemLevels"));
    assert_eq!(calls_after_the_make(&h).first(), Some(&"GetPageById"));
}

/// The names of the calls sent after the item was made again, in their order.
fn calls_after_the_make(h: &Harness) -> Vec<&'static str> {
    (h.api.calls.iter().map(op_name))
        .skip_while(|name| *name != "CreateItem")
        .skip(1)
        .collect()
}

// 新しいidが返ると、シェルがその項目の本文に付けた最後の番号は、新しいidの行に移る（ADR 104）。
#[test]
fn the_last_number_of_the_body_moves_to_the_new_id() {
    let mut h = lost_while_typed("typed here");
    h.send(Event::BodyChanged {
        item_id: "b".into(),
        body: "typed here".into(),
        now_ms: 0,
        told: 4,
    });

    file_changed(&mut h);

    let rows = h.view().outline.rows;
    let told = rows.iter().find(|row| row.item.id == "new1").unwrap().told;
    assert_eq!(told, 4);
}

// 新しいidが返ったあとに、シェルが古いidで本文を伝えても、本文は新しいidに保存され、番号も新しいidの行に付く（#1612）。
#[test]
fn a_body_told_with_the_old_id_after_the_new_id_came_goes_to_the_new_id() {
    let mut h = lost_while_typed("typed here");
    file_changed(&mut h);

    h.send(Event::BodyChanged {
        item_id: "b".into(),
        body: "typed here and more".into(),
        now_ms: 0,
        told: 5,
    });
    h.fire_timers();

    assert_eq!(
        update_calls(&h.api),
        [("new1".to_string(), Some("typed here and more".to_string()))]
    );
    assert_eq!(h.model.edits.told.get("new1"), Some(&5));
    assert!(!h.model.edits.told.contains_key("b"));
}

// 古いidで届いた打鍵も同じく、新しいidに保存され、番号も新しいidに付く（#1612）。
#[test]
fn a_typing_told_with_the_old_id_after_the_new_id_came_goes_to_the_new_id() {
    let mut h = lost_while_typed("typed here");
    file_changed(&mut h);

    h.send(Event::Typed {
        item_id: "b".into(),
        body: "typed here!".into(),
        cursor: 11,
        now_ms: 0,
        told: 5,
    });
    h.fire_timers();

    assert_eq!(
        update_calls(&h.api),
        [("new1".to_string(), Some("typed here!".to_string()))]
    );
    assert_eq!(h.model.edits.told.get("new1"), Some(&5));
    assert!(!h.model.edits.told.contains_key("b"));
}

// 古いidで届いた編集の求めも、新しいidの項目を編集する（#1612）。
#[test]
fn an_edit_requested_with_the_old_id_after_the_new_id_came_edits_the_new_id() {
    let mut h = lost_while_typed("typed here");
    file_changed(&mut h);
    h.send(Event::EditFinished {
        item_id: "new1".into(),
    });

    h.send(Event::EditRequested {
        item_id: "b".into(),
        place: crate::app::EditPlace::Markdown(0),
    });

    assert!(h.model.state.is_editing("new1"));
    assert!(!h.model.state.is_editing("b"));
}

// 古いidの項目から次の項目へ移ると、新しいidの項目の編集が終わる（#1612）。
#[test]
fn an_editor_switched_from_the_old_id_after_the_new_id_came_ends_the_edit_of_the_new_id() {
    let mut h = lost_while_typed("typed here");
    file_changed(&mut h);

    h.send(Event::EditorSwitched {
        from_id: "b".into(),
        to_id: "c".into(),
        cursor: 0,
    });

    assert!(!h.model.state.is_editing("new1"));
    assert!(h.model.state.is_editing("c"));
}

// 打ちかけの文が2つ以上のブロックなら、作成は1つ目のブロックだけを送る。項目は打った文のまま残り、編集の終わりに、分割のルールで残りのブロックが新しい項目になる（ADR 098）。
#[test]
fn a_lost_typing_of_two_blocks_is_made_with_the_first_block_and_split_when_the_edit_ends() {
    let mut h = lost_while_typed("para\n- item");

    file_changed(&mut h);
    let bodies: Vec<String> = create_calls(&h.api).into_iter().map(|c| c.3).collect();
    assert_eq!(bodies, ["para"]);
    assert_eq!(h.outline(), ["a:1=a", "new1:2=para\n- item", "c:1=c"]);

    h.send(Event::EditFinished {
        item_id: "new1".into(),
    });
    let batch = &batch_calls(&h.api)[0];
    assert!(
        matches!(&batch[0], BatchOpInput::Update { id, body: Some(body), .. } if id == "new1" && body == "para")
    );
    assert!(
        matches!(&batch[1], BatchOpInput::Insert { position, body, .. } if *position == ItemPosition::after("new1") && body == "- item")
    );
}

// 消える前の打ちかけは、新しいidの項目の打ちかけとして取り消せる。取り消しは新しいidへ送られ、カーソルも新しいidの項目に戻る。
#[test]
fn an_undo_of_the_typing_before_the_reload_goes_to_the_new_id() {
    let mut h = lost_while_typed("typed here");
    file_changed(&mut h);

    h.send(Event::Undo);

    assert_eq!(h.outline(), ["a:1=a", "new1:2=", "c:1=c"]);
    let undone = &batch_calls(&h.api)[0];
    assert!(
        matches!(&undone[0], BatchOpInput::Update { id, body: Some(body), .. } if id == "new1" && body.is_empty())
    );
    assert_eq!(h.model.state.focused_item_id(), Some("new1"));
}

// 手元の並びで前にあった項目もサーバーの版になければ、打っている項目はページの最初に新しい項目として作られる。
#[test]
fn a_lost_typed_item_whose_item_before_went_too_is_made_first() {
    let mut h = Harness::with_items(vec![item("a", 1, "a"), item("b", 1, "")]);
    typed(&mut h, "b", "typed here");
    server_has(&mut h, vec![item("c", 1, "c")]);

    file_changed(&mut h);

    let positions: Vec<String> = create_calls(&h.api).into_iter().map(|c| c.1).collect();
    assert_eq!(positions, ["first"]);
    assert_eq!(h.bodies(), ["new1=typed here", "c=c"]);
}

/// The items `a`, `b` and `c`, with `body` typed into `b` and the cursor 4 characters into
/// it. The next reading of the page has lost `b`.
fn lost_while_typed(body: &str) -> Harness {
    let mut h = Harness::with_items(vec![item("a", 1, "a"), item("b", 2, ""), item("c", 1, "c")]);
    typed(&mut h, "b", body);
    h.model.state.set_focused_item("b", Some(4));
    server_has(&mut h, vec![item("a", 1, "a"), item("c", 1, "c")]);
    h
}

// 打っている項目も、字下げと並びはサーバーの版になる。残すのは本文だけである。
#[test]
fn a_typed_item_takes_its_level_and_place_from_the_server() {
    let mut h = Harness::with_items(vec![item("a", 1, ""), item("b", 1, "b")]);
    typed(&mut h, "a", "typed here");
    server_has(
        &mut h,
        vec![item("b", 1, "b"), item("a", 2, "from the file")],
    );

    file_changed(&mut h);

    assert_eq!(h.outline(), ["b:1=b", "a:2=typed here"]);
    assert!(create_calls(&h.api).is_empty());
}

// 編集していない項目の本文が読み直しで変わっても、エディタは開かない。フォーカスの印が残っていても、カーソルを奪わない。
#[test]
fn a_changed_body_of_an_item_not_edited_opens_no_editor() {
    let mut h = Harness::with_items(vec![item("a", 1, "a")]);
    h.model.state.set_focused_item("a", Some(1));
    server_has(&mut h, vec![item("a", 1, "from the file")]);

    file_changed(&mut h);

    assert_eq!(h.bodies(), ["a=from the file"]);
    assert!(h.focused_editor_requests().is_empty());
}

// 打っていない編集中の項目が最初の項目で、サーバーの版で消えていたら、編集は終わり、どのエディタも開かない。
#[test]
fn a_lost_first_item_not_typed_into_ends_the_edit_and_opens_no_editor() {
    let mut h = Harness::with_items(vec![item("a", 1, "a"), item("b", 1, "b")]);
    h.model.state.add_editing_item("a");
    h.model.state.set_focused_item("a", Some(1));
    server_has(&mut h, vec![item("b", 1, "b")]);

    file_changed(&mut h);

    assert_eq!(h.bodies(), ["b=b"]);
    assert!(h.model.state.editing_item_ids().is_empty());
    assert!(h.focused_editor_requests().is_empty());
}

// サーバーの拡張が項目を書いたと知らされると、ファイルの変更と同じように、表示中のページが読み直される。
#[test]
fn items_written_by_an_extension_reload_the_page() {
    let mut h = Harness::with_items(vec![item("a", 1, "")]);

    h.send(Event::Sse(crate::effects::SseEvent::Message(
        r#"{"type":"pagesUpdated","pageId":"page1","source":"extension"}"#.into(),
    )));
    h.fire_timers();

    assert!(h.api.called("GetPageById"));
}

// MCPのツールがページを変えたと知らされると、表示中のページが読み直される。
#[test]
fn a_change_over_mcp_reloads_the_page() {
    let mut h = Harness::with_items(vec![item("a", 1, "")]);

    h.send(Event::Sse(crate::effects::SseEvent::Message(
        r#"{"type":"pagesUpdated","pageId":"page1","source":"mcp"}"#.into(),
    )));
    h.fire_timers();

    assert!(h.api.called("GetPageById"));
}

/// A page shown by a client that has started, and the ID it named itself with.
fn started_with_a_page() -> (Harness, ClientId) {
    let me = ClientId::new();
    let mut h = Harness::with_items(vec![item("a", 1, "")]);
    h.send(Event::Start {
        client_id: me.clone(),
        opens_new_day: true,
    });
    (h, me)
}

/// The server tells that the client `by` changed the shown page through the API.
fn changed_by(h: &mut Harness, by: &ClientId) {
    h.send(Event::Sse(crate::effects::SseEvent::Message(format!(
        r#"{{"type":"pagesUpdated","pageId":"page1","source":"app","clientId":"{}"}}"#,
        by.as_str()
    ))));
    h.fire_timers();
}

// ほかのクライアントがAPIでページを変えたと知らされると、表示中のページが読み直される。
#[test]
fn a_change_by_another_client_reloads_the_page() {
    let (mut h, _) = started_with_a_page();

    changed_by(&mut h, &ClientId::new());

    assert!(h.api.called("GetPageById"));
}

// 新しいページの項目が入ると、そこにない項目の編集中の印は消える。離れたページの項目に印が残ると、他のクライアントの変更が取り込まれなくなる。
#[test]
fn the_items_of_a_page_drop_the_edit_marks_of_the_items_not_in_it() {
    let (mut h, _) = started_with_a_page();
    h.model.state.add_editing_item("item-of-the-page-left");
    h.model.state.set_items(vec![item("a", 1, "")]);

    changed_by(&mut h, &ClientId::new());

    assert!(h.api.called("GetPageById"));
}

// このクライアント自身の変更の知らせでは、ページは読み直されない。
#[test]
fn a_change_by_this_client_does_not_reload_the_page() {
    let (mut h, me) = started_with_a_page();

    changed_by(&mut h, &me);

    assert!(!h.api.called("GetPageById"));
}

/// The answer to a reading of the page that was asked for at `asked_at`: the page with "a" as
/// the server had it then.
fn page_as_it_was(asked_at: AskedAt) -> Event {
    Event::PageReplaced {
        page_id: "page1".into(),
        loaded: Box::new(PageWithItems {
            items: vec![item("a", 1, "as it was")],
            ..Default::default()
        }),
        asked_at,
    }
}

/// The answer to a page read for its indices, which gives "a" the index "a9"
fn indices_as_they_were(asked_at: AskedAt) -> Event {
    let mut a = item("a", 1, "");
    a.idx = "a9".into();
    Event::IndicesRead {
        page_id: "page1".into(),
        loaded: Box::new(PageWithItems {
            items: vec![a],
            ..Default::default()
        }),
        asked_at,
    }
}

// 並び順の値のための読み直しの答えは、頼んだあとにこちらで変更がなければ、項目の値になる。
#[test]
fn the_indices_read_again_are_taken_when_nothing_changed_here() {
    let mut h = Harness::with_items(vec![item("a", 1, "")]);
    let asked_at = AskedAt::now(&h.model);

    h.send(indices_as_they_were(asked_at));

    assert_eq!(h.model.state.get_item_by_id("a").unwrap().idx, "a9");
}

// 並び順の値のための読み直しの答えは、頼んだあとにこちらで変更があれば捨てる。その変更の答えが、改めて確かめられる。
#[test]
fn the_indices_read_again_are_dropped_when_a_change_here_overtook_them() {
    let mut h = Harness::with_items(vec![item("a", 1, "")]);
    let asked_at = AskedAt::now(&h.model);
    change_here(&mut h);

    h.send(indices_as_they_were(asked_at));

    assert_eq!(h.model.state.get_item_by_id("a").unwrap().idx, "a");
}

/// Changes the body of "a" here, as an undo or an edit does.
fn change_here(h: &mut Harness) {
    let before = item("a", 1, "");
    let after = item("a", 1, "changed here");
    h.model
        .state
        .update_item("a", |i| i.body = after.body.clone());
    h.model.undo.record_update("body", &before, &after, 0);
}

// 読み直しを頼んだあとにこちらで変更がなければ、答えのページが画面に出る。
#[test]
fn the_page_read_again_is_shown_when_nothing_changed_here_since_it_was_asked_for() {
    let mut h = Harness::with_items(vec![item("a", 1, "")]);
    let asked_at = AskedAt::now(&h.model);

    h.send(page_as_it_was(asked_at));

    assert_eq!(h.bodies(), ["a=as it was"]);
    assert!(!h.api.called("GetPageById"));
}

// 読み直しを頼んだあとにこちらで変更があれば、答えのページは画面に出ず、ページをもう一度読む。要求は順に送るので、答えを待つ間に取り消しができる。
#[test]
fn a_page_read_before_a_change_made_here_is_not_shown_and_the_page_is_read_once_more() {
    let mut h = Harness::with_items(vec![item("a", 1, "")]);
    let asked_at = AskedAt::now(&h.model);
    change_here(&mut h);
    h.api.answer_next(
        "GetPageById",
        Ok(crate::effects::ApiOutput::Page(PageWithItems {
            items: vec![item("a", 1, "with the change")],
            ..Default::default()
        })),
    );

    h.send(page_as_it_was(asked_at));

    assert_eq!(h.bodies(), ["a=with the change"]);
    assert_eq!(h.api.calls_named("GetPageById").len(), 1);
}

// 編集中でも、追い越された読み直しは、編集の終わりを待たずにもう一度読む。
#[test]
fn the_reading_that_a_change_overtook_is_done_again_at_once_while_editing() {
    let mut h = Harness::with_items(vec![item("a", 1, "")]);
    h.model.state.add_editing_item("a");
    let asked_at = AskedAt::now(&h.model);
    change_here(&mut h);

    h.send(page_as_it_was(asked_at));

    assert_eq!(h.api.calls_named("GetPageById").len(), 1);
}
