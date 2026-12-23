//! The entry actions of the Input mode (ADR 120, 4): a step into the Input mode asks the shell
//! to focus the editor of its item, and only the item of the Input mode is the one edited
//! (ADR 120, 1 and 11).

use crate::app::{EditPlace, Event};
use crate::effects::{ApiOutput, SseEvent};
use crate::harness::{item, typed, Harness};
use crate::model::PageWithItems;
use crate::outline::transition::Trigger;

fn click(h: &mut Harness, item_id: &str) {
    h.send(Event::EditRequested {
        item_id: item_id.into(),
        place: EditPlace::Unplaced,
    });
}

fn blur(h: &mut Harness, item_id: &str) {
    h.send(Event::EditFinished {
        item_id: item_id.into(),
    });
}

/// The item and the cursor that the view asks the shell to focus, and the number of the
/// request.
fn asked(h: &Harness) -> Option<(String, Option<usize>, u64)> {
    (h.view().outline.focus_request).map(|r| (r.item_id, r.cursor, r.seq))
}

/// The page is read again after a change in its file, and the server has `items` only.
fn read_again(h: &mut Harness, items: Vec<crate::model::Item>) {
    h.api.answer_next(
        "GetPageById",
        Ok(ApiOutput::Page(PageWithItems {
            items,
            ..Default::default()
        })),
    );
    h.send(Event::Sse(SseEvent::Message(
        r#"{"type":"pagesUpdated","pageId":"page1","source":"file"}"#.into(),
    )));
}

// viewのfocused_item_idは、Inputの項目である。編集を終えてReadになると、Noneになる（ADR 120、決定11）。
#[test]
fn the_view_names_the_item_of_the_input_mode_and_none_in_read() {
    let mut h = Harness::with_items(vec![item("a", 1, "hello"), item("b", 1, "")]);
    click(&mut h, "a");
    assert_eq!(h.view().outline.focused_item_id.as_deref(), Some("a"));

    blur(&mut h, "a");

    assert_eq!(h.view().outline.focused_item_id, None);
}

// 編集中の項目から選択を始めると、viewのfocused_item_idはNoneになる。Selectでは、編集中の項目はない（ADR 120、決定11）。
#[test]
fn the_view_names_no_item_in_select() {
    let mut h = Harness::with_items(vec![item("a", 1, "hello"), item("b", 1, "")]);
    click(&mut h, "a");

    h.send(Event::ShiftSelect {
        item_id: "a".into(),
    });

    assert!(h.model.state.item_selection_mode());
    assert_eq!(h.view().outline.focused_item_id, None);
}

// 打った項目の入力欄が外れ、保存の答えを待つ間も、viewのfocused_item_idはNoneである。保存待ちの項目は、編集中の項目ではない（ADR 120、決定11）。
#[test]
fn the_view_names_no_item_while_the_item_left_awaits_its_save() {
    let mut h = Harness::with_items(vec![item("a", 1, "hello"), item("b", 1, "")]);
    click(&mut h, "a");
    typed(&mut h, "a", "hello!");
    h.hold("UpdateItem");

    blur(&mut h, "a");

    assert!(h.model.state.is_editing("a"));
    assert_eq!(h.view().outline.focused_item_id, None);
}

// Inputに入る遷移は、カーソルがなくても、入った項目の入力欄へのフォーカスを求める（ADR 120、決定4）。
#[test]
fn a_step_into_the_input_mode_asks_for_the_focus_without_a_cursor() {
    let mut h = Harness::with_items(vec![item("a", 1, "hello")]);

    h.take(Trigger::Edit { item: "a".into() });

    assert_eq!(
        asked(&h).map(|(id, cursor, _)| (id, cursor)),
        Some(("a".into(), None))
    );
}

// Inputの項目をクリックし直すと、入った回は変わらず、カーソルだけが押した所へ動く。
#[test]
fn a_click_on_the_item_of_the_input_mode_moves_only_the_cursor() {
    let mut h = Harness::with_items(vec![item("a", 1, "hello")]);
    click(&mut h, "a");
    let entered = h.model.state.mode().clone();
    let before = asked(&h).unwrap().2;

    h.send(Event::EditRequested {
        item_id: "a".into(),
        place: EditPlace::Markdown(2),
    });

    assert_eq!(h.model.state.mode(), &entered);
    let (id, cursor, seq) = asked(&h).unwrap();
    assert_eq!((id.as_str(), cursor), ("a", Some(2)));
    assert!(seq > before);
}

