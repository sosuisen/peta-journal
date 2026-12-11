//! A body of two top-level blocks or more is split into items when its edit ends (ADR 098).

use crate::app::{EditPlace, Event};
use crate::harness::{batch_calls, item, typed, update_calls, Harness};
use crate::model::{BatchOpInput, ItemExt, ItemPosition, PropertyValue, TranscludedTrees};
use crate::testing::item_with;

/// The update of the body of an item, as the split sends it for the first block.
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

/// The insert of a new item that a later block of a body becomes.
fn insert(name: &str, after: &str, level: i32, body: &str) -> BatchOpInput {
    BatchOpInput::Insert {
        name: Some(name.into()),
        page_id: "page1".into(),
        position: ItemPosition::after(after),
        level,
        body: body.into(),
        transclude_item_id: None,
        properties: Default::default(),
    }
}

fn finish(h: &mut Harness, item_id: &str) {
    h.send(Event::EditFinished {
        item_id: item_id.into(),
    });
}

// 分けたあとの元の項目は、サーバーが1つ目のブロックから読み取ったタグを持つ。
#[test]
fn the_item_split_takes_what_the_server_parsed_from_its_first_block() {
    let mut h = Harness::with_items(vec![item("a", 1, "")]);
    typed(&mut h, "a", "para #tag\n- item");
    finish(&mut h, "a");
    let a = h.model.state.get_item_by_id("a").expect("a is shown");
    assert_eq!(a.tags(), ["tag"]);
}

// 編集を終えると、2つのブロックの本文は1つのbatchで送られる。1つ目のブロックは元の項目に残り、2つ目は元の項目のすぐ下の同じレベルの新しい項目になる。答えのidで手元に並び、エディタは閉じる。
#[test]
fn the_end_of_an_edit_splits_a_body_of_two_blocks_into_two_items_in_one_batch() {
    let mut h = Harness::with_items(vec![item("a", 1, ""), item("d", 1, "d")]);
    typed(&mut h, "a", "para\n- item");
    finish(&mut h, "a");
    assert_eq!(
        batch_calls(&h.api),
        [vec![
            update("a", "para"),
            insert("$block2", "a", 1, "- item")
        ]]
    );
    assert_eq!(h.api.calls.len(), 1, "one request does it all");
    assert_eq!(h.outline(), ["a:1=para", "inserted1:1=- item", "d:1=d"]);
    assert!(!h.model.state.is_editing("a"));
}

// 子があり開いている項目では、新しい項目は元の項目のすぐ下に、子の先頭として1つ深いレベルで順に入る。元の項目の子を奪わない。
#[test]
fn the_new_items_of_an_open_parent_go_first_among_its_children() {
    let mut h = Harness::with_items(vec![item("a", 1, ""), item("c", 2, "child")]);
    typed(&mut h, "a", "# H\npara\n- item");
    finish(&mut h, "a");
    assert_eq!(
        batch_calls(&h.api),
        [vec![
            update("a", "# H"),
            insert("$block2", "a", 2, "para"),
            insert("$block3", "$block2", 2, "- item"),
        ]]
    );
    assert_eq!(
        h.outline(),
        [
            "a:1=# H",
            "inserted1:2=para",
            "inserted2:2=- item",
            "c:2=child"
        ]
    );
}

// 子があり畳んでいる項目では、新しい項目は最後の子孫の下に、元の項目と同じレベルで入る。子の先頭では、隠れて見えなくなるためである。
#[test]
fn the_new_item_of_a_collapsed_parent_goes_after_its_last_descendant() {
    let mut h = Harness::with_items(vec![
        item_with("a", 1, |i| i.collapsed = true),
        item("c", 2, "child"),
        item("g", 3, "grandchild"),
        item("b", 1, "b"),
    ]);
    typed(&mut h, "a", "para\n- item");
    finish(&mut h, "a");
    assert_eq!(
        batch_calls(&h.api),
        [vec![
            update("a", "para"),
            insert("$block2", "g", 1, "- item")
        ]]
    );
    assert_eq!(
        h.outline(),
        [
            "a:1=para",
            "c:2=child",
            "g:3=grandchild",
            "inserted1:1=- item",
            "b:1=b"
        ]
    );
}

