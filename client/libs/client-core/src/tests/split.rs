use crate::app::Event;
use crate::effects::ApiOutput;
use crate::harness::{batch_calls, create_calls, item, typed, update_calls, Harness};
use crate::model::{
    BatchOpInput, Batched, Item, ItemPosition, Page, PageWithItems, TranscludedTrees,
};
use crate::testing::item_with;

fn harness() -> Harness {
    let mut h = Harness::with_items(vec![item("a", 1, "hello world"), item("b", 1, "body of b")]);
    h.edit_item("a");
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

/// The update of the item that a split keeps the text before the cursor in.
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

/// The insert of a new item that a split makes, named `name` in its batch.
fn insert(
    name: &str,
    page_id: &str,
    position: ItemPosition,
    level: i32,
    body: &str,
) -> BatchOpInput {
    BatchOpInput::Insert {
        name: Some(name.into()),
        page_id: page_id.into(),
        position,
        level,
        body: body.into(),
        transclude_item_id: None,
        properties: Default::default(),
    }
}

fn after(id: &str) -> ItemPosition {
    ItemPosition::after(id)
}

/// The batches sent, as their operations
fn batches(h: &Harness) -> Vec<Vec<BatchOpInput>> {
    batch_calls(&h.api)
}

/// The names of the requests sent, in their order
fn requests(h: &Harness) -> Vec<&'static str> {
    h.api.calls.iter().map(crate::harness::op_name).collect()
}

/// What the server answers for the batch of a split: the item written, and the new item it
/// made of the insert `$split1`.
fn batched(written: Item, made: Item) -> crate::effects::ApiResult<ApiOutput> {
    let names = [("$split1".to_string(), made.id.clone())].into();
    Ok(ApiOutput::Batched(Box::new(Batched {
        items: vec![written, made],
        created: Vec::new(),
        names,
    })))
}

// 途中での Enter は、前の項目の更新と後ろの項目の作成を、1つのbatchでサーバーに送る。カーソルより前の文が残り、残りは下の新しい項目に移る。編集は新しい項目に移り、カーソルはその先頭に置かれる。
#[test]
fn enter_in_the_middle_keeps_the_text_before_the_cursor_and_moves_the_rest_below() {
    let mut h = harness();
    enter(&mut h, "a", 5);
    assert_eq!(h.bodies(), ["a=hello", "inserted1= world", "b=body of b"]);
    assert_eq!(
        batches(&h),
        [vec![
            update("a", "hello"),
            insert("$split1", "page1", after("a"), 1, " world")
        ]]
    );
    assert_eq!(h.api.calls.len(), 1, "one request does it all");
    assert!(h.model.state.is_editing("inserted1"));
    assert!(!h.model.state.is_editing("a"));
    assert_eq!(h.focused_editor_requests(), [Some("inserted1".to_string())]);
    assert_eq!(h.focus_cursor(), Some(0));
}

// 2行目以降の行頭でのEnterは、カーソルの直前の改行を除いて分割する。上の項目の最後に改行は残らない（#927）。
#[test]
fn enter_at_the_start_of_a_later_line_leaves_no_newline_at_the_end_of_the_item_above() {
    let mut h = Harness::with_items(vec![item("a", 1, "abc\ndef")]);
    h.edit_item("a");
    enter(&mut h, "a", 4);
    assert_eq!(h.bodies(), ["a=abc", "inserted1=def"]);
}

// 閉じていないコードフェンスの中のEnterは、項目を分けずに改行を入れ、カーソルを次の行へ進める。改行はふつうの入力と同じく後で保存される。
#[test]
fn enter_inside_an_open_code_fence_adds_a_line_instead_of_an_item() {
    let mut h = Harness::with_items(vec![item("a", 1, "```\n日本語\n```")]);
    h.edit_item("a");
    enter(&mut h, "a", 7);
    assert_eq!(h.bodies(), ["a=```\n日本語\n\n```"]);
    assert_eq!(h.focus_cursor(), Some(8));
    assert!(h.model.state.is_editing("a"));
    assert!(!h.model.key_relay.is_holding());
    assert!(create_calls(&h.api).is_empty());
    assert!(update_calls(&h.api).is_empty());
    h.fire_timers();
    assert_eq!(
        update_calls(&h.api),
        [("a".into(), Some("```\n日本語\n\n```".into()))]
    );
}

// 開いたブロックの中のEnterは、どの種類のブロックでも改行になる。数式のブロック、複数行の引用、HTMLのブロックである（ADR 050）。
#[test]
fn enter_inside_any_open_block_adds_a_line_instead_of_an_item() {
    for body in ["```math\nx\n```", ">>>\nab\n>>>", "<!--\nab\n-->"] {
        let mut h = Harness::with_items(vec![item("a", 1, body)]);
        h.edit_item("a");
        let cursor = body.find('\n').unwrap() + 2;
        enter(&mut h, "a", cursor);
        let (before, after) = body.split_at(cursor);
        assert_eq!(h.bodies(), [format!("a={before}\n{after}")], "{body:?}");
        assert!(batches(&h).is_empty(), "{body:?}");
    }
}

// 閉じていないブロックより前でのEnterは項目を分ける。後ろの項目には、閉じる記号を補った本文が入る。サーバーは閉じていない本文を断るからである（ADR 050）。
#[test]
fn enter_before_an_unclosed_block_sends_the_rest_closed() {
    let mut h = Harness::with_items(vec![item("a", 1, "")]);
    h.edit_item("a");
    typed(&mut h, "a", "a\n>>>\nb");
    enter(&mut h, "a", 1);
    assert_eq!(
        batches(&h),
        [vec![
            update("a", "a"),
            insert("$split1", "page1", after("a"), 1, "\n>>>\nb\n>>>")
        ]]
    );
}

// 閉じていない複数行のNOTEのアラートの中のEnterは、項目を分けずに改行を入れる。他のブロックと同じである（#1433）。
#[test]
fn enter_inside_an_unclosed_note_alert_adds_a_line_instead_of_an_item() {
    let body = ">>> [!NOTE] Title\nab";
    let mut h = Harness::with_items(vec![item("a", 1, body)]);
    h.edit_item("a");
    enter(&mut h, "a", 19);
    assert_eq!(h.bodies(), ["a=>>> [!NOTE] Title\na\nb"]);
    assert_eq!(h.focus_cursor(), Some(20));
    assert!(batches(&h).is_empty());
}

