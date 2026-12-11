//! A scan of the folder, or a stop of the device, in the middle of a change of the file of a
//! page and of its record (#1436, #1689). A scan on another thread waits until the file and
//! its record agree again; a device that stopped there finds out at its next scan which write
//! did not end, and writes the page again.

use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

use hmtid::Hmtid;
use journal_core::domain::model::ItemPosition;
use journal_core::infrastructure::export::export_service::Step;
use journal_core::infrastructure::export::import_service::Outcome;
use journal_core::infrastructure::export::reconcile_service::{Gone, ScanSummary};
use parking_lot::Mutex;

use crate::common::devices::{two_devices, two_devices_made, Device};
use crate::common::pages::by_the_client;

const PAGE: &str = "docs/d/a.md";

/// A thread that a step of a change of a file started
type Started<T> = Arc<Mutex<Option<JoinHandle<T>>>>;

impl Device {
    /// At `step` of the next change of a file, starts `scan` on another thread, as the scan of
    /// the server runs beside the export. The change goes on once the scan waits for it, or
    /// is done; `join` waits for the scan.
    fn scan_at<T: Send + 'static>(
        &self,
        step: Step,
        scan: impl FnOnce() -> T + Send + 'static,
    ) -> Started<T> {
        let started: Started<T> = Arc::default();
        let slot = started.clone();
        let export = self.core.export.clone();
        self.core.export.at_next(step, move || {
            let scan = std::thread::spawn(scan);
            // Ten seconds at most
            let mut looks = 0;
            while export.files().waiting() == 0 && !scan.is_finished() {
                looks += 1;
                assert!(looks < 10_000, "the scan neither waited nor ended");
                std::thread::sleep(Duration::from_millis(1));
            }
            *slot.lock() = Some(scan);
        });
        started
    }

    /// The whole scan of the folder at `step` of the next change of a file
    fn folder_scan_at(&self, step: Step) -> Started<ScanSummary> {
        let reconcile = self.core.reconcile.clone();
        self.scan_at(step, move || reconcile.scan())
    }

    /// The file of the page taken in at `step` of the next change of a file, as the watcher
    /// does when it hears of the file
    fn file_taken_in_at(&self, step: Step) -> Started<Outcome> {
        let import = self.core.import.clone();
        let root = self.root.clone();
        self.scan_at(step, move || import.sync_file(&root, PAGE))
    }

    /// Asks at `step` of the next change of a file what the file of the page being gone
    /// means, as the scan and the watcher do
    fn gone_asked_at(&self, step: Step) -> Started<Gone> {
        let reconcile = self.core.reconcile.clone();
        let root = self.root.clone();
        self.scan_at(step, move || reconcile.file_gone(&root, PAGE))
    }

    /// Adds an item dated long before the file of its page, as an item taken in from a
    /// conflicted copy keeps the date it has in the copy
    fn add_dated_long_ago(&self, page_id: &hmtid::Hmtid, body: &str) {
        let id = self.add(page_id, body);
        let conn = self.core.db.conn().unwrap();
        conn.execute(
            "UPDATE items SET modified_date = 1, created_date = 1 WHERE id = ?",
            [id.as_str()],
        )
        .unwrap();
    }

    /// Writes the file of the page and stops at `step`, as a device that is switched off
    /// there; then starts again
    fn stopped_while_writing(self, page: &hmtid::Hmtid, step: Step) -> Device {
        // The queue gives the page up before it is written, as `process_export_queue` does
        let conn = self.core.db.conn().unwrap();
        conn.execute(
            "DELETE FROM export_queue WHERE page_id = ?",
            [page.as_str()],
        )
        .unwrap();
        drop(conn);
        let export = self.core.export.clone();
        let page = page.clone();
        self.stopped_at(step, move || {
            export.export_page(&page).unwrap();
        })
    }

    /// Runs `change` and stops at `step` of it, as a device that is switched off there; then
    /// starts again
    fn stopped_at(self, step: Step, change: impl FnOnce() + Send + 'static) -> Device {
        self.core
            .export
            .at_next(step, || panic!("the device stops here"));
        let stopped = std::thread::spawn(change).join();
        assert!(stopped.is_err(), "the change did not stop");
        self.started_again()
    }

    /// Renames the page to `b`, in the same folder
    fn rename_to_b(&self, page: &hmtid::Hmtid) {
        self.core
            .journal
            .update_page(
                page.as_str(),
                Some("b"),
                Some("d/"),
                false,
                &by_the_client(),
            )
            .unwrap();
    }

    fn holds(&self, rel_path: &str, body: &str) -> bool {
        std::fs::read_to_string(self.root.join(rel_path)).is_ok_and(|f| f.contains(body))
    }
}

