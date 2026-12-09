//! The keys between the edit of the page and the edit of an item (#1838, `docs/edit-modes-web.md`):
//! Down and Up on the page select an item seen, Up and Down move the selection, Enter edits the
//! item at its cursor, and Escape in an editor selects the item edited.

use crate::app::{Event, SelectionKey};
use crate::effects::UiOp;
use crate::harness::{item, typed, update_calls, Harness};
use crate::keys::{Chord, EditorState, Key, KeyMap, KeyPress};
use crate::testing::item_with;

/// The rows `a` with its children `a1` and `a2`, `b`, `c` folded over its child `c1`, and `d`.
fn outline() -> Harness {
    Harness::with_items(vec![
        item("a", 1, "body of a"),
        item("a1", 2, ""),
        item("a2", 2, ""),
        item("b", 1, "body of b"),
        item_with("c", 1, |i| i.collapsed = true),
        item("c1", 2, ""),
        item("d", 1, ""),
    ])
}

fn selected(h: &Harness) -> Vec<String> {
    let mut ids: Vec<String> = h.model.state.selected_item_ids().iter().cloned().collect();
    ids.sort();
    ids
}

fn select(h: &mut Harness, item_id: &str) {
    h.send(Event::SelectItem {
        item_id: item_id.into(),
    });
}

fn key(h: &mut Harness, key: SelectionKey) {
    h.send(Event::SelectionKey(key));
}

/// The items the core asked the shell to scroll into the screen.
fn revealed(h: &Harness) -> Vec<String> {
    h.ui.iter()
        .filter_map(|op| match op {
            UiOp::RevealItem { item_id } => Some(item_id.clone()),
            _ => None,
        })
        .collect()
}

/// Escape in the editor of the item, as the web shell hands it to the core.
fn escape_in(h: &mut Harness, item_id: &str) {
    let press = KeyPress::InEditor {
        item_id: item_id.into(),
        chord: Chord {
            key: Key::Escape,
            shift: false,
            ctrl: false,
            alt: false,
            cmd: false,
        },
        editor: EditorState {
            text: String::new(),
            selection_start: 0,
            selection_end: 0,
            on_first_line: true,
            on_last_line: true,
        },
    };
    let event = KeyMap::web().event_of(&press, h.now_ms);
    h.send(event.expect("Escape means something in a web editor"));
}

// ページで選んだ項目は、子ごと選ばれ、画面に見える所までスクロールされる（#1838）。
#[test]
fn an_item_selected_from_the_page_is_selected_with_its_children_and_scrolled_into_the_screen() {
    let mut h = outline();

    select(&mut h, "a");

    assert!(h.model.state.item_selection_mode());
    assert_eq!(selected(&h), ["a", "a1", "a2"]);
    assert_eq!(revealed(&h), ["a"]);
}

// 項目を編集している間は、ページから項目を選ばない。編集はそのまま続く（#1838）。
#[test]
fn no_item_is_selected_from_the_page_while_an_item_is_edited() {
    let mut h = outline();
    h.model.state.add_editing_item("b");

    select(&mut h, "a");

    assert!(!h.model.state.item_selection_mode());
    assert!(h.model.state.is_editing("b"));
}

// 選択中の↓と↑は、選択を1つの項目に縮めて次と前の行へ移す。親の次は最初の子であり、子から↑で親へ戻ると、親は子ごと選ばれる（#1838）。
#[test]
fn down_and_up_move_the_selection_row_by_row_into_and_out_of_the_children() {
    let mut h = outline();
    select(&mut h, "a");

    key(&mut h, SelectionKey::Down);
    assert_eq!(selected(&h), ["a1"]);
    key(&mut h, SelectionKey::Down);
    assert_eq!(selected(&h), ["a2"]);
    key(&mut h, SelectionKey::Down);
    assert_eq!(selected(&h), ["b"]);
    key(&mut h, SelectionKey::Up);
    key(&mut h, SelectionKey::Up);
    key(&mut h, SelectionKey::Up);
    assert_eq!(selected(&h), ["a", "a1", "a2"]);
}

// 畳まれた親の次の行は、隠れた子ではなく、その次の項目である。畳まれた親は、隠れた子ごと選ばれる（#1838）。
#[test]
fn down_skips_the_children_hidden_under_a_folded_item() {
    let mut h = outline();
    select(&mut h, "b");

    key(&mut h, SelectionKey::Down);
    assert_eq!(selected(&h), ["c", "c1"]);
    key(&mut h, SelectionKey::Down);
    assert_eq!(selected(&h), ["d"]);
    key(&mut h, SelectionKey::Up);
    assert_eq!(selected(&h), ["c", "c1"]);
}