// 閉じていない複数行のNOTEのアラートより前でのEnterは項目を分け、後ろの項目には`>>>`の行を補った本文が入る（#1433）。
#[test]
fn enter_before_an_unclosed_note_alert_sends_the_rest_closed() {
    let mut h = Harness::with_items(vec![item("a", 1, "")]);
    h.edit_item("a");
    typed(&mut h, "a", "a\n>>> [!NOTE] Title\nb");
    enter(&mut h, "a", 1);
    assert_eq!(
        batches(&h)[0][1],
        insert(
            "$split1",
            "page1",
            after("a"),
            1,
            "\n>>> [!NOTE] Title\nb\n>>>"
        )
    );
}

// 閉じたコードフェンスの後のEnterは、ふつうに項目を分ける。
#[test]
fn enter_after_a_closed_code_fence_splits_the_item() {
    let mut h = Harness::with_items(vec![item("a", 1, "```\ncode\n```\nafter")]);
    h.edit_item("a");
    enter(&mut h, "a", 12);
    assert_eq!(h.bodies(), ["a=```\ncode\n```", "inserted1=\nafter"]);
}

// 分けたあとの後ろの本文が2つ以上のブロックなら、ブロックごとの項目に分けて、同じbatchで送る。編集は、後ろの最初の項目に移る（ADR 098）。
#[test]
fn a_rest_of_two_blocks_becomes_two_items_in_the_same_batch() {
    let mut h = Harness::with_items(vec![item("a", 1, ""), item("b", 1, "b")]);
    typed(&mut h, "a", "head tail\n- item");
    enter(&mut h, "a", "head ".len());
    assert_eq!(
        batches(&h),
        [vec![
            update("a", "head "),
            insert("$split1", "page1", after("a"), 1, "tail"),
            insert("$split2", "page1", after("$split1"), 1, "- item"),
        ]]
    );
    assert_eq!(
        h.bodies(),
        ["a=head ", "inserted1=tail", "inserted2=- item", "b=b"]
    );
    assert_eq!(h.focused_editor_requests(), [Some("inserted1".to_string())]);
}

// 分けたあとの前の本文が2つ以上のブロックなら、元の項目は1つ目のブロックを持ち、残りのブロックは、後ろの項目の上に並ぶ新しい項目になる。編集は、カーソルの後ろの文の項目に移る（ADR 098）。
#[test]
fn a_kept_text_of_two_blocks_keeps_its_first_block_and_the_rest_goes_above_the_new_item() {
    let mut h = Harness::with_items(vec![item("a", 1, "")]);
    typed(&mut h, "a", "para\n- one two");
    enter(&mut h, "a", "para\n- one ".len());
    assert_eq!(
        batches(&h),
        [vec![
            update("a", "para"),
            insert("$split1", "page1", after("a"), 1, "- one "),
            insert("$split2", "page1", after("$split1"), 1, "two"),
        ]]
    );
    assert_eq!(h.bodies(), ["a=para", "inserted1=- one ", "inserted2=two"]);
    assert_eq!(h.focused_editor_requests(), [Some("inserted2".to_string())]);
}

// 先頭での Enter で、本文が2つ以上のブロックなら、元の項目は1つ目のブロックを持ち、残りのブロックは元の項目の下の新しい項目になる。空の項目は上に入る（ADR 098）。
#[test]
fn enter_at_the_start_of_a_body_of_two_blocks_splits_its_blocks_below() {
    let mut h = Harness::with_items(vec![item("a", 1, "")]);
    typed(&mut h, "a", "para\n- item");
    enter(&mut h, "a", 0);
    assert_eq!(
        batches(&h),
        [vec![
            update("a", "para"),
            insert("$split1", "page1", ItemPosition::First, 1, ""),
            insert("$split2", "page1", after("a"), 1, "- item"),
        ]]
    );
    assert_eq!(h.bodies(), ["inserted1=", "a=para", "inserted2=- item"]);
    assert_eq!(h.focused_editor_requests(), [Some("inserted1".to_string())]);
}

// 末尾での Enter は、空の項目を下に置き、その項目が編集される。サーバーの答えを待ってから表示する。
#[test]
fn enter_at_the_end_puts_an_empty_item_below_and_edits_it() {
    let mut h = harness();
    enter(&mut h, "a", "hello world".len());
    assert_eq!(h.bodies(), ["a=hello world", "inserted1=", "b=body of b"]);
    assert_eq!(
        batches(&h),
        [vec![
            update("a", "hello world"),
            insert("$split1", "page1", after("a"), 1, "")
        ]]
    );
    assert!(h.model.state.is_editing("inserted1"));
    assert_eq!(h.model.state.input_item_id(), Some("inserted1"));
}

// カーソルが本文より後ろにあっても、末尾での Enter になる。
#[test]
fn a_cursor_past_the_end_of_the_body_is_an_enter_at_its_end() {
    let mut h = harness();
    enter(&mut h, "a", 99);
    assert_eq!(h.bodies(), ["a=hello world", "inserted1=", "b=body of b"]);
}

// 空の項目での Enter は、空の項目を下に置く。上に置く理由になる本文がないためである。
#[test]
fn enter_in_an_empty_item_puts_the_empty_item_below() {
    let mut h = Harness::with_items(vec![item("a", 1, ""), item("b", 1, "b")]);
    h.edit_item("a");
    enter(&mut h, "a", 0);
    assert_eq!(
        batches(&h)[0][1],
        insert("$split1", "page1", after("a"), 1, "")
    );
}

// 分割に失敗すると、画面は変わらず、元の項目の編集が続く。キーの保留は終わる。
#[test]
fn a_split_that_fails_changes_nothing_on_screen_and_stops_holding_keys() {
    let mut h = harness();
    h.api.fail_next("ApplyBatch", "offline");
    enter(&mut h, "a", 5);
    assert_eq!(h.bodies(), ["a=hello world", "b=body of b"]);
    assert!(h.model.state.is_editing("a"));
    assert!(!h.model.key_relay.is_holding());
    assert!(h.focused_editor_requests().is_empty());
    assert!(!h.model.undo.can_undo());
}

// 先頭での Enter は空の項目を上に置き、その新しい項目が編集される。ページの最初の項目なら、空の項目はページの先頭に入る。
#[test]
fn enter_at_the_start_puts_an_empty_item_above_and_keeps_editing_the_new_one() {
    let mut h = harness();
    enter(&mut h, "a", 0);
    assert_eq!(h.bodies(), ["inserted1=", "a=hello world", "b=body of b"]);
    assert_eq!(
        batches(&h),
        [vec![
            update("a", "hello world"),
            insert("$split1", "page1", ItemPosition::First, 1, "")
        ]]
    );
    assert_eq!(h.focused_editor_requests(), [Some("inserted1".to_string())]);
    assert!(h.model.state.is_editing("inserted1"));
    assert!(!h.model.state.is_editing("a"));
}