fn join<T>(started: Started<T>) -> T {
    let scan = started.lock().take().expect("the step was not reached");
    scan.join().unwrap()
}

// ---- A scan while the file is written ----

// ページの最初のファイルを書いている間に足した項目は、その間にフォルダーの走査がファイルを取り込んでも残る（#1436）。
#[test]
fn an_item_added_while_the_first_file_is_written_stays_when_a_scan_takes_the_file_in() {
    let dir = tempfile::tempdir().unwrap();
    let a = Device::new(dir.path());
    let page = a.doc("a");
    a.add(&page, "x");
    let items = a.core.item_service.clone();
    let added_to = page.clone();
    a.core.export.at_next(Step::AfterWrite, move || {
        items
            .create_item(&added_to, &ItemPosition::Last, 1, "added meanwhile")
            .unwrap();
    });
    let scan = a.file_taken_in_at(Step::AfterWrite);

    a.core.export.export_page(&page).unwrap();

    // The scan waited for the export: it found the file and its record agree
    assert_eq!(join(scan), Outcome::Unchanged);
    assert_eq!(a.bodies(&page), ["x", "added meanwhile"]);
}

// ファイルを書き直している間に走査が前のファイルを読んでも、前のファイルより古い日付の項目は消えない。
#[test]
fn an_item_dated_before_the_file_stays_when_a_scan_reads_the_file_while_it_is_written_again() {
    let dir = tempfile::tempdir().unwrap();
    let a = Device::new(dir.path());
    let page = a.doc("a");
    a.add(&page, "x");
    a.core.export.export_page(&page).unwrap();
    a.add_dated_long_ago(&page, "y");
    let scan = a.file_taken_in_at(Step::BeforeWrite);

    a.core.export.export_page(&page).unwrap();
    join(scan);

    assert_eq!(a.bodies(&page), ["x", "y"]);
    assert!(a.holds(PAGE, "y"));
}

// ページの最初のファイルを書いている間に走査が来ても、そのページを消すかは尋ねない。
#[test]
fn a_page_whose_first_file_is_being_written_is_not_offered_for_deletion() {
    let dir = tempfile::tempdir().unwrap();
    let a = Device::new(dir.path());
    let page = a.doc("a");
    a.add(&page, "x");
    let scan = a.folder_scan_at(Step::BeforeWrite);

    a.core.export.export_page(&page).unwrap();

    assert_eq!(join(scan).new_missing, 0);
    assert!(a.missing().is_empty(), "{:?}", a.missing());
    assert!(a.holds(PAGE, "x"));
}

// ページの最初のファイルを書いている間に、ファイルが無いことの意味を尋ねると、書き終えるのを待ってから答える。書いたファイルがあるので、何もしない。
#[test]
fn a_file_being_written_is_found_there_once_the_write_ends() {
    let dir = tempfile::tempdir().unwrap();
    let a = Device::new(dir.path());
    let page = a.doc("a");
    a.add(&page, "x");
    let gone = a.gone_asked_at(Step::BeforeWrite);

    a.core.export.export_page(&page).unwrap();

    assert_eq!(join(gone), Gone::Nothing);
}

// 名前を変えたページのファイルを書いている間に走査が来ても、そのページを消すかは尋ねない（#1689）。
#[test]
fn a_page_whose_file_moves_to_its_new_name_is_not_offered_for_deletion() {
    let dir = tempfile::tempdir().unwrap();
    let a = Device::new(dir.path());
    let page = a.doc("a");
    a.add(&page, "x");
    a.core.export.export_page(&page).unwrap();
    a.rename_to_b(&page);
    let scan = a.folder_scan_at(Step::OldFileGone);

    a.core.export.export_page(&page).unwrap();

    assert_eq!(join(scan).new_missing, 0);
    assert!(a.missing().is_empty(), "{:?}", a.missing());
    assert!(a.holds("docs/d/b.md", "x"));
}