// 新しい項目は、元の項目のプロパティを引き継がない。タスクの接頭辞は、1つ目のブロックに付いたまま元の項目に残る。
#[test]
fn the_new_items_take_no_properties_and_a_task_prefix_stays_in_the_first_block() {
    let mut h = Harness::with_items(vec![item_with("a", 1, |i| {
        i.types = vec!["task".into()];
        i.properties
            .insert("plan".into(), PropertyValue::Text("2026-12-02".into()));
    })]);
    typed(&mut h, "a", "- [ ] task\n# H");
    finish(&mut h, "a");
    assert_eq!(
        batch_calls(&h.api),
        [vec![
            update("a", "- [ ] task"),
            insert("$block2", "a", 1, "# H")
        ]]
    );
}

// 打って分けた結果は、取り消しの記録1つになる。1回の取り消しで、新しい項目が消え、元の項目の本文も打つ前に戻る。
#[test]
fn one_undo_takes_back_the_typing_and_the_items_that_the_split_made() {
    let mut h = Harness::with_items(vec![item("a", 1, "")]);
    typed(&mut h, "a", "# H\npara\n- item");
    finish(&mut h, "a");
    h.send(Event::Undo);
    assert_eq!(h.outline(), ["a:1="]);
    let undone = &batch_calls(&h.api)[1];
    assert!(
        matches!(&undone[0], BatchOpInput::Update { id, body: Some(body), .. } if id == "a" && body.is_empty())
    );
    assert_eq!(
        undone[1..],
        [
            BatchOpInput::Delete {
                id: "inserted2".into()
            },
            BatchOpInput::Delete {
                id: "inserted1".into()
            }
        ]
    );
}

// 別の項目をクリックして編集を離れたときも、本文は項目に分けて送られる。編集は、クリックした項目に移る。
#[test]
fn clicking_another_item_splits_the_body_of_the_one_left() {
    let mut h = Harness::with_items(vec![item("a", 1, ""), item("d", 1, "d")]);
    h.send(Event::EditRequested {
        item_id: "a".into(),
        place: EditPlace::Markdown(0),
    });
    typed(&mut h, "a", "para\n- item");
    h.send(Event::EditRequested {
        item_id: "d".into(),
        place: EditPlace::Markdown(0),
    });
    assert_eq!(
        batch_calls(&h.api),
        [vec![
            update("a", "para"),
            insert("$block2", "a", 1, "- item")
        ]]
    );
    assert_eq!(h.outline(), ["a:1=para", "inserted1:1=- item", "d:1=d"]);
    assert!(!h.model.state.is_editing("a"));
    assert!(h.model.state.is_editing("d"));
    assert_eq!(h.model.edits.edit_handovers, 0);
}

// #1590より前に保存された、2つのブロックの本文を持つ項目は、何も打たずに編集を終えても、項目に分けて送られる（ADR 098）。分けないと、`.md`を読み直した端末とだけ並びが食い違う（#1454）。
#[test]
fn finishing_the_edit_of_a_stored_body_of_two_blocks_splits_it_without_typing() {
    let mut h = Harness::with_items(vec![item("a", 1, "para\n- item"), item("d", 1, "d")]);
    h.edit_item("a");
    finish(&mut h, "a");
    assert_eq!(
        batch_calls(&h.api),
        [vec![
            update("a", "para"),
            insert("$block2", "a", 1, "- item")
        ]]
    );
    assert_eq!(h.outline(), ["a:1=para", "inserted1:1=- item", "d:1=d"]);
    assert!(!h.model.state.is_editing("a"));
}

// 何も打たずに別の項目をクリックして離れたときも、保存されていた2つのブロックの本文は項目に分けられ、編集はクリックした項目に移る。
#[test]
fn clicking_away_from_a_stored_body_of_two_blocks_splits_it_without_typing() {
    let mut h = Harness::with_items(vec![item("a", 1, "para\n- item"), item("d", 1, "d")]);
    h.send(Event::EditRequested {
        item_id: "a".into(),
        place: EditPlace::Markdown(0),
    });
    h.send(Event::EditRequested {
        item_id: "d".into(),
        place: EditPlace::Markdown(0),
    });
    assert_eq!(
        batch_calls(&h.api),
        [vec![
            update("a", "para"),
            insert("$block2", "a", 1, "- item")
        ]]
    );
    assert_eq!(h.outline(), ["a:1=para", "inserted1:1=- item", "d:1=d"]);
    assert!(h.model.state.is_editing("d"));
}