// 2番目以降の項目の先頭での Enter でも、空の項目はその項目の直前に、同じ階層で入る。
#[test]
fn enter_at_the_start_of_a_later_item_puts_the_empty_item_right_above_it() {
    let mut h = Harness::with_items(vec![item("a", 1, "a"), item("b", 2, "body of b")]);
    enter(&mut h, "b", 0);
    assert_eq!(
        batches(&h)[0][1],
        insert("$split1", "page1", after("a"), 2, "")
    );
    assert_eq!(h.outline(), ["a:1=a", "inserted1:2=", "b:2=body of b"]);
}

// ジャーナルは何日ものページを見せる。ページの最初の項目の先頭での Enter では、空の項目はそのページの先頭に入り、画面ではその項目の直前に表示される。
#[test]
fn enter_at_the_start_of_the_first_item_of_a_day_puts_the_empty_item_first_on_its_page() {
    let mut h = Harness::with_items(vec![
        item("a", 1, "a"),
        item_with("d", 1, |i| {
            i.page_id = "day2".into();
            i.body = "day".into();
        }),
    ]);
    enter(&mut h, "d", 0);
    assert_eq!(
        batches(&h)[0][1],
        insert("$split1", "day2", ItemPosition::First, 1, "")
    );
    assert_eq!(h.items_ids(), ["a", "inserted1", "d"]);
}

// 開いている親を分割すると、新しい項目はその最初の子になる。親の直後に同じ階層で置くと、子を奪ってしまうためである。
#[test]
fn a_split_of_an_open_parent_puts_the_new_item_in_as_its_first_child() {
    let mut h = Harness::with_items(vec![item("a", 1, "parent"), item("c", 2, "")]);
    enter(&mut h, "a", "par".len());
    assert_eq!(
        batches(&h)[0][1],
        insert("$split1", "page1", after("a"), 2, "ent")
    );
    assert_eq!(h.outline(), ["a:1=par", "inserted1:2=ent", "c:2="]);
}

// 折りたたまれた親を分割すると、新しい項目は隠れている子孫の後ろに、親と同じ階層で入る。
#[test]
fn a_split_of_a_collapsed_parent_puts_the_new_item_after_its_hidden_descendants() {
    let mut h = Harness::with_items(vec![
        item_with("a", 1, |i| {
            i.body = "parent".into();
            i.collapsed = true;
        }),
        item("c", 2, ""),
        item("d", 3, ""),
        item("e", 1, ""),
    ]);
    enter(&mut h, "a", "parent".len());
    assert_eq!(
        batches(&h)[0][1],
        insert("$split1", "page1", after("d"), 1, "")
    );
    assert_eq!(h.items_ids(), ["a", "c", "d", "inserted1", "e"]);
}

// 空の最後の子での Enter は、項目を作る代わりにその子をアウトデントする。
#[test]
fn enter_on_an_empty_last_child_outdents_it_instead() {
    let mut h = Harness::with_items(vec![item("a", 1, ""), item("e", 2, "")]);
    enter(&mut h, "e", 0);
    assert!(!h.api.called("ApplyBatch"));
    assert!(h.api.called("ShiftItemLevels"));
    assert_eq!(h.model.state.get_item_by_id("e").unwrap().level, 1);
    assert_eq!(h.focused_editor_requests(), [Some("e".to_string())]);
}

// エディタにフォーカスする指示は、番号を付けてビューモデルにも入る。番号は指示のたびに増える。カーソルの位置が変わらないアウトデントでも入る。
#[test]
fn every_order_to_focus_an_editor_is_numbered_in_the_view_model() {
    let mut h = Harness::with_items(vec![item("a", 1, "hello"), item("e", 2, "")]);
    assert_eq!(h.view().outline.focus_order, None);

    enter(&mut h, "e", 0);
    let first = h.view().outline.focus_order.unwrap();
    assert_eq!(first.item_id.as_deref(), Some("e"));

    enter(&mut h, "a", 5);
    let second = h.view().outline.focus_order.unwrap();
    assert_eq!(second.item_id.as_deref(), Some("inserted1"));
    assert!(second.number > first.number);
}

// Enterで分けると、次のエディタへのフォーカスの要求が出て、その答えで、キーの保留は解かれる。
#[test]
fn a_split_asks_to_focus_the_next_editor_and_its_answer_ends_the_hold() {
    let mut h = harness();
    enter(&mut h, "a", 5);
    // The focus request released the held keys
    assert!(!h.model.key_relay.is_holding());
    assert!(!h.focused_editor_requests().is_empty());
}

// 途中での Enter の undo は、元の本文を戻し、作られた項目を消す。カーソルは Enter を押した位置に戻る。
#[test]
fn undo_of_an_enter_in_the_middle_puts_the_body_back_and_removes_the_new_item() {
    let mut h = harness();
    enter(&mut h, "a", 5);

    h.send(Event::Undo);

    assert_eq!(h.bodies(), ["a=hello world", "b=body of b"]);
    assert!(h.model.state.is_editing("a"));
    assert_eq!(h.focus_cursor(), Some(5));
    let batch = &batches(&h)[1];
    assert!(
        matches!(&batch[0], BatchOpInput::Update { id, body, .. } if id == "a" && body.as_deref() == Some("hello world")),
        "{batch:?}"
    );
    assert_eq!(
        batch[1],
        BatchOpInput::Delete {
            id: "inserted1".into()
        }
    );
}

// 1つの Enter で項目がいくつもできても、1回の undo ですべて消える（ADR 098）。戻った本文が2つ以上のブロックなら、取り消しの書き込みがまた分ける。
#[test]
fn one_undo_removes_all_the_items_one_enter_made() {
    let mut h = Harness::with_items(vec![item("a", 1, "")]);
    typed(&mut h, "a", "para\n- one two");
    enter(&mut h, "a", "para\n- one ".len());

    h.send(Event::Undo);

    let undo = &batches(&h)[1];
    let deleted: Vec<&BatchOpInput> = (undo.iter())
        .filter(|op| matches!(op, BatchOpInput::Delete { .. }))
        .collect();
    assert_eq!(
        deleted,
        [
            &BatchOpInput::Delete {
                id: "inserted2".into()
            },
            &BatchOpInput::Delete {
                id: "inserted1".into()
            }
        ]
    );
}

