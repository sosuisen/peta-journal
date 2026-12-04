//! A body of two top-level blocks or more is not saved (ADR 098). The core splits such a body
//! into items before it sends it; the server refuses what comes in otherwise.

use journal_core::error::AppError;
use journal_core::journal::CreateItemInput;
use serde_json::json;

use crate::common::items::{id, input, vs};
use crate::common::pages::by_the_client;
use crate::common::Core;

/// What the journal answers when a body has two top-level blocks or more.
const TWO_BLOCKS: &str =
    "1つの項目の本文は、Markdownのブロックを1つだけ持てます。ブロックごとに項目を分けてください。";

/// A paragraph and a list: two top-level blocks.
const PARA_AND_LIST: &str = "para\n- item";

// 2つ以上のブロックを持つ本文での更新は断られ、本文はそのまま残る。断るときの文は決まっている。
#[test]
fn an_update_to_a_body_of_two_blocks_is_refused() {
    let notes = Core::new();
    let page = notes.new_doc_page("two-blocks-update");
    let rows = notes.fill(&page, &["a"]);

    let updated = notes.core.journal.update_item(
        &id(&rows[0]),
        input(json!({ "body": PARA_AND_LIST })),
        &by_the_client(),
    );

    assert!(
        matches!(&updated, Err(AppError::BadRequest(message)) if message == TWO_BLOCKS),
        "{updated:?}"
    );
    assert_eq!(notes.outline_of(&page), vs(&["1:a"]));
}

// 2つ以上のブロックを持つ本文での作成は断られ、項目はできない。
#[test]
fn an_item_of_two_blocks_is_not_created() {
    let notes = Core::new();
    let page = notes.new_doc_page("two-blocks-create");
    notes.fill(&page, &["a"]);

    let created = notes.core.journal.create_item(
        input::<CreateItemInput>(
            json!({ "pageId": page, "position": "last", "level": 1, "body": "# H\nPara" }),
        ),
        &by_the_client(),
    );

    assert!(
        matches!(&created, Err(AppError::BadRequest(message)) if message == TWO_BLOCKS),
        "{created:?}"
    );
    assert_eq!(notes.outline_of(&page), vs(&["1:a"]));
}

// バッチの本文の1つでも2つ以上のブロックを持てば、バッチ全体が断られる。ほかの更新も作成も書かれない。
#[test]
fn a_batch_with_one_body_of_two_blocks_is_refused_as_a_whole() {
    let notes = Core::new();
    let page = notes.new_doc_page("two-blocks-batch");
    let rows = notes.fill(&page, &["a", "b"]);

    let batch = notes.batch(json!([
        { "op": "update", "id": id(&rows[0]), "body": "one block" },
        { "op": "insert", "pageId": page, "position": "last", "level": 1, "body": "new" },
        { "op": "update", "id": id(&rows[1]), "body": PARA_AND_LIST },
    ]));

    assert!(matches!(batch, Err(AppError::BadRequest(_))), "{batch:?}");
    assert_eq!(notes.outline_of(&page), vs(&["1:a", "1:b"]));
}

// 1つのブロックの本文は、行が分かれていても、`\`だけの行で段落をつないでいても、脚注の定義を持っていても保存される。数えるのは、ページに書く形で`parse_page`が分ける項目の数である。
#[test]
fn a_body_of_one_block_is_saved_with_its_lines_backslash_lines_and_footnote_definitions() {
    let notes = Core::new();
    let page = notes.new_doc_page("one-block");
    let rows = notes.fill(&page, &["a"]);

    for body in [
        "line one\nline two",
        "para one\n\\\npara two",
        "- one\n- two\n  - three",
        "see[^1]\n\n[^1]: the note",
    ] {
        let updated = notes.core.journal.update_item(
            &id(&rows[0]),
            input(json!({ "body": body })),
            &by_the_client(),
        );
        assert!(updated.is_ok(), "{body:?}: {updated:?}");
    }
}
