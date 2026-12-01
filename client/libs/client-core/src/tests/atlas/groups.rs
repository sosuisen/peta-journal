//! Grouping cards by dropping one on another, and the title of a group.

use super::*;

/// A group item `g`, its title the body, with the cards of one and two under it, and the card
/// of three alone. Nothing but the cards under it makes the item a group.
fn atlas_with_group(title: &str, side: Option<&str>) -> Harness {
    let props: Vec<(&str, &str)> = side.map(|s| ("atlas_side", s)).into_iter().collect();
    atlas_of(
        vec![child("one"), child("three"), child("two")],
        vec![
            parent_item("g", 1, title, &props),
            card_item("one", 2, Some("0,0,0,40")),
            card_item("two", 2, Some("100,0,0,40")),
            card_item("three", 1, Some("200,0,0,40")),
        ],
    )
}

fn ungroup(h: &mut Harness, card_ids: &[&str]) {
    h.send(Event::UngroupAtlasCards {
        card_ids: card_ids.iter().map(|id| id.to_string()).collect(),
        places: vec![],
    });
}

// 子を持つレベル1のアイテムはグループであり、その下にあるカードは、そのグループに属する。
#[test]
fn a_card_under_an_item_of_level_1_belongs_to_its_group() {
    let h = atlas_with_group("", None);

    let groups: Vec<_> = h
        .view()
        .atlas_cards
        .into_iter()
        .map(|c| (c.page_id, group_of(&c.groups)))
        .collect();
    assert_eq!(
        groups,
        [
            ("a/b/one".to_string(), Some("g".to_string())),
            ("a/b/three".to_string(), None),
            ("a/b/two".to_string(), Some("g".to_string())),
        ]
    );
}

// 親も`atlas_bounds`を持つ。カードは親からの相対の座標を持ち、カードのグループは親の座標を持つ。入れ子でも、どの段も1つ上の親からの相対である。
#[test]
fn a_card_is_counted_from_its_parent_and_its_groups_carry_the_places_of_the_parents() {
    let h = atlas_of(
        vec![child("one")],
        vec![
            parent_item("outer", 1, "", &[("atlas_bounds", "100,200,0,40")]),
            parent_item("inner", 2, "", &[("atlas_bounds", "10,20,0,40")]),
            card_item("one", 3, Some("1,2,0,40")),
        ],
    );

    let card = h.view().atlas_cards.remove(0);
    let places: Vec<_> = card
        .groups
        .iter()
        .map(|g| (g.id.as_str(), g.x, g.y))
        .collect();
    assert_eq!(places, [("outer", 100.0, 200.0), ("inner", 10.0, 20.0)]);
    assert_eq!(card.bounds.map(|b| (b.x, b.y)), Some((1.0, 2.0)));
}

// どのグループにもないカードの上にカードをドロップすると、1回の送信で、ドロップ先の場所に空の項目が作られ、両方のカードがその下のレベル2に移される。読み直したアウトラインが表示に反映される。
#[test]
fn cards_dropped_on_a_card_go_under_a_new_item_in_one_batch() {
    let mut h = atlas_with(&[("one", Some("9,0,0,40")), ("two", Some("0,0,0,40"))]);
    answer_outline(
        &mut h,
        vec![
            parent_item("g", 1, "", &[]),
            card_item("two", 2, Some("0,0,0,40")),
            card_item("one", 2, Some("9,0,0,40")),
        ],
    );
    // The target itself is not among the cards that join it
    group(&mut h, &["a/b/one", "a/b/two"], "a/b/two");

    assert_eq!(
        batches(&h),
        [[
            made(
                ItemPosition::after("i-two"),
                "",
                &[("atlas_bounds", "5,0,0,40")]
            ),
            leveled_at("i-two", 2, "-5,0,0,40"),
            leveled_at("i-one", 2, "4,0,0,40"),
            moved(&["i-two", "i-one"], NEW),
        ]]
    );
    let groups: Vec<_> = h
        .view()
        .atlas_cards
        .into_iter()
        .map(|c| group_of(&c.groups))
        .collect();
    assert_eq!(groups, [Some("g".to_string()), Some("g".to_string())]);
}