// 2行目以降の行頭での Enter の undo は、改行のある元の本文を戻す。カーソルは Enter を押した位置に戻る（#927）。
#[test]
fn undo_of_an_enter_at_the_start_of_a_later_line_puts_the_newline_back() {
    let mut h = Harness::with_items(vec![item("a", 1, "abc\ndef")]);
    h.edit_item("a");
    enter(&mut h, "a", 4);

    h.send(Event::Undo);

    assert_eq!(h.bodies(), ["a=abc\ndef"]);
    assert_eq!(h.focus_cursor(), Some(4));
}

// 末尾や先頭での Enter は本文を変えないので、undo には作成だけが記録される。
#[test]
fn an_enter_that_leaves_the_body_as_it_is_records_only_the_creation() {
    let mut h = harness();
    enter(&mut h, "a", 0);

    h.send(Event::Undo);

    assert_eq!(h.bodies(), ["a=hello world", "b=body of b"]);
    assert_eq!(
        batches(&h)[1],
        [BatchOpInput::Delete {
            id: "inserted1".into()
        }]
    );
}

// 入力してまだ保存していない文は、分割のbatchに入って届く。その自動保存は取り消される。
#[test]
fn typed_text_not_saved_yet_travels_in_the_split_and_its_auto_save_is_dropped() {
    let mut h = harness();
    typed(&mut h, "a", "hello world!");
    enter(&mut h, "a", 5);
    assert_eq!(
        batches(&h),
        [vec![
            update("a", "hello"),
            insert("$split1", "page1", after("a"), 1, " world!")
        ]]
    );
    assert!(h.pending_timer_ids().is_empty());
    h.fire_timers();
    assert!(update_calls(&h.api).is_empty());
    assert_eq!(h.bodies(), ["a=hello", "inserted1= world!", "b=body of b"]);
}

// 分割に失敗すると、batchに入っていた未保存の入力は、もう一度自動保存にかけられる。
#[test]
fn after_a_failed_split_the_text_typed_and_not_saved_yet_is_auto_saved_again() {
    let mut h = harness();
    typed(&mut h, "a", "hello world!");
    h.api.fail_next("ApplyBatch", "offline");
    enter(&mut h, "a", 5);
    h.fire_timers();
    assert_eq!(
        update_calls(&h.api),
        [("a".into(), Some("hello world!".into()))]
    );
}

// 分割の失敗が、編集がその項目を出たあとに届くと、batchに入っていた未保存の入力は、自動保存を待たずにその場で保存に出る（ADR 120、決定5、T34）。
#[test]
fn a_split_that_fails_after_the_edit_left_the_item_saves_its_typed_text_at_once() {
    let mut h = harness();
    typed(&mut h, "a", "hello world!");
    h.api.fail_next("ApplyBatch", "offline");
    h.hold("ApplyBatch");
    enter(&mut h, "a", 5);
    h.send(Event::EditFinished {
        item_id: "a".into(),
    });
    assert!(update_calls(&h.api).is_empty());

    h.release_held();

    assert_eq!(
        update_calls(&h.api),
        [("a".into(), Some("hello world!".into()))]
    );
    assert!(h.pending_timer_ids().is_empty());
}

// 保存済みの本文での分割が失敗しても、何も保存されない。
#[test]
fn a_failed_split_saves_nothing_when_the_item_had_no_unsaved_text() {
    let mut h = harness();
    h.api.fail_next("ApplyBatch", "offline");
    enter(&mut h, "a", 5);
    h.fire_timers();
    assert!(update_calls(&h.api).is_empty());
}

// 答えが届いたときに元の項目がもう画面に無ければ、何も表示しない。待っている間に別のページへ移った場合である。キーの保留は終わる。
#[test]
fn the_answer_to_a_split_of_an_item_no_longer_shown_changes_nothing() {
    let mut h = harness();
    h.model.state.delete_item("a");
    h.model
        .key_relay
        .hold_until_focus(crate::outline::KeyTarget::new("a", None));
    h.send(Event::SplitDone {
        item_id: "a".into(),
        cursor_before: 0,
        written: Box::new(item("a", 1, "")),
        made: vec![item("n", 1, "")],
        focus_id: "n".into(),
        places: Some(vec![after("a")]),
    });
    assert_eq!(h.items_ids(), ["b"]);
    assert!(!h.model.undo.can_undo());
    assert!(!h.model.key_relay.is_holding());
    assert!(h.focused_editor_requests().is_empty());
}

// 元の項目は、残した本文の描画モデルで表示される。分割で本文が変わるためである。
#[test]
fn the_item_that_was_split_shows_the_text_it_keeps() {
    let mut h = harness();
    enter(&mut h, "a", 5);
    let rows = h.view().outline.rows;
    let row = rows.iter().find(|r| r.item.id == "a").unwrap();
    assert_eq!(row.body_model, crate::testing::shown("hello"));
}

/// The transclusion of the tests below: an item of this page that shows the item "s"
fn root() -> Item {
    item_with("root", 1, |i| i.transclude_item_id = Some("s".into()))
}

/// An item of the source page
fn source(id: &str, level: i32, body: &str) -> Item {
    item_with(id, level, |i| {
        i.page_id = "src".into();
        i.body = body.into();
    })
}

/// A host page with "a", the transclusion "root" of the source item "s", and then
/// `own_after_root`. `tree` is what the transclusion shows: "s" and the items below it.
fn transclusion_of(own_after_root: Vec<Item>, tree: Vec<Item>) -> Harness {
    let mut own = vec![item("a", 1, ""), root()];
    own.extend(own_after_root);
    let mut h = Harness::with_items(own);
    h.model
        .state
        .set_transcluded_trees(TranscludedTrees::from([("s".to_string(), tree)]));
    h
}

/// A host page with "a", then the transclusion root "root" of source item "s", whose child
/// "c" is the last transcluded item.
fn transclusion_harness(own_after_root: Vec<Item>) -> Harness {
    transclusion_of(
        own_after_root,
        vec![source("s", 1, "shown"), source("c", 2, "child")],
    )
}

/// What the server answers when the host page is read again: its items, and the items the
/// transclusion shows.
fn reloaded(own: Vec<Item>, tree: Vec<Item>) -> crate::effects::ApiResult<ApiOutput> {
    Ok(ApiOutput::Page(PageWithItems {
        page: Page {
            id: "page1".into(),
            ..Default::default()
        },
        items: own,
        transcluded_trees: TranscludedTrees::from([("s".to_string(), tree)]),
    }))
}

/// What the server answers for the batch of a split inside a transclusion: the item written
/// to, of the source page, with the body it keeps, and the new item `n` on the given page.
fn split_on_source_answer(
    written_id: &str,
    kept: &str,
    new_page_id: &str,
) -> crate::effects::ApiResult<ApiOutput> {
    batched(
        item_with(written_id, 1, |i| {
            i.page_id = "src".into();
            i.body = kept.into();
        }),
        item_with("n", 1, |i| i.page_id = new_page_id.into()),
    )
}

