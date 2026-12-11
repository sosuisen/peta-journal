//! The save that ends the edit of an item answers late: the editor of the item closes then,
//! unless an edit of the item began again while the save was on its way.

use crate::app::{EditPlace, Event};
use crate::effects::{ApiOutput, SseEvent};
use crate::harness::{item, typed, update_calls, Harness};
use crate::model::PageWithItems;

/// Two items, with "a" edited and typed into, as a click on it and a key would leave them.
fn typed_into_a() -> Harness {
    let mut h = Harness::with_items(vec![item("a", 1, "hello"), item("b", 1, "body of b")]);
    click(&mut h, "a");
    typed(&mut h, "a", "hello!");
    h
}

fn click(h: &mut Harness, item_id: &str) {
    h.send(Event::EditRequested {
        item_id: item_id.into(),
        place: EditPlace::Unplaced,
    });
}

/// The item whose editor the view asks the shell to focus.
fn asked_to_edit(h: &Harness) -> Option<String> {
    h.view().outline.focus_request.map(|r| r.item_id)
}

// 打った項目aからbをクリックすると、aは保存が返るまで編集中で、保存が返るとaの編集は終わる。
#[test]
fn the_edit_of_the_item_left_ends_when_its_save_returns() {
    let mut h = typed_into_a();
    h.hold("UpdateItem");
    click(&mut h, "b");
    assert!(h.model.state.is_editing("a"));
    h.release_held();
    assert_eq!(asked_to_edit(&h).as_deref(), Some("b"));
    assert!(!h.model.state.is_editing("a"));
    assert!(h.model.state.is_editing("b"));
}

// bのあとにクリックした項目aに打ち、aの入力欄が外れると、aは保存が返るまで編集中で、保存が返るとaの編集は終わる。
#[test]
fn the_edit_of_an_item_ends_when_the_save_after_its_blur_returns() {
    let mut h = Harness::with_items(vec![item("a", 1, "hello"), item("b", 1, "body of b")]);
    click(&mut h, "b");
    click(&mut h, "a");
    typed(&mut h, "a", "hello!");
    h.hold("UpdateItem");
    h.send(Event::EditFinished {
        item_id: "a".into(),
    });
    assert!(h.model.state.is_editing("a"));
    h.release_held();
    assert!(!h.model.state.is_editing("a"));
}

// 打った項目aからbをクリックし、aの保存が返る前にaをクリックし直すと、保存が返ったあともaは編集中のままである。遅れて届く保存の答えは、そのあとに始まった編集を終えない。
#[test]
fn an_item_clicked_again_before_its_save_returns_stays_edited() {
    let mut h = typed_into_a();
    h.hold("UpdateItem");
    click(&mut h, "b");
    click(&mut h, "a");
    h.release_held();
    assert_eq!(asked_to_edit(&h).as_deref(), Some("a"));
    assert!(h.model.state.is_editing("a"));
    assert!(!h.model.state.is_editing("b"));
}

// 打った項目aの入力欄が外れて保存が始まり、保存が返る前にaをクリックし直すと、保存が返ったあともaは編集中のままである。
#[test]
fn an_item_clicked_again_after_its_blur_and_before_its_save_returns_stays_edited() {
    let mut h = typed_into_a();
    h.hold("UpdateItem");
    h.send(Event::EditFinished {
        item_id: "a".into(),
    });
    click(&mut h, "a");
    h.release_held();
    assert_eq!(asked_to_edit(&h).as_deref(), Some("a"));
    assert!(h.model.state.is_editing("a"));
}

// 打った項目aの入力欄が外れ、遅れて保存が返ると、aの編集は終わる。そのあいだに、aでない編集欄が文を求められても同じである。
#[test]
fn a_late_save_after_a_blur_ends_the_edit_even_after_an_editor_that_is_no_item_was_asked() {
    let mut h = typed_into_a();
    h.hold("UpdateItem");
    h.send(Event::EditFinished {
        item_id: "a".into(),
    });
    let now_ms = h.now_ms;
    h.send(Event::Typed {
        item_id: "atlas-dialog".into(),
        body: "see [[".into(),
        cursor: 6,
        now_ms,
        told: 0,
    });
    h.release_held();
    assert!(!h.model.state.is_editing("a"));
}

// aをクリックし直したあと、保存が返る前にbへ戻ると、保存が返ったあとにaの編集の印は残らない。bは編集中である。
#[test]
fn an_item_clicked_again_and_left_again_before_its_save_returns_is_no_longer_edited() {
    let mut h = typed_into_a();
    h.hold("UpdateItem");
    click(&mut h, "b");
    click(&mut h, "a");
    click(&mut h, "b");
    h.release_held();
    assert_eq!(asked_to_edit(&h).as_deref(), Some("b"));
    assert!(!h.model.state.is_editing("a"));
    assert!(h.model.state.is_editing("b"));
}

