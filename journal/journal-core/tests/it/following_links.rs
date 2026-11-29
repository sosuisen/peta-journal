//! The wikilinks to a page follow it when it is renamed or moved in the app (ADR 094).

use journal_core::journal::PageAnswer;

use crate::common::items::id;
use crate::common::pages::by_the_client;
use crate::common::Core;

impl Core {
    /// A new page at the top whose one item has the body. Gives the page and the item.
    fn page_with(&self, title: &str, body: &str) -> (String, String) {
        let page = self.new_doc_page(title);
        let item = id(&self.fill(&page, &[body])[0]);
        (page, item)
    }

    /// Gives the page the title and the folder, as the client does
    fn move_to(&self, page_id: &str, title: Option<&str>, dir_path: Option<&str>) -> PageAnswer {
        self.core
            .journal
            .update_page(page_id, title, dir_path, false, &by_the_client())
            .unwrap()
    }

    /// The body of the item
    fn body_of(&self, item_id: &str) -> String {
        self.item(item_id)["body"].as_str().unwrap().to_string()
    }
}

// 名前を変えると、ほかのページのリンクが書き換わり、その項目とページの日時が進み、ページの書き出しが待つ。
#[test]
fn renaming_a_page_rewrites_the_links_of_another_page_and_queues_its_file() {
    let notes = Core::new();
    let target = notes.doc_in("a/", "Old");
    let (linking, item) = notes.page_with("linking", "see [[a/Old]] and [[a/Old|that]]");
    notes.core.export.process_whole_queue();
    let item_before = notes.item(&item)["modifiedDate"].as_i64().unwrap();
    let page_before = notes.page(&linking)["page"]["modifiedDate"]
        .as_i64()
        .unwrap();
    notes.clock.advance(5_000);

    notes.move_to(&target, Some("New"), Some("b/"));

    assert_eq!(notes.body_of(&item), "see [[b/New]] and [[b/New|that]]");
    assert!(notes.item(&item)["modifiedDate"].as_i64().unwrap() > item_before);
    assert!(
        notes.page(&linking)["page"]["modifiedDate"]
            .as_i64()
            .unwrap()
            > page_before
    );
    assert!(notes.core.export.waits(&linking.parse().unwrap()));
}
