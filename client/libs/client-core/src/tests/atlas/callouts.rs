//! The callouts written on the canvas.

use super::*;

fn callout(key: &str, x: f64, y: f64, side: &str, text: &str) -> Callout {
    Callout {
        key: key.into(),
        x,
        y,
        scale: 1.0,
        side: side.into(),
        text: text.into(),
        groups: Vec::new(),
    }
}

/// An atlas whose items are the given callouts
fn atlas_with_callouts(callouts: Vec<Item>) -> Harness {
    atlas_of(vec![], callouts)
}

/// The item of a callout of the text, as the core writes it, with its bubble above
fn callout_item(id: &str, text: &str, bounds: &str) -> Item {
    atlas_item(
        id,
        1,
        &callout_body(text),
        &[("atlas_bounds", bounds), ("atlas_side", "top")],
    )
}

/// An atlas with the callout `c` of the text Hello at (10, 20) and scale 1.5, its bubble above
fn atlas_with_callout() -> Harness {
    atlas_with_callouts(vec![callout_item("c", "Hello", "10,20,0,60")])
}

// 吹き出しは、本文がNOTEのアラート1つの項目であり、レベル1にあっても、位置・倍率・辺と、アラートの中の文を持って表示される。1行ずつ`>`を付ける形も同じで、題は`[題] `として文の頭に出る。`atlas_type`がcalloutでも、本文がアラートでない項目は、吹き出しではなくカードである。
#[test]
fn a_callout_is_an_item_whose_body_is_a_note_alert_shown_with_the_text_inside() {
    let h = atlas_with_callouts(vec![
        atlas_item(
            "c",
            1,
            ">>> [!NOTE]\nHello\nthere\n>>>",
            &[("atlas_bounds", "10,20,0,60"), ("atlas_side", "top")],
        ),
        atlas_item(
            "q",
            1,
            "> [!note] Title\n> Hi",
            &[("atlas_bounds", "1,2,0,40")],
        ),
        atlas_item(
            "typed",
            1,
            "Typed",
            &[("atlas_type", "callout"), ("atlas_bounds", "3,4,0,40")],
        ),
    ]);

    let shown = Callout {
        scale: 1.5,
        ..callout("c", 10.0, 20.0, "top", "Hello\nthere")
    };
    let view = h.view();
    assert_eq!(
        view.atlas_callouts,
        [shown, callout("q", 1.0, 2.0, "top", "[Title] Hi")]
    );
    let cards: Vec<&str> = view.atlas_links.iter().map(|l| l.label.as_str()).collect();
    assert_eq!(cards, ["Typed"]);
}

// 境界がない吹き出しや高さが0の吹き出しは、表示から除かれる。辺のない吹き出しは上に表示される。
#[test]
fn a_callout_without_a_place_is_left_out() {
    let mut no_side = callout_item("b", "Hi", "1,2,0,40");
    no_side.properties.remove("atlas_side");
    let h = atlas_with_callouts(vec![
        atlas_item("a", 1, &callout_body("Hi"), &[]),
        no_side,
        callout_item("z", "Hi", "1,2,0,0"),
    ]);

    // A callout without a side has its bubble above
    assert_eq!(
        h.view().atlas_callouts,
        [callout("b", 1.0, 2.0, "top", "Hi")]
    );
}

// 吹き出しは、丸めた座標と辺を持つレベル1の項目として作られる。本文は、前後の空白を除いたテキストを`>>> [!NOTE]`の行と`>>>`の行で包んだものである。`atlas_type`は書かれない。読み直したアウトラインが表示される。
#[test]
fn a_callout_is_made_as_an_item_at_the_point_with_its_side_and_text() {
    let mut h = atlas_with_callouts(vec![]);
    answer_outline(
        &mut h,
        vec![callout_item("new", "Hi: there", "10,-21,0,40")],
    );
    h.send(Event::AddAtlasCallout {
        x: 10.4,
        y: -20.6,
        side: "left".into(),
        text: " Hi: there ".into(),
    });

    assert_eq!(
        batches(&h),
        [[made(
            ItemPosition::Last,
            ">>> [!NOTE]\nHi: there\n>>>",
            &[("atlas_bounds", "10,-21,0,40"), ("atlas_side", "left")]
        )]]
    );
    assert_eq!(h.view().atlas_callouts.len(), 1);
}

