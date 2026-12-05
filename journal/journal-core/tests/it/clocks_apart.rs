//! Two devices whose clocks are apart: a device dates what it changes after the dates it
//! read from the other device, so what it changes after it took in a change is the newer of
//! the two (ADR 105). The tests here do not say which device acts later with `acts_after`:
//! the device knows it from what it took in.

use hmtid::Hmtid;
use journal_core::clock::{Clock, RISE_LIMIT_MILLIS};
use journal_core::infrastructure::export::definitions_file::DEFINITIONS_FILE;
use journal_core::infrastructure::export::import_service::Outcome;

use crate::common::devices::{a_ahead_millis, a_back_millis, two_devices, Device, ATLAS};
use crate::item_merge::dated;

const PAGE: &str = "docs/d/a.md";

/// How far the clock of A is ahead of the clock of B in the tests of a change that stays:
/// three seconds, five minutes, and one millisecond less than the limit
const AHEAD: [i64; 3] = [3_000, 300_000, RISE_LIMIT_MILLIS - 1];

struct Devices {
    _dir: tempfile::TempDir,
    a: Device,
    b: Device,
    page: Hmtid,
    x: Hmtid,
    y: Hmtid,
}

/// Two devices that both hold the items x and y of the page a. The clock of A is then put
/// ahead of the clock of B by the milliseconds given, whatever a run by hand put them apart
/// by
fn a_ahead_by(millis: i64) -> Devices {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = two_devices(dir.path());
    let page = a.page_in("d/", "a").unwrap();
    let x = a.add(&page, "x");
    let y = a.add(&page, "y");
    b.receive(&a, PAGE);
    put_a_ahead_by(millis, &a, &b);
    Devices {
        _dir: dir,
        a,
        b,
        page,
        x,
        y,
    }
}

/// Puts the clock of A ahead of the clock of B by the milliseconds given. No clock goes back: the dates of a device never do.
fn put_a_ahead_by(millis: i64, a: &Device, b: &Device) {
    let more = millis - a_ahead_millis() + a_back_millis();
    a.clock.advance(more.max(0));
    b.clock.advance((-more).max(0));
}

impl Device {
    /// How far the dates the device gives are ahead of its own clock
    fn dates_ahead_by(&self) -> i64 {
        self.core.db.now_millis() - self.clock.now_millis()
    }

    /// Whether the dates of the device are no further ahead of its clock than they were at
    /// the time given, when it had not read the dates yet that the test is about
    fn dates_are_no_further_ahead_than(&self, before: i64) -> bool {
        self.dates_ahead_by() < before.max(0) + 1_000
    }

    fn date_of(&self, item_id: &Hmtid) -> i64 {
        let item = self.core.item_service.get_item_by_id(item_id).unwrap();
        item.modified_date
    }
}

// 時計の遅れた端末が、相手の編集を取り込んだあとで同じ項目を編集すると、その編集が両方に残る。遅れた端末のファイルが先に届く場合。
#[test]
fn an_edit_after_taking_in_the_edit_of_a_device_ahead_stays_when_its_file_comes_first() {
    for ahead in AHEAD {
        let d = a_ahead_by(ahead);
        d.a.write(&d.y, "y from A");
        d.b.receive(&d.a, PAGE);

        d.b.write(&d.y, "y from B");
        d.a.receive(&d.b, PAGE);
        d.b.receive(&d.a, PAGE);

        assert_eq!(d.a.bodies(&d.page), ["x", "y from B"], "{ahead}");
        assert_eq!(d.b.bodies(&d.page), ["x", "y from B"], "{ahead}");
        assert!(d.a.conflicts().is_empty() && d.b.conflicts().is_empty());
    }
}

