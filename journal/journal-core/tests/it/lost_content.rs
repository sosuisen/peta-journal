//! What loses in an import and goes away is kept in a `.conflict` file next to the page
//! (ADR 105, decision 4). A copy of the page of this device is named `conflict-local`; a
//! copy of the file that arrived is named `conflict-remote`.

use std::path::Path;

use hmtid::Hmtid;
use journal_core::clock::RISE_LIMIT_MILLIS;
use journal_core::infrastructure::export::import_service::Outcome;

use crate::common::devices::{a_ahead_millis, two_devices, Device};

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