// 範囲を選んでいるときの↓と↑は、選択カーソルの次と前の行へ、選択を1つに縮めて移す（#1838）。
#[test]
fn down_and_up_from_a_range_go_from_the_cursor_of_the_selection() {
    let mut h = outline();
    select(&mut h, "b");
    key(&mut h, SelectionKey::ExtendDown);
    assert_eq!(selected(&h), ["b", "c", "c1"]);
    key(&mut h, SelectionKey::Down);
    assert_eq!(selected(&h), ["d"]);

    select(&mut h, "d");
    key(&mut h, SelectionKey::ExtendUp);
    key(&mut h, SelectionKey::ExtendUp);
    assert_eq!(selected(&h), ["b", "c", "c1", "d"]);
    key(&mut h, SelectionKey::Up);
    assert_eq!(selected(&h), ["a2"]);
}

// ↓と↑で移った項目は、選択の始点にもなる。続くShift+↑は、その項目から範囲を広げる（#1838）。
#[test]
fn the_item_moved_to_is_where_the_selection_starts() {
    let mut h = outline();
    select(&mut h, "b");
    key(&mut h, SelectionKey::Down);
    key(&mut h, SelectionKey::Down);

    key(&mut h, SelectionKey::ExtendUp);

    assert_eq!(selected(&h), ["c", "c1", "d"]);
}

// 最初の行での↑と、最後の行での↓は、何もしない。選択はそのまま残る（#1838）。
#[test]
fn up_on_the_first_row_and_down_on_the_last_row_do_nothing() {
    let mut h = outline();
    select(&mut h, "a");
    key(&mut h, SelectionKey::Up);
    assert_eq!(selected(&h), ["a", "a1", "a2"]);

    select(&mut h, "d");
    key(&mut h, SelectionKey::Down);
    assert_eq!(selected(&h), ["d"]);
    assert!(h.model.state.item_selection_mode());
}

// 選択カーソルが↓↑とShift+↓↑で動くたびに、その項目が見える所までのスクロールがシェルに頼まれる（#1838）。
#[test]
fn each_move_of_the_cursor_of_the_selection_asks_for_its_item_to_be_seen() {
    let mut h = outline();
    select(&mut h, "b");
    key(&mut h, SelectionKey::Down);
    key(&mut h, SelectionKey::Up);
    key(&mut h, SelectionKey::ExtendUp);
    key(&mut h, SelectionKey::ExtendDown);

    assert_eq!(revealed(&h), ["b", "c", "b", "a", "b"]);
}

// 選択中のEnterは、選択カーソルの項目を、カーソルを本文の末尾に置いて編集する。選択は解ける（#1838）。
#[test]
fn enter_edits_the_item_at_the_cursor_of_the_selection_from_the_end_of_its_body() {
    let mut h = outline();
    select(&mut h, "d");
    key(&mut h, SelectionKey::ExtendUp);
    key(&mut h, SelectionKey::ExtendUp);

    key(&mut h, SelectionKey::Edit);

    assert!(h.model.state.is_editing("b"));
    assert_eq!(h.focus_cursor(), Some("body of b".chars().count()));
    assert!(!h.model.state.item_selection_mode());
    assert!(selected(&h).is_empty());
}

// 選択カーソルが元の見つからない写しにあるとき、Enterは何もしない。選択はそのまま残る（#1838）。
#[test]
fn enter_on_a_transclusion_whose_source_is_gone_does_nothing() {
    let mut h = Harness::with_items(vec![
        item("a", 1, ""),
        item_with("t", 1, |i| i.transclude_item_id = Some("gone".into())),
    ]);
    select(&mut h, "t");

    key(&mut h, SelectionKey::Edit);

    assert!(!h.model.state.is_editing("t"));
    assert_eq!(selected(&h), ["t"]);
}

/// Drags out of the editor of `b` and lets the button go over `b` itself, so the selection has
/// moved to no other item.
fn dragged_and_released_over_b() -> Harness {
    let mut h = outline();
    h.model.state.add_editing_item("b");
    h.send(Event::DragBeyondBounds {
        item_id: "b".into(),
    });
    h.send(Event::SelectionMouseUp);
    h
}

// ドラッグを同じ項目の上で離した選択では、選択の始点が選択カーソルになる。↓、Shift+↓、Enterは、そこから動く（#1838）。
#[test]
fn a_selection_dragged_and_released_over_its_item_goes_on_from_where_it_started() {
    let mut h = dragged_and_released_over_b();
    key(&mut h, SelectionKey::ExtendDown);
    assert_eq!(selected(&h), ["b", "c", "c1"]);

    let mut h = dragged_and_released_over_b();
    key(&mut h, SelectionKey::Down);
    assert_eq!(selected(&h), ["c", "c1"]);

    let mut h = dragged_and_released_over_b();
    key(&mut h, SelectionKey::Edit);
    assert!(h.model.state.is_editing("b"));
}