// トランスクルージョンの途中での Enter も、1つのbatchで送る。書くのは元の項目で、後ろの文は元のページで元の項目の最初の子になる。答えが届くと、ページをサーバーから読み直す。
#[test]
fn enter_in_a_transclusion_sends_one_batch_and_then_reads_the_page_again() {
    let mut h = transclusion_harness(Vec::new());
    h.api
        .answer_next("ApplyBatch", split_on_source_answer("s", "sho", "src"));
    enter(&mut h, "root", "sho".len());
    assert_eq!(
        batches(&h),
        [vec![
            update("s", "sho"),
            insert("$split1", "src", after("s"), 2, "wn")
        ]]
    );
    assert_eq!(requests(&h), ["ApplyBatch", "GetPageById"]);
}

// 子を見せていないトランスクルージョンを途中で分割すると、後ろの文は元のページで元の項目の直後に、同じ階層で入る。元のページの文は、見せているページへ移らない。
#[test]
fn the_rest_of_a_split_transclusion_goes_below_its_source_item_on_the_source_page() {
    let mut h = transclusion_of(
        vec![item("b", 1, "below")],
        vec![source("s", 2, "alpha beta")],
    );
    enter(&mut h, "root", "alpha ".len());
    assert_eq!(
        batches(&h),
        [vec![
            update("s", "alpha "),
            insert("$split1", "src", after("s"), 2, "beta")
        ]]
    );
}

// 折りたたまれたトランスクルージョンを途中で分割すると、後ろの文は元のページで、元の項目の子孫の後ろに元の項目と同じ階層で入る。直後に置くと、元の項目の子を奪ってしまうためである。
#[test]
fn the_rest_of_a_collapsed_transclusion_goes_after_the_descendants_of_its_source_item() {
    let mut h = transclusion_of(
        Vec::new(),
        vec![source("s", 2, "alpha beta"), source("c", 3, "child")],
    );
    h.model.state.update_item("root", |i| i.collapsed = true);
    enter(&mut h, "root", "alpha ".len());
    assert_eq!(
        batches(&h)[0][1],
        insert("$split1", "src", after("c"), 2, "beta")
    );
}

// 自前の子を隠しているトランスクルージョンを途中で分割しても、元の項目に子がなければ、後ろの文は元のページで元の項目の直後に入る。このページの項目のidは、元のページでの位置を指せない。
#[test]
fn the_rest_of_a_collapsed_transclusion_with_own_children_goes_below_its_source_item() {
    let mut h = transclusion_of(
        vec![item("own", 2, "own child")],
        vec![source("s", 2, "alpha beta")],
    );
    h.model.state.update_item("root", |i| i.collapsed = true);
    enter(&mut h, "root", "alpha ".len());
    assert_eq!(
        batches(&h)[0][1],
        insert("$split1", "src", after("s"), 2, "beta")
    );
}

// 開いているトランスクルージョンを途中で分割すると、元の項目が元のページで折りたたまれていても、後ろの文は元の項目の最初の子になる。子を見せるかどうかは、トランスクルージョンの側で決まる。
#[test]
fn the_rest_of_an_open_transclusion_is_the_first_child_of_its_source_item() {
    let collapsed_source = item_with("s", 2, |i| {
        i.page_id = "src".into();
        i.body = "alpha beta".into();
        i.collapsed = true;
    });
    let mut h = transclusion_of(Vec::new(), vec![collapsed_source, source("c", 3, "child")]);
    enter(&mut h, "root", "alpha ".len());
    assert_eq!(
        batches(&h)[0][1],
        insert("$split1", "src", after("s"), 3, "beta")
    );
}

// 自前の子を見せているトランスクルージョンを途中で分割すると、元の項目に子がなくても、後ろの文は元の項目の最初の子になる。このページでは、自前の子の上に現れる。
#[test]
fn the_rest_of_a_transclusion_with_own_children_is_the_first_child_of_its_source_item() {
    let mut h = transclusion_of(
        vec![item("own", 2, "own child")],
        vec![source("s", 2, "alpha beta")],
    );
    enter(&mut h, "root", "alpha ".len());
    assert_eq!(
        batches(&h)[0][1],
        insert("$split1", "src", after("s"), 3, "beta")
    );
}

// 見せている最後の項目の末尾での Enter では、空の項目をこのページでトランスクルージョンの下に作る。読み直したページに現れ、編集はその項目に移る。
#[test]
fn the_edit_moves_to_the_new_item_below_the_transclusion_once_the_page_is_read_again() {
    let mut h = transclusion_harness(vec![item("b", 1, "")]);
    h.edit_item("c");
    h.api
        .answer_next("ApplyBatch", split_on_source_answer("c", "child", "page1"));
    h.api.answer_next(
        "GetPageById",
        reloaded(
            vec![item("a", 1, ""), root(), item("n", 1, ""), item("b", 1, "")],
            vec![source("s", 1, "shown"), source("c", 2, "child")],
        ),
    );
    enter(&mut h, "c", "child".len());
    assert_eq!(
        batches(&h),
        [vec![
            update("c", "child"),
            insert("$split1", "page1", after("root"), 1, "")
        ]]
    );
    assert_eq!(h.items_ids(), ["a", "root", "n", "b"]);
    assert!(h.model.state.is_editing("n"));
    assert!(!h.model.state.is_editing("c"));
    assert_eq!(h.focused_editor_requests(), [Some("n".to_string())]);
    assert_eq!(h.focus_cursor(), Some(0));
    assert!(!h.model.key_relay.is_holding());
}

// 見せている最後の項目が折りたたまれていて、その下に隠れた子があっても、末尾での Enter では空の項目がトランスクルージョンの下に入る。隠れた項目は、見せている項目に数えない。
#[test]
fn a_collapsed_item_is_the_last_a_transclusion_shows_though_it_hides_children() {
    let collapsed = item_with("c", 2, |i| {
        i.page_id = "src".into();
        i.body = "child".into();
        i.collapsed = true;
    });
    let mut h = transclusion_of(
        Vec::new(),
        vec![source("s", 1, "alpha"), collapsed, source("h", 3, "hidden")],
    );
    enter(&mut h, "c", "child".len());
    assert_eq!(
        batches(&h)[0][1],
        insert("$split1", "page1", after("root"), 1, "")
    );
}