// 閉じていないブロックの中のEnterは、Inputの項目なら、改行の後ろへカーソルを動かす。
#[test]
fn enter_in_an_open_block_of_the_item_of_the_input_mode_moves_the_cursor() {
    let mut h = Harness::with_items(vec![item("a", 1, "```\ncode")]);
    click(&mut h, "a");
    let now_ms = h.now_ms;

    h.send(Event::EnterPressed {
        item_id: "a".into(),
        cursor: 8,
        now_ms,
    });

    assert_eq!(h.bodies(), ["a=```\ncode\n"]);
    let (id, cursor, _) = asked(&h).unwrap();
    assert_eq!((id.as_str(), cursor), ("a", Some(9)));
}

// 閉じていないブロックの中のEnterが、Inputでない項目に届いても、本文は変わるが、その項目へのフォーカスは求めない（ADR 120、決定4）。Inputでない項目の本文の変化は、その場で保存に出て、保存がブロックを閉じる（決定5）。
#[test]
fn enter_in_an_open_block_of_an_item_out_of_the_input_mode_asks_for_no_focus() {
    let mut h = Harness::with_items(vec![item("a", 1, "```\ncode"), item("b", 1, "")]);
    click(&mut h, "b");
    let before = asked(&h);
    let now_ms = h.now_ms;

    h.send(Event::EnterPressed {
        item_id: "a".into(),
        cursor: 8,
        now_ms,
    });

    assert_eq!(h.bodies(), ["a=```\ncode\n```", "b="]);
    assert_eq!(asked(&h), before);
    assert_eq!(h.model.state.input_item_id(), Some("b"));
}

// Readの項目のコードブロックの中にEnterが届くと、行は足されるが、フォーカスは求めず、Readのままである（ADR 120、決定4。カーソルだけを動かす遷移は、ReadとSelectでは起きない）。入力欄が外れたときの保存が、閉じていないブロックを閉じる。
#[test]
fn enter_in_a_code_block_of_an_item_in_read_asks_for_no_focus() {
    let mut h = Harness::with_items(vec![item("a", 1, "```\ncode")]);
    click(&mut h, "a");
    blur(&mut h, "a");
    let before = asked(&h);
    let now_ms = h.now_ms;

    h.send(Event::EnterPressed {
        item_id: "a".into(),
        cursor: 8,
        now_ms,
    });

    assert_eq!(h.bodies(), ["a=```\ncode\n\n```"]);
    assert_eq!(asked(&h), before);
    assert_eq!(h.model.state.mode(), &crate::outline::mode::Mode::Read);
}

// 保存待ちの項目aがあるReadで、ほかの項目bをクリックしても、aは、保存の答えが届くまで保存待ちのままである。aは、編集中の項目ではないので、bの編集はaを離れない。
#[test]
fn a_click_in_read_leaves_the_item_awaiting_its_save_until_the_answer() {
    let mut h = Harness::with_items(vec![item("a", 1, "hello"), item("b", 1, "")]);
    click(&mut h, "a");
    typed(&mut h, "a", "hello!");
    h.hold("UpdateItem");
    blur(&mut h, "a");

    click(&mut h, "b");

    assert!(h.model.state.awaiting_save().contains_key("a"));
    h.release_held();
    assert!(!h.model.state.is_editing("a"));
    assert_eq!(h.model.state.input_item_id(), Some("b"));
}

// Readで、保存を待つ項目が、ファイルの変更で消えても、その上の項目の編集は始まらない。Inputでない間は、編集中の項目はない（ADR 120、決定1）。
#[test]
fn an_item_awaiting_its_save_gone_in_read_opens_no_editor() {
    let mut h = Harness::with_items(vec![item("b", 1, "above"), item("a", 1, "hello")]);
    click(&mut h, "a");
    typed(&mut h, "a", "hello!");
    h.hold("UpdateItem");
    blur(&mut h, "a");
    let before = asked(&h);

    read_again(&mut h, vec![item("b", 1, "above")]);

    assert_eq!(h.model.state.input_item_id(), None);
    assert_eq!(asked(&h), before);
}

// Inputの項目が、ファイルの変更で消えると、その上の項目の編集が始まり、カーソルは本文の末尾に置かれる。
#[test]
fn the_item_of_the_input_mode_gone_moves_the_edit_to_the_item_above() {
    let mut h = Harness::with_items(vec![item("b", 1, "above"), item("a", 1, "hello")]);
    click(&mut h, "a");

    read_again(&mut h, vec![item("b", 1, "above")]);

    assert_eq!(h.model.state.input_item_id(), Some("b"));
    let (id, cursor, _) = asked(&h).unwrap();
    assert_eq!((id.as_str(), cursor), ("b", Some(5)));
}

