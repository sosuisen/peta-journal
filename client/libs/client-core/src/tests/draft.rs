//! The text of an editor that is no item, as the dialog of a text of an atlas: the core keeps it
//! as a draft and rewrites it as it does the body of an item, and saves nothing of it.

use crate::app::{Event, WikiLinkContext};
use crate::effects::ApiOutput;
use crate::harness::Harness;
use crate::model::SearchResult;

/// The name the dialog goes by, which no item has.
const DIALOG: &str = "atlas-dialog";

fn typed(h: &mut Harness, body: &str, cursor: usize) {
    let now_ms = h.now_ms;
    h.send(Event::Typed {
        item_id: DIALOG.into(),
        body: body.into(),
        cursor,
        now_ms,
        told: 0,
    });
}

fn changed(h: &mut Harness, body: &str) {
    let now_ms = h.now_ms;
    h.send(Event::BodyChanged {
        item_id: DIALOG.into(),
        body: body.into(),
        now_ms,
        told: 0,
    });
}

/// What the core asks the editor to take: whose editor, the text, and the cursor in it.
fn asked(h: &Harness) -> Option<(String, Option<String>, Option<usize>)> {
    let request = h.view().outline.focus_request?;
    Some((request.item_id, request.text, request.cursor))
}

/// The number of what the core last asked the editor to take.
fn asking(h: &Harness) -> Option<u64> {
    h.view().outline.focus_request.map(|request| request.seq)
}

// 項目でない編集欄に打った開き括弧は、coreが閉じる。coreは、閉じた文と、打った所のカーソルを、その編集欄に求める。求めるたびに、番号が進む。何も保存しない。
#[test]
fn an_opening_typed_into_an_editor_that_is_no_item_is_closed_and_the_editor_is_asked_to_take_it() {
    let mut h = Harness::with_items(vec![]);
    typed(&mut h, "see [[", 6);

    assert_eq!(
        asked(&h),
        Some((DIALOG.into(), Some("see [[]]".into()), Some(6)))
    );
    let first = asking(&h);
    typed(&mut h, "see [[]] and [[", 15);
    assert!(asking(&h) > first);
    assert!(h.api.calls.is_empty());
    assert!(h.pending_timer_ids().is_empty());
}

// 短くなった文は閉じない。前の文は、coreが持つ下書きである。編集欄が渡した文も、coreが閉じた文も、下書きになる。
#[test]
fn a_text_that_got_shorter_than_the_draft_is_not_closed() {
    let mut h = Harness::with_items(vec![]);
    changed(&mut h, "see [[abc");
    typed(&mut h, "[[", 2);
    assert_eq!(asked(&h), None);

    typed(&mut h, "[[ and [[", 9);
    assert_eq!(
        asked(&h),
        Some((DIALOG.into(), Some("[[ and [[]]".into()), Some(9)))
    );
    let closed = asking(&h);
    typed(&mut h, "[[ and [[", 9);
    assert_eq!(asking(&h), closed);
}

/// The editor tells its text and its cursor, and the page name `title` is offered for the
/// link the cursor is in.
fn offered(h: &mut Harness, text: &str, cursor: usize, title: &str) {
    let found = SearchResult {
        page_title: title.into(),
        ..Default::default()
    };
    h.api
        .answer_next("SearchPageNames", Ok(ApiOutput::SearchResults(vec![found])));
    h.send(Event::WikiQuery {
        item_id: DIALOG.into(),
        context: Some(WikiLinkContext::Editor {
            text: text.into(),
            cursor,
        }),
    });
    h.fire_timers();
}

// 選んだページ名は、下書きの、カーソルのあるリンクに入る。カーソルは、編集欄が最後に伝えた位置である。coreは、その文と名前の後のカーソルを編集欄に求め、候補を閉じる。何も保存しない。
#[test]
fn a_picked_name_goes_into_the_link_of_the_draft_that_the_cursor_is_in() {
    let mut h = Harness::with_items(vec![]);
    let text = "[[a/b]] 日 [[To]] c";
    changed(&mut h, text);
    offered(&mut h, text, 14, "Todo");
    h.send(Event::WikiPick {
        title: "Todo".into(),
    });

    assert_eq!(
        asked(&h),
        Some((
            DIALOG.into(),
            Some("[[a/b]] 日 [[Todo]] c".into()),
            Some(16)
        ))
    );
    assert_eq!(h.view().outline.wiki.item_id, None);
    assert_eq!(
        h.api.calls_named("SearchPageNames").len(),
        h.api.calls.len()
    );
    assert!(h.pending_timer_ids().is_empty());
}

// 編集が終わると、下書きは捨てられ、その編集欄の候補も閉じる。次に打った文は、前の文と比べられない。
#[test]
fn the_end_of_the_edit_drops_the_draft_and_closes_its_page_names() {
    let mut h = Harness::with_items(vec![]);
    let text = "a long text [[To]]";
    changed(&mut h, text);
    offered(&mut h, text, 16, "Todo");
    h.send(Event::EditFinished {
        item_id: DIALOG.into(),
    });

    assert_eq!(h.view().outline.wiki.item_id, None);
    typed(&mut h, "[[", 2);
    assert_eq!(
        asked(&h),
        Some((DIALOG.into(), Some("[[]]".into()), Some(2)))
    );
}
