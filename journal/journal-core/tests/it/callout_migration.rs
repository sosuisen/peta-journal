//! The callouts of an atlas made NOTE alerts once, when a device starts the server that
//! knows them as alerts (ADR 097), and what the files of the atlas do to them afterwards. A
//! device that has not started that server yet writes the callouts in the old form: the
//! text as the body, and `atlas_type="callout"`.

use hmtid::Hmtid;
use journal_core::domain::model::Item;
use journal_core::infrastructure::export::import_service::Outcome;

use crate::common::devices::{time_passes, two_devices, Device, ATLAS};

/// The version of the database before the callouts became alerts
const BEFORE: i64 = 7;

const OLD: [(&str, &str); 2] = [("atlas_type", "callout"), ("atlas_bounds", "1,2,3,4")];

impl Device {
    /// Three callouts of the old form on the atlas: of one line, of two lines, and of two
    /// paragraphs, which the database holds with a line of one backslash between them
    fn old_callouts(&self) -> [Hmtid; 3] {
        ["Hello", "one\ntwo", "first\n\\\nsecond"].map(|text| self.atlas_item(1, text, &OLD))
    }

    fn item(&self, id: &Hmtid) -> Item {
        self.core.items.find_by_id(id).unwrap().unwrap()
    }

    /// Whether any of the items has a value of `atlas_type`
    fn has_types(&self, items: &[Hmtid]) -> bool {
        let ids: Vec<&Hmtid> = items.iter().collect();
        self.props_of(&ids)
            .values()
            .any(|props| props.contains_key("atlas_type"))
    }

    fn atlas_modified(&self) -> i64 {
        let atlas = self.core.pages.find_by_id(&self.atlas_id());
        atlas.unwrap().unwrap().modified_date
    }
}

const NEW_OUTLINE: [&str; 4] = [
    "1:",
    "1:>>> [!NOTE]\nHello\n>>>",
    "1:>>> [!NOTE]\none\ntwo\n>>>",
    "1:>>> [!NOTE]\nfirst\n\nsecond\n>>>",
];

const OLD_OUTLINE: [&str; 4] = ["1:", "1:Hello", "1:one\ntwo", "1:first\n\\\nsecond"];

// 古い形の吹き出しを持つ端末が新しいサーバーを起動すると、アトラスのファイルは、包んだ本文で、atlas_typeなしで書かれる。項目の日時は1ミリ秒進み、ページの日時は変わらない。書いたファイルを取り込み直しても、何も変わらない。
#[test]
fn a_device_that_starts_the_new_server_writes_its_callouts_as_alerts_without_the_type() {
    let dir = tempfile::tempdir().unwrap();
    let (a, _b) = two_devices(dir.path());
    let callouts = a.old_callouts();
    let old_file = a.file(ATLAS);
    let old_dates = callouts.each_ref().map(|id| a.item(id).modified_date);
    let page_date = a.atlas_modified();
    assert!(old_file.contains("atlas_type=\"callout\""), "{old_file}");

    time_passes(&[&a]);
    let a = a.started_again_from_version(BEFORE);

    assert_eq!(a.outline(), NEW_OUTLINE);
    assert!(!a.has_types(&callouts));
    assert_eq!(
        callouts.each_ref().map(|id| a.item(id).modified_date),
        old_dates.map(|date| date + 1)
    );
    assert_eq!(a.atlas_modified(), page_date);
    // The file waits to be written
    assert_eq!(a.on_disk(ATLAS), old_file);
    let new_file = a.file(ATLAS);
    assert!(!new_file.contains("atlas_type"), "{new_file}");
    assert!(
        new_file.contains(">>> [!NOTE]\nfirst\n\nsecond\n>>>\n"),
        "{new_file}"
    );
    assert_eq!(new_file.matches(">>> [!NOTE]").count(), 3, "{new_file}");
    let front_matter = |file: &str| file.split("\n---\n").next().unwrap().to_string();
    assert_eq!(front_matter(&new_file), front_matter(&old_file));

    assert_eq!(a.sync(ATLAS), Outcome::Unchanged);
    assert_eq!(a.outline(), NEW_OUTLINE);
    assert!(a.conflicts().is_empty(), "{:?}", a.conflicts());
}