// 編集中のEscapeは、打った文を保存して編集を終え、その項目を子ごと選ぶ（#1838、#721）。
#[test]
fn escape_in_an_editor_saves_the_text_and_selects_the_item_with_its_children() {
    let mut h = outline();
    typed(&mut h, "a", "typed in a");

    escape_in(&mut h, "a");

    assert_eq!(
        update_calls(&h.api),
        [("a".into(), Some("typed in a".into()))]
    );
    assert!(!h.model.state.is_editing("a"));
    assert!(h.model.state.item_selection_mode());
    assert_eq!(selected(&h), ["a", "a1", "a2"]);
}

// Escapeで選択に戻ったあとのEnterは、同じ項目の編集に戻る（#1838）。
#[test]
fn enter_after_escape_edits_the_same_item_again() {
    let mut h = outline();
    typed(&mut h, "b", "body of b");

    escape_in(&mut h, "b");
    key(&mut h, SelectionKey::Edit);

    assert!(h.model.state.is_editing("b"));
    assert!(!h.model.state.item_selection_mode());
}

// 選択中に、選択の操作でない編集をCtrl+Zで戻すと、その項目の編集に入り、選択は解ける（#1838）。
#[test]
fn an_undo_of_an_edit_in_a_selection_edits_the_item_and_ends_the_selection() {
    let mut h = outline();
    typed(&mut h, "a", "typed in a");
    escape_in(&mut h, "a");
    select(&mut h, "d");

    key(&mut h, SelectionKey::Undo);

    assert!(h.model.state.is_editing("a"));
    assert!(!h.model.state.item_selection_mode());
    assert!(selected(&h).is_empty());
}

/// Down on the page, with the screen showing `first_seen` at its top.
fn down_on_the_page(h: &mut Harness, first_seen: &str) {
    let press = KeyPress::OnPage {
        chord: Chord {
            key: Key::Down,
            shift: false,
            ctrl: false,
            alt: false,
            cmd: false,
        },
        first_seen: Some(first_seen.into()),
        last_seen: None,
    };
    let event = KeyMap::web().event_of(&press, h.now_ms);
    h.send(event.expect("Down on the web page with a row seen selects it"));
}

// ページの読み直しで新しいidになった項目を、シェルが古いidで見えている行として渡しても、↓は新しいidの項目を選ぶ（ADR 098、#1838）。
#[test]
fn down_on_the_page_with_the_old_id_seen_selects_the_item_by_its_new_id() {
    let mut h = outline();
    h.model.edits.renamed.insert("old-b".into(), "b".into());

    down_on_the_page(&mut h, "old-b");

    assert!(h.model.state.item_selection_mode());
    assert_eq!(selected(&h), ["b"]);
}

// 見えている行として渡された項目がもうページになければ、↓は何も選ばない（#1838）。
#[test]
fn down_on_the_page_with_an_item_seen_that_is_gone_selects_nothing() {
    let mut h = outline();
    h.model.state.delete_item("b");

    down_on_the_page(&mut h, "b");

    assert!(!h.model.state.item_selection_mode());
    assert!(selected(&h).is_empty());
}

// 項目の編集中に、ページの↓が届いても、何も選ばず、編集はそのまま続く（#1838）。
#[test]
fn down_on_the_page_while_an_item_is_edited_does_nothing() {
    let mut h = outline();
    h.model.state.add_editing_item("b");

    down_on_the_page(&mut h, "a");

    assert!(!h.model.state.item_selection_mode());
    assert!(selected(&h).is_empty());
    assert!(h.model.state.is_editing("b"));
}

// 選択カーソルの項目が消えたあとのEnterは、何もしない。消えた項目を編集中にしない（#1838）。
#[test]
fn enter_on_a_cursor_whose_item_is_gone_does_nothing() {
    let mut h = outline();
    select(&mut h, "b");
    h.model.state.delete_item("b");

    key(&mut h, SelectionKey::Edit);

    assert!(h.model.state.editing_item_ids().is_empty());
}

