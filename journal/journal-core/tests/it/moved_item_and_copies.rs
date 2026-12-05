//! An item that a conflicted copy brings back to the page it was moved away from (ADR 110,
//! #1721). The walk is list D of the simulation of #1662:
//! `d0 moveto x b; d0 export; d1 body z; d1 export; d0 up; d1 up; d0 down <copy>;
//! d1 take a.md; d1 export; d0 take <copy>; d0 export; d1 take <copy>; d0 up; d1 up`,
//! made with the two-device helpers and a cloud folder played by hand.
//!
//! B takes in the file of A, which holds x no more, and deletes x. Its own conflicted copy
//! then brings x back to the page, as a copy does for any item that only the version that
//! lost holds. B cannot tell this x from an item that A never saw, so it keeps it when the
//! next file of A comes. The file of the page that x moved to then holds the id of an item
//! that, as far as B knows, no file of a page ever held, with a later date: the writer of
//! that file moved the item, so the item goes to that page with its id.

use std::time::Duration;

use hmtid::Hmtid;
use journal_core::domain::model::ItemPosition;

use serde_json::json;

use crate::common::devices::{two_devices, Device};
use crate::common::items::input;
use crate::common::pages::by_the_client;

const A_MD: &str = "docs/d/a.md";
const B_MD: &str = "docs/d/b.md";
const C_MD: &str = "docs/d/c.md";
const COPY1: &str = "docs/d/a (B's conflicted copy 2026-12-05).md";
const COPY2: &str = "docs/d/a (B's conflicted copy 2026-12-06).md";
const COPY_OF_B_MD: &str = "docs/d/b (A's conflicted copy 2026-12-05).md";

fn pause() {
    std::thread::sleep(Duration::from_millis(30));
}

/// The cloud brings a file into the folder of the device, which takes it in
fn take(d: &Device, rel: &str, content: &str) {
    let target = d.root.join(rel);
    std::fs::create_dir_all(target.parent().unwrap()).unwrap();
    std::fs::write(&target, content).unwrap();
    d.sync(rel);
    pause();
}

fn rows(d: &Device, page: &Hmtid) -> Vec<String> {
    d.core
        .page_service
        .get_page_items(page)
        .unwrap()
        .into_iter()
        .filter(|i| !i.body.is_empty())
        .map(|i| {
            let id = i.id.to_string();
            format!("{}:{}", &id[id.len() - 4..], i.body)
        })
        .collect()
}

fn bodies(d: &Device, page: &Hmtid) -> Vec<String> {
    let mut bodies = d.bodies(page);
    bodies.sort();
    bodies
}

/// Two devices in the walk, just before B takes in the file of the page that x moved to
struct Walk {
    _dir: tempfile::TempDir,
    a: Device,
    b: Device,
    /// The page that x left and the page it moved to
    pa: Hmtid,
    pb: Hmtid,
    x: Hmtid,
    /// An item of a third page that shows x
    t: Hmtid,
    /// The first conflicted copy: the file of page a that B wrote, with x as it was
    copy: String,
}

fn before_the_file_of_the_new_page() -> Walk {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = two_devices(dir.path());
    let pa = a.page_in("d/", "a").unwrap();
    let pb = a.doc("b");
    let x = a.add(&pa, "x #moved");
    a.core
        .item_service
        .create_item(&pa, &ItemPosition::After(x.clone()), 2, "k")
        .unwrap();
    a.add(&pa, "y");
    let z = a.add(&pa, "z");
    a.add(&pb, "w");
    a.ensure_defined("note");
    a.core
        .item_service
        .set_property(&x, "note", "text", "kept")
        .unwrap();
    let pc = a.doc("c");
    let t = a.add(&pc, "");
    a.core.item_service.set_transclusion(&t, &x).unwrap();
    b.receive(&a, A_MD);
    b.receive(&a, B_MD);
    b.receive(&a, C_MD);
    pause();

    a.core
        .item_service
        .move_items(std::slice::from_ref(&x), &pb, &ItemPosition::Last, None)
        .unwrap();
    pause();
    a.export();
    pause();
    b.write(&z, "z-B");
    pause();
    b.export();
    pause();
    // The upload of A wins: the file of B becomes the first conflicted copy
    let a_first = a.on_disk(A_MD);
    let b_first = b.on_disk(A_MD);

    take(&b, A_MD, &a_first);
    b.export();
    pause();
    let b_second = b.on_disk(A_MD);
    take(&a, COPY1, &b_first);
    a.export();
    pause();
    take(&b, COPY1, &b_first);
    // The upload of A wins again: the file of B becomes the second conflicted copy
    take(&a, COPY2, &b_second);
    a.export();
    pause();
    take(&b, A_MD, &a.on_disk(A_MD));
    Walk {
        _dir: dir,
        a,
        b,
        pa,
        pb,
        x,
        t,
        copy: b_first,
    }
}