// シェルが閉じると伝えたとき、編集中の項目に打った2つのブロックの本文は、項目に分けて送られる。
#[test]
fn closing_splits_the_typed_body_of_two_blocks() {
    let mut h = Harness::with_items(vec![item("a", 1, "")]);
    typed(&mut h, "a", "para\n- item");
    h.send(Event::Closing);
    assert_eq!(
        batch_calls(&h.api),
        [vec![
            update("a", "para"),
            insert("$block2", "a", 1, "- item")
        ]]
    );
    assert_eq!(h.api.calls.len(), 1);
    assert_eq!(h.closes, 1);
}

/// A page with a transclusion root `root` of the source item `s` of the page `src`, which has
/// the child `sc`, and with the item `d` below it.
fn transclusion_harness() -> Harness {
    let mut h = Harness::with_items(vec![
        item_with("root", 1, |i| i.transclude_item_id = Some("s".into())),
        item("d", 1, "d"),
    ]);
    let on_source = |id: &str, level: i32, body: &str| {
        let mut source = item(id, level, body);
        source.page_id = "src".into();
        source
    };
    let mut trees = TranscludedTrees::new();
    trees.insert(
        "s".into(),
        vec![on_source("s", 1, "src"), on_source("sc", 2, "child")],
    );
    h.model.state.set_transcluded_trees(trees);
    h
}

// 打った文を持つトランスクルージョンのルートが、Inputのまま消えると、打った文は保存されずに消え、元の項目の名で待っていた自動保存の時計も止まる（ADR 120、決定5、T27）。
#[test]
fn a_typed_transclusion_root_that_goes_stops_the_auto_save_of_its_source() {
    let mut h = transclusion_harness();
    typed(&mut h, "root", "typed");
    assert!(h.model.edits.pending_saves.contains_key("s"));

    let gone = h.model.state.delete_items(&["root".to_string()]);
    h.take(gone);
    h.fire_timers();

    assert!(h.model.edits.pending_saves.is_empty());
    assert!(update_calls(&h.api).is_empty());
}

/// The names of the requests sent, in their order
fn requests(h: &Harness) -> Vec<&'static str> {
    h.api.calls.iter().map(crate::harness::op_name).collect()
}

// トランスクルージョンのルートに打った本文を分けた新しい項目は、表示している元の項目のページに、元の項目について決まる場所に作られる。答えが届くと、ページを読み直す。
#[test]
fn the_new_items_of_a_transclusion_root_go_on_the_page_of_its_source() {
    let mut h = transclusion_harness();
    typed(&mut h, "root", "para\n- item");
    finish(&mut h, "root");
    let mut inserted = insert("$block2", "s", 2, "- item");
    if let BatchOpInput::Insert { page_id, .. } = &mut inserted {
        *page_id = "src".into();
    }
    assert_eq!(batch_calls(&h.api), [vec![update("s", "para"), inserted]]);
    assert_eq!(requests(&h), ["ApplyBatch", "GetPageById"]);
}

// トランスクルージョンで表示している子孫の項目に打った本文も、その項目のページに、その項目について決まる場所に分けられる。
#[test]
fn the_new_items_of_a_transcluded_descendant_go_below_it_on_its_page() {
    let mut h = transclusion_harness();
    typed(&mut h, "sc", "para\n- item");
    finish(&mut h, "sc");
    let mut inserted = insert("$block2", "sc", 2, "- item");
    if let BatchOpInput::Insert { page_id, .. } = &mut inserted {
        *page_id = "src".into();
    }
    assert_eq!(batch_calls(&h.api), [vec![update("sc", "para"), inserted]]);
    assert_eq!(requests(&h), ["ApplyBatch", "GetPageById"]);
}

// 答えを待つ間、トランスクルージョンのルートは、1つ目のブロックだけを見せる。
#[test]
fn a_transclusion_root_shows_the_first_block_while_the_split_is_on_its_way() {
    let mut h = transclusion_harness();
    typed(&mut h, "root", "para\n- item");
    h.hold("ApplyBatch");
    finish(&mut h, "root");
    assert_eq!(h.bodies(), ["root=para", "d=d"]);
}

// サーバーが新しい項目に、手元の並びで上と下の間に入らない並びの値を付けたときは、ページの並びの値を読み直す。サーバーは周りの値を付け直すことがある。
#[test]
fn the_indices_are_read_again_when_a_new_item_does_not_sort_in_its_place() {
    // The server gives the new item the index that "b" holds here
    let b = item_with("b", 1, |i| {
        i.body = "b".into();
        i.idx = "a\u{1}".into();
    });
    let mut h = Harness::with_items(vec![item("a", 1, ""), b]);
    typed(&mut h, "a", "para\n- item");
    finish(&mut h, "a");
    assert_eq!(requests(&h), ["ApplyBatch", "GetPageById"]);
    assert_eq!(h.outline(), ["a:1=para", "inserted1:1=- item", "b:1=b"]);
}