// 消したページのファイルを消している間に走査が来ても、そのページを消すかは尋ねない（#1689）。
#[test]
fn a_page_being_deleted_is_not_offered_for_deletion_again() {
    let dir = tempfile::tempdir().unwrap();
    let a = Device::new(dir.path());
    let page = a.doc("a");
    a.add(&page, "x");
    a.core.export.export_page(&page).unwrap();
    let scan = a.folder_scan_at(Step::OldFileGone);

    a.core.page_service.delete_page(&page).unwrap();

    assert_eq!(join(scan).new_missing, 0);

    assert!(a.missing().is_empty(), "{:?}", a.missing());
}

// 名前を変えたページを書く前に、古いファイルがよそで消されたら、走査はそのページを消すかを尋ねる。新しい名前のファイルも、書いている途中の印も、まだ無いためである。
#[test]
fn the_old_file_of_a_renamed_page_not_written_yet_that_goes_elsewhere_is_asked_about() {
    let dir = tempfile::tempdir().unwrap();
    let a = Device::new(dir.path());
    let page = a.doc("a");
    a.add(&page, "x");
    a.core.export.export_page(&page).unwrap();
    a.rename_to_b(&page);

    std::fs::remove_file(a.root.join(PAGE)).unwrap();

    assert_eq!(a.missing(), [PAGE]);
}

// 中身を変えずに時刻だけが変わったファイル（同期の道具が触れた）は、走査のあとも、そのページを書き直させない。
#[test]
fn a_file_touched_elsewhere_with_the_same_content_does_not_make_its_page_be_written_again() {
    let dir = tempfile::tempdir().unwrap();
    let a = Device::new(dir.path());
    let page = a.doc("a");
    a.add(&page, "x");
    a.export();
    let file = a.root.join(PAGE);
    let later = std::fs::metadata(&file).unwrap().modified().unwrap() + Duration::from_secs(60);
    std::fs::File::options()
        .write(true)
        .open(&file)
        .unwrap()
        .set_modified(later)
        .unwrap();

    a.scan();

    let conn = a.core.db.conn().unwrap();
    let queued: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM export_queue WHERE page_id = ?",
            [page.as_str()],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(queued, 0);
}

// ---- A device that stopped while it wrote a file ----

// 最初のファイルを書く前に止まった端末は、次の走査でそのページを消すかを尋ねず、ファイルを書く。
#[test]
fn a_device_that_stopped_before_the_first_file_was_written_writes_it_after_the_scan() {
    let dir = tempfile::tempdir().unwrap();
    let a = Device::new(dir.path());
    let page = a.doc("a");
    a.add(&page, "x");
    // The index pages that came with the page have their files
    for other in a.core.pages.find_all().unwrap() {
        if other.id != page {
            a.core.export.export_page(&other.id).unwrap();
        }
    }

    let a = a.stopped_while_writing(&page, Step::BeforeWrite);

    assert_eq!(
        a.core.reconcile.scan(),
        ScanSummary {
            exported: 1,
            ..ScanSummary::default()
        }
    );
    assert!(a.missing().is_empty(), "{:?}", a.missing());
    a.export();
    assert!(a.holds(PAGE, "x"));
}

// 書き直す前に止まった端末は、次の走査で前のファイルを取り込まない。前のファイルより古い日付の項目も残り、ファイルに書かれる。
#[test]
fn a_device_that_stopped_before_a_file_was_written_again_keeps_its_items_and_writes_them() {
    let dir = tempfile::tempdir().unwrap();
    let a = Device::new(dir.path());
    let page = a.doc("a");
    a.add(&page, "x");
    a.core.export.export_page(&page).unwrap();
    a.add_dated_long_ago(&page, "y");

    let a = a.stopped_while_writing(&page, Step::BeforeWrite);
    a.scan();

    assert_eq!(a.bodies(&page), ["x", "y"]);
    a.export();
    assert!(a.holds(PAGE, "y"));
    assert!(a.conflicts().is_empty(), "{:?}", a.conflicts());
}