// 新しいグループの親は、子になるカードの座標の重心を、自分の`atlas_bounds`として持つ。カードの`atlas_bounds`は、同じ送信で、その親からの相対の座標に書き直される。重心は整数に丸められる。
#[test]
fn a_new_group_lies_at_the_centroid_of_its_cards_and_they_are_counted_from_it() {
    let mut h = atlas_with(&[
        ("one", Some("0,100,0,40")),
        ("three", Some("61,50,0,60")),
        ("two", Some("30,0,0,40")),
    ]);
    group(&mut h, &["a/b/two", "a/b/three"], "a/b/one");

    assert_eq!(
        batches(&h),
        [[
            made(
                ItemPosition::after("i-one"),
                "",
                &[("atlas_bounds", "30,50,0,40")]
            ),
            leveled_at("i-two", 2, "0,-50,0,40"),
            leveled_at("i-three", 2, "31,0,0,60"),
            leveled_at("i-one", 2, "-30,50,0,40"),
            moved(&["i-two", "i-three", "i-one"], NEW),
        ]]
    );
}

// グループのカードの上にドロップされたカードの`atlas_bounds`は、同じ送信で、そのグループの親からの相対の座標に書き直される。
#[test]
fn a_card_that_joins_a_group_is_counted_from_the_parent_of_the_group() {
    let mut h = atlas_of(
        vec![child("one"), child("three"), child("two")],
        vec![
            parent_item("g", 1, "", &[("atlas_bounds", "100,200,0,40")]),
            card_item("one", 2, Some("0,0,0,40")),
            card_item("two", 2, Some("0,100,0,40")),
            card_item("three", 1, Some("130,250,0,40")),
        ],
    );
    group(&mut h, &["a/b/three"], "a/b/one");

    assert_eq!(
        batches(&h),
        [[
            leveled_at("i-three", 2, "30,50,0,40"),
            moved(&["i-three"], "i-one")
        ]]
    );
}

// グループのカードの上にドロップされたカードは、下に兄弟がなければ、そのグループの木の末尾に、レベル2で移される。
#[test]
fn a_card_dropped_on_a_card_of_a_group_goes_to_its_end_with_no_card_below_it() {
    let mut h = atlas_with_group("", None);
    group(&mut h, &["a/b/three"], "a/b/one");

    assert_eq!(
        batches(&h),
        [[leveled("i-three", 2), moved(&["i-three"], "i-two")]]
    );
}

// グループのカードの上にドロップされたカードは、自分より下にある最初の兄弟の前に入る。
#[test]
fn a_card_dropped_on_a_card_of_a_group_goes_in_before_the_first_card_below_it() {
    let mut h = atlas_of(
        vec![child("one"), child("three"), child("two")],
        vec![
            parent_item("g", 1, "", &[]),
            card_item("one", 2, Some("0,0,0,40")),
            card_item("two", 2, Some("0,100,0,40")),
            card_item("three", 1, Some("0,50,0,40")),
        ],
    );
    group(&mut h, &["a/b/three"], "a/b/one");

    assert_eq!(
        batches(&h),
        [[leveled("i-three", 2), moved(&["i-three"], "i-one")]]
    );
}

// 新しいグループでは、ドロップ先のカードより上にあるカードが、その前に並ぶ。
#[test]
fn a_card_that_lies_above_the_card_it_is_dropped_on_comes_before_it_in_the_new_group() {
    let mut h = atlas_with(&[("one", Some("0,100,0,40")), ("two", Some("0,0,0,40"))]);
    group(&mut h, &["a/b/two"], "a/b/one");

    assert_eq!(
        batches(&h),
        [[
            made(
                ItemPosition::after("i-one"),
                "",
                &[("atlas_bounds", "0,50,0,40")]
            ),
            leveled_at("i-two", 2, "0,-50,0,40"),
            leveled_at("i-one", 2, "0,50,0,40"),
            moved(&["i-two", "i-one"], NEW),
        ]]
    );
}

