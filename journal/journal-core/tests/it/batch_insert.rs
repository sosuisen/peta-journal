//! The items a batch makes without an id, the names it gives them, and the items it restores
//! with their ids (ADR 098).

use serde_json::json;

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