// 書き直す前に止まった端末は、止まっている間に外から届いたファイルを、ほかの端末のファイルと同じく項目ごとに取り込む。控えにして上書きしない。
#[test]
fn a_file_from_elsewhere_that_came_while_the_device_was_stopped_is_taken_in() {
    let dir = tempfile::tempdir().unwrap();
    let a = Device::new(dir.path());
    let page = a.doc("a");
    a.add(&page, "x");
    a.core.export.export_page(&page).unwrap();
    a.add(&page, "y");

    let a = a.stopped_while_writing(&page, Step::BeforeWrite);
    let edited = std::fs::read_to_string(a.root.join(PAGE))
        .unwrap()
        .replace("\nx\n", "\nx edited elsewhere\n");
    std::fs::write(a.root.join(PAGE), edited).unwrap();
    a.scan();
    a.export();

    assert_eq!(a.bodies(&page), ["x edited elsewhere", "y"]);
    assert!(a.holds(PAGE, "x edited elsewhere") && a.holds(PAGE, "y"));
    assert!(a.conflicts().is_empty(), "{:?}", a.conflicts());
}

// 名前を変えたページの古いファイルを消した直後に止まった端末は、次の走査で、そのページを消すかを尋ねない。新しい名前のファイルを書く。
#[test]
fn a_device_that_stopped_while_it_moved_a_file_to_a_new_name_writes_it_there() {
    let dir = tempfile::tempdir().unwrap();
    let a = Device::new(dir.path());
    let page = a.doc("a");
    a.add(&page, "x");
    a.core.export.export_page(&page).unwrap();
    a.rename_to_b(&page);

    let a = a.stopped_while_writing(&page, Step::OldFileGone);

    assert!(a.missing().is_empty(), "{:?}", a.missing());
    a.export();
    assert!(a.holds("docs/d/b.md", "x"));
    assert!(a.missing().is_empty(), "{:?}", a.missing());
}

// 消したページのファイルを消した直後に止まった端末は、次の走査で、そのページを消すかを尋ねない。ページの記録も残らない。
#[test]
fn a_device_that_stopped_while_it_deleted_a_page_does_not_ask_about_it() {
    let dir = tempfile::tempdir().unwrap();
    let a = Device::new(dir.path());
    let page = a.doc("a");
    a.add(&page, "x");
    a.core.export.export_page(&page).unwrap();
    let pages = a.core.page_service.clone();
    let deleted = page.clone();

    let a = a.stopped_at(Step::OldFileGone, move || {
        pages.delete_page(&deleted).unwrap();
    });

    assert!(a.missing().is_empty(), "{:?}", a.missing());
    assert!(a
        .core
        .file_sync_state
        .find_by_page_id(&page)
        .unwrap()
        .is_empty());
}

// 最初のファイルを書いた直後に止まった端末は、次の走査でそのファイルをページそのものとして取り込まない。書いたあとに足した項目は残る。
#[test]
fn a_device_that_stopped_right_after_the_first_file_was_written_keeps_the_items_added_since() {
    let dir = tempfile::tempdir().unwrap();
    let a = Device::new(dir.path());
    let page = a.doc("a");
    a.add(&page, "x");
    let items = a.core.item_service.clone();
    let added_to = page.clone();
    a.core.export.at_next(Step::AfterWrite, move || {
        items
            .create_item(&added_to, &ItemPosition::Last, 1, "added meanwhile")
            .unwrap();
    });

    let a = a.stopped_while_writing(&page, Step::AfterWrite);
    a.scan();

    assert_eq!(a.bodies(&page), ["x", "added meanwhile"]);
    a.export();
    assert!(a.holds(PAGE, "added meanwhile"));
}

