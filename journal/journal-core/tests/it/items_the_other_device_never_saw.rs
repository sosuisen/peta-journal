//! An item added on one device stays on both, whatever the order of the files (#1721). The
//! walk is the one that the simulation of #1662 found to lose the item:
//! `d0 add a 2; d1 body y; d1 write; d0 write; d0 scan; d1 body x; d1 write;
//! d0 down docs/d/a.md; d0 scan`, made with the two-device helpers and a cloud folder
//! played by hand. The clocks are the clock of the system (no skew, no jump), the times of
//! the files are those the file system gives, and a file that the cloud brings keeps the
//! time its writer gave it, as Dropbox does (or gets the time it came, with `KEEP_MTIME`
//! off).
//!
//! The variants ask what else a real device and a real cloud may do between the steps:
//!
//! - `AsReported`: nothing more.
//! - `AExportsBeforeSecond`: A writes the page that the copy changed (its export runs every
//!   5 s) before the second file of B comes. The cloud then has two versions of the page
//!   that A did not get: A's file loses again and becomes a second conflicted copy.
//! - `BTakesCopyFirst`: B takes in the conflicted copy of A before it makes its second
//!   change, as the cloud brings the copy to B too.

use std::path::Path;
use std::time::Duration;

use journal_core::domain::model::ItemPosition;

use crate::common::devices::{two_devices, Device};

const PAGE: &str = "docs/d/a.md";
const COPY1: &str = "docs/d/a (A's conflicted copy 2026-12-05).md";
/// A second copy of the same day: what name Dropbox gives it is not known here, so it gets a
/// day of its own, as the simulation does (a ` (1)` inside the brackets is not taken for a
/// copy by `path_mapper::conflicted_copy_of`)
const COPY2: &str = "docs/d/a (A's conflicted copy 2026-12-06).md";
const COPY_OF_B: &str = "docs/d/a (B's conflicted copy 2026-12-05).md";

#[derive(Clone, Copy, Debug, PartialEq)]
enum Variant {
    AsReported,
    AExportsBeforeSecond,
    BTakesCopyFirst,
    /// As reported, but the first change of B adds an item in place of editing y: the copy
    /// of A then holds nothing older than the database
    BAddsFirst,
}

fn pause() {
    std::thread::sleep(Duration::from_millis(30));
}

/// The cloud brings the file of one device into the folder of the other
fn bring(from: &Path, to: &Path, from_rel: &str, to_rel: &str, keep_mtime: bool) {
    let src = from.join(from_rel);
    let dst = to.join(to_rel);
    std::fs::create_dir_all(dst.parent().unwrap()).unwrap();
    std::fs::copy(&src, &dst).unwrap();
    if keep_mtime {
        let mtime = std::fs::metadata(&src).unwrap().modified().unwrap();
        let f = std::fs::File::options().write(true).open(&dst).unwrap();
        f.set_modified(mtime).unwrap();
    }
}

/// The upload of A lost: its file becomes the conflicted copy (a rename keeps the time) and
/// the file of B takes its place
fn a_loses(a: &Device, b: &Device, copy: &str, keep_mtime: bool) {
    std::fs::rename(a.root.join(PAGE), a.root.join(copy)).unwrap();
    bring(&b.root, &a.root, PAGE, PAGE, keep_mtime);
}

fn has(d: &Device, body: &str) -> bool {
    let page = d.page_in("d/", "a").unwrap();
    let items = d.core.page_service.get_page_items(&page).unwrap();
    items.iter().any(|i| i.body == body)
}

/// Returns whether the added item is on A and on B at the end
fn run(variant: Variant, keep_mtime: bool) -> (bool, bool) {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = two_devices(dir.path());
    let page = a.page_in("d/", "a").unwrap();
    let items = &a.core.item_service;
    let x = items
        .create_item(&page, &ItemPosition::Last, 1, "x")
        .unwrap()
        .id;
    let y = items
        .create_item(&page, &ItemPosition::Last, 1, "y")
        .unwrap()
        .id;
    b.receive(&a, PAGE);
    pause();

    // 1. d0 add a 2
    let added = "added-on-A";
    a.core
        .item_service
        .create_item(&page, &ItemPosition::Last, 1, added)
        .unwrap();
    pause();
    // 2. d1 body y; d1 write (B sends first)
    if variant == Variant::BAddsFirst {
        b.core
            .item_service
            .create_item(&page, &ItemPosition::Last, 1, "added-on-B")
            .unwrap();
    } else {
        b.core
            .item_service
            .update_item(&y, Some("y-B1"), None, None)
            .unwrap();
    }
    pause();
    b.export();
    pause();
    // 3. d0 write: A's upload loses to B's file
    a.export();
    pause();
    a_loses(&a, &b, COPY1, keep_mtime);
    if variant == Variant::BTakesCopyFirst {
        bring(&a.root, &b.root, COPY1, COPY1, keep_mtime);
        b.scan();
    }
    pause();
    // 4. d0 scan
    a.scan();
    pause();
    if variant == Variant::AExportsBeforeSecond {
        a.export();
        pause();
    }
    // 5. d1 body x; d1 write
    if variant == Variant::BTakesCopyFirst {
        b.export();
        pause();
    }
    b.core
        .item_service
        .update_item(&x, Some("x-B2"), None, None)
        .unwrap();
    pause();
    b.export();
    pause();
    // 6. d0 down docs/d/a.md; d0 scan
    if variant == Variant::AExportsBeforeSecond {
        // A's file differs from the version it last got: its upload loses again
        a_loses(&a, &b, COPY2, keep_mtime);
    } else {
        bring(&b.root, &a.root, PAGE, PAGE, keep_mtime);
    }
    a.scan();
    pause();
    // Let the two settle: A writes, B takes A's file
    a.export();
    b.receive(&a, PAGE);
    (has(&a, added), has(&b, added))
}

