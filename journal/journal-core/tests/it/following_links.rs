//! The wikilinks to a page follow it when it is renamed or moved in the app (ADR 094).

use journal_core::error::AppError;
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
        self.try_move_to(page_id, title, dir_path).unwrap()
    }

    /// Tries to give the page the title and the folder, as the client does
    fn try_move_to(
        &self,
        page_id: &str,
        title: Option<&str>,
        dir_path: Option<&str>,
    ) -> Result<PageAnswer, AppError> {
        self.core
            .journal
            .update_page(page_id, title, dir_path, false, &by_the_client())
    }

    /// Makes the database refuse any new body of the item, as a disk that fails would, so a
    /// change that writes it fails there
    fn refuse_new_bodies_of(&self, item_id: &str) {
        self.with_database(&format!(
            "CREATE TRIGGER refuse_body BEFORE UPDATE OF body ON items \
             WHEN NEW.id = '{item_id}' BEGIN SELECT RAISE(ABORT, 'refused'); END;"
        ));
    }

    /// Makes the database refuse to queue the file of the page, so a change that queues it
    /// fails there
    fn refuse_to_queue(&self, page_id: &str) {
        self.with_database(&format!(
            "CREATE TRIGGER refuse_queue BEFORE INSERT ON export_queue \
             WHEN NEW.page_id = '{page_id}' BEGIN SELECT RAISE(ABORT, 'refused'); END;"
        ));
    }

    /// Runs the SQL on the database of the core, beside the core
    fn with_database(&self, sql: &str) {
        let db = self.root.parent().unwrap().join("data").join("journal.db");
        rusqlite::Connection::open(db)
            .unwrap()
            .execute_batch(sql)
            .unwrap();
    }

    /// The folder and the name of the page
    fn path_of(&self, page_id: &str) -> String {
        let page = &self.page(page_id)["page"];
        format!(
            "{}{}",
            page["dirPath"].as_str().unwrap(),
            page["name"].as_str().unwrap()
        )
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

// 名前を変えたページ自身の項目のリンクも書き換わる。
#[test]
fn renaming_a_page_rewrites_the_links_on_the_page_itself() {
    let notes = Core::new();
    let (page, item) = notes.page_with("self-old", "this is [[self-old]]");

    notes.move_to(&page, Some("self-new"), None);

    assert_eq!(notes.body_of(&item), "this is [[self-new]]");
}

// リンクを書き換えたページは、クライアントに知らされる。
#[test]
fn the_clients_hear_of_the_pages_whose_links_were_rewritten() {
    let notes = Core::new();
    let target = notes.new_doc_page("told-old");
    let (linking, _) = notes.page_with("told-linking", "[[told-old]]");
    let (other, _) = notes.page_with("told-other", "[[told-elsewhere]]");

    let told = notes.times_told(&[&linking, &other], || {
        notes.move_to(&target, Some("told-new"), None);
    });

    assert_eq!(told, vec![1, 0]);
}

// indexページを別のフォルダーへ動かすと、下のページへのリンクも書き換わる。
#[test]
fn moving_an_index_page_rewrites_the_links_to_the_pages_under_it() {
    let notes = Core::new();
    notes.doc_in("tree/", "leaf");
    let index = notes.doc_in("tree/", "index");
    let (_, item) = notes.page_with(
        "tree-linking",
        "[[tree]] [[tree/index]] [[tree/leaf]] [[tree/]]",
    );

    notes.move_to(&index, None, Some("forest/tree/"));

    assert_eq!(
        notes.body_of(&item),
        "[[forest/tree]] [[forest/tree/index]] [[forest/tree/leaf]] [[forest/tree/]]"
    );
}

// 書き出したファイルは、新しいパスへの相対リンクを持つ。
#[test]
fn the_written_file_links_to_the_file_of_the_new_path() {
    let notes = Core::new();
    let target = notes.doc_in("a/", "file-old");
    let linking = notes.doc_in("notes/", "q");
    notes.fill(&linking, &["see [[a/file-old]]"]);

    notes.move_to(&target, Some("file-new"), Some("b/"));
    notes.core.export.process_whole_queue();

    let file = std::fs::read_to_string(notes.root.join("docs/notes/q.md")).unwrap();
    assert!(
        file.contains("see [b/file-new](../b/file-new.md)"),
        "{file}"
    );
}

// ファイルを手で動かして取り込んでも、リンクは書き換わらない。
#[test]
fn a_file_moved_by_hand_rewrites_no_link() {
    let notes = Core::new();
    let target = notes.doc_in("a/", "by-hand");
    let (_, item) = notes.page_with("by-hand-linking", "[[a/by-hand]]");
    notes.core.export.process_whole_queue();
    let docs = notes.root.join("docs");
    std::fs::create_dir_all(docs.join("b")).unwrap();
    std::fs::rename(docs.join("a/by-hand.md"), docs.join("b/moved.md")).unwrap();

    notes.core.reconcile.scan();

    assert_eq!(notes.page(&target)["page"]["name"], "moved");
    assert_eq!(notes.body_of(&item), "[[a/by-hand]]");
}

// トランスクルードした項目は、元の項目の書き換えに従う。
#[test]
fn a_transclusion_follows_the_rewrite_of_its_source() {
    let notes = Core::new();
    let target = notes.new_doc_page("shown-old");
    let (_, source) = notes.page_with("shown-source", "[[shown-old]]");
    let (_, shown) = notes.page_with("shown-host", "");
    notes.transclude(&shown, &source);

    notes.move_to(&target, Some("shown-new"), None);

    assert_eq!(notes.body_of(&source), "[[shown-new]]");
    assert_eq!(notes.body_of(&shown), "[[shown-new]]");
}

// リンクの書き換えが失敗すると、名前の変更もリンクの書き換えも残らない。
#[test]
fn a_rewrite_that_fails_leaves_neither_the_rename_nor_any_rewrite() {
    let notes = Core::new();
    let target = notes.doc_in("a/", "tx-old");
    let (first_page, first) = notes.page_with("tx-first", "[[a/tx-old]]");
    let (_, second) = notes.page_with("tx-second", "[[a/tx-old]]");
    notes.core.export.process_whole_queue();
    notes.refuse_new_bodies_of(&second);

    let renamed = notes.try_move_to(&target, Some("tx-new"), Some("b/"));

    assert!(renamed.is_err(), "{renamed:?}");
    assert_eq!(notes.path_of(&target), "a/tx-old");
    assert_eq!(notes.body_of(&first), "[[a/tx-old]]");
    assert!(!notes.core.export.waits(&first_page.parse().unwrap()));
    assert!(!notes.core.export.waits(&target.parse().unwrap()));
}

// タグページの名前の変更が途中で失敗すると、タグの付け替えも残らない。
#[test]
fn a_tag_rename_that_fails_leaves_no_tag_renamed() {
    let notes = Core::new();
    let old = "tag-tx-old";
    let tagged = notes.new_doc_page("tag-tx-tagged");
    notes.set_tags(&tagged, old);
    let (_, item) = notes.page_with("tag-tx-body", &format!("#{old}"));
    let tag_page = notes.doc_page_named(old).unwrap();
    notes.refuse_new_bodies_of(&item);

    let renamed = notes.try_move_to(&tag_page, Some("tag-tx-new"), None);

    assert!(renamed.is_err(), "{renamed:?}");
    assert_eq!(
        notes.page(&tagged)["page"]["properties"]["tags"],
        serde_json::json!([old])
    );
    assert_eq!(notes.doc_page_named(old), Some(tag_page));
}

// 名前を変えたページの書き出しを待ち行列に積めなければ、名前の変更もリンクの書き換えも残らない。積むのも同じトランザクションの中だからである。
#[test]
fn a_rename_whose_file_cannot_be_queued_is_not_kept() {
    let notes = Core::new();
    let target = notes.doc_in("a/", "queue-old");
    let (_, item) = notes.page_with("queue-linking", "[[a/queue-old]]");
    notes.core.export.process_whole_queue();
    notes.refuse_to_queue(&target);

    let renamed = notes.try_move_to(&target, Some("queue-new"), None);

    assert!(renamed.is_err(), "{renamed:?}");
    assert_eq!(notes.path_of(&target), "a/queue-old");
    assert_eq!(notes.body_of(&item), "[[a/queue-old]]");
}
