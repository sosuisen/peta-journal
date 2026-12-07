//! A device whose clock was set back after it wrote: the system corrected the clock, or the
//! user set it back (#1662). The dates the device gives never go back, so they stand at the
//! latest date it gave and rise by one millisecond with each change, until its clock passes
//! them. The file system and the other device go on by the real time meanwhile.
//!
//! The failing tests here are ignored: each shows one cause that #1662 found and that is not
//! decided yet. To run them:
//!
//! ```text
//! cargo test -p journal-core --test it clock_set_back -- --ignored
//! ```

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
/// waits for it.
fn real_time_passes() {
    std::thread::sleep(Duration::from_millis(30));
}

// 時計を戻した端末のファイルで、相手は控えのファイル（`.conflict`）を作らない。今は作るので、止めてある（原因1、#1662）。
// 原因1：時計を戻した端末のファイルを、相手は「手で書き換えたファイル」と見て、要らない`.conflict`を作る。
// 相手の「前回の同期」は、ファイルシステムが付けたファイルの時刻である。時計を戻した端末のページの日付は、
// 1ミリ秒ずつしか進まないので、その時刻より後にならない（`plan_merge`の`facts.file_modified <= last_synced`）。
#[test]
#[ignore = "#1662: the other device takes the file of a device with its clock set back as edited by hand"]
fn the_file_of_a_device_with_its_clock_set_back_makes_no_backup_on_the_other_device() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = two_devices(dir.path());
    let page = a.page_in("d/", "a").unwrap();
    let x = a.add(&page, "x");
    let y = a.add(&page, "y");
    set_back(&a, 3_000);
    // The file of A reaches B a moment after A dated its items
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
// 端末の「前回の同期」は、取り込んだファイルの時刻（実の時刻）である。足した項目の日付は、それより後にならないが、
// 足した項目は、この端末の知るかぎり、ファイルにあったことがないので残る（`plan_merge`の`!was_in_file`、#1721）。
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

// 1日時計を戻して再起動した端末の編集は、相手に届く。今は届かないので、止めてある（原因3、#1662）。
// 原因3：10分より大きく時計を戻して再起動した端末は、前より前の日付を付ける。その端末の編集は、相手で負ける。
// 起動のときにDBのいちばん後の日付から始める決まり（ADR 105の決定3）は、上限（今 + 10分）より後の日付を使わない。
#[test]
#[ignore = "#1662: a device started again with its clock set back by more than the limit dates its edit before the item"]
fn an_edit_by_a_device_started_again_with_its_clock_set_back_by_a_day_reaches_the_other_device() {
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

    assert_eq!(b.bodies(&page), ["x", "y from A"]);
    assert_eq!(a.bodies(&page), ["x", "y from A"]);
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
    #[allow(
        clippy::disallowed_methods,
        reason = "the time of the file system itself, which a clock of the device set back does not move"
    )]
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
