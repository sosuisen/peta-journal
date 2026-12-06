//! What loses in an import and goes away is kept in a `.conflict` file next to the page
//! (ADR 105, decision 4). A copy of the page of this device is named `conflict-local`; a
//! copy of the file that arrived is named `conflict-remote`.

use std::path::Path;

use hmtid::Hmtid;
use journal_core::clock::{Clock, RISE_LIMIT_MILLIS};
use journal_core::domain::model::ItemPosition;
use journal_core::infrastructure::export::import_service::Outcome;
use journal_core::infrastructure::export::path_mapper::conflict_time;

use crate::common::devices::{a_ahead_millis, time_passes, two_devices, two_devices_made, Device};

const PAGE: &str = "docs/d/a.md";

impl Device {
    /// The copies of the page of this device, kept when the database lost to a file
    fn local_copies(&self) -> Vec<String> {
        self.copies_named(".conflict-local-")
    }

    /// The copies of files that arrived and lost to the database
    fn remote_copies(&self) -> Vec<String> {
        self.copies_named(".conflict-remote-")
    }

    fn copies_named(&self, marker: &str) -> Vec<String> {
        let mut copies = self.conflicts();
        copies.retain(|path| path.contains(marker));
        copies
    }
}

fn text_of(path: &str) -> String {
    std::fs::read_to_string(path).unwrap()
}

/// Two devices that both hold the items x and y of the page a
fn two_devices_with_items(dir: &Path) -> (Device, Device, Hmtid, Hmtid, Hmtid) {
    let (a, b) = two_devices(dir);
    let page = a.page_in("d/", "a").unwrap();
    let x = a.add(&page, "x");
    let y = a.add(&page, "y");
    b.receive(&a, PAGE);
    (a, b, page, x, y)
}

// この端末で編集してまだ書き出していない項目が、届いたファイルの後の編集に負けると、取り込む前のページがconflict-localに残る。
#[test]
fn an_edit_not_written_yet_that_loses_to_a_file_is_kept_as_a_local_copy() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b, page, x, _) = two_devices_with_items(dir.path());
    a.write(&x, "x from A");
    b.acts_after(&a);
    b.write(&x, "x from B");
    a.deliver(&b, PAGE);

    assert_eq!(a.sync(PAGE), Outcome::Conflict);

    assert_eq!(a.bodies(&page), ["x from B", "y"]);
    let copies = a.local_copies();
    assert_eq!(copies.len(), 1, "{:?}", a.conflicts());
    assert!(copies[0].contains("a.conflict-local-"), "{copies:?}");
    assert!(text_of(&copies[0]).contains("x from A"));
    assert!(a.remote_copies().is_empty());
}

// conflict-localは、取り込む前のページを書き出しと同じ形で持つ。負けなかった項目も、ページのidも入る。
#[test]
fn the_local_copy_is_the_page_as_it_was_written_out_before_the_import() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b, page, x, _) = two_devices_with_items(dir.path());
    a.write(&x, "x from A");
    b.acts_after(&a);
    b.write(&x, "x from B");
    a.deliver(&b, PAGE);
    let before = a.core.page_service.get_page(&page).unwrap().unwrap();
    let items = a.core.page_service.get_page_items(&page).unwrap();
    let as_written = a
        .core
        .export
        .serialize_to_outline_markdown(&before, &items)
        .unwrap();

    a.sync(PAGE);

    assert_eq!(text_of(&a.local_copies()[0]), as_written);
}

// 相手の編集を取り込むだけで、この端末で何も失わないときは、どの控えもできない。
#[test]
fn a_file_that_replaces_what_this_device_did_not_change_leaves_no_copy() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b, page, x, y) = two_devices_with_items(dir.path());
    b.acts_after(&a);
    b.write(&x, "x from B");

    assert_eq!(a.receive(&b, PAGE), Outcome::Imported);
    // Also when this device changed another item meanwhile
    a.write(&y, "y from A");
    b.acts_after(&a);
    b.write(&x, "x again from B");
    assert_eq!(a.receive(&b, PAGE), Outcome::Imported);

    assert_eq!(a.bodies(&page), ["x again from B", "y from A"]);
    assert!(a.conflicts().is_empty(), "{:?}", a.conflicts());
}