// aをクリックし直したあとで保存が失敗しても、aは編集中で、bは編集中でない。
#[test]
fn an_item_clicked_again_stays_edited_when_its_save_fails() {
    let mut h = typed_into_a();
    h.hold("UpdateItem");
    click(&mut h, "b");
    click(&mut h, "a");
    h.api.fail_next("UpdateItem", "offline");
    h.release_held();
    assert_eq!(asked_to_edit(&h).as_deref(), Some("a"));
    assert!(h.model.state.is_editing("a"));
    assert!(!h.model.state.is_editing("b"));
}

// aをクリックし直したあと、保存が返る前に、ファイルの変更でaが消えると、編集は上の項目に移る。遅れて届く保存の答えは、その編集を終えない。
#[test]
fn a_late_save_of_an_item_that_went_meanwhile_leaves_the_edit_that_moved_on() {
    let mut h = Harness::with_items(vec![item("b", 1, "body of b"), item("a", 1, "hello")]);
    click(&mut h, "a");
    typed(&mut h, "a", "hello!");
    h.hold("UpdateItem");
    click(&mut h, "b");
    click(&mut h, "a");
    h.api.answer_next(
        "GetPageById",
        Ok(ApiOutput::Page(PageWithItems {
            items: vec![item("b", 1, "body of b")],
            ..Default::default()
        })),
    );
    h.send(Event::Sse(SseEvent::Message(
        r#"{"type":"pagesUpdated","pageId":"page1","source":"file"}"#.into(),
    )));
    h.release_held();
    assert_eq!(h.bodies(), ["b=body of b"]);
    assert_eq!(asked_to_edit(&h).as_deref(), Some("b"));
    assert!(h.model.state.is_editing("b"));
    assert!(!h.model.state.is_editing("a"));
}

/// The number of the request that asks the shell to focus an editor: a new request has a
/// greater one.
fn focus_requests(h: &Harness) -> u64 {
    h.view().outline.focus_request.map_or(0, |r| r.seq)
}

// aをクリックし直したあと、保存が返る前に入力欄の外をクリックすると、保存が返ったあとにaの編集の印は残らない。そのあとのファイルの変更も、aの入力欄を開き直さない。
#[test]
fn an_item_clicked_again_and_blurred_before_its_save_returns_is_no_longer_edited() {
    let mut h = typed_into_a();
    h.hold("UpdateItem");
    click(&mut h, "b");
    click(&mut h, "a");
    h.send(Event::EditFinished {
        item_id: "a".into(),
    });
    h.release_held();
    assert!(!h.model.state.is_editing("a"));
    let asked = focus_requests(&h);
    h.api.answer_next(
        "GetPageById",
        Ok(ApiOutput::Page(PageWithItems {
            items: vec![
                item("a", 1, "changed in the file"),
                item("b", 1, "body of b"),
            ],
            ..Default::default()
        })),
    );
    h.send(Event::Sse(SseEvent::Message(
        r#"{"type":"pagesUpdated","pageId":"page1","source":"file"}"#.into(),
    )));
    assert_eq!(h.bodies(), ["a=changed in the file", "b=body of b"]);
    assert_eq!(focus_requests(&h), asked);
}

// aをクリックし直したあと、保存が返る前にaを動かすと、描き直しでaの入力欄が外れても、aの編集は続く。動かす間の外れは、引き継ぎが止める。
#[test]
fn an_item_clicked_again_and_moved_before_its_save_returns_stays_edited() {
    let mut h = typed_into_a();
    h.hold("UpdateItem");
    click(&mut h, "b");
    click(&mut h, "a");
    h.blurs_when_drawn = Some("a".into());
    h.send(Event::MoveDown {
        item_id: "a".into(),
    });
    assert_eq!(h.items_ids(), ["b", "a"]);
    assert!(h.model.state.is_editing("a"));
    h.release_held();
    assert!(h.model.state.is_editing("a"));
}

// 打った項目aからbをクリックしたあと、保存が返る前にaの入力欄の外れが届いても、何も起きない。aは二度保存されず、保存が返るまで編集中で、bの編集も続く（ADR 057）。
#[test]
fn the_late_blur_of_the_item_left_does_nothing_while_its_save_runs() {
    let mut h = typed_into_a();
    h.hold("UpdateItem");
    click(&mut h, "b");
    h.send(Event::EditFinished {
        item_id: "a".into(),
    });
    assert!(h.model.state.is_editing("a"));
    h.release_held();
    assert_eq!(update_calls(&h.api), [("a".into(), Some("hello!".into()))]);
    assert!(!h.model.state.is_editing("a"));
    assert!(h.model.state.is_editing("b"));
}