/// The mode, as `Read`, `Select` or `Input(item)`, and the items awaiting their save.
fn mode_and_awaiting(h: &Harness) -> (String, Vec<String>) {
    let state = &h.model.state;
    let mode = match (state.item_selection_mode(), state.input_item_id()) {
        (true, _) => "Select".to_string(),
        (false, Some(item)) => format!("Input({item})"),
        (false, None) => "Read".to_string(),
    };
    let mut awaiting: Vec<String> = state.awaiting_save().keys().cloned().collect();
    awaiting.sort();
    (mode, awaiting)
}

/// Whether ↓ / ↑ in Read, Ctrl+Z in Read and a new day of the journal happen now: the three
/// steps that an item awaiting its save holds back.
fn read_steps_open(h: &Harness) -> [bool; 3] {
    let state = &h.model.state;
    [
        Trigger::SeenRow { item: "b".into() },
        Trigger::PageUndo,
        Trigger::NewDay,
    ]
    .map(|trigger| state.allows(&trigger, false))
}

/// Items `a` and `b`, `a` clicked and typed into, its saves held.
fn typed_into_a() -> Harness {
    let mut h = Harness::with_items(vec![item("a", 1, "hello"), item("b", 1, "")]);
    click(&mut h, "a");
    typed(&mut h, "a", "hello!");
    h.hold("UpdateItem");
    h
}

/// The held save of `a` is answered with a refusal.
fn refuse_the_save(h: &mut Harness) {
    h.api.fail_next("UpdateItem", "refused");
    h.release_held();
}

fn step(mode: &str, awaiting: &[&str]) -> (String, Vec<String>) {
    let awaiting = awaiting.iter().map(|id| id.to_string()).collect();
    (mode.to_string(), awaiting)
}

// Readで保存を待つ項目aの保存をサーバーが断ると、その答えでaは保存待ちから外れる。そのあとbをクリックし、外をクリックしてReadに戻ると、保存待ちはなく、Readの↓/↑、Ctrl+Z、日誌の新しい日は効く。断られた本文は、送り直されない（#1696）。
#[test]
fn a_refused_save_in_read_ends_the_wait_at_its_answer() {
    let mut h = typed_into_a();
    blur(&mut h, "a");
    assert_eq!(mode_and_awaiting(&h), step("Read", &["a"]));

    refuse_the_save(&mut h);
    assert_eq!(mode_and_awaiting(&h), step("Read", &[]));
    click(&mut h, "b");
    assert_eq!(mode_and_awaiting(&h), step("Input(b)", &[]));
    blur(&mut h, "b");

    assert_eq!(mode_and_awaiting(&h), step("Read", &[]));
    assert_eq!(read_steps_open(&h), [true; 3]);
    assert_eq!(h.api.calls_named("UpdateItem").len(), 1);
}

// Readで保存を待つ項目aがあるときにbをクリックすると、aは保存を待ち続け、その保存が断られた答えで外れる。外をクリックしてReadに戻ると、Readの↓/↑、Ctrl+Z、日誌の新しい日は効く。PR #1863の前は、bのクリックでaが保存待ちから外れていた。
#[test]
fn a_refused_save_of_the_item_left_in_read_ends_the_wait_after_a_click() {
    let mut h = typed_into_a();
    blur(&mut h, "a");
    click(&mut h, "b");
    assert_eq!(mode_and_awaiting(&h), step("Input(b)", &["a"]));

    refuse_the_save(&mut h);
    assert_eq!(mode_and_awaiting(&h), step("Input(b)", &[]));
    blur(&mut h, "b");

    assert_eq!(mode_and_awaiting(&h), step("Read", &[]));
    assert_eq!(read_steps_open(&h), [true; 3]);
}

// 打った項目aからbをクリックし、aの保存をサーバーが断ると、aは保存を待ったまま残る。外をクリックしてReadに戻っても残り、Readの↓/↑、Ctrl+Z、日誌の新しい日は効かないままである。編集が移るときの保存（`DirtyEdit::save`）は、断られると保存の終わりを知らせないためである。今のmainの事実で、PR #1863の前も同じだった。保存の失敗の扱い（#1696、#1779）を決めたら、このテストを直す。
#[test]
fn a_refused_save_of_the_item_left_for_another_keeps_it_awaiting_in_read() {
    let mut h = typed_into_a();
    click(&mut h, "b");
    assert_eq!(mode_and_awaiting(&h), step("Input(b)", &["a"]));

    refuse_the_save(&mut h);
    assert_eq!(mode_and_awaiting(&h), step("Input(b)", &["a"]));
    blur(&mut h, "b");

    assert_eq!(mode_and_awaiting(&h), step("Read", &["a"]));
    assert_eq!(read_steps_open(&h), [false; 3]);
}