// 見せている項目のうち最後でないものを末尾で分割すると、空の項目は元のページで、ふつうの分割と同じ場所に入る。折りたたまれた項目の後ろにも、見せている項目が続くことがある。
#[test]
fn a_split_at_the_end_of_an_item_that_is_not_the_last_shown_stays_on_the_source_page() {
    let collapsed = item_with("c", 2, |i| {
        i.page_id = "src".into();
        i.body = "child a".into();
        i.collapsed = true;
    });
    let mut h = transclusion_of(
        Vec::new(),
        vec![
            source("s", 1, "alpha"),
            collapsed,
            source("h", 3, "hidden"),
            source("d", 2, "child b"),
        ],
    );
    enter(&mut h, "c", "child a".len());
    assert_eq!(
        batches(&h),
        [vec![
            update("c", "child a"),
            insert("$split1", "src", after("h"), 2, "")
        ]]
    );
}

// 見せている最後の項目でも、途中での分割では、後ろの文は元のページでその直後に入る。元のページの文は、見せているページへ移らない。
#[test]
fn the_rest_of_the_last_item_a_transclusion_shows_stays_on_the_source_page() {
    let mut h = transclusion_harness(Vec::new());
    enter(&mut h, "c", "ch".len());
    assert_eq!(
        batches(&h),
        [vec![
            update("c", "ch"),
            insert("$split1", "src", after("c"), 2, "ild")
        ]]
    );
}

// トランスクルージョンの先頭での Enter は、このページでその直前に空の項目を作り、本文は元の項目に保存する。空の項目は、読み直しのあと編集される。
#[test]
fn enter_at_the_start_of_a_transclusion_edits_the_empty_item_put_above_it() {
    let mut h = transclusion_harness(Vec::new());
    h.api
        .answer_next("ApplyBatch", split_on_source_answer("s", "shown", "page1"));
    h.api.answer_next(
        "GetPageById",
        reloaded(
            vec![item("a", 1, ""), item("n", 1, ""), root()],
            vec![source("s", 1, "shown"), source("c", 2, "child")],
        ),
    );
    enter(&mut h, "root", 0);
    assert_eq!(
        batches(&h),
        [vec![
            update("s", "shown"),
            insert("$split1", "page1", after("a"), 1, "")
        ]]
    );
    assert_eq!(h.items_ids(), ["a", "n", "root"]);
    assert_eq!(h.focused_editor_requests(), [Some("n".to_string())]);
}

// 見せている項目の先頭での Enter は、元のページでその直前に空の項目を作り、ページを読み直す。
#[test]
fn enter_at_the_start_of_an_item_a_transclusion_shows_puts_the_empty_item_above_it_on_the_source_page(
) {
    let mut h = transclusion_harness(Vec::new());
    enter(&mut h, "c", 0);
    assert_eq!(
        batches(&h),
        [vec![
            update("c", "child"),
            insert("$split1", "src", after("s"), 2, "")
        ]]
    );
    assert_eq!(requests(&h), ["ApplyBatch", "GetPageById"]);
}

// 子を見せていないトランスクルージョンの末尾での Enter は、このページでその直後に空の項目を作り、本文は元の項目に保存する。
#[test]
fn enter_at_the_end_of_a_transclusion_that_shows_no_children_puts_an_empty_item_below_it_on_its_page(
) {
    let mut h = transclusion_of(vec![item("b", 1, "below")], vec![source("s", 2, "alpha")]);
    typed(&mut h, "root", "alpha typed");
    enter(&mut h, "root", "alpha typed".len());
    assert_eq!(
        batches(&h),
        [vec![
            update("s", "alpha typed"),
            insert("$split1", "page1", after("root"), 1, "")
        ]]
    );
}

// 折りたたまれたトランスクルージョンの末尾での Enter は、元の項目に子があっても、このページで隠れている自前の子孫の後ろに空の項目を作る。
#[test]
fn enter_at_the_end_of_a_collapsed_transclusion_puts_the_empty_item_after_its_own_hidden_descendants(
) {
    let mut h = transclusion_of(
        vec![item("own", 2, "own child"), item("b", 1, "below")],
        vec![source("s", 2, "alpha"), source("c", 3, "child")],
    );
    h.model.state.update_item("root", |i| i.collapsed = true);
    enter(&mut h, "root", "alpha".len());
    assert_eq!(
        batches(&h)[0][1],
        insert("$split1", "page1", after("own"), 1, "")
    );
}

// 自前の子を見せているトランスクルージョンの末尾での Enter は、元の項目に子がなければ、このページで自前の子の先頭に空の項目を作る。
#[test]
fn enter_at_the_end_of_a_transclusion_with_own_children_puts_the_empty_item_in_as_their_first() {
    let mut h = transclusion_of(
        vec![item("own", 2, "own child")],
        vec![source("s", 2, "alpha")],
    );
    enter(&mut h, "root", "alpha".len());
    assert_eq!(
        batches(&h)[0][1],
        insert("$split1", "page1", after("root"), 2, "")
    );
}

// 元の項目の子を見せているトランスクルージョンの末尾での Enter は、元のページで元の項目の最初の子に空の項目を作る。このページでは、トランスクルージョンのすぐ下に現れる。
#[test]
fn enter_at_the_end_of_a_transclusion_that_shows_children_puts_the_empty_item_in_as_the_first_child_of_its_source(
) {
    let mut h = transclusion_harness(Vec::new());
    enter(&mut h, "root", "shown".len());
    assert_eq!(
        batches(&h),
        [vec![
            update("s", "shown"),
            insert("$split1", "src", after("s"), 2, "")
        ]]
    );
}

/// A host page with "a" and the transclusion "root" of the source item "s", which has no
/// children. A split in the middle of "root" makes the new item "n" on the source page,
/// below "s", where the host page does not show it.
fn split_that_leaves_the_page() -> Harness {
    let mut h = transclusion_of(Vec::new(), vec![source("s", 1, "shown")]);
    h.edit_item("root");
    h.api
        .answer_next("ApplyBatch", split_on_source_answer("s", "sho", "src"));
    h.api.answer_next(
        "GetPageById",
        reloaded(vec![item("a", 1, ""), root()], vec![source("s", 1, "sho")]),
    );
    h
}

// 新しい項目が元のページにでき、このページがそれを見せないときは、編集は分割した項目に残り、カーソルは残った文の末尾に置かれる。後ろの文は、このページからは見えなくなる。
#[test]
fn the_edit_stays_in_the_transclusion_when_the_page_does_not_show_the_new_item() {
    let mut h = split_that_leaves_the_page();
    enter(&mut h, "root", "sho".len());
    assert_eq!(h.model.current_item("root").unwrap().body, "sho");
    assert!(h.model.state.is_editing("root"));
    assert_eq!(h.focused_editor_requests(), [Some("root".to_string())]);
    assert_eq!(h.focus_cursor(), Some(3));
    assert!(!h.model.key_relay.is_holding());
}