// 2台が同じ項目を同じ中身にしたときは、失うものがないので、控えはできない。
#[test]
fn the_same_edit_on_both_devices_leaves_no_copy() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b, page, x, _) = two_devices_with_items(dir.path());
    a.write(&x, "the same");
    b.acts_after(&a);
    b.write(&x, "the same");

    assert_eq!(a.receive(&b, PAGE), Outcome::Imported);

    assert_eq!(a.bodies(&page), ["the same", "y"]);
    assert!(a.conflicts().is_empty(), "{:?}", a.conflicts());
}

// 一度書き出した編集が負けるときは、conflict-localはできない。そのファイルを取り込む相手の側に、conflict-remoteができる。
#[test]
fn an_edit_already_written_out_that_loses_leaves_no_local_copy() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b, page, x, _) = two_devices_with_items(dir.path());
    a.write(&x, "x from A");
    a.export();
    b.acts_after(&a);
    b.write(&x, "x from B");

    a.receive(&b, PAGE);

    assert_eq!(a.bodies(&page), ["x from B", "y"]);
    assert!(a.local_copies().is_empty(), "{:?}", a.conflicts());
}

// 1回の取り込みで、ある項目はこの端末が勝ち、別の項目は届いたファイルが勝つと、両方の控えができる。
#[test]
fn one_import_that_loses_on_both_sides_keeps_a_copy_of_each() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b, page, x, y) = two_devices_with_items(dir.path());
    a.write(&y, "y from A");
    b.acts_after(&a);
    b.write(&x, "x from B");
    b.write(&y, "y from B");
    a.acts_after(&b);
    a.write(&x, "x from A");
    a.deliver(&b, PAGE);

    assert_eq!(a.sync(PAGE), Outcome::Conflict);

    assert_eq!(a.bodies(&page), ["x from A", "y from B"]);
    let (local, remote) = (a.local_copies(), a.remote_copies());
    assert_eq!((local.len(), remote.len()), (1, 1), "{:?}", a.conflicts());
    assert!(text_of(&local[0]).contains("y from A"));
    assert!(text_of(&remote[0]).contains("x from B"));
}

// Dropboxのconflicted copyの後の編集に、書き出していない編集が負けるときも、conflict-localに残る。
#[test]
fn an_edit_not_written_yet_that_loses_to_a_conflicted_copy_is_kept_as_a_local_copy() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b, page, x, _) = two_devices_with_items(dir.path());
    a.write(&x, "x from A");
    b.acts_after(&a);
    b.write(&x, "x from B");
    let copy = "docs/d/a (PC's conflicted copy 2026-12-04).md";
    std::fs::write(a.root.join(copy), b.file(PAGE)).unwrap();

    assert_eq!(a.sync(copy), Outcome::Conflict);

    assert_eq!(a.bodies(&page), ["x from B", "y"]);
    let copies = a.local_copies();
    assert_eq!(copies.len(), 1, "{:?}", a.conflicts());
    assert!(copies[0].contains("a.conflict-local-"), "{copies:?}");
    assert!(text_of(&copies[0]).contains("x from A"));
}

// 上限を超えて進んだ時計の端末から取り込んだ項目は、この端末が付けた日付ではないので、次に置き換わっても控えはできない。
#[test]
fn an_item_dated_past_the_limit_by_the_other_device_leaves_no_copy_when_replaced() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b, page, x, _) = two_devices_with_items(dir.path());
    b.clock
        .advance(RISE_LIMIT_MILLIS + 60_000 + a_ahead_millis().max(0));
    b.write(&x, "x from B");
    assert_eq!(a.receive(&b, PAGE), Outcome::Imported);

    b.write(&x, "x again from B");
    assert_eq!(a.receive(&b, PAGE), Outcome::Imported);

    assert_eq!(a.bodies(&page), ["x again from B", "y"]);
    assert!(a.conflicts().is_empty(), "{:?}", a.conflicts());
}