// 同じグループのカードの上にドロップされたカードは、動かない。
#[test]
fn a_card_dropped_on_a_card_of_its_own_group_stays() {
    let mut h = atlas_with_group("", None);
    group(&mut h, &["a/b/two"], "a/b/one");

    assert!(batches(&h).is_empty());
}

// ほかのグループから移されたカードは、元のグループを残す。カードが1枚になったグループも解かれない。
#[test]
fn a_card_taken_to_another_group_leaves_its_old_group_as_it_is() {
    let mut h = atlas_of(
        vec![child("one"), child("three"), child("two")],
        vec![
            parent_item("g", 1, "", &[]),
            card_item("one", 2, Some("0,0,0,40")),
            card_item("two", 2, Some("100,0,0,40")),
            parent_item("h", 1, "", &[]),
            card_item("three", 2, Some("50,0,0,40")),
        ],
    );
    group(&mut h, &["a/b/two"], "a/b/three");

    assert_eq!(
        batches(&h),
        [[leveled("i-two", 2), moved(&["i-two"], "i-three")]]
    );
}

// 自分自身や存在しないカードの上にドロップされたカードは、グループを作らない。
#[test]
fn a_card_dropped_on_itself_or_on_no_card_makes_no_group() {
    let mut h = atlas_with(&[("one", Some("0,0,0,40"))]);
    group(&mut h, &["a/b/one"], "a/b/one");
    group(&mut h, &["a/b/one"], "a/b/none");

    assert!(batches(&h).is_empty());
}

// 配置とグループ化が同時に行われたカードは、置いた位置のまま、新しい親からの相対の座標で書かれる。位置の保存がサーバーに届く前でも、グループ化の送信が、表示されていた位置から座標を作るためである。
#[test]
fn a_card_placed_and_grouped_at_once_is_written_where_it_was_placed() {
    let mut h = atlas_with(&[("one", None), ("two", Some("9,0,0,40"))]);
    answer_outline(
        &mut h,
        vec![
            parent_item("g", 1, "", &[("atlas_bounds", "7,3,0,40")]),
            card_item("two", 2, Some("2,-3,0,40")),
            card_item("one", 2, Some("-2,2,0,40")),
        ],
    );
    place(&mut h, "a/b/one", 5.0, 5.0);
    group(&mut h, &["a/b/one"], "a/b/two");

    assert_eq!(
        batches(&h),
        [[
            made(
                ItemPosition::after("i-two"),
                "",
                &[("atlas_bounds", "7,3,0,40")]
            ),
            leveled_at("i-two", 2, "2,-3,0,40"),
            leveled_at("i-one", 2, "-2,2,0,40"),
            moved(&["i-two", "i-one"], NEW),
        ]]
    );
    assert_eq!(
        bounds_of(&h, "a/b/one").map(|b| (b.x, b.y)),
        Some((-2.0, 2.0))
    );
}

// グループ化が拒否されると、アウトラインは元のまま保たれ、アラートが表示される。
#[test]
fn a_refused_group_leaves_the_outline_as_it_was() {
    let mut h = atlas_with_group("", None);
    h.api.fail_next("ApplyBatch", "refused");
    group(&mut h, &["a/b/three"], "a/b/one");

    assert_eq!(bounds_of(&h, "a/b/three").map(|b| b.x), Some(200.0));
    assert!(h.ui.iter().any(|op| matches!(op, UiOp::Alert(_))));
    assert!(!h.api.called("GetPageById"));
}

// グループの外へドラッグされたカードは、グループの木の末尾の次に、グループと同じレベルで移される。
#[test]
fn a_card_dragged_out_of_its_group_goes_behind_the_group_at_its_level() {
    let mut h = atlas_with_group("", None);
    ungroup(&mut h, &["a/b/one"]);

    assert_eq!(
        batches(&h),
        [[leveled("i-one", 1), moved(&["i-one"], "i-two")]]
    );
}