// ファイルを書いた直後に止まった端末は、次の走査で自分のファイルを取り込み、その項目がファイルにあると覚える（`in_file_date`、ADR 110）。
// 覚えないと、相手がそのファイルを受け取って消した項目が、この端末にいつまでも残る。
#[test]
fn an_item_of_a_file_written_right_before_the_device_stopped_goes_when_the_other_device_deletes_it()
{
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = two_devices(dir.path());
    let page = a.page_in("d/", "a").unwrap();
    a.add(&page, "x");
    let y = a.add(&page, "y");

    let a = a.stopped_while_writing(&page, Step::AfterWrite);
    a.scan();
    b.receive(&a, PAGE);
    b.acts_after(&a);
    b.delete(&y);
    a.receive(&b, PAGE);

    assert_eq!(a.bodies(&page), ["x"]);
}

// 書き直した直後に止まった端末が、次の走査で自分のファイルを取り込んでも、書いたあとにここで消した項目は戻らない（ADR 006）。
#[test]
fn an_item_deleted_here_after_the_write_does_not_come_back_from_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let a = Device::new(dir.path());
    let page = a.doc("a");
    a.add(&page, "x");
    let y = a.add(&page, "y");
    a.core.export.export_page(&page).unwrap();
    a.add(&page, "z");
    let items = a.core.item_service.clone();
    a.core.export.at_next(Step::AfterWrite, move || {
        items.delete_item(&y).unwrap();
    });

    let a = a.stopped_while_writing(&page, Step::AfterWrite);
    a.scan();

    assert_eq!(a.bodies(&page), ["x", "z"]);
    a.export();
    assert!(!a.holds(PAGE, "y"));
}

// 書き直す前か、書いた直後に止まった端末のファイルが、止まっている間によそで消されたら、次の走査は、そのページを消すかを尋ねる。書き直しは、同じ名前のファイルを消さないためである。
#[test]
fn a_file_deleted_elsewhere_while_the_device_was_stopped_in_a_write_again_is_asked_about() {
    for step in [Step::BeforeWrite, Step::AfterWrite] {
        let dir = tempfile::tempdir().unwrap();
        let a = Device::new(dir.path());
        let page = a.doc("a");
        a.add(&page, "x");
        a.core.export.export_page(&page).unwrap();
        a.add(&page, "y");

        let a = a.stopped_while_writing(&page, step);
        std::fs::remove_file(a.root.join(PAGE)).unwrap();

        assert_eq!(a.missing(), [PAGE], "{step:?}");
    }
}

// 止まっている間によそで消されたファイルについて尋ねられ、「戻す」と答えると、ページは項目をすべて持ったまま、そのファイルに書き戻される。もう尋ねない。
#[test]
fn a_file_deleted_elsewhere_in_a_stop_comes_back_with_every_item_when_the_user_restores_it() {
    let dir = tempfile::tempdir().unwrap();
    let a = Device::new(dir.path());
    let page = a.doc("a");
    a.add(&page, "x");
    a.core.export.export_page(&page).unwrap();
    a.add(&page, "y");
    let a = a.stopped_while_writing(&page, Step::BeforeWrite);
    std::fs::remove_file(a.root.join(PAGE)).unwrap();
    assert_eq!(a.missing(), [PAGE]);

    // The user answers "restore" for the page whose file went
    a.core.export.export_page(&page).unwrap();

    assert!(a.holds(PAGE, "x") && a.holds(PAGE, "y"));
    assert_eq!(a.bodies(&page), ["x", "y"]);
    assert!(a.missing().is_empty(), "{:?}", a.missing());
}

// 止まっている間によそで消されたファイルについて尋ねられ、「削除」と答えると、ページは消え、その記録も残らない。次の走査でも、ページは戻らない。
#[test]
fn a_file_deleted_elsewhere_in_a_stop_takes_its_page_away_when_the_user_deletes_it() {
    let dir = tempfile::tempdir().unwrap();
    let a = Device::new(dir.path());
    let page = a.doc("a");
    a.add(&page, "x");
    a.core.export.export_page(&page).unwrap();
    a.add(&page, "y");
    let a = a.stopped_while_writing(&page, Step::BeforeWrite);
    std::fs::remove_file(a.root.join(PAGE)).unwrap();
    assert_eq!(a.missing(), [PAGE]);

    // The user answers "delete" for the page whose file went
    a.core.page_service.delete_page(&page).unwrap();

    assert!(a.page_in("d/", "a").is_none());
    assert!(!a.root.join(PAGE).exists());
    assert!(a.missing().is_empty(), "{:?}", a.missing());
    a.scan();
    assert!(a.page_in("d/", "a").is_none());
}

