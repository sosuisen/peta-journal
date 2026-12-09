//! PageDown and PageUp scroll the page by a screen, or with Shift by half a screen. The core
//! asks the shell for the scroll, as the shell knows the height of the screen; the edit stays as
//! it is (#1836).

use crate::app::{EditPlace, Event};
use crate::effects::UiOp;
use crate::harness::{item, typed, Harness};
use crate::keys::PageScroll;

fn two_items() -> Harness {
    Harness::with_items(vec![item("a", 1, "hello"), item("b", 1, "body of b")])
}

/// What the core does for a key that scrolls the page: the operations it asks of the shell, and
/// whether it changed the view or called the server.
fn scrolled(h: &mut Harness, scroll: PageScroll) -> Vec<UiOp> {
    let view = h.view();
    let calls = h.api.calls.len();
    let asked = h.ui.len();
    h.send(Event::ScrollPage(scroll));
    assert_eq!(h.view(), view, "the view changed");
    assert_eq!(h.api.calls.len(), calls, "the server was called");
    h.ui.split_off(asked)
}

// 項目の編集中にページをスクロールしても、シェルにスクロールを頼むだけで、編集中の項目も、打った本文も、変わらない（#1836）。
#[test]
fn a_page_scroll_while_editing_only_asks_the_shell_to_scroll() {
    let mut h = two_items();
    h.send(Event::EditRequested {
        item_id: "a".into(),
        place: EditPlace::Unplaced,
    });
    typed(&mut h, "a", "hello world");

    for scroll in [
        PageScroll::Down,
        PageScroll::Up,
        PageScroll::HalfDown,
        PageScroll::HalfUp,
    ] {
        assert_eq!(scrolled(&mut h, scroll), vec![UiOp::ScrollPage(scroll)]);
    }
    assert!(h.model.state.is_editing("a"));
}

// どの項目も編集していないときも、ページのスクロールは、同じようにシェルに頼まれる（#1836）。
#[test]
fn a_page_scroll_with_no_edit_asks_the_shell_to_scroll_too() {
    let mut h = two_items();

    assert_eq!(
        scrolled(&mut h, PageScroll::Down),
        vec![UiOp::ScrollPage(PageScroll::Down)]
    );
}