/// The file without the dates of its items, as a server wrote it before the items had dates
fn without_item_dates(file: &str) -> String {
    let dates = regex::Regex::new(r#" modified="[^"]*""#).unwrap();
    dates.replace_all(file, "").into_owned()
}

// この端末で消した項目を、相手が知らずに編集していた。届いたファイルの編集は断るが、そのファイルはconflict-remoteに残る。
#[test]
fn an_edit_of_an_item_deleted_here_is_refused_and_kept_as_a_remote_copy() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b, page, _, y) = two_devices_with_items(dir.path());
    b.write(&y, "y from B");
    a.acts_after(&b);
    a.delete(&y);
    a.deliver(&b, PAGE);

    assert_eq!(a.sync(PAGE), Outcome::Conflict);

    assert_eq!(a.bodies(&page), ["x"]);
    let copies = a.remote_copies();
    assert_eq!(copies.len(), 1, "{:?}", a.conflicts());
    assert!(copies[0].contains("a.conflict-remote-"), "{copies:?}");
    assert!(text_of(&copies[0]).contains("y from B"));
    assert!(a.local_copies().is_empty());
    // The copy does not bring the item back: it goes on the other device too
    b.receive(&a, PAGE);
    assert_eq!(b.bodies(&page), ["x"]);
}

// 消した項目を、消す前のまま持つファイルが届いても、失うものがないので、控えはできない。
#[test]
fn a_file_that_holds_a_deleted_item_as_it_was_leaves_no_copy() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b, page, x, y) = two_devices_with_items(dir.path());
    a.delete(&y);

    a.receive(&b, PAGE);
    // Also when the other device changed another item meanwhile
    b.acts_after(&a);
    b.write(&x, "x from B");
    assert_eq!(a.receive(&b, PAGE), Outcome::Imported);

    assert_eq!(a.bodies(&page), ["x from B"]);
    assert!(a.conflicts().is_empty(), "{:?}", a.conflicts());
}

// 相手の編集を取り込んでから消した項目は、その編集を持つファイルがまた届いても、控えにならない。
#[test]
fn an_edit_taken_in_before_the_deletion_leaves_no_copy_when_its_file_comes_again() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b, page, x, y) = two_devices_with_items(dir.path());
    b.write(&y, "y from B");
    a.receive(&b, PAGE);
    a.acts_after(&b);
    a.delete(&y);
    b.write(&x, "x from B");

    assert_eq!(a.receive(&b, PAGE), Outcome::Imported);

    assert_eq!(a.bodies(&page), ["x from B"]);
    assert!(a.conflicts().is_empty(), "{:?}", a.conflicts());
}

// 消したときの項目の日付を記録していない削除（古い版のサーバーでした削除）は、編集と見分けられないので、今までどおり控えを作らない。
#[test]
fn a_deletion_recorded_without_the_date_of_the_item_leaves_no_copy() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b, page, _, y) = two_devices_with_items(dir.path());
    b.write(&y, "y from B");
    a.acts_after(&b);
    a.delete(&y);
    let conn = a.core.db.conn().unwrap();
    conn.execute("UPDATE deleted_items SET item_modified_date = NULL", [])
        .unwrap();
    drop(conn);

    assert_eq!(a.receive(&b, PAGE), Outcome::Imported);

    assert_eq!(a.bodies(&page), ["x"]);
    assert!(a.conflicts().is_empty(), "{:?}", a.conflicts());
}

// 項目に日付のないファイル（古い版のサーバーが書いたファイル）の項目は、編集と見分けられないので、控えを作らない。
#[test]
fn a_deleted_item_without_a_date_in_the_file_leaves_no_copy() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b, page, _, y) = two_devices_with_items(dir.path());
    b.write(&y, "y from B");
    let file_of_b = without_item_dates(&b.file(PAGE));
    a.acts_after(&b);
    a.delete(&y);
    std::fs::write(a.root.join(PAGE), file_of_b).unwrap();

    assert_eq!(a.sync(PAGE), Outcome::Imported);

    assert_eq!(a.bodies(&page), ["x"]);
    assert!(a.conflicts().is_empty(), "{:?}", a.conflicts());
}

// Dropboxのconflicted copyが、この端末で消した項目の編集を持つときも、そのコピーはconflict-remoteに残る。
#[test]
fn an_edit_of_a_deleted_item_in_a_conflicted_copy_is_kept_as_a_remote_copy() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b, page, _, y) = two_devices_with_items(dir.path());
    b.write(&y, "y from B");
    a.acts_after(&b);
    a.delete(&y);
    a.export();
    let copy = "docs/d/a (PC's conflicted copy 2026-12-04).md";
    std::fs::write(a.root.join(copy), b.file(PAGE)).unwrap();

    assert_eq!(a.sync(copy), Outcome::Conflict);

    assert_eq!(a.bodies(&page), ["x"]);
    let copies = a.remote_copies();
    assert_eq!(copies.len(), 1, "{:?}", a.conflicts());
    assert!(text_of(&copies[0]).contains("y from B"));
}