// 2つ以上のブロックの本文を持つ項目を消して取り消すと、1つ目のブロックが元のidの項目に戻り、2つ目からのブロックは同じ要求で新しい項目になる。新しい項目はすぐ見え、答えのidに替わる。
#[test]
fn the_undo_of_a_delete_makes_an_item_of_two_blocks_again_as_two_items() {
    let mut h = Harness::with_items(vec![item("a", 1, "x"), item("d", 1, "d")]);
    h.model.undo.begin("delete-selection", None);
    h.model.undo.push_delete(&item("b", 1, "para\n- item"));
    h.model.undo.commit(None, 0);
    h.hold("ApplyBatch");

    h.send(Event::Undo);

    assert_eq!(h.bodies(), ["a=x", "b=para", "$sync1-block2=- item", "d=d"]);
    let shown = h.model.state.get_item_by_id("$sync1-block2").unwrap();
    assert_eq!((shown.page_id.as_str(), shown.level), ("page1", 1));
    h.release_held();
    assert_eq!(
        batch_calls(&h.api),
        [vec![
            BatchOpInput::Restore {
                id: "b".into(),
                page_id: "page1".into(),
                position: ItemPosition::after("a"),
                level: 1,
                body: "para".into(),
                transclude_item_id: None,
                properties: Default::default(),
            },
            insert("$sync1-block2", "b", 1, "- item"),
        ]]
    );
    assert_eq!(h.bodies(), ["a=x", "b=para", "inserted2=- item", "d=d"]);
    assert_eq!(requests(&h), ["ApplyBatch"]);
}

// やり直しで送る本文の更新も、2つ以上のブロックなら、送る前に項目に分ける。
#[test]
fn a_redo_splits_a_body_of_two_blocks_before_it_sends_it() {
    let mut h = Harness::with_items(vec![item("a", 1, "para"), item("c", 1, "c")]);
    let mut typed = item("a", 1, "para\n- item");
    typed.idx = "a".into();
    h.model.undo.begin("body", None);
    h.model.undo.push_update(&item("a", 1, "para"), &typed);
    h.model.undo.commit(None, 0);
    h.send(Event::Undo);
    h.send(Event::Redo);
    let redo = batch_calls(&h.api).pop().expect("the redo is sent");
    assert_eq!(redo[0], {
        let mut first = update("a", "para");
        if let BatchOpInput::Update {
            level, collapsed, ..
        } = &mut first
        {
            *level = Some(1);
            *collapsed = Some(false);
        }
        first
    });
    assert_eq!(redo[1..], [insert("$sync2-block2", "a", 1, "- item")]);
}

// トランスクルージョンが見せていた、2つのブロックの本文の項目を消して取り消すと、元のページで、作り直した項目のすぐ下に、同じレベルで新しい項目ができる。このページは、元のページの並びを持たないためである。
#[test]
fn the_undo_of_a_delete_in_a_transclusion_splits_the_body_below_the_item_made_again() {
    let mut h = transclusion_harness();
    let mut gone = item("sd", 2, "para\n- item");
    gone.page_id = "src".into();
    h.model.undo.begin("delete-selection", None);
    h.model.undo.push_delete(&gone);
    h.model.undo.commit(None, 0);

    h.send(Event::Undo);

    let mut inserted = insert("$sync1-block2", "sd", 2, "- item");
    if let BatchOpInput::Insert { page_id, .. } = &mut inserted {
        *page_id = "src".into();
    }
    let batch = batch_calls(&h.api).remove(0);
    assert!(
        matches!(&batch[0], BatchOpInput::Restore { id, body, .. } if id == "sd" && body == "para")
    );
    assert_eq!(batch[1..], [inserted]);
}

/// Whether a batch inserts a new item, which takes an id the server gives.
fn inserts(batch: &[BatchOpInput]) -> bool {
    batch
        .iter()
        .any(|op| matches!(op, BatchOpInput::Insert { .. }))
}