// 書き直す前に止まった端末の次の走査は、前のファイルのままのファイルを見て、そのページを書き出しに戻す。書き出しが書くまで、書いている途中の印は残る。
#[test]
fn the_mark_of_a_write_that_did_not_end_stays_until_the_page_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let a = Device::new(dir.path());
    let page = a.doc("a");
    a.add(&page, "x");
    a.core.export.export_page(&page).unwrap();
    a.add(&page, "y");

    let a = a.stopped_while_writing(&page, Step::BeforeWrite);
    a.scan();

    let marked = |a: &Device| {
        a.core
            .file_sync_state
            .find_by_path(PAGE)
            .unwrap()
            .unwrap()
            .is_being_written()
    };
    assert!(marked(&a));
    a.export();
    assert!(!marked(&a));
    assert!(a.holds(PAGE, "y"));
}

// 書き直した直後に止まった端末は、書いたあとに足した項目を、次の走査のあとも持っている。
#[test]
fn an_item_added_after_a_write_again_stays_when_the_device_stopped_right_after_it() {
    let dir = tempfile::tempdir().unwrap();
    let a = Device::new(dir.path());
    let page = a.doc("a");
    a.add(&page, "x");
    a.core.export.export_page(&page).unwrap();
    a.add(&page, "y");
    let items = a.core.item_service.clone();
    let added_to = page.clone();
    a.core.export.at_next(Step::AfterWrite, move || {
        items
            .create_item(&added_to, &ItemPosition::Last, 1, "added meanwhile")
            .unwrap();
    });

    let a = a.stopped_while_writing(&page, Step::AfterWrite);
    a.scan();

    assert_eq!(a.bodies(&page), ["x", "y", "added meanwhile"]);
    a.export();
    assert!(a.holds(PAGE, "added meanwhile"));
}

// 名前を変えたページを、新しい名前で書く前か、書いた直後に止まった端末は、次の走査のあと、項目を失わず、新しい名前で書く。そのページを消すかは尋ねない。
#[test]
fn a_device_that_stopped_in_the_write_of_a_renamed_page_writes_it_under_the_new_name() {
    for step in [Step::BeforeWrite, Step::AfterWrite] {
        let dir = tempfile::tempdir().unwrap();
        let a = Device::new(dir.path());
        let page = a.doc("a");
        a.add(&page, "x");
        a.core.export.export_page(&page).unwrap();
        a.rename_to_b(&page);
        a.add(&page, "y");

        let a = a.stopped_while_writing(&page, step);
        a.scan();

        assert!(a.missing().is_empty(), "{step:?}: {:?}", a.missing());
        assert_eq!(a.bodies(&page), ["x", "y"], "{step:?}");
        a.export();
        assert!(a.holds("docs/d/b.md", "y"), "{step:?}");
        assert!(!a.root.join(PAGE).exists(), "{step:?}");
    }
}

/// A device that stopped right after it wrote the page `second` to `d/a.md`, in a crossing of
/// renames: the page `first` was `a` and became `z`, and then `second` (`c`) became `a`, before
/// `first` was written under its new name. An item was added to `second` after the write. The
/// device has scanned once after the stop.
fn stopped_after_the_write_of_a_crossing_rename(dir: &std::path::Path) -> (Device, Hmtid, Hmtid) {
    let a = Device::new(dir);
    let first = a.doc("a");
    a.add(&first, "x");
    a.core.export.export_page(&first).unwrap();
    let second = a.doc("c");
    a.add(&second, "y");
    a.core.export.export_page(&second).unwrap();
    a.core
        .journal
        .update_page(
            first.as_str(),
            Some("z"),
            Some("d/"),
            false,
            &by_the_client(),
        )
        .unwrap();
    a.core
        .journal
        .update_page(
            second.as_str(),
            Some("a"),
            Some("d/"),
            false,
            &by_the_client(),
        )
        .unwrap();
    let items = a.core.item_service.clone();
    let added_to = second.clone();
    a.core.export.at_next(Step::AfterWrite, move || {
        items
            .create_item(&added_to, &ItemPosition::Last, 1, "added meanwhile")
            .unwrap();
    });

    let a = a.stopped_while_writing(&second, Step::AfterWrite);
    a.scan();
    (a, first, second)
}

