//! The app loses the focus while an item is edited, as when the user goes to another window: the
//! edit ends. When the app gets the focus again, the same item is edited again, with the cursor
//! where it was (#1829).

use crate::app::{EditPlace, Event, Route};
use crate::effects::{ApiOutput, SseEvent};
use crate::harness::{item, typed, Harness};
use crate::model::{DocPage, Page, PageWithItems};

/// Two items, with "a" edited, as a click on it leaves them.
fn editing_a() -> Harness {
    let mut h = Harness::with_items(vec![item("a", 1, "hello"), item("b", 1, "body of b")]);
    click(&mut h, "a");
    h
}

fn click(h: &mut Harness, item_id: &str) {
    h.send(Event::EditRequested {
        item_id: item_id.into(),
        place: EditPlace::Unplaced,
    });
}

/// The editor of the item loses the focus with the cursor `cursor` characters into it.
/// `app_focused` is whether the app still had the focus then.
fn blurred(h: &mut Harness, item_id: &str, cursor: usize, app_focused: bool) {
    h.send(Event::EditorBlurred {
        item_id: item_id.into(),
        cursor,
        app_focused,
    });
}

/// The app loses the focus while "a" is edited with the cursor at `cursor`: the editor loses it
/// first, and the app after, as a browser tells them.
fn app_left_while_editing_a(h: &mut Harness, cursor: usize) {
    blurred(h, "a", cursor, false);
    h.send(Event::AppLostFocus);
}

/// The item and the cursor of the last order to focus an editor, when the view asks the shell
/// for one.
fn asked_to_edit(h: &Harness) -> Option<(String, Option<usize>)> {
    h.view()
        .outline
        .focus_request
        .map(|request| (request.item_id, request.cursor))
}