// 同じ場面で、進んだ端末の別の書き出しが先に届いても、遅れた端末の編集が両方に残る。
#[test]
fn an_edit_after_taking_in_the_edit_of_a_device_ahead_stays_when_the_other_file_comes_first() {
    for ahead in AHEAD {
        let d = a_ahead_by(ahead);
        d.a.write(&d.y, "y from A");
        d.b.receive(&d.a, PAGE);

        d.b.write(&d.y, "y from B");
        d.a.write(&d.x, "x from A");
        d.b.receive(&d.a, PAGE);
        d.a.receive(&d.b, PAGE);

        assert_eq!(d.a.bodies(&d.page), ["x from A", "y from B"], "{ahead}");
        assert_eq!(d.b.bodies(&d.page), ["x from A", "y from B"], "{ahead}");
        assert!(d.a.conflicts().is_empty() && d.b.conflicts().is_empty());
    }
}

// 時計の遅れた端末が、相手の編集を取り込んだあとでその項目を消すと、項目は両方で消えたままになる。
#[test]
fn a_deletion_after_taking_in_the_edit_of_a_device_ahead_stays_on_both() {
    for ahead in AHEAD {
        let d = a_ahead_by(ahead);
        d.a.write(&d.y, "y from A");
        d.b.receive(&d.a, PAGE);

        d.b.delete(&d.y);
        d.a.receive(&d.b, PAGE);
        d.b.receive(&d.a, PAGE);

        assert_eq!(d.a.bodies(&d.page), ["x"], "{ahead}");
        assert_eq!(d.b.bodies(&d.page), ["x"], "{ahead}");
        assert!(d.a.conflicts().is_empty() && d.b.conflicts().is_empty());
    }
}

// 時計の進んだ端末が項目を消すと、その項目を取り込んでいた遅れた端末でも消える。
#[test]
fn a_deletion_by_a_device_ahead_takes_the_item_from_the_device_behind() {
    for ahead in AHEAD {
        let d = a_ahead_by(ahead);
        d.a.write(&d.y, "y from A");
        d.b.receive(&d.a, PAGE);

        d.a.delete(&d.y);
        d.b.receive(&d.a, PAGE);

        assert_eq!(d.b.bodies(&d.page), ["x"], "{ahead}");
        assert!(d.b.conflicts().is_empty());
    }
}

// 時計の遅れた端末が、相手の足した定義を取り込んだあとでその定義を消すと、定義は両方で消えたままになる。
#[test]
fn a_definition_deleted_after_taking_it_in_from_a_device_ahead_stays_deleted_on_both() {
    for ahead in AHEAD {
        let d = a_ahead_by(ahead);
        d.a.define("level_n", "number", true);
        d.b.receive(&d.a, DEFINITIONS_FILE);

        d.b.undefine("level_n");
        d.a.receive(&d.b, DEFINITIONS_FILE);
        d.b.receive(&d.a, DEFINITIONS_FILE);

        assert_eq!(d.a.definition("level_n"), None, "{ahead}");
        assert_eq!(d.b.definition("level_n"), None, "{ahead}");
    }
}

// 時計の遅れた端末が、相手の消した定義を取り込んだあとで同じキーを定義し直すと、定義は両方に残る。
#[test]
fn a_definition_added_again_after_taking_in_its_deletion_by_a_device_ahead_stays_on_both() {
    for ahead in AHEAD {
        let d = a_ahead_by(ahead);
        d.a.define("level_n", "number", true);
        d.b.receive(&d.a, DEFINITIONS_FILE);
        d.a.undefine("level_n");
        d.b.receive(&d.a, DEFINITIONS_FILE);

        d.b.define("level_n", "number", false);
        d.a.receive(&d.b, DEFINITIONS_FILE);
        d.b.receive(&d.a, DEFINITIONS_FILE);

        let defined = Some(("number".to_string(), false));
        assert_eq!(d.a.definition("level_n"), defined, "{ahead}");
        assert_eq!(d.b.definition("level_n"), defined, "{ahead}");
    }
}