/// How often B told its clients that the page changed, among the messages given
fn times_told(messages: &[serde_json::Value], page: &Hmtid) -> usize {
    messages
        .iter()
        .filter(|m| m["type"] == "pagesUpdated" && m["pageId"] == page.as_str())
        .count()
}

// 相手が別のページへ動かした項目を、競合コピーが元のページへ戻しても、項目は、動かした先のページのファイルが届くと、元のIDのままそのページへ移る（ADR 110の「開発者が決めること」の2）。
// 本文は失われない。動かした端末では、その項目をトランスクルージョンしていた項目は、トランスクルージョンのまま残る。
#[test]
fn an_item_moved_away_that_a_copy_brings_back_goes_to_its_new_page_with_its_id() {
    let w = before_the_file_of_the_new_page();
    let (a, b, pa, pb) = (&w.a, &w.b, &w.pa, &w.pb);
    take(b, B_MD, &a.on_disk(B_MD));

    for _ in 0..3 {
        b.export();
        pause();
        take(a, A_MD, &b.on_disk(A_MD));
        take(a, B_MD, &b.on_disk(B_MD));
        take(a, C_MD, &b.on_disk(C_MD));
        a.export();
        pause();
        take(b, A_MD, &a.on_disk(A_MD));
        take(b, B_MD, &a.on_disk(B_MD));
        take(b, C_MD, &a.on_disk(C_MD));
    }
    for d in [a, b] {
        // The move stands and nothing is lost
        assert_eq!(bodies(d, pb), ["w", "x #moved"]);
        // The x that the first copy made on A, with an id of its own (the open issue #1683)
        assert_eq!(bodies(d, pa), ["k", "x #moved", "y", "z-B"]);
        // x has the id it had, on the page it moved to
        let moved = d.core.item_service.get_item_by_id(&w.x).unwrap();
        assert_eq!(moved.page_id, *pb);
    }
    assert_eq!(rows(a, pa), rows(b, pa));
    assert_eq!(rows(a, pb), rows(b, pb));
    // The item that shows x goes on showing it on the device that moved x
    let shown = a.core.item_service.get_item_by_id(&w.t).unwrap();
    assert_eq!(shown.transclude_item_id, Some(w.x.clone()));
    // B deleted x when the file of A came without it, so its transclusion was undone before
    // the copy brought x back: the item holds the text of x as its own (as on main)
    let shown = b.core.item_service.get_item_by_id(&w.t).unwrap();
    assert_eq!(shown.body, "x #moved");
    assert_eq!(shown.transclude_item_id, None);
}

// 項目が別のページへ移ると、端末は、項目が出ていったページも変わったことを、画面に知らせる。
#[test]
fn the_clients_are_told_that_the_page_an_item_left_changed() {
    let w = before_the_file_of_the_new_page();
    let since = w.b.told.messages().len();

    take(&w.b, B_MD, &w.a.on_disk(B_MD));

    let told = &w.b.told.messages()[since..];
    assert_eq!(times_told(told, &w.pa), 1, "{told:?}");
    assert_eq!(times_told(told, &w.pb), 1, "{told:?}");
}

// 別のページへ移った項目は、検索では、移った先のページの項目として1回だけ見つかる。
#[test]
fn an_item_that_went_to_its_new_page_is_found_there_alone() {
    let w = before_the_file_of_the_new_page();

    take(&w.b, B_MD, &w.a.on_disk(B_MD));

    let found = w.b.core.journal.search_combined("moved", None).unwrap();
    let found = serde_json::to_value(found).unwrap();
    let pages: Vec<&str> = found["results"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["itemId"] == w.x.as_str())
        .map(|r| r["pageId"].as_str().unwrap())
        .collect();
    assert_eq!(pages, [w.pb.as_str()]);
}

