//! A device whose clock was set back after it wrote: the system corrected the clock, or the
//! user set it back (#1662). The dates the device gives never go back, so they stand at the
//! latest date it gave and rise by one millisecond with each change, until its clock passes
//! them. The file system and the other device go on by the real time meanwhile.
//!
//! The clock of a device rises past the times of the files it reads and writes too, as past
//! any date it reads (ADR 105), so that what the device changes next is dated after its last
//! sync.

use std::time::Duration;

use journal_core::infrastructure::export::import_service::Outcome;

use crate::common::devices::{a_back_millis, time_passes, two_devices, Device};

const PAGE: &str = "docs/d/a.md";

/// Sets the clock of A back until it is behind by the milliseconds given, whatever a run by
/// hand set it back by already (`A_BACK_MILLIS`).
fn set_back(a: &Device, millis: i64) {
    a.set_clock_back(millis - a_back_millis());
}

/// A moment of the real time passes. The file system dates a file by the real time, which
/// no clock of a test moves, so a test that needs a file dated after a date of a device
/// waits for it. There is no better way today: #1657 is to decide how a test sets the time
/// of a file. No other test should wait like this.
fn real_time_passes() {
    std::thread::sleep(Duration::from_millis(30));
}

// 時計を戻した端末のファイルを取り込んでも、相手は要らない`.conflict`を作らない。共有フォルダが、ファイルの時刻を、書いた端末の値のまま届けるときである。
// 届いた時刻を付ける共有フォルダでは、相手の「前回の同期」が、書いた端末の見た時刻より後になりうるので、まだ起きる（#1662）。
// 相手の「前回の同期」は、ファイルシステムが付けたファイルの時刻である。端末の時計がその時刻を見ないと、時計を戻した端末のページの日付は、
// その時刻より後にならず、相手は「手で書き換えたファイル」と見る（`plan_merge`の`facts.file_modified <= last_synced`、#1662の原因1）。
#[test]
fn the_file_of_a_device_with_its_clock_set_back_makes_no_backup_on_the_other_device() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = two_devices(dir.path());
    let page = a.page_in("d/", "a").unwrap();
    let x = a.add(&page, "x");
    let y = a.add(&page, "y");
    set_back(&a, 3_000);
    // The file of A reaches B a moment after A dated its items
    real_time_passes();
    b.receive_with_its_time(&a, PAGE);

    a.write(&x, "x from A");
    time_passes(&[&b]);
    b.write(&y, "y from B");

    assert_eq!(b.receive_with_its_time(&a, PAGE), Outcome::Imported);
    assert_eq!(b.bodies(&page), ["x from A", "y from B"]);
    assert!(b.conflicts().is_empty(), "{:?}", b.conflicts());
}

// 届いた時刻を付ける共有フォルダでも、時計を戻した端末のファイルを取り込んだ相手は、要らない`.conflict`を作らない。原因1の残りの形である。
// ファイルが相手に届くのは、書いた端末がそれを書いた少しあとである。相手の「前回の同期」は届いた時刻になり、書いた端末が見た時刻より後になる。
// 書いた端末の次のページの日付はそれより後にならず、相手は「手で書き換えたファイル」と見る。中身は失われない。
#[test]
#[ignore = "#1662: with files dated at their arrival the other device still makes a backup nobody needs; the change of the clock does not reach its check"]
fn the_file_of_a_device_with_its_clock_set_back_makes_no_backup_when_files_are_dated_at_their_arrival(
) {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = two_devices(dir.path());
    let page = a.page_in("d/", "a").unwrap();
    let x = a.add(&page, "x");
    let y = a.add(&page, "y");
    set_back(&a, 3_000);
    a.export();
    // The file of A reaches B a moment after A wrote it
    real_time_passes();
    b.receive(&a, PAGE);

    a.write(&x, "x from A");
    time_passes(&[&b]);
    b.write(&y, "y from B");

    assert_eq!(b.receive(&a, PAGE), Outcome::Imported);
    assert_eq!(b.bodies(&page), ["x from A", "y from B"]);
    assert!(b.conflicts().is_empty(), "{:?}", b.conflicts());
}

// 時計を戻した端末は、相手のファイルを取り込んだあとで自分が足した項目を、相手の次のファイルで失わない。
// 端末の「前回の同期」は、取り込んだファイルの時刻（実の時刻）である。端末の時計がその時刻を見ないと、足した項目の日付は、それより後にならず、
// 「前回の同期のあとにここで変えた項目」と見なされない（`plan_merge`の`old.modified_date > last_synced`、#1662の原因2）。
#[test]
fn a_device_with_its_clock_set_back_keeps_the_item_it_added_after_it_took_in_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = two_devices(dir.path());
    let page = a.page_in("d/", "a").unwrap();
    set_back(&a, 3_000);
    b.add(&page, "from B");
    b.export();
    // The file of B reaches A a moment after B wrote it
    real_time_passes();
    a.receive(&b, PAGE);

    a.add(&page, "from A");
    time_passes(&[&b]);
    b.add(&page, "more from B");
    a.receive(&b, PAGE);

    assert!(
        a.bodies(&page).contains(&"from A".to_string()),
        "{:?}",
        a.bodies(&page)
    );
}