/// The server reads the page again with these items, as after the file of the page changed.
fn page_read_again(h: &mut Harness, items: Vec<crate::model::Item>) {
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

// 項目aの編集中にアプリがフォーカスを失うと、aの編集は終わり、フォーカスが戻ると、aが元のカーソルの位置で編集中に戻る。
#[test]
fn the_edit_comes_back_with_its_cursor_when_the_app_gets_the_focus_again() {
    let mut h = editing_a();
    app_left_while_editing_a(&mut h, 3);
    assert!(!h.model.state.is_editing("a"));
    h.send(Event::AppGotFocus);
    assert!(h.model.state.is_editing("a"));
    assert_eq!(asked_to_edit(&h), Some(("a".into(), Some(3))));
    assert_eq!(h.focused_editor_requests().last(), Some(&Some("a".into())));
}

// アプリが先にフォーカスを失い、そのあとで入力欄の外れが届いても、フォーカスが戻るとaが元の位置で編集中に戻る。
#[test]
fn the_edit_comes_back_when_the_app_loses_the_focus_before_the_editor() {
    let mut h = editing_a();
    h.send(Event::AppLostFocus);
    blurred(&mut h, "a", 2, false);
    assert!(!h.model.state.is_editing("a"));
    h.send(Event::AppGotFocus);
    assert!(h.model.state.is_editing("a"));
    assert_eq!(asked_to_edit(&h), Some(("a".into(), Some(2))));
}

// アプリが先にフォーカスを失ったと届いていれば、入力欄の外れがアプリはまだフォーカスを持つと言っても、編集は戻る。
#[test]
fn the_edit_comes_back_when_the_app_lost_the_focus_first_whatever_the_blur_says() {
    let mut h = editing_a();
    h.send(Event::AppLostFocus);
    blurred(&mut h, "a", 2, true);
    h.send(Event::AppGotFocus);
    assert!(h.model.state.is_editing("a"));
    assert_eq!(asked_to_edit(&h), Some(("a".into(), Some(2))));
}

// アプリがフォーカスを持ったまま入力欄が外れた（アプリの中の別の所をクリックした）ときは、あとでアプリがフォーカスを失って戻っても、編集は戻らない。
#[test]
fn an_edit_ended_inside_the_app_does_not_come_back() {
    let mut h = editing_a();
    blurred(&mut h, "a", 3, true);
    h.send(Event::AppLostFocus);
    h.send(Event::AppGotFocus);
    assert!(!h.model.state.is_editing("a"));
    assert!(h.focused_editor_requests().is_empty());
}

// アプリがフォーカスを失ったと言う入力欄の外れのあとに、アプリの中の外れが届くと、前に覚えた編集は捨てられ、フォーカスが戻っても編集は戻らない。
#[test]
fn a_blur_inside_the_app_forgets_the_edit_kept_before() {
    let mut h = editing_a();
    blurred(&mut h, "a", 3, false);
    blurred(&mut h, "a", 3, true);
    h.send(Event::AppLostFocus);
    h.send(Event::AppGotFocus);
    assert!(!h.model.state.is_editing("a"));
    assert!(h.focused_editor_requests().is_empty());
}

// 外れている間に、覚えた項目がファイルの読み直しで消えていたら、フォーカスが戻っても編集は戻らない。
#[test]
fn the_edit_does_not_come_back_when_its_item_is_gone() {
    let mut h = editing_a();
    app_left_while_editing_a(&mut h, 3);
    page_read_again(&mut h, vec![item("b", 1, "body of b")]);
    h.send(Event::AppGotFocus);
    assert!(!h.model.state.is_editing("a"));
    assert!(h.focused_editor_requests().is_empty());
}

// 外れている間に、覚えた項目の本文がカーソルの位置より短くなっていたら、カーソルは本文の末尾に置かれる。
#[test]
fn the_cursor_goes_to_the_end_of_a_body_that_got_shorter() {
    let mut h = editing_a();
    app_left_while_editing_a(&mut h, 5);
    page_read_again(
        &mut h,
        vec![item("a", 1, "日本"), item("b", 1, "body of b")],
    );
    h.send(Event::AppGotFocus);
    assert!(h.model.state.is_editing("a"));
    assert_eq!(asked_to_edit(&h), Some(("a".into(), Some(2))));
}

// 外れている間に、表示するページが変わっていたら、フォーカスが戻っても編集は戻らない。
#[test]
fn the_edit_does_not_come_back_on_another_page() {
    let mut h = editing_a();
    app_left_while_editing_a(&mut h, 3);
    let other = Page {
        id: "page2".into(),
        name: "other".into(),
        page_type: "doc".into(),
        ..Default::default()
    };
    h.api.answer_next(
        "GetOrCreateDoc",
        Ok(ApiOutput::DocPage(DocPage {
            page: other.clone(),
            items: vec![],
            created: false,
        })),
    );
    h.api.answer_next(
        "GetPageById",
        Ok(ApiOutput::Page(PageWithItems {
            page: other,
            items: vec![item("a", 1, "hello")],
            transcluded_trees: Default::default(),
        })),
    );
    h.send(Event::Route {
        route: Route::Page {
            name: "other".into(),
            fragment: None,
        },
        today: "2026-12-09".into(),
    });
    assert_eq!(h.model.shown_page_id().as_deref(), Some("page2"));
    h.send(Event::AppGotFocus);
    assert!(!h.model.state.is_editing("a"));
    assert!(h.focused_editor_requests().is_empty());
}

// 外れている間に、ほかの項目bの編集が始まっていたら、フォーカスが戻ってもaの編集は戻らず、bの編集が続く。
#[test]
fn the_edit_does_not_come_back_after_another_edit_began() {
    let mut h = editing_a();
    app_left_while_editing_a(&mut h, 3);
    click(&mut h, "b");
    h.send(Event::AppGotFocus);
    assert!(!h.model.state.is_editing("a"));
    assert!(h.model.state.is_editing("b"));
    assert!(h.focused_editor_requests().is_empty());
}

// フォーカスが2回続けて戻っても、編集を戻す注文は1回だけ出る。
#[test]
fn the_edit_comes_back_once_when_the_focus_comes_back_twice() {
    let mut h = editing_a();
    app_left_while_editing_a(&mut h, 3);
    h.send(Event::AppGotFocus);
    h.send(Event::AppGotFocus);
    assert_eq!(h.focused_editor_requests(), [Some("a".into())]);
}

// フォーカスが戻ってから、もう一度アプリの外れと戻りがあっても、入力欄の外れがなければ、編集を戻す注文は出ない。覚えたものは1回使うと捨てられる。
#[test]
fn the_edit_is_forgotten_once_it_came_back() {
    let mut h = editing_a();
    app_left_while_editing_a(&mut h, 3);
    h.send(Event::AppGotFocus);
    h.send(Event::AppLostFocus);
    h.send(Event::AppGotFocus);
    assert_eq!(h.focused_editor_requests(), [Some("a".into())]);
}

// 打った項目aの保存が返る前にフォーカスが戻ると、保存が返ったあともaは編集中のままである。打った文は一度だけ保存される。
#[test]
fn an_edit_that_comes_back_before_its_save_returns_stays() {
    let mut h = editing_a();
    typed(&mut h, "a", "hello!");
    h.hold("UpdateItem");
    app_left_while_editing_a(&mut h, 6);
    h.send(Event::AppGotFocus);
    h.release_held();
    assert!(h.model.state.is_editing("a"));
    assert_eq!(asked_to_edit(&h), Some(("a".into(), Some(6))));
    assert_eq!(
        crate::harness::update_calls(&h.api),
        [("a".into(), Some("hello!".into()))]
    );
}

// アプリのフォーカスが外れて戻るだけで、編集していなければ、何も起きない。
#[test]
fn the_focus_of_the_app_coming_back_without_an_edit_does_nothing() {
    let mut h = Harness::with_items(vec![item("a", 1, "hello")]);
    h.send(Event::AppLostFocus);
    h.send(Event::AppGotFocus);
    assert!(!h.model.state.is_editing("a"));
    assert!(h.focused_editor_requests().is_empty());
}