// 同じ吹き出しを持つ2つの端末が、別々に新しいサーバーを起動すると、同じファイルを書く。あとで片方のファイルがもう片方に届いても、吹き出しの項目は変わらない。
#[test]
fn the_file_of_a_device_that_started_the_new_server_later_changes_no_callout_here() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = two_devices(dir.path());
    let callouts = a.old_callouts();
    b.receive(&a, ATLAS);
    assert_eq!(b.outline(), OLD_OUTLINE);

    time_passes(&[&a]);
    let a = a.started_again_from_version(BEFORE);
    time_passes(&[&a, &b]);
    let b = b.started_again_from_version(BEFORE);

    assert_eq!(b.file(ATLAS), a.file(ATLAS));
    assert_eq!(b.receive(&a, ATLAS), Outcome::Unchanged);
    // A file that says more: the card of A is new, and the callouts are as they are on B
    let items_on_b = callouts.each_ref().map(|id| b.item(id));
    time_passes(&[&a, &b]);
    a.atlas_item(1, "A card", &[]);
    assert_eq!(b.receive(&a, ATLAS), Outcome::Imported);
    assert_eq!(callouts.each_ref().map(|id| b.item(id)), items_on_b);
    assert!(!b.has_types(&callouts));
    assert_eq!(b.outline()[..4], NEW_OUTLINE);
    assert_eq!(b.file(ATLAS), a.file(ATLAS));
    assert!(b.conflicts().is_empty(), "{:?}", b.conflicts());
}

// まだ新しいサーバーを起動していない端末のファイルは、吹き出しを古い形と古い日時で持つ。それを取り込んでも、古い本文もatlas_typeも戻らない。その端末は、こちらのファイルを取り込んで、新しい形になる。
#[test]
fn a_file_of_a_device_before_the_new_server_does_not_bring_the_old_callouts_back() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = two_devices(dir.path());
    let callouts = a.old_callouts();
    b.receive(&a, ATLAS);
    time_passes(&[&a]);
    let a = a.started_again_from_version(BEFORE);
    a.export();

    // B changes another item, so its file is newer and its callouts are as old as before
    b.acts_after(&a);
    b.atlas_item(1, "A card of B", &[]);
    // A takes the file in later, or only the date of the page in the front matter differs
    a.acts_after(&b);
    assert_eq!(a.receive(&b, ATLAS), Outcome::Imported);

    assert_eq!(a.outline()[..4], NEW_OUTLINE);
    assert_eq!(a.outline()[4], "1:A card of B");
    assert!(!a.has_types(&callouts));
    assert!(a.conflicts().is_empty(), "{:?}", a.conflicts());

    assert_eq!(b.receive(&a, ATLAS), Outcome::Imported);
    assert_eq!(b.outline()[..4], NEW_OUTLINE);
    assert!(!b.has_types(&callouts));
    assert_eq!(b.file(ATLAS), a.file(ATLAS));
}

// 置き換える前に書いたファイルそのものが、あとでフォルダに戻っても、古い本文もatlas_typeも戻らない。前回の同期より新しくないファイルは、手で書き換えたものとして扱われるので、控えのファイルが残る。
#[test]
fn the_file_written_before_the_new_server_does_not_bring_the_old_callouts_back() {
    let dir = tempfile::tempdir().unwrap();
    let (a, _b) = two_devices(dir.path());
    let callouts = a.old_callouts();
    let old_file = a.file(ATLAS);
    time_passes(&[&a]);
    let a = a.started_again_from_version(BEFORE);
    a.export();

    std::fs::write(a.root.join(ATLAS), &old_file).unwrap();
    assert_eq!(a.sync(ATLAS), Outcome::Conflict);

    assert_eq!(a.outline(), NEW_OUTLINE);
    assert!(!a.has_types(&callouts));
    assert_eq!(a.conflicts().len(), 1, "{:?}", a.conflicts());
    assert_eq!(a.file(ATLAS).matches(">>> [!NOTE]").count(), 3);
}

// まだ新しいサーバーを起動していない端末が、あとで吹き出しを書き換えると、そのファイルの項目は新しい日時を持つ。取り込むと、その吹き出しは古い形で戻る（ADR 097が受け入れた結果である）。
#[test]
fn an_old_callout_changed_later_on_a_device_before_the_new_server_comes_back_as_written() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = two_devices(dir.path());
    let callouts = a.old_callouts();
    b.receive(&a, ATLAS);
    time_passes(&[&a]);
    let a = a.started_again_from_version(BEFORE);
    a.export();

    b.acts_after(&a);
    b.core
        .item_service
        .update_item(&callouts[0], Some("Hello again"), None, None)
        .unwrap();
    assert_eq!(a.receive(&b, ATLAS), Outcome::Imported);

    assert_eq!(a.outline()[1], "1:Hello again");
    assert_eq!(a.outline()[2..], NEW_OUTLINE[2..]);
    assert!(a.has_types(&callouts[..1]));
    assert!(!a.has_types(&callouts[1..]));
}