// 2つのブロックを打って編集を終え、取り消しとやり直しを何度くり返しても、項目は重ならず、どの段も同じ並びになる。
#[test]
fn undoing_and_redoing_a_split_again_and_again_makes_no_item_twice() {
    let mut h = Harness::with_items(vec![item("a", 1, ""), item("d", 1, "d")]);
    typed(&mut h, "a", "para\n- item");
    finish(&mut h, "a");
    let split = ["a=para", "inserted1=- item", "d=d"];
    assert_eq!(h.bodies(), split);

    for _ in 0..2 {
        h.send(Event::Undo);
        assert_eq!(h.bodies(), ["a=", "d=d"]);
        h.send(Event::Redo);
        assert_eq!(h.bodies(), split);
    }
    let batches = batch_calls(&h.api);
    assert!(!batches[1..].iter().any(|batch| inserts(batch)));
}

// トランスクルージョンのルートに打って分けた記録は、打つ前の本文と1つ目のブロックを持つ。ほかの項目の記録の、2つ以上のブロックの本文には触れない。
#[test]
fn a_split_takes_in_the_typing_of_its_item_only() {
    let mut h = transclusion_harness();
    let other = item("x", 1, "para\n- other");
    h.model.undo.begin("delete-selection", None);
    h.model.undo.push_delete(&other);
    h.model.undo.commit(None, 0);
    typed(&mut h, "root", "para\n- item");
    finish(&mut h, "root");

    let split = h.model.undo.pop_undo().unwrap();
    assert_eq!(split.label, "blocks");
    let bodies: Vec<(&str, &str)> = (split.ops.iter())
        .filter_map(|op| match op {
            crate::outline::UndoOp::Update { before, after } => {
                Some((before.body.as_str(), after.body.as_str()))
            }
            _ => None,
        })
        .collect();
    assert_eq!(bodies, [("src", "para")]);
    let deleted = h.model.undo.pop_undo().unwrap();
    assert_eq!(
        deleted.ops,
        [crate::outline::UndoOp::Delete { item: other }]
    );
}

// 取り消しで分けた本文の新しい項目は、取り消しの履歴に入る。やり直しは2つの項目を消し、もう一度の取り消しは、2つを同じidで戻す。
#[test]
fn the_items_that_an_undo_splits_off_are_undone_and_redone_with_it() {
    let mut h = Harness::with_items(vec![item("a", 1, "x"), item("d", 1, "d")]);
    h.model.undo.begin("delete-selection", None);
    h.model.undo.push_delete(&item("b", 1, "para\n- item"));
    h.model.undo.commit(None, 0);
    let made = ["a=x", "b=para", "inserted2=- item", "d=d"];

    h.send(Event::Undo);
    assert_eq!(h.bodies(), made);
    h.send(Event::Redo);
    assert_eq!(h.bodies(), ["a=x", "d=d"]);
    h.send(Event::Undo);
    assert_eq!(h.bodies(), made);

    let batches = batch_calls(&h.api);
    let deleted = |id: &str| BatchOpInput::Delete { id: id.into() };
    assert!(batches[1].contains(&deleted("b")) && batches[1].contains(&deleted("inserted2")));
    let made_again = |id: &str| {
        (batches[2].iter())
            .any(|op| matches!(op, BatchOpInput::Restore { id: made, .. } if made == id))
    };
    assert!(made_again("b") && made_again("inserted2"));
    assert!(!inserts(&batches[1]) && !inserts(&batches[2]));
}

/// A harness whose undo stack deletes the item `c`, and then the item `b` of two blocks.
fn deleted_two_blocks() -> Harness {
    let mut h = Harness::with_items(vec![item("a", 1, "x"), item("d", 1, "d")]);
    h.model.undo.begin("delete-selection", None);
    h.model.undo.push_delete(&item("c", 1, "c"));
    h.model.undo.commit(None, 0);
    h.model.undo.begin("delete-selection", None);
    h.model.undo.push_delete(&item("b", 1, "para\n- item"));
    h.model.undo.commit(None, 0);
    h
}

// 取り消しが分けた項目のidを待つ間に押した取り消しは、答えのあとで走る。待つ間の履歴は、項目のidを持たないためである。
#[test]
fn an_undo_waits_for_the_ids_of_the_items_that_the_undo_before_split_off() {
    let mut h = deleted_two_blocks();
    h.hold("ApplyBatch");
    h.send(Event::Undo);
    h.send(Event::Undo);
    assert!(!h.bodies().contains(&"c=c".to_string()));

    h.release_held();

    assert_eq!(batch_calls(&h.api).len(), 2);
    assert!(h.bodies().contains(&"c=c".to_string()));
}