// ドラッグの間に編集が始まって選択が解けたら、ドラッグも終わる。次に項目へマウスが入っても、選択は戻らない（#1838）。
#[test]
fn a_drag_ends_with_the_selection_when_an_edit_begins_in_the_middle_of_it() {
    let mut h = outline();
    h.model.state.add_editing_item("b");
    h.send(Event::DragBeyondBounds {
        item_id: "b".into(),
    });
    // An answer that comes in the middle of the drag edits an item, as an undo does
    h.model.state.add_editing_item("a");

    h.send(Event::ItemMouseEnter {
        item_id: "d".into(),
    });

    assert!(!h.model.state.item_selection_mode());
    assert!(selected(&h).is_empty());
    assert!(!h.model.state.is_dragging());
}

/// Edits `a`, types into it, drags out of it over `b`, and presses Ctrl+Z on the page in the
/// middle of the drag: the undo edits `a` again.
fn undone_in_the_middle_of_a_drag() -> Harness {
    let mut h = outline();
    h.send(Event::EditRequested {
        item_id: "a".into(),
        place: crate::app::EditPlace::Unplaced,
    });
    h.send(Event::Typed {
        item_id: "a".into(),
        body: "body of a!".into(),
        cursor: 10,
        now_ms: h.now_ms,
        told: 0,
    });
    h.send(Event::DragBeyondBounds {
        item_id: "a".into(),
    });
    h.send(Event::DragBeyondBounds {
        item_id: "b".into(),
    });
    key(&mut h, SelectionKey::Undo);
    h
}

// ドラッグの途中でCtrl+Zが項目を編集中にすると、選択が解け、ドラッグも一緒に終わる（#1839、ADR 119）。
#[test]
fn an_undo_in_the_middle_of_a_drag_ends_the_drag_with_the_selection() {
    let h = undone_in_the_middle_of_a_drag();

    let view = h.view().outline;
    assert!(!view.selection_mode);
    assert!(view.rows.iter().all(|row| !row.is_selected));
    let edited: Vec<&str> = view
        .rows
        .iter()
        .filter(|row| row.is_editing)
        .map(|row| row.item.id.as_str())
        .collect();
    assert_eq!(edited, ["a"]);
    assert!(!h.model.state.is_dragging());
}

// ドラッグの途中でCtrl+Zが編集に戻したあと、マウスが項目に入っても、選択は戻らない（#1838、#1839）。
#[test]
fn the_mouse_entering_an_item_after_an_undo_in_the_middle_of_a_drag_selects_nothing() {
    let mut h = undone_in_the_middle_of_a_drag();

    h.send(Event::ItemMouseEnter {
        item_id: "d".into(),
    });

    assert!(h.model.state.is_editing("a"));
    assert!(!h.model.state.item_selection_mode());
    assert!(selected(&h).is_empty());
    assert_eq!(crate::modes::broken_invariants(&h.model), []);
}

/// Sends the mouse into `d`, and then a click outside the items, after a selection that began
/// once an undo in the middle of a drag had edited `a` again. The selection must stay
/// `selected` after the mouse enters `d`, and end with the click.
fn mouse_into_d_and_click_outside_leave(h: &mut Harness, selected_before: &[&str]) {
    h.send(Event::ItemMouseEnter {
        item_id: "d".into(),
    });
    assert_eq!(selected(h), selected_before, "no drag is left to extend");

    h.send(Event::SelectionClickOutside);
    assert!(!h.model.state.item_selection_mode());
}

// ドラッグの途中のCtrl+Zのあと、エディターのShift+↓で選択を始めても、ドラッグは戻らない。マウスが項目に入っても選択は広がらず、外のクリックで選択が解ける（#1839）。
// このPRの前の形（`Model.selection`）では、残ったドラッグ中の印が選択に戻り、選択がdまで広がって、外のクリックも効かなかった。
#[test]
fn a_selection_from_an_editor_after_an_undo_in_the_middle_of_a_drag_is_no_drag() {
    let mut h = undone_in_the_middle_of_a_drag();

    h.send(Event::ShiftSelect {
        item_id: "a".into(),
    });
    assert_eq!(selected(&h), ["a", "a1", "a2"]);

    mouse_into_d_and_click_outside_leave(&mut h, &["a", "a1", "a2"]);
}

// ドラッグの途中のCtrl+Zのあと、エディターのEscapeで選択に入っても、ドラッグは戻らない（#1839）。
// このPRの前の形では、Escapeの選択に、残ったドラッグ中の印が戻っていた。
#[test]
fn a_selection_by_escape_after_an_undo_in_the_middle_of_a_drag_is_no_drag() {
    let mut h = undone_in_the_middle_of_a_drag();

    escape_in(&mut h, "a");
    assert_eq!(selected(&h), ["a", "a1", "a2"]);

    mouse_into_d_and_click_outside_leave(&mut h, &["a", "a1", "a2"]);
}
