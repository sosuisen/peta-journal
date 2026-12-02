//! The Edit of a card and the Add Card of the canvas: the body of an item as Markdown.

use super::*;

fn edit(h: &mut Harness, card_id: &str, text: &str) {
    h.send(Event::SetAtlasCardText {
        card_id: card_id.into(),
        text: text.into(),
        color: None,
    });
}

/// An atlas with the card of one, the link card `l` and the plain card `p`
fn atlas_of_three() -> Harness {
    atlas_of(
        vec![child("one")],
        vec![
            card_item("one", 1, Some("0,0,0,40")),
            atlas_item("l", 1, "[[x/Target]]", &[("atlas_bounds", "10,20,0,40")]),
            atlas_item("p", 1, "plain", &[("atlas_bounds", "30,20,0,40")]),
        ],
    )
}

// Editで書いたMarkdownは、そのままカードの項目の本文になる。ページのカードはページで、リンクカードとノーマルカードは項目で名指す。前後の空白は取り除かれる。
#[test]
fn the_markdown_written_in_the_edit_of_a_card_is_the_body_of_its_item() {
    // One atlas for each: the outline read again after a change has only what the test answers
    let edited = |card_id: &str, text: &str| {
        let mut h = atlas_of_three();
        edit(&mut h, card_id, text);
        batches(&h)
    };

    assert_eq!(
        [
            edited("a/b/one", "[[a/b/one]]\nabout one "),
            edited("l", " [[x/Target|Shown]]\nmore"),
            edited("p", "**plain** text"),
        ],
        [
            [[written("i-one", "[[a/b/one]]\nabout one")]],
            [[written("l", "[[x/Target|Shown]]\nmore")]],
            [[written("p", "**plain** text")]],
        ]
    );
}

// 本文が変わらないEdit、空のEdit、カードでないもののEditでは、何も送られない。
#[test]
fn an_edit_that_changes_nothing_or_empties_a_card_or_names_no_card_sends_nothing() {
    let mut h = atlas_of_three();
    edit(&mut h, "l", "[[x/Target]] ");
    edit(&mut h, "p", "  ");
    edit(&mut h, "nothing", "text");

    assert!(batches(&h).is_empty());
}

/// Markdown of two blocks in the form of the file: a blank line between two blocks is no
/// boundary there (ADR 070), so these blocks touch
const MARKDOWN_OF_TWO_BLOCKS: [&str; 2] = ["para\n- item", "# heading\npara"];

/// Markdown of one block in the form of the file: two paragraphs are one, as the blank line
/// between them is written as a line of one backslash (ADR 070, ADR 099). The blank lines in a
/// list or a code block stay, and a footnote definition is no block of its own, so the blank
/// line before it stays too (ADR 099)
const MARKDOWN_OF_ONE_BLOCK: [&str; 4] = [
    "para one\n\npara two",
    "- one\n\n- two",
    "```\ncode\n\nmore\n```",
    "para[^1]\n\n[^1]: note",
];

// Markdownのブロックがファイルの形で2つ以上になるEditは、保存されず、ブロックが2つ以上あるというエラーが出る。
#[test]
fn an_edit_of_two_blocks_or_more_is_not_saved_and_an_error_is_shown() {
    let mut h = atlas_of_three();
    for text in MARKDOWN_OF_TWO_BLOCKS {
        edit(&mut h, "p", text);
    }

    assert!(batches(&h).is_empty());
    assert_eq!(h.alerts(), [TWO_BLOCKS_OR_MORE; 2]);
}

// Markdownのブロックがファイルの形で1つになるEditは、保存される。空行で分けた2つの段落、リスト、コードブロック、脚注の定義を持つ段落がそうである。
#[test]
fn an_edit_of_one_block_is_saved() {
    // One atlas for each: the outline read again after a change has only what the test answers
    let edited = |text: &str| {
        let mut h = atlas_of_three();
        edit(&mut h, "p", text);
        (batches(&h), h.alerts())
    };

    let sent = MARKDOWN_OF_ONE_BLOCK.map(edited);
    // The batch has the bodies in the form of the file
    assert_eq!(
        sent,
        [
            "para one\n\\\npara two",
            "- one\n\n- two",
            "```\ncode\n\nmore\n```",
            "para[^1]\n\n[^1]: note",
        ]
        .map(|body| (vec![vec![written("p", body)]], vec![]))
    );
}

