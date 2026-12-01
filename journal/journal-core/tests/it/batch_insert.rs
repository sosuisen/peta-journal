//! The items a batch makes without an id, the names it gives them, and the items it restores
//! with their ids (ADR 098).

use serde_json::json;

use journal_core::error::AppError;

use crate::batch::is_bad_request;
use crate::common::items::{field_of_each, id, vs};
use crate::common::Core;

// idを持たない作成は、サーバーが付けたidで、指定の位置と階層に項目を作り、答えに入れる。
#[test]
fn an_insert_makes_an_item_with_an_id_the_server_gives() {
    let notes = Core::new();
    let page = notes.new_doc_page("items-batch-insert");
    let rows = notes.fill(&page, &["a", "c"]);

    let batch = notes.batched(json!([{
        "op": "insert", "pageId": page, "position": format!("after:{}", id(&rows[0])),
        "level": 2, "body": "b",
    }]));

    let stored = notes.items(&page);
    assert_eq!(notes.outline_of(&page), vs(&["1:a", "2:b", "1:c"]));
    assert!(
        hmtid::Hmtid::parse(&id(&stored[1])).is_ok(),
        "{}",
        stored[1]
    );
    assert_eq!(
        field_of_each(&batch, "items", "id"),
        vec![json!(id(&stored[1]))]
    );
}

// idを持たない作成も、写す元の項目とプロパティを渡すと、トランスクルージョンとして作り、プロパティを書く。
#[test]
fn an_insert_makes_a_transclusion_and_writes_the_properties_it_is_given() {
    let notes = Core::new();
    notes.define_key("status");
    let page = notes.new_doc_page("items-batch-insert-fields");
    let rows = notes.fill(&page, &["source"]);

    let batch = notes.batched(json!([{
        "op": "insert", "pageId": page, "position": "last", "level": 1, "body": "source",
        "transcludeItemId": id(&rows[0]), "properties": { "status": "done" },
    }]));

    let made = notes.item(field_of_each(&batch, "items", "id")[0].as_str().unwrap());
    assert_eq!(made["transcludeItemId"], json!(id(&rows[0])));
    assert_eq!(made["properties"]["status"], json!("done"));
}

// 名前を付けた作成のあとに、その名前を`after:`に書いた作成を続けると、項目は送った順に並ぶ。
#[test]
fn inserts_placed_after_one_another_by_their_names_come_out_in_the_order_sent() {
    let notes = Core::new();
    let page = notes.new_doc_page("items-batch-insert-order");
    let rows = notes.fill(&page, &["a", "e"]);

    notes.batched(json!([
        { "op": "insert", "name": "$b", "pageId": page,
          "position": format!("after:{}", id(&rows[0])), "level": 1, "body": "b" },
        { "op": "insert", "name": "$c", "pageId": page, "position": "after:$b",
          "level": 2, "body": "c" },
        { "op": "insert", "pageId": page, "position": "after:$c", "level": 2, "body": "d" },
    ]));

    assert_eq!(
        notes.outline_of(&page),
        vs(&["1:a", "1:b", "2:c", "2:d", "1:e"])
    );
}

// あとの操作は、更新の対象、移動する項目の一覧、削除の対象に名前を書け、名前はその作成に付いたidに読み替えられる。
#[test]
fn a_later_update_move_or_delete_names_an_inserted_item_by_its_name() {
    let notes = Core::new();
    let page = notes.new_doc_page("items-batch-insert-targets");
    let rows = notes.fill(&page, &["a"]);

    let batch = notes.batched(json!([
        { "op": "insert", "name": "$u", "pageId": page,
          "position": format!("after:{}", id(&rows[0])), "level": 1, "body": "u" },
        { "op": "insert", "name": "$m", "pageId": page, "position": "after:$u", "level": 1,
          "body": "m" },
        { "op": "insert", "name": "$d", "pageId": page, "position": "after:$m", "level": 1,
          "body": "d" },
        { "op": "update", "id": "$u", "body": "updated" },
        { "op": "move", "ids": ["$m"], "pageId": page, "position": "first" },
        { "op": "delete", "id": "$d" },
    ]));

    assert_eq!(notes.outline_of(&page), vs(&["1:m", "1:a", "1:updated"]));
    assert_eq!(
        field_of_each(&batch, "items", "body"),
        vec![json!("updated"), json!("m")]
    );
}

// 同じ名前を2つの作成に付けたバッチは断られ、ほかの操作も書かれない。
#[test]
fn a_batch_that_gives_a_name_twice_is_refused_and_writes_nothing() {
    let notes = Core::new();
    let page = notes.new_doc_page("items-batch-name-twice");
    let rows = notes.fill(&page, &["a"]);

    let batch = notes.batch(json!([
        { "op": "update", "id": id(&rows[0]), "body": "changed" },
        { "op": "insert", "name": "$x", "pageId": page, "position": "last", "level": 1,
          "body": "x" },
        { "op": "insert", "name": "$x", "pageId": page, "position": "last", "level": 1,
          "body": "y" },
    ]));

    assert!(is_bad_request(&batch), "{batch:?}");
    assert_eq!(notes.outline_of(&page), vs(&["1:a"]));
}