// aをクリックし直して打ち、保存が返る前に入力欄の外をクリックすると、打った文は保存され、保存が返るとaの編集は終わる。
#[test]
fn the_typing_in_an_item_clicked_again_is_saved_when_it_blurs_before_the_first_save_returns() {
    let mut h = typed_into_a();
    h.hold("UpdateItem");
    click(&mut h, "b");
    click(&mut h, "a");
    typed(&mut h, "a", "hello again");
    h.send(Event::EditFinished {
        item_id: "a".into(),
    });
    h.release_held();
    assert_eq!(
        update_calls(&h.api),
        [
            ("a".into(), Some("hello!".into())),
            ("a".into(), Some("hello again".into()))
        ]
    );
    assert!(!h.model.state.is_editing("a"));
    assert!(!h.model.state.is_editing("b"));
}

// aに打ってbをクリックし、bにも打ってからaをクリックし直し、保存が返る前に入力欄の外をクリックすると、保存が返ったあと、aにもbにも編集の印は残らない。
#[test]
fn an_item_clicked_again_from_a_typed_item_and_blurred_before_the_saves_return_is_no_longer_edited()
{
    let mut h = typed_into_a();
    h.hold("UpdateItem");
    click(&mut h, "b");
    typed(&mut h, "b", "body of b!");
    click(&mut h, "a");
    h.send(Event::EditFinished {
        item_id: "a".into(),
    });
    h.release_held();
    assert!(!h.model.state.is_editing("a"));
    assert!(!h.model.state.is_editing("b"));
}

// 打った項目aからbをクリックし、aの保存が返る前に入力欄の外をクリックすると、bの編集は終わる。引き継ぎが止めるのは、離れたaの外れだけである。
#[test]
fn the_item_clicked_ends_its_edit_when_it_blurs_before_the_save_of_the_item_left_returns() {
    let mut h = typed_into_a();
    h.hold("UpdateItem");
    click(&mut h, "b");
    h.send(Event::EditFinished {
        item_id: "b".into(),
    });
    assert!(!h.model.state.is_editing("b"));
    h.release_held();
    assert!(!h.model.state.is_editing("a"));
    assert!(!h.model.state.is_editing("b"));
}

// aをクリックし直して動かし、移動が終わったあと、aの保存が返る前に入力欄の外をクリックすると、保存が返ったあとにaの編集の印は残らない。終わった移動は、外れを止めない。
#[test]
fn an_item_clicked_again_moved_and_blurred_before_its_save_returns_is_no_longer_edited() {
    let mut h = typed_into_a();
    h.hold("UpdateItem");
    click(&mut h, "b");
    click(&mut h, "a");
    h.blurs_when_drawn = Some("a".into());
    h.send(Event::MoveDown {
        item_id: "a".into(),
    });
    h.blurs_when_drawn = None;
    h.send(Event::EditFinished {
        item_id: "a".into(),
    });
    h.release_held();
    assert_eq!(h.items_ids(), ["b", "a"]);
    assert!(!h.model.state.is_editing("a"));
}

// bをクリックしたときに起きたaの入力欄の外れが、aをクリックし直したあとに遅れて届いても、利用者が今いるaの編集は終わらない。
// 今は終わる（#1727）。届く出来事は`an_item_clicked_again_and_blurred_before_its_save_returns_is_no_longer_edited`と同じで、コアには見分けられない。
#[test]
#[ignore = "#1727: a late blur of the item left ends its edit after it was clicked again"]
fn the_late_blur_of_the_item_left_does_not_end_its_edit_after_it_was_clicked_again() {
    let mut h = typed_into_a();
    h.hold("UpdateItem");
    click(&mut h, "b");
    click(&mut h, "a");
    h.send(Event::EditFinished {
        item_id: "a".into(),
    });
    h.release_held();
    assert!(h.model.state.is_editing("a"));
}

/// The number of the save that the item `id` awaits.
fn save_awaited(h: &Harness, id: &str) -> u64 {
    h.model.state.awaiting_save()[id]
}

// 打った項目aから下の矢印で出ると、編集はすぐにbへ移り、aの保存は1回だけ出る。そのあとに届いたaの入力欄の外れと自動保存の時計は、もう一度保存を出さない（ADR 120、決定5）。
#[test]
fn an_arrow_moves_the_edit_at_once_and_saves_the_item_left_once() {
    let mut h = typed_into_a();
    h.hold("UpdateItem");

    h.send(Event::NavigateDown {
        item_id: "a".into(),
        cursor: 0,
    });
    assert_eq!(h.model.state.input_item_id(), Some("b"));
    assert!(h.model.state.awaiting_save().contains_key("a"));
    h.send(Event::EditFinished {
        item_id: "a".into(),
    });
    h.fire_timers();
    h.release_held();

    assert_eq!(update_calls(&h.api), [("a".into(), Some("hello!".into()))]);
    assert!(!h.model.state.is_editing("a"));
    assert_eq!(h.model.state.input_item_id(), Some("b"));
}