// 時計を戻した端末は、相手のファイルを取り込んでから再起動しても、そのあとで足した項目を、相手の次のファイルで失わない。
// 起動のとき、時計は「前回の同期」のいちばん後の時刻からも始める。
#[test]
fn a_device_with_its_clock_set_back_keeps_the_item_it_added_after_it_took_in_a_file_and_started_again(
) {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = two_devices(dir.path());
    let page = a.page_in("d/", "a").unwrap();
    set_back(&a, 3_000);
    b.add(&page, "from B");
    b.export();
    // The file of B reaches A a moment after B wrote it
    real_time_passes();
    a.receive(&b, PAGE);
    let a = a.started_again();

    a.add(&page, "from A");
    time_passes(&[&b]);
    b.add(&page, "more from B");
    a.receive(&b, PAGE);

    assert!(
        a.bodies(&page).contains(&"from A".to_string()),
        "{:?}",
        a.bodies(&page)
    );
}

// 上限（10分）より大きく時計を戻して再起動した端末の編集は、負ける。相手は、その編集の入ったファイルを`.conflict`に残す。
// 起動のときにDBのいちばん後の日付から始める決まり（ADR 105の決定3）は、上限（今 + 10分）より後の日付を使わないので、
// 端末は前より前の日付を付ける。#1662で、この場面は受け入れると決めた。
#[test]
fn an_edit_by_a_device_started_again_with_its_clock_set_back_by_a_day_loses_and_stays_in_a_backup()
{
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = two_devices(dir.path());
    let page = a.page_in("d/", "a").unwrap();
    a.add(&page, "x");
    let y = a.add(&page, "y");
    b.receive(&a, PAGE);
    set_back(&a, 86_400_000);
    let a = a.started_again();

    a.write(&y, "y from A");
    b.receive(&a, PAGE);
    a.receive(&b, PAGE);

    assert_eq!(b.bodies(&page), ["x", "y"]);
    assert_eq!(a.bodies(&page), ["x", "y"]);
    let backups: Vec<String> = (b.conflicts().iter())
        .map(|path| std::fs::read_to_string(path).unwrap())
        .collect();
    assert_eq!(backups.len(), 1, "{:?}", b.conflicts());
    assert!(backups[0].contains("y from A"), "{}", backups[0]);
}

// 上限（10分）の内で時計を戻して再起動した端末の編集は、相手に届く。DBのいちばん後の日付から始めるからである（ADR 105の決定3）。
#[test]
fn an_edit_by_a_device_started_again_with_its_clock_set_back_by_five_minutes_reaches_the_other_device(
) {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = two_devices(dir.path());
    let page = a.page_in("d/", "a").unwrap();
    a.add(&page, "x");
    let y = a.add(&page, "y");
    b.receive(&a, PAGE);
    set_back(&a, 300_000);
    let a = a.started_again();

    a.write(&y, "y from A");
    b.receive(&a, PAGE);
    a.receive(&b, PAGE);

    assert_eq!(b.bodies(&page), ["x", "y from A"]);
    assert_eq!(a.bodies(&page), ["x", "y from A"]);
}

// 項目を足したあと、書き出す前に、ページのファイルの更新時刻だけが変わっても（中身は同じ）、足した項目は、相手の次のファイルで消えない。
// 時計のずれはない。足した項目は、この端末の知るかぎり、ファイルにあったことがないので、相手が消したはずがない（#1721）。
#[test]
fn an_item_added_before_only_the_time_of_the_file_changed_stays_when_the_next_file_comes() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = two_devices(dir.path());
    let page = a.page_in("d/", "a").unwrap();
    a.add(&page, "x");
    b.receive(&a, PAGE);
    a.receive(&b, PAGE);

    a.add(&page, "y");
    real_time_passes();
    let file = std::fs::File::options()
        .write(true)
        .open(a.root.join(PAGE))
        .unwrap();
    file.set_modified(std::time::SystemTime::now()).unwrap();
    a.sync(PAGE);
    time_passes(&[&b]);
    b.add(&page, "z");
    a.receive(&b, PAGE);

    // y and z were both added at the end, so the ids decide their order
    let mut bodies = a.bodies(&page);
    bodies.sort();
    assert_eq!(bodies, ["x", "y", "z"]);
    assert!(a.conflicts().is_empty(), "{:?}", a.conflicts());
}

// 上限より大きく時計を戻した端末も、相手のファイルを取り込んだあとで足した項目を、相手の次のファイルで失わない。
// 時計はファイルの時刻を追えないが、足した項目は、この端末の知るかぎり、ファイルにあったことがない（#1721）。
#[test]
fn a_device_with_its_clock_set_back_by_a_day_keeps_the_item_it_added_after_it_took_in_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = two_devices(dir.path());
    let page = a.page_in("d/", "a").unwrap();
    set_back(&a, 86_400_000);
    b.add(&page, "from B");
    b.export();
    // The file of B reaches A a moment after B wrote it
    real_time_passes();
    a.receive(&b, PAGE);

    a.add(&page, "from A");
    time_passes(&[&b]);
    b.add(&page, "more from B");
    a.receive(&b, PAGE);

    assert!(
        a.bodies(&page).contains(&"from A".to_string()),
        "{:?}",
        a.bodies(&page)
    );
    assert!(a.conflicts().is_empty(), "{:?}", a.conflicts());
}