// どの作成にも付いていない名前や、作成より前の操作で使った名前があるバッチは、その名前を挙げて断られ、ほかの操作も書かれない。
#[test]
fn a_batch_that_uses_a_name_not_given_before_is_refused_and_writes_nothing() {
    let notes = Core::new();
    let page = notes.new_doc_page("items-batch-name-unknown");
    let rows = notes.fill(&page, &["a"]);

    let unknown = notes.batch(json!([
        { "op": "update", "id": id(&rows[0]), "body": "changed" },
        { "op": "insert", "pageId": page, "position": "after:$nobody", "level": 1,
          "body": "x" },
    ]));
    let too_early = notes.batch(json!([
        { "op": "update", "id": id(&rows[0]), "body": "changed" },
        { "op": "delete", "id": "$later" },
        { "op": "insert", "name": "$later", "pageId": page, "position": "last", "level": 1,
          "body": "x" },
    ]));

    for (batch, name) in [(unknown, "$nobody"), (too_early, "$later")] {
        let Err(AppError::BadRequest(message)) = batch else {
            panic!("{batch:?}");
        };
        assert!(message.contains(&format!("'{name}'")), "{message}");
        assert!(message.contains("name"), "{message}");
    }
    assert_eq!(notes.outline_of(&page), vs(&["1:a"]));
}

// バッチの答えの`names`は、名前ごとに、その作成に付いたidを返す。名前のない作成は入らない。
#[test]
fn the_answer_gives_the_id_each_name_got() {
    let notes = Core::new();
    let page = notes.new_doc_page("items-batch-insert-names");

    let batch = notes.batched(json!([
        { "op": "insert", "name": "$one", "pageId": page, "position": "first", "level": 1,
          "body": "one" },
        { "op": "insert", "pageId": page, "position": "after:$one", "level": 1, "body": "two" },
        { "op": "insert", "name": "$three", "pageId": page, "position": "last", "level": 1,
          "body": "three" },
    ]));

    let stored = notes.items(&page);
    let made = |body: &str| id(stored.iter().find(|item| item["body"] == body).unwrap());
    assert_eq!(
        batch["names"],
        json!({ "$one": made("one"), "$three": made("three") })
    );
}

impl Core {
    /// How many marks of deletion the item has: 1 after the server deleted it, else 0
    fn deletion_marks(&self, item_id: &str) -> i64 {
        let conn = self.core.db.conn().unwrap();
        conn.query_row(
            "SELECT COUNT(*) FROM deleted_items WHERE id = ?",
            [item_id],
            |r| r.get(0),
        )
        .unwrap()
    }

    /// Writes a mark of deletion for the item, as if the server had deleted it
    fn mark_deleted(&self, item_id: &str) {
        let conn = self.core.db.conn().unwrap();
        conn.execute(
            "INSERT INTO deleted_items (id, deleted_date) VALUES (?, 0)",
            [item_id],
        )
        .unwrap();
    }
}

// 戻す操作は、消した項目を同じidで指定の位置と階層に作り直し、消した印を消す。
#[test]
fn a_restore_makes_a_deleted_item_again_with_its_id_and_forgets_the_mark() {
    let notes = Core::new();
    let page = notes.new_doc_page("items-batch-restore");
    let rows = notes.fill(&page, &["a", "  gone", "c"]);
    notes.delete_item(&id(&rows[1]));

    let batch = notes.batched(json!([{
        "op": "restore", "id": id(&rows[1]), "pageId": page,
        "position": format!("after:{}", id(&rows[0])), "level": 2, "body": "back",
    }]));

    assert_eq!(notes.outline_of(&page), vs(&["1:a", "2:back", "1:c"]));
    assert_eq!(id(&notes.items(&page)[1]), id(&rows[1]));
    assert_eq!(
        field_of_each(&batch, "items", "id"),
        vec![json!(id(&rows[1]))]
    );
    assert_eq!(notes.deletion_marks(&id(&rows[1])), 0);
}

// 消した印のないidを戻す操作があるバッチは断られ、ほかの操作も書かれない。サーバーが付けて消したidだけを戻せるためである。
#[test]
fn a_batch_that_restores_an_id_without_the_mark_is_refused_and_writes_nothing() {
    let notes = Core::new();
    let page = notes.new_doc_page("items-batch-restore-unmarked");
    let rows = notes.fill(&page, &["a"]);
    let never_made = hmtid::Generator::new('_', false).generate().to_string();

    let batch = notes.batch(json!([
        { "op": "update", "id": id(&rows[0]), "body": "changed" },
        { "op": "restore", "id": never_made, "pageId": page, "position": "last", "level": 1,
          "body": "x" },
    ]));

    assert!(is_bad_request(&batch), "{batch:?}");
    assert_eq!(notes.outline_of(&page), vs(&["1:a"]));
}

// 今ある項目のidを戻す操作は、消した印があっても断られ、ほかの操作も書かれない。今ある項目を上書きしないためである。
#[test]
fn a_batch_that_restores_an_item_that_exists_is_refused_and_writes_nothing() {
    let notes = Core::new();
    let page = notes.new_doc_page("items-batch-restore-existing");
    let rows = notes.fill(&page, &["a", "here"]);
    notes.mark_deleted(&id(&rows[1]));

    let batch = notes.batch(json!([
        { "op": "update", "id": id(&rows[0]), "body": "changed" },
        { "op": "restore", "id": id(&rows[1]), "pageId": page, "position": "first",
          "level": 1, "body": "over" },
    ]));

    assert!(is_bad_request(&batch), "{batch:?}");
    assert_eq!(notes.outline_of(&page), vs(&["1:a", "1:here"]));
}