// アトラスのカードも同じ。時計の遅れた端末が、相手の編集を取り込んだあとでしたカードの編集は、両方に残る。
#[test]
fn an_edit_of_a_card_after_taking_in_the_edit_of_a_device_ahead_stays_on_both() {
    for ahead in AHEAD {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = two_devices(dir.path());
        let atlas = a.atlas_id();
        let card = a.add(&atlas, "[[d/c1]]");
        b.receive(&a, ATLAS);
        put_a_ahead_by(ahead, &a, &b);
        a.write(&card, "[[d/c1-from-a]]");
        b.receive(&a, ATLAS);

        b.write(&card, "[[d/c1-from-b]]");
        a.receive(&b, ATLAS);
        b.receive(&a, ATLAS);

        assert_eq!(a.bodies(&atlas), ["[[d/c1-from-b]]"], "{ahead}");
        assert_eq!(b.bodies(&atlas), ["[[d/c1-from-b]]"], "{ahead}");
    }
}

// conflicted copyから取り込んだ日付も、時計は覚える。コピーを取り込んだあとの編集は、進んだ端末の版に勝つ。
#[test]
fn an_edit_after_taking_in_a_copy_of_a_device_ahead_stays_on_both() {
    for ahead in AHEAD {
        let d = a_ahead_by(ahead);
        d.a.write(&d.y, "y from A");
        let version_of_a = d.a.file(PAGE);
        let copy = "docs/d/a (PC's conflicted copy 2026-11-05).md";
        std::fs::write(d.b.root.join(copy), &version_of_a).unwrap();
        assert_eq!(d.b.sync(copy), Outcome::Imported);
        assert_eq!(d.b.bodies(&d.page), ["x", "y from A"]);

        d.b.write(&d.y, "y from B");
        d.a.receive(&d.b, PAGE);

        assert_eq!(d.a.bodies(&d.page), ["x", "y from B"], "{ahead}");
    }
}

// settings/properties.jsonのconflicted copyから取り込んだ日付も、時計は覚える。
#[test]
fn a_definition_deleted_after_taking_it_in_from_a_copy_of_a_device_ahead_stays_deleted() {
    for ahead in AHEAD {
        let d = a_ahead_by(ahead);
        d.a.define("level_n", "number", true);
        d.b.define("owner", "text", true);
        let copy = "settings/properties (PC's conflicted copy 2026-11-15).json";
        d.a.export();
        std::fs::copy(d.a.root.join(DEFINITIONS_FILE), d.b.root.join(copy)).unwrap();
        assert_eq!(d.b.sync(copy), Outcome::Imported);

        d.b.undefine("level_n");
        d.a.receive(&d.b, DEFINITIONS_FILE);

        assert_eq!(d.a.definition("level_n"), None, "{ahead}");
    }
}

// 取り込んだあと、遅れた端末が付ける日付は、取り込んだ項目の日付より後になる。別の項目に付ける日付も同じ。
#[test]
fn a_device_behind_dates_what_it_changes_after_the_dates_it_took_in() {
    let d = a_ahead_by(300_000);
    d.a.write(&d.y, "y from A");
    d.b.receive(&d.a, PAGE);

    d.b.write(&d.x, "x from B");

    assert!(d.b.date_of(&d.x) > d.a.date_of(&d.y));
    assert!(d.b.date_of(&d.x) <= d.a.date_of(&d.y) + 10);
}

// ページの日付（フロントマターのmodified）だけが先でも、時計はその日付を覚える。
#[test]
fn the_date_of_the_page_in_a_file_is_followed_as_the_dates_of_its_items_are() {
    let d = a_ahead_by(0);
    let written = d.a.file(PAGE);
    let page_date = d.b.clock.now_millis() + 300_000;
    let file = regex::Regex::new(r"(?m)^modified: .*$")
        .unwrap()
        .replace(&written, format!("modified: {}", format_date(page_date)))
        .into_owned();
    assert_ne!(file, written);
    std::fs::write(d.b.root.join(PAGE), file).unwrap();

    d.b.sync(PAGE);

    assert!(d.b.core.db.now_millis() > page_date);
}