// 名前の変更が交差しても（ページ A の a.md を書く前に、ページ B を a に改名した）、B を a.md に書いた直後に止まった端末は、書いたあとに B に足した項目を失わない。
#[test]
fn a_page_renamed_to_the_old_name_of_another_keeps_its_items_when_the_device_stopped_after_its_write(
) {
    let dir = tempfile::tempdir().unwrap();
    let (a, _, second) = stopped_after_the_write_of_a_crossing_rename(dir.path());

    assert_eq!(a.bodies(&second), ["y", "added meanwhile"]);
    a.export();
    assert!(a.holds(PAGE, "added meanwhile"));
}

// 名前の変更が交差して、B を a.md に書いた直後に止まった端末では、前に a だった A は、消すかを尋ねられず、項目をそのまま持って、新しい名前のファイルに書かれる。
#[test]
fn the_page_that_had_the_name_before_a_crossing_rename_is_not_asked_about_and_goes_to_its_new_name()
{
    let dir = tempfile::tempdir().unwrap();
    let (a, first, _) = stopped_after_the_write_of_a_crossing_rename(dir.path());

    assert!(a.missing().is_empty(), "{:?}", a.missing());
    a.export();
    assert!(a.holds("docs/d/z.md", "x"));
    assert_eq!(a.bodies(&first), ["x"]);
}

// 書き直した直後に止まった端末は、次の走査で自分のファイルを取り込んでも、項目を失わない。
#[test]
fn a_device_that_stopped_right_after_a_file_was_written_again_keeps_its_items() {
    let dir = tempfile::tempdir().unwrap();
    let a = Device::new(dir.path());
    let page = a.doc("a");
    a.add(&page, "x");
    a.core.export.export_page(&page).unwrap();
    a.add_dated_long_ago(&page, "y");

    let a = a.stopped_while_writing(&page, Step::AfterWrite);
    a.scan();

    assert_eq!(a.bodies(&page), ["x", "y"]);
    assert!(a.missing().is_empty(), "{:?}", a.missing());
}

// ---- A write that fails ----

// ページのファイルを書けなかったときは、そのファイルがあるとは記録しない。走査は、ページを消すかを尋ねない。
// A folder that may not be written to; Windows has no such mode bits
#[cfg(unix)]
#[test]
fn a_page_whose_file_cannot_be_written_is_not_offered_for_deletion() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let a = Device::new(dir.path());
    let page = a.doc("a");
    a.add(&page, "x");
    let folder = a.root.join("docs/d");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o555)).unwrap();

    assert!(a.core.export.export_page(&page).is_err());
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o755)).unwrap();

    assert!(!a.root.join(PAGE).exists());
    assert!(a.missing().is_empty(), "{:?}", a.missing());
}

// ページのファイルを書き直せなかったときは、前のファイルが書いたままのものだと分かる。走査はそれを取り込まない。
#[cfg(unix)]
#[test]
fn the_file_left_by_a_write_that_failed_is_not_taken_in_as_a_change() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let a = Device::new(dir.path());
    let page = a.doc("a");
    a.add(&page, "x");
    a.core.export.export_page(&page).unwrap();
    a.add(&page, "y");
    let folder = a.root.join("docs/d");
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o555)).unwrap();

    assert!(a.core.export.export_page(&page).is_err());
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o755)).unwrap();

    assert_eq!(a.sync(PAGE), Outcome::Unchanged);
}

// ファイルを書けなかった書き出しは、書いたあとの段に来ない。次に書くファイルでも、その段は来ない。
#[cfg(unix)]
#[test]
fn a_write_that_failed_does_not_reach_the_step_after_the_write_with_the_next_file() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let a = Device::new(dir.path());
    let page = a.doc("a");
    a.add(&page, "x");
    let other = a.doc("b");
    a.add(&other, "y");
    let reached = Arc::new(Mutex::new(false));
    let flag = reached.clone();
    a.core
        .export
        .at_next(Step::AfterWrite, move || *flag.lock() = true);
    let folder = a.root.join("docs/d");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o555)).unwrap();

    let failed = a.core.export.export_page(&page);
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o755)).unwrap();
    a.core.export.export_page(&other).unwrap();

    assert!(failed.is_err());
    assert!(!*reached.lock());
}