// 1回の取り込みで、この端末の後の編集に負ける項目と、この端末の削除に断られる編集があっても、届いたファイルの控えは1つである。
#[test]
fn one_import_with_an_edit_that_loses_and_an_edit_that_is_refused_keeps_one_remote_copy() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b, page, x, y) = two_devices_with_items(dir.path());
    b.write(&x, "x from B");
    b.write(&y, "y from B");
    a.acts_after(&b);
    a.write(&x, "x from A");
    a.delete(&y);
    a.export();
    a.deliver(&b, PAGE);

    assert_eq!(a.sync(PAGE), Outcome::Conflict);

    assert_eq!(a.bodies(&page), ["x from A"]);
    let copies = a.conflicts();
    assert_eq!(copies.len(), 1, "{copies:?}");
    let copy = text_of(&copies[0]);
    assert!(copy.contains("x from B") && copy.contains("y from B"));
}

// 消したあとの相手の編集は、今までどおり項目を戻す。失うものがないので、控えはできない。
#[test]
fn an_edit_after_the_deletion_brings_the_item_back_and_leaves_no_copy() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b, page, _, y) = two_devices_with_items(dir.path());
    a.delete(&y);
    b.acts_after(&a);
    b.write(&y, "y from B");

    assert_eq!(a.receive(&b, PAGE), Outcome::Imported);

    assert_eq!(a.bodies(&page), ["x", "y from B"]);
    assert!(a.conflicts().is_empty(), "{:?}", a.conflicts());
}

/// Two devices as `two_devices_with_items` makes them. The clock of A stands still, a
/// minute ahead of the clock of B: what A changes is the later, and what it writes within
/// the test is written within one second
fn two_devices_with_a_standing_still(dir: &Path) -> (Device, Device, Hmtid, Hmtid, Hmtid) {
    let (a, b) = two_devices_made(dir, Device::with_stopped_clock, Device::new);
    let page = a.page_in("d/", "a").unwrap();
    let x = a.add(&page, "x");
    let y = a.add(&page, "y");
    b.receive(&a, PAGE);
    a.clock.advance(60_000 + a_ahead_millis().abs());
    (a, b, page, x, y)
}

fn name_of(path: &str) -> String {
    let name = Path::new(path).file_name().unwrap();
    name.to_string_lossy().into_owned()
}

// 控えの名前の日時は、システムの時計ではなく、端末に渡した時計の時刻である。
#[test]
fn the_name_of_a_copy_carries_the_time_of_the_clock_of_the_device() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b, _, x, y) = two_devices_with_a_standing_still(dir.path());
    let a_year = 365 * 86_400_000;
    a.clock.advance(a_year);
    b.clock.advance(a_year);
    a.write(&y, "y from A");
    b.acts_after(&a);
    b.write(&x, "x from B");
    b.write(&y, "y from B");
    a.clock.advance(60_000);
    a.write(&x, "x from A");
    let time = conflict_time(a.clock.now_millis());

    assert_eq!(a.receive(&b, PAGE), Outcome::Conflict);

    let names: Vec<String> = a.conflicts().iter().map(|path| name_of(path)).collect();
    assert_eq!(
        names.iter().collect::<std::collections::BTreeSet<_>>(),
        [
            format!("a.conflict-local-{time}.md"),
            format!("a.conflict-remote-{time}.md")
        ]
        .iter()
        .collect()
    );
}

// 同じ秒に2つのファイルが負けると、控えは2つとも残る。後の控えの名前には番号が付く。
#[test]
fn two_files_that_lose_in_the_same_second_are_both_kept() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b, page, x, _) = two_devices_with_a_standing_still(dir.path());
    a.write(&x, "x from A");
    a.export();
    let time = conflict_time(a.clock.now_millis());
    b.write(&x, "x from B");
    assert_eq!(a.receive(&b, PAGE), Outcome::Conflict);

    time_passes(&[&b]);
    b.write(&x, "x again from B");
    assert_eq!(a.receive(&b, PAGE), Outcome::Conflict);

    assert_eq!(a.bodies(&page), ["x from A", "y"]);
    let mut copies = a.remote_copies();
    copies.sort();
    let names: Vec<String> = copies.iter().map(|path| name_of(path)).collect();
    assert_eq!(
        names,
        [
            format!("a.conflict-remote-{time}-2.md"),
            format!("a.conflict-remote-{time}.md")
        ]
    );
    assert!(text_of(&copies[0]).contains("x again from B"));
    assert!(text_of(&copies[1]).contains("x from B"));
}