// テキストが空の吹き出しは追加されない。
#[test]
fn an_empty_callout_is_not_added() {
    let mut h = atlas_with_callouts(vec![]);
    h.send(Event::AddAtlasCallout {
        x: 0.0,
        y: 0.0,
        side: "top".into(),
        text: "  ".into(),
    });

    assert!(batches(&h).is_empty());
}

/// Add Callout with the text at the origin, its bubble above
fn add(h: &mut Harness, text: &str) {
    h.send(Event::AddAtlasCallout {
        x: 0.0,
        y: 0.0,
        side: "top".into(),
        text: text.into(),
    });
}

/// Texts of a callout whose wrapped body has two or more blocks: a line of `>>>` closes the
/// alert, even in a code block
const TEXTS_OF_TWO_BLOCKS: [&str; 3] = [
    "first\n>>>\nsecond",
    "first\n>>>\nsecond\n>>>\nthird",
    "```\n>>>\n```",
];

// 包んだ本文のMarkdownのブロックが2つ以上になる文の吹き出しは、追加されず、ブロックが2つ以上あるというエラーが出る。閉じない形も、閉じて3つになる形も、コードブロックの中の`>>>`の行も同じである。
#[test]
fn a_callout_whose_wrapped_body_has_two_blocks_or_more_is_not_added_and_an_error_is_shown() {
    let mut h = atlas_with_callouts(vec![]);
    for text in TEXTS_OF_TWO_BLOCKS {
        add(&mut h, text);
    }

    assert!(batches(&h).is_empty());
    assert_eq!(h.alerts(), [TWO_BLOCKS_OR_MORE; 3]);
}

// 包んだ本文が1つのブロックになる文の吹き出しは、追加される。アラートの中の複数の段落、引用の行、脚注の参照と定義がそうである。
#[test]
fn a_callout_whose_wrapped_body_is_one_block_is_added() {
    let mut h = atlas_with_callouts(vec![]);
    for text in ["one\n\ntwo", "> quoted", "note[^1]\n\n[^1]: more"] {
        add(&mut h, text);
    }

    let bodies: Vec<String> = batches(&h)
        .into_iter()
        .flatten()
        .filter_map(|op| match op {
            BatchOpInput::Create { body, .. } => Some(body),
            _ => None,
        })
        .collect();
    assert_eq!(
        bodies,
        [
            ">>> [!NOTE]\none\n\ntwo\n>>>",
            ">>> [!NOTE]\n> quoted\n>>>",
            ">>> [!NOTE]\nnote[^1]\n\n[^1]: more\n>>>",
        ]
    );
    assert!(h.alerts().is_empty());
}

fn edit(h: &mut Harness, side: &str, text: &str) {
    h.send(Event::SetAtlasCallout {
        key: "c".into(),
        side: side.into(),
        text: text.into(),
    });
}

// テキストを編集された吹き出しは、項目の本文が、新しい文を`>>> [!NOTE]`の行と`>>>`の行で包み直したものに書き換えられる。中の文が変わらない編集は送られない。
#[test]
fn the_body_of_the_item_of_an_edited_callout_is_the_new_text_wrapped_again() {
    let mut h = atlas_with_callout();
    edit(&mut h, "top", "Bye");
    // No change
    edit(&mut h, "top", " Hello ");

    assert_eq!(batches(&h), [[written("c", ">>> [!NOTE]\nBye\n>>>")]]);
}

// 包んだ本文のMarkdownのブロックが2つ以上になる文に編集された吹き出しは、本文も辺も保存されず、ブロックが2つ以上あるというエラーが出る。
#[test]
fn a_callout_edited_into_a_text_of_two_blocks_or_more_is_not_saved_and_an_error_is_shown() {
    let mut h = atlas_with_callout();
    for text in TEXTS_OF_TWO_BLOCKS {
        edit(&mut h, "bottom", text);
    }

    assert!(batches(&h).is_empty());
    assert_eq!(h.alerts(), [TWO_BLOCKS_OR_MORE; 3]);
}