// 消えたファイルのページを書けなかったときは、消えたという記録も、いつ消えたかも、前のまま残る。
#[cfg(unix)]
#[test]
fn a_missing_file_whose_page_cannot_be_written_stays_missing_since_it_went() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let a = Device::new(dir.path());
    let page = a.doc("a");
    a.add(&page, "x");
    a.core.export.export_page(&page).unwrap();
    std::fs::remove_file(a.root.join(PAGE)).unwrap();
    a.scan();
    let before = a.core.file_sync_state.find_by_path(PAGE).unwrap();
    let folder = a.root.join("docs/d");
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o555)).unwrap();

    let written = a.core.export.export_page(&page);
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o755)).unwrap();

    assert!(written.is_err());
    assert_eq!(a.core.file_sync_state.find_by_path(PAGE).unwrap(), before);
}

// ---- The old file of a renamed page ----

// 名前を変えたページの古いファイルに、ほかの端末の変更が届いていて、まだ取り込んでいなければ、書き出しは、古いファイルを消す前に、その控えを残す。取り込みを待たないのは、古いファイルを取り込むと、ページがその名前へ戻り、改名が取り消されるためである（#1707）。
#[test]
fn the_old_file_of_a_renamed_page_with_a_change_not_taken_in_is_kept_as_a_backup() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = two_devices(dir.path());
    let page = a.page_in("d/", "a").unwrap();
    b.add(&page, "from b");
    a.deliver(&b, PAGE);
    a.rename_to_b(&page);

    a.export();

    assert!(!a.root.join(PAGE).exists());
    assert!(a.root.join("docs/d/b.md").exists());
    let kept: Vec<_> = a
        .conflicts()
        .into_iter()
        .filter(|c| std::fs::read_to_string(c).is_ok_and(|f| f.contains("from b")))
        .collect();
    assert_eq!(kept.len(), 1, "{:?}", a.conflicts());
}

// 名前を変えたページの古いファイルの控えは、古いファイルの名前で作る。新しいパスにも取り込んでいないファイルがあり、待たずに書き出す端末で、2 つの控えが同じ秒にできても、どちらも残る（#1709 の見直し L1）。
#[test]
fn the_backup_of_the_old_file_of_a_renamed_page_is_named_after_the_old_file() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = two_devices_made(dir.path(), Device::not_waiting, Device::new);
    let page = a.page_in("d/", "a").unwrap();
    b.add(&page, "from b");
    a.deliver(&b, PAGE);
    a.rename_to_b(&page);
    std::fs::write(a.root.join("docs/d/b.md"), "- stranger\n").unwrap();

    a.export();

    let kept = |text: &str| {
        a.conflicts()
            .into_iter()
            .filter(|c| std::fs::read_to_string(c).is_ok_and(|f| f.contains(text)))
            .collect::<Vec<_>>()
    };
    assert_eq!(kept("from b").len(), 1, "{:?}", a.conflicts());
    assert_eq!(kept("stranger").len(), 1, "{:?}", a.conflicts());
    assert!(
        std::path::Path::new(&kept("from b")[0])
            .file_name()
            .is_some_and(|name| name
                .to_string_lossy()
                .starts_with(&format!("a.conflict-{}-remote-", a.name()))),
        "{:?}",
        a.conflicts()
    );
}

// 名前を変えたページの古いファイルが、記録のとおりなら、書き出しは控えを作らずに消す。
#[test]
fn the_old_file_of_a_renamed_page_as_it_was_written_goes_without_a_backup() {
    let dir = tempfile::tempdir().unwrap();
    let (a, _b) = two_devices(dir.path());
    let page = a.page_in("d/", "a").unwrap();
    a.rename_to_b(&page);

    a.export();

    assert!(!a.root.join(PAGE).exists());
    assert!(a.root.join("docs/d/b.md").exists());
    assert!(a.conflicts().is_empty(), "{:?}", a.conflicts());
}