/// The Edit of a card with a color picked in its dialog
fn edit_in(h: &mut Harness, card_id: &str, text: &str, color: &str) {
    h.send(Event::SetAtlasCardText {
        card_id: card_id.into(),
        text: text.into(),
        color: Some(color.into()),
    });
}

/// The operation that writes the body of an item when one is given, and its color, or takes
/// the color away for none
fn colored(id: &str, body: Option<&str>, color: Option<&str>) -> BatchOpInput {
    BatchOpInput::Update {
        id: id.into(),
        body: body.map(str::to_string),
        level: None,
        collapsed: None,
        task: None,
        properties: color
            .map(|color| ("atlas_color".to_string(), color.into()))
            .into_iter()
            .collect(),
        dropped_properties: color
            .is_none()
            .then(|| "atlas_color".to_string())
            .into_iter()
            .collect(),
    }
}

/// An atlas with the plain card `p`, which stores no color, and the plain card `red`
fn atlas_of_two_plain_cards() -> Harness {
    let place = ("atlas_bounds", "0,0,0,40");
    atlas_of(
        vec![],
        vec![
            atlas_item("p", 1, "plain", &[place]),
            atlas_item("red", 1, "note", &[place, ("atlas_color", "#FFCAC4")]),
        ],
    )
}

// Editで選んだ色は、本文と同じ1回の送信で、項目のatlas_colorに書かれる。色だけを変えても書かれる。白を選ぶと、atlas_colorが消える。
#[test]
fn the_color_picked_in_the_edit_of_a_plain_card_goes_with_its_body_in_one_batch() {
    let edited = |card_id: &str, text: &str, color: &str| {
        let mut h = atlas_of_two_plain_cards();
        edit_in(&mut h, card_id, text, color);
        batches(&h)
    };

    assert_eq!(
        [
            edited("p", "new text", "#edffc4"),
            edited("p", "plain", "#D1E1FF"),
            edited("red", "note", "#FFFFFF"),
        ],
        [
            [[colored("p", Some("new text"), Some("#EDFFC4"))]],
            [[colored("p", None, Some("#D1E1FF"))]],
            [[colored("red", None, None)]],
        ]
    );
}

// 今の色と同じ色を選んだEdit、色のないカードで白を選んだEdit、9色にない色のEdit、空のEditでは、本文が変わらなければ何も送られない。
#[test]
fn an_edit_that_picks_the_color_a_card_has_or_one_not_offered_sends_nothing() {
    let mut h = atlas_of_two_plain_cards();
    edit_in(&mut h, "red", "note", "#ffcac4");
    edit_in(&mut h, "p", "plain", "#FFFFFF");
    edit_in(&mut h, "p", "plain", "#FFD8A8");
    edit_in(&mut h, "p", " ", "#EDFFC4");

    assert!(batches(&h).is_empty());
}

// Editでノーマルカードがリンクカードになるときは、色を持てなくなるので、同じ送信で保存されていたatlas_colorが消える。ダイアログで選んだ色は書かれない。
#[test]
fn a_plain_card_that_its_edit_makes_a_link_card_loses_its_stored_color_in_the_same_batch() {
    let edited = |card_id: &str, color: &str| {
        let mut h = atlas_of_two_plain_cards();
        edit_in(&mut h, card_id, "[[x/Target]]", color);
        batches(&h)
    };

    assert_eq!(
        [
            edited("red", "#FFCAC4"),
            edited("red", "#EDFFC4"),
            edited("p", "#EDFFC4")
        ],
        [
            [[colored("red", Some("[[x/Target]]"), None)]],
            [[colored("red", Some("[[x/Target]]"), None)]],
            [[written("p", "[[x/Target]]")]],
        ]
    );
}

fn add(h: &mut Harness, x: f64, y: f64, text: &str) {
    h.send(Event::AddAtlasCard {
        x,
        y,
        text: text.into(),
        color: None,
    });
}