// トランスクルージョンの分割の undo は、元の項目の本文を戻し、作られた項目を消す。このページに見えていない項目も消す。
#[test]
fn undo_of_a_split_transclusion_puts_the_body_of_the_source_back_and_removes_the_new_item() {
    let mut h = split_that_leaves_the_page();
    enter(&mut h, "root", "sho".len());

    h.send(Event::Undo);

    let batch = &batches(&h)[1];
    assert!(
        matches!(&batch[0], BatchOpInput::Update { id, body, .. } if id == "s" && body.as_deref() == Some("shown")),
        "{batch:?}"
    );
    assert_eq!(batch[1], BatchOpInput::Delete { id: "n".into() });
}

// 分割のあとの読み直しの答えより先に取り消すと、編集とカーソルは取り消しが置いた所に残る。読み直しのあとの編集の移動は行わない。
#[test]
fn an_undo_that_overtakes_the_reading_after_a_split_keeps_the_cursor_where_the_undo_put_it() {
    // The split is answered and recorded, and the page is read again
    let mut h = split_that_leaves_the_page();
    enter(&mut h, "root", "sho".len());
    let asked_after_the_split = crate::ops::file_reload::AskedAt::now(&h.model);
    h.send(Event::Undo);
    assert_eq!(h.model.current_item("root").unwrap().body, "shown");
    let focused = h.focused_editor_requests().len();
    // The page is read once more at once, and the server has the undo by then
    h.api.answer_next(
        "GetPageById",
        reloaded(
            vec![item("a", 1, ""), root()],
            vec![source("s", 1, "shown")],
        ),
    );

    // The answers of the reading that was asked for before the undo
    h.send(Event::PageReplaced {
        page_id: "page1".into(),
        loaded: Box::new(PageWithItems {
            items: vec![item("a", 1, ""), root()],
            transcluded_trees: TranscludedTrees::from([(
                "s".to_string(),
                vec![source("s", 1, "sho")],
            )]),
            ..Default::default()
        }),
        asked_at: asked_after_the_split,
    });
    h.send(Event::SplitPageReloaded {
        item_id: "root".into(),
        created_id: "n".into(),
        asked_at: asked_after_the_split,
    });

    assert_eq!(h.model.current_item("root").unwrap().body, "shown");
    assert_eq!(h.focus_cursor(), Some(3));
    assert_eq!(h.focused_editor_requests().len(), focused);
    assert!(!h.model.key_relay.is_holding());
}

// 答えのあと読み直すのは、トランスクルージョンのあるページである。ジャーナルは何日ものページを見せるので、画面のページとは限らない。
#[test]
fn the_page_read_again_is_the_page_of_the_transclusion() {
    for split_id in ["root", "c"] {
        let mut h = transclusion_harness(Vec::new());
        h.model
            .state
            .update_item("root", |i| i.page_id = "day2".into());
        enter(&mut h, split_id, 2);
        assert_eq!(
            h.api.calls[1],
            crate::effects::ApiOp::GetPageById {
                page_id: "day2".into()
            },
            "after a split of {split_id}"
        );
    }
}

// トランスクルージョンに入力してまだ保存していない文も、分割のbatchに入って元の項目に届く。トランスクルージョンは元の項目の本文を見せ、打った文字は保存されるまで自分で持つ。
#[test]
fn text_typed_into_a_transclusion_and_not_saved_yet_travels_in_the_split() {
    let mut h = transclusion_harness(Vec::new());
    h.edit_item("root");
    typed(&mut h, "root", "shown typed");
    enter(&mut h, "root", "shown ty".len());
    assert_eq!(batches(&h)[0][0], update("s", "shown ty"));
    assert_eq!(
        batches(&h)[0][1],
        insert("$split1", "src", after("s"), 2, "ped")
    );
    h.fire_timers();
    assert!(update_calls(&h.api).is_empty());
}

// トランスクルージョンの分割に失敗すると、batchに入っていた未保存の入力は、もう一度自動保存にかけられ、元の項目に保存される。
#[test]
fn after_a_failed_split_the_text_typed_into_a_transclusion_is_auto_saved_again() {
    let mut h = transclusion_harness(Vec::new());
    h.edit_item("root");
    typed(&mut h, "root", "shown typed");
    h.api.fail_next("ApplyBatch", "offline");
    enter(&mut h, "root", 8);
    h.fire_timers();
    assert_eq!(
        update_calls(&h.api),
        [("s".into(), Some("shown typed".into()))]
    );
}

// トランスクルージョンの元の項目の並びが手元にないときは、トランスクルージョンのページを読んでから、batchを組んで送る（ADR 098）。
#[test]
fn enter_in_a_transclusion_whose_source_is_not_at_hand_reads_the_page_before_the_batch() {
    let copy = item_with("root", 1, |i| {
        i.transclude_item_id = Some("s".into());
        i.body = "shown".into();
    });
    let mut h = Harness::with_items(vec![item("a", 1, ""), copy]);
    h.api.answer_next(
        "GetPageById",
        reloaded(
            vec![item("a", 1, ""), root()],
            vec![source("s", 1, "shown"), source("c", 2, "child")],
        ),
    );
    enter(&mut h, "root", "sho".len());
    assert_eq!(requests(&h)[..2], ["GetPageById", "ApplyBatch"]);
    assert_eq!(
        batches(&h),
        [vec![
            update("s", "sho"),
            insert("$split1", "src", after("s"), 2, "wn")
        ]]
    );
}

// 読んでも元の項目がない（壊れた）トランスクルージョンでの Enter は、何も書かない。画面は変わらず、キーの保留は終わる。
#[test]
fn enter_in_a_broken_transclusion_writes_nothing() {
    let broken = item_with("root", 1, |i| {
        i.transclude_item_id = Some("gone".into());
        i.body = "shown".into();
    });
    let mut h = Harness::with_items(vec![item("a", 1, ""), broken]);
    enter(&mut h, "root", 0);
    assert_eq!(requests(&h), ["GetPageById"]);
    assert_eq!(h.items_ids(), ["a", "root"]);
    assert!(!h.model.key_relay.is_holding());
}

// 元の項目の並びを読めなかったときは、何も書かない。打った文は、もう一度自動保存にかけられ、元の項目に保存される。
#[test]
fn enter_in_a_transclusion_whose_page_cannot_be_read_writes_nothing() {
    let mut h = Harness::with_items(vec![item("a", 1, ""), root()]);
    typed(&mut h, "root", "typed");
    h.api.fail_next("GetPageById", "offline");
    enter(&mut h, "root", 2);
    assert!(batches(&h).is_empty());
    assert!(!h.model.key_relay.is_holding());
    h.fire_timers();
    assert_eq!(update_calls(&h.api), [("s".into(), Some("typed".into()))]);
}

