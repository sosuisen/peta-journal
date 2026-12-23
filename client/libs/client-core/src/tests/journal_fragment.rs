//! A journal URL with an item as its fragment, as a backlink or a search result opens it.

use crate::app::{Event, Route};
use crate::effects::UiOp;
use crate::harness::{typed, Harness};
use crate::model::{JournalPage, Page};
use crate::testing::item_with;

// 項目をフラグメントに持つジャーナル URL では、その項目までスクロールされて選択される。
#[test]
fn a_journal_url_with_an_item_scrolls_to_the_item_and_selects_it() {
    let mut h = Harness::new();
    h.send(Event::Route {
        route: Route::Page {
            name: "2031-01-02".into(),
            fragment: Some("item-2031-01-02".into()),
        },
        today: "2031-01-05".into(),
    });

    assert!(h.ui.iter().any(|op| matches!(
        op,
        UiOp::ScrollToItem { item_id, .. } if item_id == "item-2031-01-02"
    )));
    assert!(h
        .view()
        .outline
        .rows
        .iter()
        .any(|r| r.item.id == "item-2031-01-02" && r.is_selected));
}

// 項目のないジャーナル URL ではスクロールされない。
#[test]
fn a_journal_url_without_an_item_does_not_scroll() {
    let mut h = Harness::new();
    h.send(Event::Route {
        route: Route::Page {
            name: "2031-01-02".into(),
            fragment: None,
        },
        today: "2031-01-05".into(),
    });

    assert!(!h
        .ui
        .iter()
        .any(|op| matches!(op, UiOp::ScrollToItem { .. })));
}

// 項目をフラグメントに持つジャーナルを読み直した答えが、項目の編集中に返ると、編集が続き、フラグメントの項目は選ばれず、画面もそこへ動かない（#1839）。
#[test]
fn a_journal_read_again_while_an_item_is_edited_neither_selects_nor_scrolls_to_the_fragment() {
    let mut h = Harness::new();
    h.send(Event::Route {
        route: Route::Page {
            name: "2031-01-02".into(),
            fragment: Some("item-2031-01-02".into()),
        },
        today: "2031-01-05".into(),
    });
    h.send(Event::EditRequested {
        item_id: "item-2031-01-02".into(),
        place: crate::app::EditPlace::Unplaced,
    });
    h.ui.clear();

    h.send(journal_read_again());

    assert_eq!(h.model.state.input_item_id(), Some("item-2031-01-02"));
    assert!(!h.model.state.item_selection_mode());
    assert!(!h
        .ui
        .iter()
        .any(|op| matches!(op, UiOp::ScrollToItem { .. })));
}

// 項目をフラグメントに持つジャーナルを読み直す間に項目を編集して終え、その保存の答えより先に読み直しの答えが返ると、フラグメントの項目は選ばれず、画面もそこへ動かず、項目は保存を待ち続ける。保存の答えが返っても、選び直さない（#1853）。
#[test]
fn a_journal_read_again_while_an_item_awaits_its_save_neither_selects_nor_scrolls_to_the_fragment()
{
    let mut h = Harness::new();
    h.send(Event::Route {
        route: Route::Page {
            name: "2031-01-02".into(),
            fragment: Some("item-2031-01-02".into()),
        },
        today: "2031-01-05".into(),
    });
    h.send(Event::EditRequested {
        item_id: "item-2031-01-02".into(),
        place: crate::app::EditPlace::Unplaced,
    });
    typed(&mut h, "item-2031-01-02", "hello");
    h.hold("UpdateItem");
    h.send(Event::EditFinished {
        item_id: "item-2031-01-02".into(),
    });
    h.ui.clear();

    h.send(journal_read_again());

    assert!(!h.model.state.item_selection_mode());
    assert!(h
        .model
        .state
        .awaiting_save()
        .contains_key("item-2031-01-02"));
    assert!(!h
        .ui
        .iter()
        .any(|op| matches!(op, UiOp::ScrollToItem { .. })));
    h.release_held();
    assert!(!h.model.state.item_selection_mode());
    assert!(h.model.state.awaiting_save().is_empty());
}

/// The answer of the journal of 2031-01-02 read again, with its one item.
fn journal_read_again() -> Event {
    Event::JournalLoaded {
        date: "2031-01-02".into(),
        title: "2031年1月2日".into(),
        loaded: Box::new(JournalPage {
            page: Page {
                id: "page-2031-01-02".into(),
                name: "2031-01-02".into(),
                page_type: "journal".into(),
                ..Default::default()
            },
            items: vec![item_with("item-2031-01-02", 1, |i| {
                i.page_id = "page-2031-01-02".into();
                i.item_type = "journal".into();
                i.name = "2031-01-02".into();
            })],
            ..Default::default()
        }),
    }
}