// 取り消しが分けた項目のidを待つ間に押した取り消しとやり直しは、取っておき、答えが届いてから押した順に行う。
#[test]
fn undos_and_redos_pressed_while_the_split_waits_run_in_their_order_after_it() {
    let mut h = deleted_two_blocks();
    h.hold("ApplyBatch");
    h.send(Event::Undo);
    h.send(Event::Undo);
    h.send(Event::Redo);
    h.release_held();
    assert_eq!(batch_calls(&h.api).len(), 3);
    assert_eq!(h.bodies(), ["a=x", "b=para", "inserted2=- item", "d=d"]);
}

// 取り消しの要求が断られたら、履歴は、分けた項目を忘れる。サーバーは、その項目を作っていない。
#[test]
fn the_history_forgets_the_items_split_off_by_an_undo_that_the_server_refused() {
    let mut h = deleted_two_blocks();
    h.api.fail_next("ApplyBatch", "refused");
    h.send(Event::Undo);
    let redo = h.model.undo.pop_redo().expect("the undo is there to redo");
    assert_eq!(redo.ops.len(), 1);
}

/// The bodies that the end of the edit of a body sends, the first block first. A body that
/// stays one block is saved as it is.
fn sent_bodies(body: &str) -> Vec<String> {
    let mut h = Harness::with_items(vec![item("a", 1, ""), item("d", 1, "d")]);
    typed(&mut h, "a", body);
    finish(&mut h, "a");
    let batch = batch_calls(&h.api).pop();
    let Some(batch) = batch else {
        return vec![body.to_string()];
    };
    (batch.into_iter())
        .filter_map(|op| match op {
            BatchOpInput::Update { body, .. } => body,
            BatchOpInput::Insert { body, .. } => Some(body),
            _ => None,
        })
        .collect()
}

// 空行で分けたブロックは、打ったとおりのブロックの項目に分かれる。空の項目や、壊れた引用の項目はできない（ADR 099）。
#[test]
fn a_body_is_split_into_the_blocks_as_they_were_typed() {
    let cases: [(&str, &[&str]); 4] = [
        ("```\ncode\n```\n\n> quote", &["```\ncode\n```", "> quote"]),
        (
            "> quote\n\n>>>\nlong quote\n>>>",
            &["> quote", ">>>\nlong quote\n>>>"],
        ),
        (
            "para\n\n>>>\nlong quote\n>>>",
            &["para", ">>>\nlong quote\n>>>"],
        ),
        ("# heading\n\n\npara", &["# heading", "para"]),
    ];
    for (body, blocks) in cases {
        assert_eq!(sent_bodies(body), blocks, "{body:?}");
    }
}

// 空行で分けた段落どうしは、1つの項目に残る。ただし、後ろの段落と組んで見出しや表ができるときは、分かれる（ADR 099）。
#[test]
fn paragraphs_stay_in_one_item_unless_a_backslash_line_would_change_their_form() {
    assert_eq!(sent_bodies("one\n\ntwo"), ["one\n\ntwo"]);
    assert_eq!(sent_bodies("one\n\n\ntwo"), ["one\n\n\ntwo"]);
    assert_eq!(sent_bodies("one\n\n==="), ["one", "==="]);
    assert_eq!(sent_bodies("one\n\n|---|"), ["one", "|---|"]);
}

// 分割の取り消しは、その前に打って編集を出たほかの項目の本文を戻さない。それは、次の取り消しで戻る。
#[test]
fn the_undo_of_a_split_keeps_the_typing_of_another_item() {
    let mut h = transclusion_harness();
    // The text of d goes to the server as the edit leaves d for the root (ADR 120, 5)
    typed(&mut h, "d", "dd");
    // The page read again after the split still has the item typed into
    let still_there: Vec<_> = h
        .model
        .state
        .items()
        .iter()
        .map(|i| (**i).clone())
        .collect();
    h.api.answer_next(
        "GetPageById",
        Ok(crate::effects::ApiOutput::Page(
            crate::model::PageWithItems {
                items: still_there,
                ..Default::default()
            },
        )),
    );
    typed(&mut h, "root", "para\n- item");
    finish(&mut h, "root");

    h.send(Event::Undo);
    assert_eq!(h.model.state.get_item_by_id("d").unwrap().body, "dd");
    h.send(Event::Undo);
    assert_eq!(h.model.state.get_item_by_id("d").unwrap().body, "d");
}