// サーバーの答えに、書いたはずの項目がないときは、分割に失敗したものとして扱う。画面は変わらず、キーの保留は終わる。
#[test]
fn an_answer_without_the_item_written_is_a_failed_split() {
    let mut h = harness();
    h.api.answer_next(
        "ApplyBatch",
        Ok(ApiOutput::Batched(Box::new(Batched {
            items: Vec::new(),
            created: Vec::new(),
            names: Default::default(),
        }))),
    );
    enter(&mut h, "a", 5);
    assert_eq!(h.bodies(), ["a=hello world", "b=body of b"]);
    assert!(!h.model.key_relay.is_holding());
    assert!(!h.model.undo.can_undo());
}

// トランスクルージョンの中での分割に失敗すると、画面は変わらず、ページも読み直さない。キーの保留は終わる。
#[test]
fn a_split_inside_a_transclusion_that_fails_changes_nothing_and_stops_holding_keys() {
    let mut h = transclusion_harness(Vec::new());
    h.api.fail_next("ApplyBatch", "offline");
    enter(&mut h, "c", 2);
    assert!(!h.model.key_relay.is_holding());
    assert_eq!(requests(&h), ["ApplyBatch"]);
    assert_eq!(h.items_ids(), ["a", "root"]);
}

// 次のエディタを待つ間に押されたキーは、そのエディタに渡される。待っていないときに押されたキーは、編集中の項目に返る（ADR 104、3a）。
// The fake server answers at once, so the wait is started by hand and ended by a merge.
#[test]
fn keys_pressed_while_waiting_for_the_next_editor_are_played_into_it() {
    let held = |k: &str| crate::model::DeferredKey {
        key: k.into(),
        code: format!("Key{}", k.to_uppercase()),
        shift_key: false,
        ctrl_key: false,
        alt_key: false,
        meta_key: false,
    };
    let mut h = harness();
    h.send(Event::KeyHeld(held("z")));
    h.model
        .key_relay
        .hold_until_focus(crate::outline::KeyTarget::new("a", None));
    h.send(Event::KeyHeld(held("x")));
    h.send(Event::BackspaceAtStart {
        item_id: "b".into(),
    });

    let replayed: Vec<Vec<String>> =
        h.ui.iter()
            .filter_map(|u| match u {
                crate::effects::UiOp::FocusEditor { replay_keys, .. } => {
                    Some(replay_keys.iter().map(|k| k.key.clone()).collect())
                }
                _ => None,
            })
            .collect();
    assert_eq!(replayed, [vec!["z".to_string()], vec!["x".to_string()]]);
}

// 分割の答えの新しい項目の並び順の値が、上と下の項目の値の間にないときは、ページを読み直す。サーバーが周りの項目の値を振り直したためで、コアの持つ値が古い。
#[test]
fn a_split_whose_new_index_is_not_between_its_neighbours_reads_the_page_again() {
    let mut h = harness();
    // The server gave the item below a new index, and the new item one past the old "b"
    h.api.answer_next(
        "ApplyBatch",
        batched(
            item("a", 1, "hello world"),
            item_with("new1", 1, |i| i.idx = "c".into()),
        ),
    );

    enter(&mut h, "a", 11);

    assert!(h.api.called("GetPageById"));
}

// 並び順の値のための読み直しは、項目の並び順の値だけを受け取り、本文は変えない。分割の直後は新しい項目を編集中で、保存前の入力を上書きしないためである。
#[test]
fn a_page_read_again_for_its_indices_takes_only_the_indices() {
    let mut h = harness();
    h.api.answer_next(
        "ApplyBatch",
        batched(
            item("a", 1, "hello world"),
            item_with("new1", 1, |i| i.idx = "c".into()),
        ),
    );
    let server_has = |id: &str, idx: &str| item_with(id, 1, |i| i.idx = idx.into());
    h.api.answer_next(
        "GetPageById",
        Ok(ApiOutput::Page(PageWithItems {
            page: Page {
                id: "page1".into(),
                ..Default::default()
            },
            items: vec![
                server_has("a", "a"),
                server_has("new1", "c"),
                server_has("b", "d"),
            ],
            ..Default::default()
        })),
    );

    enter(&mut h, "a", 11);

    assert_eq!(h.bodies(), ["a=hello world", "new1=", "b=body of b"]);
    let idx = |id: &str| h.model.state.get_item_by_id(id).unwrap().idx.clone();
    assert_eq!([idx("a"), idx("new1"), idx("b")], ["a", "c", "d"]);
}

// サーバーが分割で周りの項目の並び順の値を振り直しても、そのEnterのUndoとRedoは、新しい項目を元の位置に作り直す。
#[test]
fn undo_and_redo_of_an_enter_make_the_item_again_where_it_was_after_the_server_reindexed() {
    // b holds an index that sorts before the one the server gives the new item
    let mut h = Harness::with_items(vec![
        item("a", 1, "hello world"),
        item_with("b", 1, |i| {
            i.body = "body of b".into();
            i.idx = "a5".into();
        }),
    ]);
    h.edit_item("a");
    let at = |id: &str, idx: &str| item_with(id, 1, |i| i.idx = idx.into());
    h.api.answer_next(
        "ApplyBatch",
        batched(item("a", 1, "hello world"), at("new1", "b")),
    );
    h.api.answer_next(
        "GetPageById",
        Ok(ApiOutput::Page(PageWithItems {
            page: Page {
                id: "page1".into(),
                ..Default::default()
            },
            items: vec![at("a", "a"), at("new1", "b"), at("b", "c")],
            ..Default::default()
        })),
    );
    enter(&mut h, "a", 11);

    h.send(Event::Undo);
    h.send(Event::Redo);

    let BatchOpInput::Restore { position, .. } = &batches(&h)[2][0] else {
        panic!("not a create: {:?}", batches(&h));
    };
    assert_eq!(position, &ItemPosition::after("a"));
    assert_eq!(h.items_ids(), ["a", "new1", "b"]);
}

// 分割の答えの新しい項目の並び順の値が、上と下の項目の値の間にあるときは、ページを読み直さない。
#[test]
fn a_split_whose_new_index_is_between_its_neighbours_does_not_read_the_page_again() {
    let mut h = harness();

    enter(&mut h, "a", 11);

    assert!(!h.api.called("GetPageById"));
}