// 包んだ本文が1つのブロックになる文に編集された吹き出しは、保存される。
#[test]
fn a_callout_edited_into_a_text_of_one_block_is_saved() {
    let mut h = atlas_with_callout();
    edit(&mut h, "top", "one\n\ntwo");

    assert_eq!(
        batches(&h),
        [[written("c", ">>> [!NOTE]\none\n\ntwo\n>>>")]]
    );
    assert!(h.alerts().is_empty());
}

// 1行ずつ`>`を付ける形の吹き出しも、題の付いた吹き出しも、出ている文のままの編集では送られない。文を変えると、複数行の形に包み直され、題は文の一部になる。
#[test]
fn a_callout_written_in_another_form_is_wrapped_in_the_fence_once_its_text_changes() {
    let mut h = atlas_with_callouts(vec![atlas_item(
        "c",
        1,
        "> [!NOTE] Title\n> Hello",
        &[("atlas_bounds", "10,20,0,60"), ("atlas_side", "top")],
    )]);
    edit(&mut h, "top", "[Title] Hello");
    edit(&mut h, "top", "[Title] Bye");

    assert_eq!(
        batches(&h),
        [[written("c", ">>> [!NOTE]\n[Title] Bye\n>>>")]]
    );
}

// 辺を変えられた吹き出しは、項目のプロパティが項目の操作で書き換えられる。知らない辺は上になる。
#[test]
fn the_side_of_an_edited_callout_is_saved_as_a_property_of_its_item() {
    let mut h = atlas_with_callout();
    edit(&mut h, "bottom", "Hello");
    edit(&mut h, "middle", "Hello");

    assert_eq!(batches(&h), [[sided("c", None, "bottom")]]);
    assert!(upserts(&h).is_empty());
}

// テキストと辺を同時に変えられた吹き出しは、本文とプロパティが1回の送信で書き換えられ、そのあとアウトラインが読み直される。
#[test]
fn the_text_and_the_side_of_a_callout_edited_at_once_are_saved_in_one_batch() {
    let mut h = atlas_with_callout();
    answer_outline(
        &mut h,
        vec![atlas_item(
            "c",
            1,
            &callout_body("Bye"),
            &[("atlas_bounds", "10,20,0,60"), ("atlas_side", "bottom")],
        )],
    );
    edit(&mut h, "bottom", "Bye");

    assert_eq!(
        batches(&h),
        [[sided("c", Some(">>> [!NOTE]\nBye\n>>>"), "bottom")]]
    );
    assert!(upserts(&h).is_empty());
    let shown = &h.view().atlas_callouts[0];
    assert_eq!(
        (shown.side.as_str(), shown.text.as_str()),
        ("bottom", "Bye")
    );
}

// テキストを空にされた吹き出しは、項目が消される。
#[test]
fn the_item_of_a_callout_whose_text_is_emptied_is_deleted() {
    let mut h = atlas_with_callout();
    edit(&mut h, "bottom", "");

    assert_eq!(batches(&h), [[deleted("c")]]);
}

// グループの最後の子だった吹き出しが消されると、親でなくなった項目は、同じ送信で辺のプロパティを失う。
#[test]
fn an_item_whose_last_child_was_a_deleted_callout_loses_its_side_in_the_same_batch() {
    let mut h = atlas_of(
        vec![],
        vec![
            parent_item("g", 1, "Tools", &[("atlas_side", "left")]),
            atlas_item(
                "c",
                2,
                &callout_body("Hello"),
                &[("atlas_bounds", "10,20,0,60")],
            ),
        ],
    );
    edit(&mut h, "top", "");

    assert_eq!(batches(&h), [[deleted("c"), unsided("g")]]);
}