// 別のページへ移った項目は、プロパティとタグを保つ。
#[test]
fn an_item_that_went_to_its_new_page_keeps_its_properties() {
    let w = before_the_file_of_the_new_page();

    take(&w.b, B_MD, &w.a.on_disk(B_MD));

    let item = w.b.core.journal.get_item(w.x.as_str()).unwrap().item;
    let item = serde_json::to_value(item).unwrap();
    assert_eq!(
        item["properties"],
        json!({ "note": "kept", "tags": ["moved"] })
    );
}

// 項目が出ていったページのファイルは、その項目を持っていない。端末の知るかぎり、そのファイルは項目を持ったことがないからである。書き出しても持たない。
#[test]
fn the_file_of_the_page_an_item_left_does_not_hold_the_item() {
    let w = before_the_file_of_the_new_page();
    assert!(!w.b.on_disk(A_MD).contains(w.x.as_str()));

    take(&w.b, B_MD, &w.a.on_disk(B_MD));
    w.b.export();

    assert!(!w.b.on_disk(A_MD).contains(w.x.as_str()));
    assert!(w.b.on_disk(B_MD).contains(w.x.as_str()));
}

/// Two devices with x on page a and w on page b, and an item k of page a one level below x.
/// B then deletes x and k and makes them again, as an undo does: the rows are new, so no file
/// of a page held them as far as B knows, and B has not written the page yet.
struct Undone {
    _dir: tempfile::TempDir,
    a: Device,
    b: Device,
    pa: Hmtid,
    pb: Hmtid,
    x: Hmtid,
    k: Hmtid,
    /// The item of page a before x, at the level of x
    first: Hmtid,
}

fn an_item_made_again_by_an_undo() -> Undone {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = two_devices(dir.path());
    let pa = a.page_in("d/", "a").unwrap();
    let pb = a.doc("b");
    let before_x = a.core.page_service.get_page_items(&pa).unwrap()[0]
        .id
        .clone();
    let x = a.add(&pa, "x");
    let k = a
        .core
        .item_service
        .create_item(&pa, &ItemPosition::After(x.clone()), 2, "k")
        .unwrap()
        .id;
    a.add(&pb, "w");
    b.receive(&a, A_MD);
    b.receive(&a, B_MD);
    pause();

    b.delete(&k);
    b.delete(&x);
    let again = json!({ "ops": [
        {
            "op": "restore", "id": x.as_str(), "pageId": pa.as_str(),
            "position": format!("after:{before_x}"), "level": 1, "body": "x",
        },
        {
            "op": "restore", "id": k.as_str(), "pageId": pa.as_str(),
            "position": format!("after:{x}"), "level": 2, "body": "k",
        },
    ] });
    b.core
        .journal
        .apply_batch(input(again), &by_the_client())
        .unwrap();
    Undone {
        _dir: dir,
        a,
        b,
        pa,
        pb,
        x,
        k,
        first: before_x,
    }
}

impl Undone {
    /// A moves x to page b and writes; B takes in the file of page b
    fn a_moves_x_and_b_takes_the_file(&self) {
        self.a
            .core
            .item_service
            .move_items(
                std::slice::from_ref(&self.x),
                &self.pb,
                &ItemPosition::Last,
                None,
            )
            .unwrap();
        self.a.export();
        take(&self.b, B_MD, &self.a.on_disk(B_MD));
    }

    fn page_of_x_on_b(&self) -> Hmtid {
        let x = self.b.core.item_service.get_item_by_id(&self.x).unwrap();
        x.page_id
    }
}

// 元に戻すで作り直した項目も、どのページのファイルにもあったことがない。相手がそのあとで項目を別のページへ動かしたなら、項目は、後の変更に従って、そのページへ移る。
#[test]
fn an_item_made_again_by_an_undo_goes_to_the_page_the_other_device_moved_it_to_later() {
    let w = an_item_made_again_by_an_undo();
    w.a.acts_after(&w.b);

    w.a_moves_x_and_b_takes_the_file();

    assert_eq!(w.page_of_x_on_b(), w.pb);
    assert_eq!(bodies(&w.b, &w.pa), ["k"]);
    assert_eq!(bodies(&w.b, &w.pb), ["w", "x"]);
}