// 足した項目を書き出す前に、相手のファイルが2つ続けて届いても、足した項目は2台に残る（#1721）。
// 届いたファイルは、書いた端末の時刻を保つ（Dropboxと同じ）。#1721の前は、項目が消えた。
#[test]
fn an_item_added_stays_on_both_when_two_files_of_the_other_device_follow() {
    assert_eq!(run(Variant::AsReported, true), (true, true));
}

// 足した項目を書き出す前に、相手のファイルが2つ続けて届いても、足した項目は2台に残る。届いたファイルに、届いた時刻が付く。#1721の前は、項目が消えた。
#[test]
fn an_item_added_stays_on_both_when_the_files_are_dated_at_their_arrival() {
    assert_eq!(run(Variant::AsReported, false), (true, true));
}

// 足した項目を書き出す前に、相手のファイルが2つ続けて届いても、足した項目は2台に残る。2つめのファイルが届く前に、この端末が、競合コピーで変わったページを書き出す。
// #1721の前は、走査がフォルダーのファイルを取る順によった：競合コピーを先に取るファイルシステムでは項目が消え、ほかでは通った。
#[test]
fn an_item_added_stays_on_both_when_this_device_exports_before_the_second_file() {
    assert_eq!(run(Variant::AExportsBeforeSecond, true), (true, true));
}

// 足した項目を書き出す前に、相手のファイルが2つ続けて届いても、足した項目は2台に残る。相手が、2つめの変更の前に、この端末の競合コピーを取り込む。#1721の前も通った。
#[test]
fn an_item_added_stays_on_both_when_the_other_device_takes_the_copy_first() {
    assert_eq!(run(Variant::BTakesCopyFirst, true), (true, true));
}

// 足した項目を書き出す前に、相手のファイルが2つ続けて届いても、足した項目は2台に残る。相手の最初の変更が、編集ではなく項目の追加である。#1721の前は、項目が消えた。
#[test]
fn an_item_added_stays_on_both_when_the_other_device_adds_an_item_first() {
    assert_eq!(run(Variant::BAddsFirst, true), (true, true));
}

// 相手の削除と同時に編集した項目は、自分のファイルが負けて、相手のファイルが2つ続けて届いても、残る（#1721の試作で見つかった後戻り、列C）。
// 列C：`d0 delete y; d0 export; d0 up; d1 body y; d1 export; d1 up; d0 body x; d1 scan; d0 export; d0 up; d1 down docs/d/a.md; d1 scan`。
// 編集した項目は、自分が書き出したのでファイルにあったが、そのファイルは相手に届いていない。日付の比較が残す。
#[test]
fn an_item_edited_stays_when_its_file_lost_and_two_files_of_the_device_that_deleted_it_follow() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = two_devices(dir.path());
    let page = a.page_in("d/", "a").unwrap();
    let items = &a.core.item_service;
    let x = items
        .create_item(&page, &ItemPosition::Last, 1, "x")
        .unwrap()
        .id;
    let y = items
        .create_item(&page, &ItemPosition::Last, 1, "y")
        .unwrap()
        .id;
    b.receive(&a, PAGE);
    pause();

    items.delete_item(&y).unwrap();
    pause();
    a.export();
    pause();
    b.core
        .item_service
        .update_item(&y, Some("y-B"), None, None)
        .unwrap();
    pause();
    b.export();
    pause();
    // The upload of B lost: its file becomes the conflicted copy and the file of A, with the
    // time A gave it, takes its place
    std::fs::rename(b.root.join(PAGE), b.root.join(COPY_OF_B)).unwrap();
    bring(&a.root, &b.root, PAGE, PAGE, true);
    items.update_item(&x, Some("x-A"), None, None).unwrap();
    pause();
    b.scan();
    a.export();
    pause();
    bring(&a.root, &b.root, PAGE, PAGE, true);
    b.scan();

    assert!(has(&b, "y-B"), "the edit of B is on B");
}