// 親の下の吹き出しは、親からの相対の座標と、その上の親を持つ。動かすと、置いた点は親からの相対の座標で保存される。倍率を変えても、その座標は変わらない。
#[test]
fn a_callout_under_a_parent_is_counted_from_the_parent() {
    let mut h = atlas_of(
        vec![],
        vec![
            parent_item("g", 1, "Tools", &[("atlas_bounds", "100,200,0,40")]),
            atlas_item("c", 2, &callout_body("Hi"), &[("atlas_bounds", "1,2,0,40")]),
        ],
    );

    let callout = h.view().atlas_callouts.remove(0);
    assert_eq!((callout.x, callout.y), (1.0, 2.0));
    let groups: Vec<_> = callout
        .groups
        .iter()
        .map(|g| (g.id.as_str(), g.x, g.y))
        .collect();
    assert_eq!(groups, [("g", 100.0, 200.0)]);

    place(&mut h, "c", 150.0, 260.0);
    scale(&mut h, "c", 2.0);

    assert_eq!(
        upserts(&h),
        vec![
            ("c".into(), "atlas_bounds".into(), "50,60,0,40".into()),
            ("c".into(), "atlas_bounds".into(), "50,60,0,80".into()),
        ]
    );
}

// 移動した吹き出しは倍率を保つ。座標は整数に丸められて保存される。
#[test]
fn a_moved_callout_keeps_its_scale() {
    let mut h = atlas_with_callout();
    place(&mut h, "c", -30.4, 40.6);

    assert_eq!(
        upserts(&h),
        [("c".into(), "atlas_bounds".into(), "-30,41,0,60".into())]
    );
    assert_eq!(h.view().atlas_callouts[0].x, -30.0);
}

// カードと同じく項目のidで置いた吹き出しは、吹き出しの境界で保存される。倍率は1/100に丸められ、幅は自動に戻る。
#[test]
fn a_callout_placed_by_its_item_is_saved_with_the_bounds_of_a_callout() {
    let mut h = atlas_with_callouts(vec![callout_item("c", "Hello", "10,20,30,41.1")]);
    place(&mut h, "c", -30.4, 40.6);

    assert_eq!(
        upserts(&h),
        [("c".into(), "atlas_bounds".into(), "-30,41,0,41.2".into())]
    );
}

// カードと同じく項目のidで拡大縮小した吹き出しは、位置を保ち、倍率は1/100に丸めて保存される。
#[test]
fn a_callout_scaled_by_its_item_keeps_its_place_and_a_scale_in_hundredths() {
    let mut h = atlas_with_callout();
    scale(&mut h, "c", 1.234);

    assert_eq!(
        upserts(&h),
        [("c".into(), "atlas_bounds".into(), "10,20,0,49.2".into())]
    );
}

// 吹き出しは半分より小さくは縮まず、拡大には上限がない。
#[test]
fn a_callout_shrinks_no_smaller_than_half_and_grows_without_limit() {
    let mut h = atlas_with_callout();
    scale(&mut h, "c", 0.2);
    scale(&mut h, "c", 2.504);

    let values: Vec<String> = upserts(&h).into_iter().map(|(_, _, value)| value).collect();
    assert_eq!(values, ["10,20,0,20", "10,20,0,100"]);
}

// 丸めると変わらない移動や拡大縮小、存在しない吹き出しの移動は保存されない。
#[test]
fn a_callout_that_does_not_change_is_not_saved() {
    let mut h = atlas_with_callout();
    place(&mut h, "c", 10.2, 19.8);
    scale(&mut h, "c", 1.501);
    place(&mut h, "none", 0.0, 0.0);

    assert!(upserts(&h).is_empty());
}

// 吹き出しの移動が拒否されると、吹き出しは元の位置に戻される。
#[test]
fn a_refused_move_of_a_callout_puts_it_back() {
    let mut h = atlas_with_callout();
    h.api.fail_next("UpsertItemProperty", "refused");
    place(&mut h, "c", 0.0, 0.0);

    assert_eq!(h.view().atlas_callouts[0].x, 10.0);
}