// 項目が出ていったページでは、その項目の下にあった項目は、もうその項目の子ではない。階層のとおり、前にある項目の子になる。
#[test]
fn an_item_below_the_item_that_left_the_page_is_its_child_no_more() {
    let w = an_item_made_again_by_an_undo();
    w.a.acts_after(&w.b);
    let k = w.b.core.item_service.get_item_by_id(&w.k).unwrap();
    assert_eq!(k.parent_item_id, Some(w.x.clone()));

    w.a_moves_x_and_b_takes_the_file();

    // k is below the item before it now, as the levels of the page say
    let k = w.b.core.item_service.get_item_by_id(&w.k).unwrap();
    assert_eq!(k.parent_item_id, Some(w.first.clone()));
}

// 相手が項目を動かしたのが、元に戻すより前なら、項目は動かない。動かした先のページの項目は、新しいIDになる（#1683と同じ形で、この変更の前と同じ）。
#[test]
fn an_item_made_again_by_an_undo_stays_when_the_other_device_moved_it_before() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = two_devices(dir.path());
    let pa = a.page_in("d/", "a").unwrap();
    let pb = a.doc("b");
    let x = a.add(&pa, "x");
    a.add(&pb, "w");
    b.receive(&a, A_MD);
    b.receive(&a, B_MD);
    pause();
    a.core
        .item_service
        .move_items(std::slice::from_ref(&x), &pb, &ItemPosition::Last, None)
        .unwrap();
    a.export();
    b.acts_after(&a);
    b.delete(&x);
    let again = json!({ "ops": [{
        "op": "restore", "id": x.as_str(), "pageId": pa.as_str(),
        "position": "first", "level": 1, "body": "x",
    }] });
    b.core
        .journal
        .apply_batch(input(again), &by_the_client())
        .unwrap();

    take(&b, B_MD, &a.on_disk(B_MD));

    assert_eq!(b.core.item_service.get_item_by_id(&x).unwrap().page_id, pa);
    assert_eq!(bodies(&b, &pa), ["x"]);
    assert_eq!(bodies(&b, &pb), ["w", "x"]);
}

// 人が、項目の行を、別のページのファイルへ手で写しても、項目は動かない。写した行は項目の日付を保つので、後の変更ではない。
#[test]
fn a_line_copied_by_hand_into_the_file_of_another_page_does_not_take_the_item() {
    let w = an_item_made_again_by_an_undo();
    let line =
        w.a.on_disk(A_MD)
            .lines()
            .find(|l| l.contains(w.x.as_str()))
            .unwrap()
            .to_string();
    let by_hand = format!("{}\n{line}\nx\n", w.b.on_disk(B_MD));

    take(&w.b, B_MD, &by_hand);

    assert_eq!(w.page_of_x_on_b(), w.pa);
    assert_eq!(bodies(&w.b, &w.pa), ["k", "x"]);
    assert_eq!(bodies(&w.b, &w.pb), ["w", "x"]);
}

// 人が、競合コピーが戻した項目の行を、競合コピーから別のページのファイルへ手で写しても、項目は動かない。写した行の日付は、項目の日付と同じである。
#[test]
fn a_line_copied_by_hand_from_the_conflicted_copy_does_not_take_the_item_it_brought_back() {
    let w = before_the_file_of_the_new_page();
    let line = w.copy.lines().find(|l| l.contains(w.x.as_str())).unwrap();
    let by_hand = format!("{}\n{line}\nx #moved\n", w.b.on_disk(B_MD));

    take(&w.b, B_MD, &by_hand);

    let x = w.b.core.item_service.get_item_by_id(&w.x).unwrap();
    assert_eq!(x.page_id, w.pa);
    assert_eq!(bodies(&w.b, &w.pb), ["w", "x #moved"]);
}

// この端末でプロパティを付けた項目は、相手が動かした先のページへ移らない。この端末のプロパティは残る。
// 項目を取ると、プロパティは届いたファイルのとおりになり、この端末で付けた値が控えなしで失われる。
#[test]
fn an_item_given_a_property_here_is_not_taken_by_the_page_it_was_moved_to() {
    let w = an_item_made_again_by_an_undo();
    w.b.ensure_defined("note");
    w.b.core
        .item_service
        .set_property(&w.x, "note", "text", "here")
        .unwrap();
    w.a.acts_after(&w.b);

    w.a_moves_x_and_b_takes_the_file();

    let item = w.b.core.journal.get_item(w.x.as_str()).unwrap().item;
    let item = serde_json::to_value(item).unwrap();
    assert_eq!(item["pageId"], w.pa.as_str());
    assert_eq!(item["properties"], json!({"note": "here"}));
    assert_eq!(bodies(&w.b, &w.pb), ["w", "x"]);
}