fn format_date(millis: i64) -> String {
    journal_core::infrastructure::export::export_service::format_instant(millis)
}

// 項目の日付だけが先でも、時計はその日付を覚える。
#[test]
fn the_date_of_an_item_in_a_file_is_followed_when_the_date_of_the_page_is_older() {
    let d = a_ahead_by(0);
    let written = d.a.file(PAGE);
    let item_date = d.b.clock.now_millis() + 300_000;
    let file = regex::Regex::new(r#" modified="[^"]*""#)
        .unwrap()
        .replace_all(
            &written,
            format!(r#" modified="{}""#, format_date(item_date)),
        )
        .into_owned();
    assert_ne!(file, written);
    std::fs::write(d.b.root.join(PAGE), file).unwrap();

    d.b.sync(PAGE);

    assert!(d.b.core.db.now_millis() > item_date);
}

// 上限（今 + 10分）より後の日付は無視する。取り込んだ端末の日付は、自分の時計のままで、10分先にもならない。
#[test]
fn a_date_past_the_limit_does_not_move_the_dates_of_the_device_that_reads_it() {
    for ahead in [RISE_LIMIT_MILLIS + 60_000, 86_400_000, 365 * 86_400_000] {
        let d = a_ahead_by(ahead);
        d.a.write(&d.y, "y from A");
        let before = d.b.dates_ahead_by();

        d.b.receive(&d.a, PAGE);

        assert_eq!(d.b.bodies(&d.page), ["x", "y from A"]);
        assert!(d.b.dates_are_no_further_ahead_than(before), "{ahead}");
    }
}

// 定義のファイルの、上限より後の日付も無視する。
#[test]
fn a_date_of_a_definition_past_the_limit_does_not_move_the_dates_of_the_device() {
    let d = a_ahead_by(RISE_LIMIT_MILLIS + 60_000);
    d.a.define("level_n", "number", true);
    let before = d.b.dates_ahead_by();

    d.b.receive(&d.a, DEFINITIONS_FILE);

    assert!(d.b.definition("level_n").is_some());
    assert!(d.b.dates_are_no_further_ahead_than(before));
}

// 1つのファイルに上限の内の日付と外の日付があれば、内の日付だけを覚える。
#[test]
fn a_date_inside_the_limit_is_followed_when_another_date_of_the_file_is_past_it() {
    let d = a_ahead_by(300_000);
    d.a.write(&d.x, "x from A");
    let near = d.a.date_of(&d.x);
    d.a.clock.advance(3_600_000);
    d.a.write(&d.y, "y from A");

    d.b.receive(&d.a, PAGE);

    let ahead = d.b.dates_ahead_by();
    assert!(d.b.core.db.now_millis() > near);
    assert!(ahead < RISE_LIMIT_MILLIS, "{ahead}");
}

// 限界：10分より大きく遅れた端末の、取り込んだあとの編集は、今までと同じく負ける（ADR 105の決定2）。
#[test]
fn an_edit_by_a_device_more_than_ten_minutes_behind_still_loses() {
    let d = a_ahead_by(RISE_LIMIT_MILLIS + 60_000);
    d.a.write(&d.y, "y from A");
    d.b.receive(&d.a, PAGE);

    d.b.write(&d.y, "y from B");
    d.a.receive(&d.b, PAGE);
    d.b.receive(&d.a, PAGE);

    assert_eq!(d.a.bodies(&d.page), ["x", "y from A"]);
    assert_eq!(d.b.bodies(&d.page), ["x", "y from A"]);
}

// 時計の遅れた端末を再起動しても、取り込んだ日付を忘れない。再起動のあとの編集も、両方に残る。
#[test]
fn an_edit_after_a_restart_still_stays_against_the_edit_of_a_device_ahead() {
    for ahead in AHEAD {
        let d = a_ahead_by(ahead);
        d.a.write(&d.y, "y from A");
        d.b.receive(&d.a, PAGE);
        let b = d.b.started_again();

        b.write(&d.y, "y from B");
        d.a.receive(&b, PAGE);
        b.receive(&d.a, PAGE);

        assert_eq!(d.a.bodies(&d.page), ["x", "y from B"], "{ahead}");
        assert_eq!(b.bodies(&d.page), ["x", "y from B"], "{ahead}");
    }
}

// 定義の日付も、再起動のあとで忘れない。
#[test]
fn a_definition_deleted_after_a_restart_stays_deleted_against_a_device_ahead() {
    let d = a_ahead_by(300_000);
    d.a.define("level_n", "number", true);
    d.b.receive(&d.a, DEFINITIONS_FILE);
    let b = d.b.started_again();

    b.undefine("level_n");
    d.a.receive(&b, DEFINITIONS_FILE);

    assert_eq!(d.a.definition("level_n"), None);
}

// DBに上限より後の日付があっても、再起動した端末はその日付から始めない。
#[test]
fn a_restart_does_not_start_from_a_date_past_the_limit() {
    let d = a_ahead_by(3_600_000);
    d.a.write(&d.y, "y from A");
    d.b.receive(&d.a, PAGE);
    assert_eq!(d.b.bodies(&d.page), ["x", "y from A"]);
    let before = d.b.dates_ahead_by();

    let b = d.b.started_again();

    assert!(b.dates_are_no_further_ahead_than(before));
}

// 手で書いた遠い未来の日付も、取り込んだ端末の日付を動かさない。
#[test]
fn a_date_written_by_hand_far_ahead_does_not_move_the_dates_of_the_device() {
    let d = a_ahead_by(0);
    let far = d.b.clock.now_millis() + 365 * 86_400_000;
    let file = dated(&d.a.file(PAGE).replace("\ny\n", "\ny by hand\n"), far);
    std::fs::write(d.b.root.join(PAGE), file).unwrap();
    let before = d.b.dates_ahead_by();

    d.b.sync(PAGE);

    assert_eq!(d.b.bodies(&d.page), ["x", "y by hand"]);
    assert!(d.b.dates_are_no_further_ahead_than(before));
}

// 1日や1年進んだ時計は広がらない。そのファイルを読んだ端末の日付も、その端末のファイルを読んだ3台目の日付も、読む前より先には進まない。
#[test]
fn a_clock_far_ahead_does_not_spread_to_the_devices_that_read_its_files() {
    for ahead in [86_400_000, 365 * 86_400_000] {
        let d = a_ahead_by(ahead);
        d.a.write(&d.y, "y from A");
        let before = d.b.dates_ahead_by();
        d.b.receive(&d.a, PAGE);
        d.b.write(&d.x, "x from B");

        let c = Device::new_on_the_folder_of(&d._dir.path().join("c"), &d.b);
        c.scan();
        let z = c.add(&d.page, "z from C");

        assert_eq!(c.bodies(&d.page), ["x from B", "y from A", "z from C"]);
        assert!(d.b.dates_are_no_further_ahead_than(before), "{ahead}");
        // C follows the dates of B as far as they were ahead of the clock of C before B read
        // the file of A, and no further: a run by hand may put the clocks of A and B apart
        let near = before.max(0) + (d.b.clock.now_millis() - c.clock.now_millis()).max(0);
        assert!(c.dates_are_no_further_ahead_than(near), "{ahead}");
        assert!(
            c.date_of(&z) < c.clock.now_millis() + near + 1_000,
            "{ahead}"
        );
        assert!(d.b.date_of(&d.x) < d.b.clock.now_millis() + before.max(0) + 1_000);
    }
}
