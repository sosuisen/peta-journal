//! What the rule of #1721 costs: an item that a conflicted copy brings back is kept, though
//! the other device moved it away. The walk is list D of the simulation of #1662:
//! `d0 moveto x b; d0 export; d1 body z; d1 export; d0 up; d1 up; d0 down <copy>;
//! d1 take a.md; d1 export; d0 take <copy>; d0 export; d1 take <copy>; d0 up; d1 up`,
//! made with the two-device helpers and a cloud folder played by hand.
//!
//! B takes in the file of A, which holds x no more, and deletes x. Its own conflicted copy
//! then brings x back to the page, as a copy does for any item that only the version that
//! lost holds. B cannot tell this x from an item that A never saw (the five walks of
//! `verify_1662_walk`), so it keeps it when the next file of A comes. No text is lost: the
//! page that x left holds x once more than on main, and x on the page it moved to has a new
//! id (an id is not taken from another page: #1683).

use std::time::Duration;

use hmtid::Hmtid;
use journal_core::domain::model::ItemPosition;

use crate::common::devices::{two_devices, Device};

const A_MD: &str = "docs/d/a.md";
const B_MD: &str = "docs/d/b.md";
const COPY1: &str = "docs/d/a (B's conflicted copy 2026-12-05).md";
const COPY2: &str = "docs/d/a (B's conflicted copy 2026-12-06).md";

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

// 相手が別のページへ動かした項目を、競合コピーが元のページへ戻すと、その項目は残る。
// 本文は失われない。元のページに、本文の同じ項目が main より1つ多く残る（#1721 の決まりの費用）。
#[test]
fn an_item_moved_away_that_a_copy_brings_back_stays_as_one_more_copy_of_its_text() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = two_devices(dir.path());
    let pa = a.page_in("d/", "a").unwrap();
    let pb = a.doc("b");
    let x = a.add(&pa, "x");
    a.add(&pa, "y");
    let z = a.add(&pa, "z");
    a.add(&pb, "w");
    b.receive(&a, A_MD);
    b.receive(&a, B_MD);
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
    take(&b, B_MD, &a.on_disk(B_MD));

    for _ in 0..3 {
        b.export();
        pause();
        take(&a, A_MD, &b.on_disk(A_MD));
        take(&a, B_MD, &b.on_disk(B_MD));
        a.export();
        pause();
        take(&b, A_MD, &a.on_disk(A_MD));
        take(&b, B_MD, &a.on_disk(B_MD));
    }
    for d in [&a, &b] {
        // The move stands and nothing is lost
        assert_eq!(bodies(d, &pb), ["w", "x"]);
        // main ends with one x here, from the first copy on A. The second is the x that the
        // copy brought back on B: the cost of keeping what no file of the page held
        assert_eq!(bodies(d, &pa), ["x", "x", "y", "z-B"]);
    }
    assert_eq!(rows(&a, &pa), rows(&b, &pa));
    assert_eq!(rows(&a, &pb), rows(&b, &pb));
}