// 競合コピーは、別のページの項目を取らない。競合コピーは、ページのファイルではない。
#[test]
fn a_conflicted_copy_does_not_take_an_item_of_another_page() {
    let w = an_item_made_again_by_an_undo();
    w.a.acts_after(&w.b);
    w.a.core
        .item_service
        .move_items(std::slice::from_ref(&w.x), &w.pb, &ItemPosition::Last, None)
        .unwrap();
    w.a.export();

    take(&w.b, COPY_OF_B_MD, &w.a.on_disk(B_MD));

    assert_eq!(w.page_of_x_on_b(), w.pa);
    assert_eq!(bodies(&w.b, &w.pa), ["k", "x"]);
    assert_eq!(bodies(&w.b, &w.pb), ["w", "x"]);
}

// ページのファイルにあった項目を、この端末で編集し、まだ書き出していないとき、相手がそのあとで項目を別のページへ動かしても、項目は動かない。この端末の編集は残る。
// 「ファイルにあったことがない」の代わりに「ファイルにあったときと日付が違う」で項目を取ると、ここで編集が控えなしで失われる。
// その形では、全ケース表の1640回のうち10回（移動と編集が同時の行）で、編集か移動が失われた。
#[test]
fn an_item_edited_here_is_not_taken_by_the_page_the_other_device_moved_it_to() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = two_devices(dir.path());
    let pa = a.page_in("d/", "a").unwrap();
    let pb = a.doc("b");
    let x = a.add(&pa, "x");
    a.add(&pb, "w");
    b.receive(&a, A_MD);
    b.receive(&a, B_MD);
    pause();
    b.write(&x, "x-B");
    a.acts_after(&b);
    a.core
        .item_service
        .move_items(std::slice::from_ref(&x), &pb, &ItemPosition::Last, None)
        .unwrap();
    a.export();

    take(&b, B_MD, &a.on_disk(B_MD));

    assert_eq!(b.core.item_service.get_item_by_id(&x).unwrap().page_id, pa);
    assert_eq!(bodies(&b, &pa), ["x-B"]);
    assert_eq!(bodies(&b, &pb), ["w", "x"]);
}

fn in_file_date(d: &Device, item: &Hmtid) -> Option<i64> {
    let conn = d.core.db.conn().unwrap();
    conn.query_row(
        "SELECT in_file_date FROM items WHERE id = ?1",
        [item.as_str()],
        |row| row.get(0),
    )
    .unwrap()
}

// この端末で編集した項目を、競合コピーが戻したあと、相手がその項目を動かした先のページのファイルが来ても、項目は動かない。この端末の編集は残る。
// 項目は「ファイルにあったことがない」ように見えるが、本文がファイルのものと違う。項目を取ると、編集が控えなしで失われる（シミュレーションの列E、F、G、H）。
#[test]
fn an_item_edited_here_that_a_copy_brought_back_is_not_taken_by_the_page_it_was_moved_to() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = two_devices(dir.path());
    let pa = a.page_in("d/", "a").unwrap();
    let pb = a.doc("b");
    a.add(&pa, "x");
    let w = a.add(&pb, "w");
    a.add(&pb, "v");
    b.receive(&a, A_MD);
    b.receive(&a, B_MD);
    pause();
    a.write(&w, "w-A");
    pause();
    b.core
        .item_service
        .move_items(std::slice::from_ref(&w), &pa, &ItemPosition::Last, None)
        .unwrap();
    pause();
    b.export();
    pause();
    a.export();
    pause();
    assert!(in_file_date(&a, &w).is_some());
    // The upload of B wins: the file of A becomes a conflicted copy
    let of_a = a.on_disk(B_MD);
    take(&a, B_MD, &b.on_disk(B_MD));
    assert_eq!(bodies(&a, &pb), ["v"]);
    take(&a, COPY_OF_B_MD, &of_a);
    assert_eq!(bodies(&a, &pb), ["v", "w-A"]);
    assert_eq!(in_file_date(&a, &w), None);

    take(&a, A_MD, &b.on_disk(A_MD));

    assert_eq!(a.core.item_service.get_item_by_id(&w).unwrap().page_id, pb);
    assert_eq!(bodies(&a, &pb), ["v", "w-A"]);
    assert_eq!(bodies(&a, &pa), ["w", "x"]);
}
