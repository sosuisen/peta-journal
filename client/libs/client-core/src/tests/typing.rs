use crate::app::Event;
use crate::harness::{item, Harness};
use crate::typing::{event_of, Typing};

const NOW: u64 = 1_000;

// 打った文字は、その時刻と、シェルが付けた番号とともにコアへ届く。カーソルは、UTF-16の位置から、コアの数える文字の位置になる。絵文字は、UTF-16では2つ、コアでは1文字である。
#[test]
fn typed_text_reaches_the_core_with_its_time_its_number_and_the_cursor_in_characters() {
    let typing = Typing::Typed {
        item_id: "a".into(),
        body: "😀ab".into(),
        cursor: 3,
        told: 7,
    };

    let event = event_of(typing, NOW);

    assert_eq!(
        format!("{event:?}"),
        r#"Typed { item_id: "a", body: "😀ab", cursor: 2, now_ms: 1000, told: 7 }"#
    );
}

// カーソルのない本文の変更は、その時刻と、シェルが付けた番号とともにコアへ届く。
#[test]
fn a_change_without_a_cursor_reaches_the_core_with_its_time_and_its_number() {
    let typing = Typing::Changed {
        item_id: "a".into(),
        body: "cut".into(),
        told: 7,
    };

    let event = event_of(typing, NOW);

    assert_eq!(
        format!("{event:?}"),
        r#"BodyChanged { item_id: "a", body: "cut", now_ms: 1000, told: 7 }"#
    );
}

// 本文の外のカーソルは、本文の末尾とみなす。
#[test]
fn a_cursor_beyond_the_body_is_at_its_end() {
    let typing = Typing::Typed {
        item_id: "a".into(),
        body: "ab".into(),
        cursor: u64::MAX,
        told: 0,
    };

    let event = event_of(typing, NOW);

    assert!(format!("{event:?}").contains("cursor: 2,"));
}

/// What the row of the item `id` shows as the last number the shell told.
fn told_of(h: &Harness, id: &str) -> u64 {
    let rows = h.view().outline.rows;
    rows.iter().find(|row| row.item.id == id).unwrap().told
}

// 行のtoldは、シェルがその項目の本文に付けた最後の番号である。シェルは、これが自分の最後の番号と等しいときだけ、入力欄を行の本文で書き換える（ADR 104）。
#[test]
fn the_row_tells_the_last_number_the_shell_gave_the_body_of_the_item() {
    let mut h = Harness::with_items(vec![item("a", 1, "a"), item("b", 1, "b")]);

    h.send(Event::Typed {
        item_id: "a".into(),
        body: "ab".into(),
        cursor: 2,
        now_ms: NOW,
        told: 2,
    });

    assert_eq!((told_of(&h, "a"), told_of(&h, "b")), (2, 0));
}

// 別のページを開くと、シェルは番号を捨てる。コアも捨てるので、戻ったページの行のtoldは0である（ADR 104、#1607）。
#[test]
fn another_page_drops_the_numbers_of_the_page_left() {
    let mut h = Harness::new();
    let open = |h: &mut Harness, url: &str| {
        h.send(Event::Open {
            url: url.into(),
            today: "2026-02-10".into(),
        })
    };
    open(&mut h, "/pages/2026-02-10");
    let id = h.items_ids()[0].clone();
    h.send(Event::BodyChanged {
        item_id: id.clone(),
        body: "x".into(),
        now_ms: NOW,
        told: 5,
    });
    assert_eq!(told_of(&h, &id), 5);

    open(&mut h, "/pages/2026-02-11");
    open(&mut h, "/pages/2026-02-10");

    assert_eq!(told_of(&h, &id), 0);
}

// 項目を消すと、シェルは番号を捨てる。コアも捨てるので、取り消しで戻った項目の行のtoldは0である（ADR 104、#1607）。
#[test]
fn a_deleted_item_drops_its_number() {
    let mut h = Harness::with_items(vec![item("a", 1, "a"), item("b", 1, "b")]);
    h.send(Event::BodyChanged {
        item_id: "a".into(),
        body: "ab".into(),
        now_ms: NOW,
        told: 5,
    });
    h.fire_timers();

    h.send(Event::DeleteItem {
        item_id: "a".into(),
    });
    h.send(Event::Undo);

    assert_eq!(told_of(&h, "a"), 0);
}

// 畳んで隠れた項目も、行から消える。シェルと同じく、コアはその番号を捨てる（ADR 104、#1607）。
#[test]
fn an_item_hidden_by_a_fold_drops_its_number() {
    let mut h = Harness::with_items(vec![item("a", 1, "a"), item("b", 2, "b")]);
    h.send(Event::BodyChanged {
        item_id: "b".into(),
        body: "bc".into(),
        now_ms: NOW,
        told: 5,
    });

    h.send(Event::CollapseToggle {
        item_id: "a".into(),
    });
    h.send(Event::CollapseToggle {
        item_id: "a".into(),
    });

    assert_eq!(told_of(&h, "b"), 0);
}

// 見えている項目の番号は、ほかの項目の操作では消えない。
#[test]
fn the_number_of_a_shown_item_stays() {
    let mut h = Harness::with_items(vec![item("a", 1, "a"), item("b", 1, "b")]);
    h.send(Event::BodyChanged {
        item_id: "a".into(),
        body: "ab".into(),
        now_ms: NOW,
        told: 5,
    });

    h.send(Event::DeleteItem {
        item_id: "b".into(),
    });

    assert_eq!(told_of(&h, "a"), 5);
}