// グループのカードがすべて外へ出ても、グループだった項目は消されない。出たカードは、その項目の次に並ぶ。
#[test]
fn the_item_of_a_group_stays_when_all_its_cards_leave() {
    let mut h = atlas_with_group("Tools", None);
    ungroup(&mut h, &["a/b/two", "a/b/one"]);

    assert_eq!(
        batches(&h),
        [[
            leveled("i-one", 1),
            leveled("i-two", 1),
            moved(&["i-one", "i-two"], "g"),
        ]]
    );
}

// カードがすべて外へ出て親でなくなった項目は、同じ送信で辺のプロパティを失う。カードが残る項目は、辺を保つ。
#[test]
fn an_item_that_all_its_cards_leave_loses_its_side_in_the_same_batch() {
    let sent = |cards: &[&str]| {
        let mut h = atlas_with_group("Tools", Some("left"));
        ungroup(&mut h, cards);
        batches(&h).remove(0)
    };

    assert_eq!(
        sent(&["a/b/one"]),
        [leveled("i-one", 1), moved(&["i-one"], "i-two")]
    );
    assert_eq!(
        sent(&["a/b/two", "a/b/one"]),
        [
            leveled("i-one", 1),
            leveled("i-two", 1),
            moved(&["i-one", "i-two"], "g"),
            unsided("g"),
        ]
    );
}

// 最後のカードがほかのグループへ移って親でなくなった項目は、同じ送信で辺のプロパティを失う。
#[test]
fn an_item_whose_last_card_goes_to_another_group_loses_its_side_in_the_same_batch() {
    let sent = |card: &str, target: &str| {
        let mut h = atlas_of(
            vec![child("one"), child("three"), child("two")],
            vec![
                parent_item("g", 1, "", &[("atlas_side", "left")]),
                card_item("one", 2, Some("300,0,0,40")),
                parent_item("h", 1, "", &[("atlas_side", "right")]),
                card_item("three", 2, Some("200,0,0,40")),
                card_item("two", 1, Some("100,0,0,40")),
            ],
        );
        group(&mut h, &[card], target);
        batches(&h).remove(0)
    };

    // To a group that is there already
    assert_eq!(
        sent("a/b/one", "a/b/three"),
        [
            leveled("i-one", 2),
            moved(&["i-one"], "i-three"),
            emptied("g", Some("no title"), true),
        ]
    );
    // To a group that is made for it
    assert_eq!(
        sent("a/b/three", "a/b/two"),
        [
            made(
                ItemPosition::after("i-two"),
                "",
                &[("atlas_bounds", "150,0,0,40")]
            ),
            leveled_at("i-two", 2, "-50,0,0,40"),
            leveled_at("i-three", 2, "50,0,0,40"),
            moved(&["i-two", "i-three"], NEW),
            emptied("h", Some("no title"), true),
        ]
    );
}

// 2つのグループから同時に出たカードは、1回の送信で、それぞれのグループの次に移される。
#[test]
fn cards_that_leave_two_groups_at_once_go_behind_their_groups_in_one_batch() {
    let mut h = atlas_of(
        vec![child("one"), child("three"), child("two")],
        vec![
            parent_item("g", 1, "", &[]),
            card_item("one", 2, Some("0,0,0,40")),
            card_item("two", 2, Some("100,0,0,40")),
            parent_item("h", 1, "", &[]),
            card_item("three", 2, Some("200,0,0,40")),
        ],
    );
    ungroup(&mut h, &["a/b/three", "a/b/two"]);

    assert_eq!(
        batches(&h),
        [[
            leveled("i-two", 1),
            moved(&["i-two"], "i-one"),
            leveled("i-three", 1),
            moved(&["i-three"], "h"),
            emptied("h", Some("no title"), false),
        ]]
    );
}