// まだ取り込んでいないファイルを書き出しが上書きするときの控えも、端末に渡した時計の時刻を名前に持つ。
#[test]
fn the_copy_of_a_file_written_over_carries_the_time_of_the_clock_of_the_device() {
    let dir = tempfile::tempdir().unwrap();
    let a = Device::not_waiting(dir.path());
    let page = a.doc("a");
    let x = a.add(&page, "x");
    a.export();
    a.clock.advance(365 * 86_400_000);
    std::fs::write(a.root.join(PAGE), "not taken in").unwrap();
    a.write(&x, "x from A");
    let time_before = conflict_time(a.clock.now_millis());

    a.export();

    let time_after = conflict_time(a.clock.now_millis());
    let copies = a.remote_copies();
    assert_eq!(copies.len(), 1, "{:?}", a.conflicts());
    let name = name_of(&copies[0]);
    let named = |time: &str| name == format!("a.conflict-remote-{time}.md");
    assert!(named(&time_before) || named(&time_after), "{name}");
    assert_eq!(text_of(&copies[0]), "not taken in");
    assert!(a.on_disk(PAGE).contains("x from A"));
}

/// A directory at the path, so that no file can be written there
fn in_the_way(path: &Path) {
    std::fs::create_dir_all(path).unwrap();
}

// conflict-localを書けないときは、取り込まない。DBの項目はそのままで、取り込みはエラーになる。書けるようになった次の取り込みで、控えを書いて取り込む。
#[test]
fn a_file_is_not_taken_in_while_the_local_copy_cannot_be_written() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b, page, x, _) = two_devices_with_a_standing_still(dir.path());
    a.write(&x, "x from A");
    b.acts_after(&a);
    b.write(&x, "x from B");
    a.deliver(&b, PAGE);
    let time = conflict_time(a.clock.now_millis());
    let copy = a.root.join(format!("docs/d/a.conflict-local-{time}.md"));
    in_the_way(&copy);

    assert_eq!(a.sync(PAGE), Outcome::Error);

    assert_eq!(a.bodies(&page), ["x from A", "y"]);
    assert!(copy.is_dir());

    std::fs::remove_dir(&copy).unwrap();
    a.scan();

    assert_eq!(a.bodies(&page), ["x from B", "y"]);
    let copies = a.local_copies();
    assert_eq!(copies.len(), 1, "{:?}", a.conflicts());
    assert!(text_of(&copies[0]).contains("x from A"));
}

// conflict-remoteを書けないときも、取り込まない。書けるようになった次の取り込みで、控えを書く。
#[test]
fn a_file_is_not_taken_in_while_the_remote_copy_cannot_be_written() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b, page, x, y) = two_devices_with_a_standing_still(dir.path());
    b.write(&x, "x from B");
    b.write(&y, "y from B");
    a.write(&x, "x from A");
    a.export();
    a.deliver(&b, PAGE);
    let time = conflict_time(a.clock.now_millis());
    let copy = a.root.join(format!("docs/d/a.conflict-remote-{time}.md"));
    in_the_way(&copy);

    assert_eq!(a.sync(PAGE), Outcome::Error);

    // Not even the edit of y, which loses nothing, came in
    assert_eq!(a.bodies(&page), ["x from A", "y"]);

    std::fs::remove_dir(&copy).unwrap();
    a.scan();

    assert_eq!(a.bodies(&page), ["x from A", "y from B"]);
    let copies = a.remote_copies();
    assert_eq!(copies.len(), 1, "{:?}", a.conflicts());
    assert!(text_of(&copies[0]).contains("x from B"));
}