/// What B did before A sent its file, in the walks that the simulation found on the first
/// spike of #1721
#[derive(Clone, Copy, Debug, PartialEq)]
enum BFirst {
    /// A: `d1 first x; d1 export; d0 add a 2; d1 up; d1 body x; d1 export; d0 export; d0 up;
    /// d0 take docs/d/a.md; d1 up; d0 down docs/d/a.md; d0 scan`
    EditsY,
    /// B: `d1 delete y; d1 export; d1 up; d0 add a 2; d0 export; d1 tag a; d0 up; d1 export;
    /// d0 take docs/d/a.md; d1 up; d0 down docs/d/a.md; d0 scan`
    DeletesY,
}

/// A adds an item and writes its file, but the upload loses: B never sees that file. A takes
/// in the first file of B alone, then the second file of B and its own conflicted copy come
/// in the order given. Returns whether the added item is on A right after, and on A and on
/// B once the two have settled.
fn run_unseen_export(first: BFirst, copy_first: bool) -> (bool, bool, bool) {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = two_devices(dir.path());
    let page = a.page_in("d/", "a").unwrap();
    let items = &a.core.item_service;
    let x = items
        .create_item(&page, &ItemPosition::Last, 1, "x")
        .unwrap()
        .id;
    let y = items
        .create_item(&page, &ItemPosition::Last, 1, "y")
        .unwrap()
        .id;
    b.receive(&a, PAGE);
    pause();

    // B changes the page, writes and sends first
    if first == BFirst::DeletesY {
        b.core.item_service.delete_item(&y).unwrap();
    } else {
        b.core
            .item_service
            .update_item(&y, Some("y-B1"), None, None)
            .unwrap();
    }
    pause();
    b.export();
    let first_of_b = dir.path().join("first-of-b.md");
    std::fs::copy(b.root.join(PAGE), &first_of_b).unwrap();
    let first_time = std::fs::metadata(b.root.join(PAGE))
        .unwrap()
        .modified()
        .unwrap();
    pause();
    // A adds an item
    let added = "added-on-A";
    items
        .create_item(&page, &ItemPosition::Last, 1, added)
        .unwrap();
    pause();
    // B changes the page again and writes; this file is sent later
    b.core
        .item_service
        .update_item(&x, Some("x-B2"), None, None)
        .unwrap();
    pause();
    b.export();
    pause();
    // A writes its file. Its upload loses to the first file of B: the file of A becomes the
    // conflicted copy, and the first file of B takes its place
    a.export();
    std::fs::rename(a.root.join(PAGE), a.root.join(COPY1)).unwrap();
    std::fs::copy(&first_of_b, a.root.join(PAGE)).unwrap();
    let f = std::fs::File::options()
        .write(true)
        .open(a.root.join(PAGE))
        .unwrap();
    f.set_modified(first_time).unwrap();
    pause();
    // A takes in the first file of B alone
    a.sync(PAGE);
    pause();
    // The second file of B comes; A takes it in and its own copy, in the order given
    bring(&b.root, &a.root, PAGE, PAGE, true);
    if copy_first {
        a.sync(COPY1);
        a.sync(PAGE);
    } else {
        a.sync(PAGE);
        a.sync(COPY1);
    }
    let on_a_at_once = has(&a, added);
    pause();
    a.export();
    b.receive(&a, PAGE);
    a.receive(&b, PAGE);
    (on_a_at_once, has(&a, added), has(&b, added))
}

// この端末が書いたファイルが、相手に届かずに競合コピーになっても、足した項目は残る（#1721の試作で見つかった後戻り、列A）。
// 競合コピーを、相手の2つめのファイルより先に取り込む。
#[test]
fn an_item_whose_file_never_reached_the_other_device_stays_when_the_copy_comes_first() {
    assert_eq!(run_unseen_export(BFirst::EditsY, true), (true, true, true));
}

// 列Aで、競合コピーを、相手の2つめのファイルより後に取り込む。
#[test]
fn an_item_whose_file_never_reached_the_other_device_stays_when_the_copy_comes_last() {
    assert_eq!(run_unseen_export(BFirst::EditsY, false), (true, true, true));
}

// 列Aと同じで、相手の最初の変更が、別の項目の削除である（列B）。競合コピーを先に取り込む。
#[test]
fn an_item_whose_file_never_reached_the_other_device_stays_after_a_deletion_there_copy_first() {
    assert_eq!(
        run_unseen_export(BFirst::DeletesY, true),
        (true, true, true)
    );
}

// 列Bで、競合コピーを後に取り込む。
#[test]
fn an_item_whose_file_never_reached_the_other_device_stays_after_a_deletion_there_copy_last() {
    assert_eq!(
        run_unseen_export(BFirst::DeletesY, false),
        (true, true, true)
    );
}