// どのグループにも属さないカードのグループ解除では、何も送られない。
#[test]
fn a_card_in_no_group_leaves_nothing() {
    let mut h = atlas_with_group("", None);
    ungroup(&mut h, &["a/b/three"]);

    assert!(batches(&h).is_empty());
}

fn titled(h: &mut Harness, group_id: &str, side: &str, title: &str) {
    h.send(Event::SetAtlasGroupTitle {
        group_id: group_id.into(),
        side: side.into(),
        title: title.into(),
    });
}

// グループのタイトルは、グループの項目の本文として書かれる。タイトルの前後の空白は取り除かれる。
#[test]
fn the_title_of_a_group_is_written_as_the_body_of_its_item() {
    let mut h = atlas_with_group("", None);
    titled(&mut h, "g", "top", "  Tools  ");

    assert_eq!(batches(&h), [[written("g", "Tools")]]);
}

// タイトルの沿う辺は、グループの項目のプロパティとして、項目の操作で保存される。
#[test]
fn the_side_of_the_title_of_a_group_is_saved_as_a_property_of_its_item() {
    let mut h = atlas_with_group("Tools", None);
    titled(&mut h, "g", "left", "Tools");

    assert_eq!(batches(&h), [[sided("g", None, "left")]]);
    assert!(upserts(&h).is_empty());
}

// タイトルと辺を同時に変えると、本文とプロパティが1回の送信で書き換えられ、そのあとアウトラインが読み直される。
#[test]
fn the_title_and_its_side_changed_at_once_are_saved_in_one_batch() {
    let mut h = atlas_with_group("", None);
    answer_outline(
        &mut h,
        vec![
            parent_item("g", 1, "Tools", &[("atlas_side", "left")]),
            card_item("one", 2, Some("0,0,0,40")),
        ],
    );
    titled(&mut h, "g", "left", "Tools");

    assert_eq!(batches(&h), [[sided("g", Some("Tools"), "left")]]);
    assert!(upserts(&h).is_empty());
    assert_eq!(
        title_of(&h.view().atlas_cards[0].groups),
        Some(GroupTitle {
            side: "left".into(),
            text: "Tools".into()
        })
    );
}

// 本文がwikilinkだけのグループは、そのリンクのラベルをタイトルに描き、Editにはその本文をMarkdownのまま渡す。同じ本文が返れば、本文は書き換えられない。ラベルが返れば、それが本文になる。
#[test]
fn a_group_whose_body_is_a_link_gives_its_edit_the_body_and_keeps_it_while_it_comes_back() {
    let linked = || {
        atlas_of(
            vec![child("one")],
            vec![
                parent_item("g", 1, "[[x/Tools]]", &[]),
                card_item("one", 2, Some("0,0,0,40")),
            ],
        )
    };
    let mut same = linked();
    let group = same.view().atlas_cards[0].groups[0].clone();
    titled(&mut same, "g", "left", "[[x/Tools]]");
    let mut label = linked();
    titled(&mut label, "g", "top", "Tools");

    assert_eq!(group.body, "[[x/Tools]]");
    assert_eq!(title_of(&[group]).map(|t| t.text).as_deref(), Some("Tools"));
    assert_eq!(batches(&same), [[sided("g", None, "left")]]);
    assert_eq!(batches(&label), [[written("g", "Tools")]]);
}

// コールアウトが親のグループのタイトルを変えると、本文は、新しい文を`>>> [!NOTE]`の行と`>>>`の行で包み直したものになる。出ている文のままなら、本文は書き換えられない。空のタイトルは中の文を空にし、項目はコールアウトのままである。
#[test]
fn the_title_of_a_group_that_is_a_callout_is_wrapped_in_its_fence_again() {
    let titled_as = |title: &str| {
        let mut h = atlas_of(
            vec![child("one")],
            vec![
                parent_item("g", 1, "> [!NOTE]\n> Hello", &[]),
                card_item("one", 2, Some("0,0,0,40")),
            ],
        );
        titled(&mut h, "g", "top", title);
        batches(&h)
    };

    assert!(titled_as(" Hello ").is_empty());
    assert_eq!(
        titled_as(" Bye "),
        [[written("g", ">>> [!NOTE]\nBye\n>>>")]]
    );
    assert_eq!(titled_as(" "), [[written("g", ">>> [!NOTE]\n\n>>>")]]);
}