// 本文は同じで、項目のプロパティだけを変えてまだ書き出していない編集が負けるときも、conflict-localに残る。
#[test]
fn an_edit_of_the_properties_of_an_item_alone_that_loses_is_kept_as_a_local_copy() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b, page, x, _) = two_devices_with_items(dir.path());
    a.core
        .properties
        .insert_definition("effort_n", "number", false)
        .unwrap();
    a.core
        .item_service
        .set_property(&x, "effort_n", "number", "3")
        .unwrap();
    b.acts_after(&a);
    b.write(&x, "x from B");
    a.deliver(&b, PAGE);

    assert_eq!(a.sync(PAGE), Outcome::Conflict);

    assert_eq!(a.bodies(&page), ["x from B", "y"]);
    let copies = a.local_copies();
    assert_eq!(copies.len(), 1, "{:?}", a.conflicts());
    assert!(text_of(&copies[0]).contains("effort_n=\"3\""));
    assert!(!a.file(PAGE).contains("effort_n"));
}

// 並べ替えだけをしてまだ書き出していない項目が、相手の後の本文の編集に負けるときも、取り込む前の並びがconflict-localに残る。
#[test]
fn an_item_moved_within_its_page_that_loses_to_a_later_edit_is_kept_as_a_local_copy() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b, page, x, _) = two_devices_with_items(dir.path());
    a.core
        .item_service
        .move_items(
            std::slice::from_ref(&x),
            &page,
            &journal_core::domain::model::ItemPosition::Last,
            None,
        )
        .unwrap();
    assert_eq!(a.bodies(&page), ["y", "x"]);
    b.acts_after(&a);
    b.write(&x, "x from B");
    a.deliver(&b, PAGE);

    assert_eq!(a.sync(PAGE), Outcome::Conflict);

    assert_eq!(a.bodies(&page), ["x from B", "y"]);
    let copies = a.local_copies();
    assert_eq!(copies.len(), 1, "{:?}", a.conflicts());
    let copy = text_of(&copies[0]);
    assert!(
        copy.find("\ny\n").unwrap() < copy.find("\nx\n").unwrap(),
        "{copy}"
    );
}

/// A device whose clock is an hour ahead of the system: the times the file system gives
/// its files are earlier than all its dates, so they decide nothing
fn an_hour_ahead(dir: &Path) -> Device {
    Device::with_clock_ahead_by(dir, 3_600_000)
}

/// B sends its file of the page after A sent its own: the cloud keeps the file of A, and B
/// gets it with its own file as a conflicted copy, under the name given
fn loses_in_the_cloud(b: &Device, a: &Device, copy: &str) {
    std::fs::write(b.root.join(copy), b.file(PAGE)).unwrap();
    b.deliver(a, PAGE);
}

/// Every text the two devices hold, on their pages and in their `.conflict` files
fn every_text(devices: [&Device; 2], page: &Hmtid) -> String {
    let mut texts = String::new();
    for device in devices {
        texts += &device.bodies(page).join("\n");
        for copy in device.conflicts() {
            texts += &text_of(&copy);
        }
    }
    texts
}

// 書き出した編集がクラウドで負けて競合コピーになり、そのあと相手が同じ項目を後から動かしても、編集の文は控えに残る。コピーはページのファイルの後に取り込む（#1769）。
#[test]
fn a_written_edit_that_lost_in_the_cloud_is_kept_when_a_later_move_of_the_other_device_wins() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = two_devices_made(dir.path(), an_hour_ahead, an_hour_ahead);
    let page = a.page_in("d/", "a").unwrap();
    let x = a.add(&page, "x");
    let y = a.add(&page, "y");
    b.receive(&a, PAGE);
    // The steps of seed 584 of the simulation, with the copies taken in after the file of
    // the page, whatever order the folder lists them in
    a.write(&x, "x from A");
    a.export();
    b.acts_after(&a);
    b.write(&y, "y from B");
    let first_copy = "docs/d/a (B's conflicted copy 2026-12-06).md";
    loses_in_the_cloud(&b, &a, first_copy);
    a.acts_after(&b);
    a.core
        .item_service
        .move_items(std::slice::from_ref(&y), &page, &ItemPosition::First, None)
        .unwrap();
    b.acts_after(&a);
    b.sync(PAGE);
    b.sync(first_copy);
    // B writes the page with both edits, and loses in the cloud again: A sent the move first
    a.export();
    let second_copy = "docs/d/a (B's conflicted copy 2026-12-07).md";
    loses_in_the_cloud(&b, &a, second_copy);
    b.sync(PAGE);
    b.sync(second_copy);
    a.receive(&b, PAGE);

    assert!(
        every_text([&a, &b], &page).contains("y from B"),
        "the text is lost: {:?}",
        [a.conflicts(), b.conflicts()]
    );
}
