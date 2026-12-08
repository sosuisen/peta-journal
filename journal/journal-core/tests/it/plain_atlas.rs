//! The atlas page of a directory is a plain page (ADR 053): the server writes nothing into it
//! by itself, whatever happens to the pages of the directory.

use std::collections::BTreeMap;

use hmtid::Hmtid;
use journal_core::domain::model::ItemPosition;
use journal_core::domain::target_type::TargetType;
use journal_core::infrastructure::persistence::{PageRepository, PropertyRepository};

use crate::common::devices::{time_passes, two_devices, Device, ATLAS};
use crate::common::pages::by_the_client;
use crate::common::Core;

impl Device {
    /// An item at the end of the atlas with the properties given, written as they are
    pub(crate) fn atlas_item(&self, level: i32, body: &str, props: &[(&str, &str)]) -> Hmtid {
        let item = self
            .core
            .item_service
            .create_item(&self.atlas_id(), &ItemPosition::Last, level, body)
            .unwrap();
        let conn = self.core.items.db().conn().unwrap();
        for (key, value) in props {
            PropertyRepository::write_scalar_in(
                &conn,
                TargetType::Item,
                item.id.as_str(),
                key,
                value,
            )
            .unwrap();
        }
        item.id
    }

    /// The scalar properties of the items given, by the id of the item
    pub(crate) fn props_of(&self, items: &[&Hmtid]) -> BTreeMap<String, BTreeMap<String, String>> {
        let ids: Vec<String> = items.iter().map(|id| id.to_string()).collect();
        self.core
            .properties
            .find_scalar_by_targets(TargetType::Item, &ids)
            .unwrap()
    }
}

impl Core {
    /// A directory with its atlas page. Gives the directory and the id of the atlas.
    fn dir_with_atlas(&self, name: &str) -> (String, String) {
        self.new_doc_page(name);
        let dir = format!("{name}/");
        let atlas_id = self.atlas_of(&dir);
        (dir, atlas_id)
    }
}

// ページを作っても、アトラスにカードは足されない。
#[test]
fn a_new_page_gets_no_card_on_the_atlas() {
    let notes = Core::new();
    let (dir, atlas_id) = notes.dir_with_atlas("plain-new");
    let before = notes.outline_of(&atlas_id);

    notes.open_doc_in("b", &dir);

    assert_eq!(notes.outline_of(&atlas_id), before);
}

// ページを消しても、名前を変えても、そのページへのカードの項目は残る。名前を変えたページへのリンクだけが、新しい名前になる（ADR 094）。
#[test]
fn a_card_stays_when_its_page_is_renamed_or_deleted_and_follows_the_new_name() {
    let notes = Core::new();
    let (dir, atlas_id) = notes.dir_with_atlas("plain-keep");
    let a = notes.open_doc_in("a", &dir)["page"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let b = notes.open_doc_in("b", &dir)["page"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    notes.create_item(&atlas_id, "last", 1, &format!("[[{dir}a]]"));
    notes.create_item(&atlas_id, "last", 1, &format!("[[{dir}b]]"));
    let before = notes.outline_of(&atlas_id);
    assert_eq!(before.len(), 3, "{before:?}");

    notes
        .core
        .journal
        .update_page(&a, Some("renamed"), None, false, &by_the_client())
        .unwrap();
    notes
        .core
        .journal
        .delete_page(&b, &by_the_client())
        .unwrap();

    let renamed = format!("1:[[{dir}renamed]]");
    let after = [before[0].clone(), renamed, before[2].clone()];
    assert_eq!(notes.outline_of(&atlas_id), after);
}

// 新しく作ったアトラスのページは、ほかのページと同じく、空の項目を1つ持つ。
#[test]
fn a_new_atlas_page_starts_with_one_empty_item_as_any_page_does() {
    let notes = Core::new();

    let (_dir, atlas_id) = notes.dir_with_atlas("plain-first-item");

    assert_eq!(notes.outline_of(&atlas_id), ["1:"]);
}

// 起動しても、サーバーが以前に書いた形のアトラスは書き換わらない。項目もプロパティも修正日付もそのままで、バックアップも作られない。古い形からの移行（ADR 053）は、なくなったからである。
#[test]
fn the_start_leaves_an_atlas_of_the_form_the_server_wrote_as_it_is() {
    let dir = tempfile::tempdir().unwrap();
    let (a, _b) = two_devices(dir.path());
    a.ensure_defined("atlas_page");
    let items = [
        a.atlas_item(1, "[[d/a]]", &[("atlas_page", "sample")]),
        a.atlas_item(1, "Title", &[("atlas_type", "group")]),
        a.atlas_item(2, "[[x/b]]", &[("atlas_bounds", "30,40,0,40")]),
        a.atlas_item(1, "callout", &[("atlas_type", "callouts")]),
        a.atlas_item(2, "Hello", &[("atlas_type", "callout")]),
    ];
    let ids: Vec<&Hmtid> = items.iter().collect();
    let modified = |device: &Device| {
        let atlas = device.core.pages.find_by_id(&device.atlas_id());
        atlas.unwrap().unwrap().modified_date
    };
    let before = (a.outline(), a.props_of(&ids), modified(&a), a.file(ATLAS));

    time_passes(&[&a]);
    a.core.start_up();

    assert_eq!(
        (a.outline(), a.props_of(&ids), modified(&a), a.file(ATLAS)),
        before
    );
    assert!(a.conflicts().is_empty(), "{:?}", a.conflicts());
}

// ページのidが変わっても、項目のatlas_pageの値は書き換わらない。atlas_pageは、もうシステムのキーではないからである。
#[test]
fn a_new_id_of_a_page_leaves_the_atlas_page_values_of_the_items_as_they_are() {
    let dir = tempfile::tempdir().unwrap();
    let (a, _b) = two_devices(dir.path());
    let page = a.page_in("d/", "a").unwrap();
    a.ensure_defined("atlas_page");
    let card = a.atlas_item(1, "[[d/a]]", &[("atlas_page", page.as_str())]);
    let new_id = Hmtid::parse("2026-11-11-10-00-00-AAAAAAA").unwrap();

    let mut conn = a.core.items.db().conn().unwrap();
    let tx = conn.immediate().unwrap();
    PageRepository::rekey_in(&tx, &page, &new_id).unwrap();
    tx.commit().unwrap();

    assert_eq!(a.page_in("d/", "a"), Some(new_id));
    assert_eq!(
        a.props_of(&[&card])[card.as_str()]["atlas_page"],
        page.as_str()
    );
}

// ほかの端末から届いたindex_atlas.mdが、サーバーが以前に書いた形でも、書かれたとおりに取り込まれる。
#[test]
fn an_atlas_file_of_the_form_the_server_wrote_is_taken_in_as_it_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = two_devices(dir.path());
    a.atlas_item(1, "Title", &[("atlas_type", "group")]);
    a.atlas_item(2, "[[x/b]]", &[("atlas_bounds", "30,40,0,40")]);
    a.atlas_item(1, "callout", &[("atlas_type", "callouts")]);
    a.atlas_item(2, "Hello", &[("atlas_type", "callout")]);

    b.receive(&a, ATLAS);

    assert_eq!(
        b.outline(),
        ["1:", "1:Title", "2:[[x/b]]", "1:callout", "2:Hello"]
    );
    assert_eq!(b.file(ATLAS), a.file(ATLAS));
    assert!(b.conflicts().is_empty(), "{:?}", b.conflicts());
}