// Add Cardで書いたMarkdownは、ページの末尾のレベル1の項目になり、右クリックした点を丸めた位置に置かれる。1回の送信である。
#[test]
fn an_added_card_is_an_item_at_the_end_with_its_place_in_one_batch() {
    let mut h = atlas_of(vec![], vec![]);
    add(&mut h, 10.4, -20.6, " a note\nmore ");

    assert_eq!(
        batches(&h),
        [[made(
            ItemPosition::Last,
            "a note\nmore",
            &[("atlas_bounds", "10,-21,0,40")]
        )]]
    );
}

// 1行目がwikilinkだけのカードを足すと、読み直したアウトラインで、リンクカードとして描かれる。
#[test]
fn an_added_card_whose_first_line_is_a_link_is_a_link_card() {
    let mut h = atlas_of(vec![], vec![]);
    answer_outline(
        &mut h,
        vec![atlas_item(
            "new",
            1,
            "[[x/Target]]",
            &[("atlas_bounds", "0,0,0,40")],
        )],
    );
    add(&mut h, 0.0, 0.0, "[[x/Target]]");

    assert_eq!(
        batches(&h),
        [[made(
            ItemPosition::Last,
            "[[x/Target]]",
            &[("atlas_bounds", "0,0,0,40")]
        )]]
    );
    let links = h.view().atlas_links;
    assert_eq!(links[0].target.as_deref(), Some("x/Target"));
}

// 空のテキストや、数でない点では、何も足さない。
#[test]
fn an_empty_card_or_one_at_no_point_is_not_added() {
    let mut h = atlas_of(vec![], vec![]);
    add(&mut h, 0.0, 0.0, " \n ");
    add(&mut h, f64::NAN, 0.0, "text");
    add(&mut h, 0.0, f64::INFINITY, "text");

    assert!(batches(&h).is_empty());
}

// Markdownのブロックがファイルの形で2つ以上になるAdd Cardは、カードを足さず、ブロックが2つ以上あるというエラーが出る。1つになるAdd Cardは、カードを足す。
#[test]
fn a_card_of_two_blocks_or_more_is_not_added_and_an_error_is_shown() {
    let mut h = atlas_of(vec![], vec![]);
    for text in MARKDOWN_OF_TWO_BLOCKS {
        add(&mut h, 0.0, 0.0, text);
    }
    add(&mut h, 0.0, 0.0, "para one\n\npara two");

    assert_eq!(
        batches(&h),
        [[made(
            ItemPosition::Last,
            // In the form of the file
            "para one\n\\\npara two",
            &[("atlas_bounds", "0,0,0,40")]
        )]]
    );
    assert_eq!(h.alerts(), [TWO_BLOCKS_OR_MORE; 2]);
}

/// Add Card with a color picked in its dialog
fn add_in(h: &mut Harness, text: &str, color: &str) {
    h.send(Event::AddAtlasCard {
        x: 0.0,
        y: 0.0,
        text: text.into(),
        color: Some(color.into()),
    });
}

// Add Cardで選んだ色は、カードを作るのと同じ送信で、項目のatlas_colorに書かれる。白は既定の色なので、書かれない。
#[test]
fn the_color_picked_for_an_added_card_is_stored_in_the_same_batch_unless_it_is_white() {
    let mut h = atlas_of(vec![], vec![]);
    add_in(&mut h, "a note", "#edffc4");
    add_in(&mut h, "a note", "#FFFFFF");

    let place = ("atlas_bounds", "0,0,0,40");
    assert_eq!(
        batches(&h),
        [
            [made(
                ItemPosition::Last,
                "a note",
                &[place, ("atlas_color", "#EDFFC4")]
            )],
            [made(ItemPosition::Last, "a note", &[place])],
        ]
    );
}

// 色を選べるのはノーマルカードだけである。1行目がwikilinkだけの本文で足したカードはリンクカードになるので、選んだ色は書かれない。9色にない色も書かれない。
#[test]
fn an_added_link_card_stores_no_color_and_neither_does_a_card_of_a_color_not_offered() {
    let mut h = atlas_of(vec![], vec![]);
    add_in(&mut h, "[[x/Target]]\nmore", "#EDFFC4");
    add_in(&mut h, "a note", "#FFD8A8");

    let place = ("atlas_bounds", "0,0,0,40");
    assert_eq!(
        batches(&h),
        [
            [made(ItemPosition::Last, "[[x/Target]]\nmore", &[place])],
            [made(ItemPosition::Last, "a note", &[place])],
        ]
    );
}