/// A group `g` that is a callout with the text Hello, with the card of one under it
fn atlas_with_callout_group() -> Harness {
    atlas_of(
        vec![child("one")],
        vec![
            parent_item("g", 1, ">>> [!NOTE]\nHello\n>>>", &[]),
            card_item("one", 2, Some("0,0,0,40")),
        ],
    )
}

// 保存する本文のMarkdownのブロックが2つ以上になるタイトルは、本文も辺も保存されず、ブロックが2つ以上あるというエラーが出る。コールアウトのグループでは、`>>>`の行がアラートを閉じる。
#[test]
fn a_title_whose_body_has_two_blocks_or_more_is_not_saved_and_an_error_is_shown() {
    let mut plain = atlas_with_group("Tools", None);
    titled(&mut plain, "g", "bottom", "para\n- item");
    let mut callout = atlas_with_callout_group();
    titled(&mut callout, "g", "bottom", "first\n>>>\nsecond");

    assert!(batches(&plain).is_empty());
    assert_eq!(plain.alerts(), [TWO_BLOCKS_OR_MORE]);
    assert!(batches(&callout).is_empty());
    assert_eq!(callout.alerts(), [TWO_BLOCKS_OR_MORE]);
}

// 保存する本文が1つのブロックになるタイトルは、保存される。空行で分けた2つの段落がそうである。
#[test]
fn a_title_whose_body_is_one_block_is_saved() {
    let mut plain = atlas_with_group("Tools", None);
    titled(&mut plain, "g", "top", "one\n\ntwo");
    let mut callout = atlas_with_callout_group();
    titled(&mut callout, "g", "top", "one\n\ntwo");

    // In the form of the file
    assert_eq!(batches(&plain), [[written("g", "one\n\\\ntwo")]]);
    assert!(plain.alerts().is_empty());
    assert_eq!(
        batches(&callout),
        [[written("g", ">>> [!NOTE]\none\n\ntwo\n>>>")]]
    );
    assert!(callout.alerts().is_empty());
}

// グループの各カードはそのタイトルを持ち、辺が指定されていなければタイトルは上辺に沿う。
#[test]
fn every_card_of_a_group_carries_its_title_which_lies_along_the_top_by_default() {
    let h = atlas_with_group("Tools", None);
    let title = Some(GroupTitle {
        side: "top".into(),
        text: "Tools".into(),
    });

    let titles: Vec<_> = h
        .view()
        .atlas_cards
        .into_iter()
        .map(|c| (c.page_id, title_of(&c.groups)))
        .collect();
    assert_eq!(
        titles,
        [
            ("a/b/one".to_string(), title.clone()),
            ("a/b/three".to_string(), None),
            ("a/b/two".to_string(), title)
        ]
    );
}

// 空のタイトルは、本文を空にして、タイトルを取り去る。
#[test]
fn an_empty_title_empties_the_body_to_take_the_title_away() {
    let mut h = atlas_with_group("Tools", Some("left"));
    titled(&mut h, "g", "left", " ");

    assert_eq!(batches(&h), [[written("g", "")]]);
}

// 存在しないグループやグループでないアイテムへのタイトル、変更のないタイトルは送られず、不明な辺は上辺として扱われる。
#[test]
fn a_title_of_no_group_an_unknown_side_or_no_change_is_not_sent_as_given() {
    let mut h = atlas_with_group("Tools", None);
    titled(&mut h, "none", "top", "Nobody");
    titled(&mut h, "i-one", "top", "A card");
    titled(&mut h, "g", "top", "Tools");
    titled(&mut h, "g", "middle", "Tools");
    titled(&mut h, "g", "middle", "Other");

    assert_eq!(batches(&h), [[written("g", "Other")]]);
}