// 保存待ちの項目は、待っている番号の保存の答えでだけ外れる。前の保存の答えが後から届いても、新しい保存を待ったままである（ADR 120、決定6）。
#[test]
fn an_answer_to_an_older_save_leaves_the_item_awaiting_its_newer_save() {
    let mut h = typed_into_a();
    h.hold("UpdateItem");
    click(&mut h, "b");
    let older = save_awaited(&h, "a");
    click(&mut h, "a");
    typed(&mut h, "a", "hello!!");
    click(&mut h, "b");
    let newer = save_awaited(&h, "a");
    assert!(newer > older);

    h.send(Event::EditorClosed {
        item_id: "a".into(),
        save: Some(older),
    });
    assert!(h.model.state.awaiting_save().contains_key("a"));
    h.send(Event::EditorClosed {
        item_id: "a".into(),
        save: Some(newer),
    });
    assert!(!h.model.state.awaiting_save().contains_key("a"));
}

// 打った項目aからEscで選択に移ると、aの保存の答えが届くまで、選択の間もaは保存待ちである（ADR 120、決定10）。
#[test]
fn an_item_left_for_a_selection_awaits_its_save_while_selected() {
    let mut h = typed_into_a();
    h.hold("UpdateItem");

    h.send(Event::ShiftSelect {
        item_id: "a".into(),
    });
    assert!(matches!(
        h.model.state.mode(),
        crate::outline::mode::Mode::Select(_)
    ));
    assert!(h.model.state.awaiting_save().contains_key("a"));
    h.release_held();

    assert!(matches!(
        h.model.state.mode(),
        crate::outline::mode::Mode::Select(_)
    ));
    assert!(!h.model.state.awaiting_save().contains_key("a"));
    assert_eq!(update_calls(&h.api), [("a".into(), Some("hello!".into()))]);
}

// 入力欄の残ったInputでない項目に、打った文が届くと、自動保存を待たずにその場で保存に出て、項目は保存の答えまで保存待ちである（ADR 120、決定5。iOSとAndroidの残った入力欄、Emacsで注文がポイントを置いた項目）。
#[test]
fn text_typed_into_an_item_out_of_the_input_mode_is_saved_at_once() {
    let mut h = Harness::with_items(vec![item("a", 1, "hello"), item("b", 1, "body of b")]);
    click(&mut h, "b");
    h.hold("UpdateItem");

    let now_ms = h.now_ms;
    h.send(Event::BodyChanged {
        item_id: "a".into(),
        body: "hello!".into(),
        now_ms,
        told: 1,
    });

    assert_eq!(h.model.state.input_item_id(), Some("b"));
    assert!(h.model.state.awaiting_save().contains_key("a"));
    assert!(h.timers.is_empty(), "no auto-save waits for a pause");
    h.release_held();
    assert_eq!(update_calls(&h.api), [("a".into(), Some("hello!".into()))]);
    assert!(!h.model.state.awaiting_save().contains_key("a"));
}

// Inputでないトランスクルージョンのルートに打った文が届くと、元の項目の本文も変わり、その場で元の項目へ保存に出る（ADR 120、決定5）。
#[test]
fn text_typed_into_a_transclusion_root_out_of_the_input_mode_goes_to_its_source_at_once() {
    let root = crate::testing::item_with("r", 1, |i| {
        i.body = "hello".into();
        i.transclude_item_id = Some("s".into());
    });
    let mut h = Harness::with_items(vec![root, item("b", 1, "body of b")]);
    let mut trees = crate::model::TranscludedTrees::new();
    trees.insert("s".into(), vec![item("s", 1, "hello")]);
    h.model.state.set_transcluded_trees(trees);
    click(&mut h, "b");
    h.hold("UpdateItem");

    let now_ms = h.now_ms;
    h.send(Event::BodyChanged {
        item_id: "r".into(),
        body: "hello!".into(),
        now_ms,
        told: 1,
    });

    // The source shows the text before the answer to its save comes
    assert_eq!(h.model.state.transcluded_trees()["s"][0].body, "hello!");
    h.release_held();
    assert_eq!(update_calls(&h.api), [("s".into(), Some("hello!".into()))]);
    assert_eq!(h.model.state.input_item_id(), Some("b"));
}
