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

use crate::common::devices::{two_devices, Device};

const A_MD: &str = "docs/d/a.md";
const B_MD: &str = "docs/d/b.md";
const C_MD: &str = "docs/d/c.md";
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

// 相手が別のページへ動かした項目を、競合コピーが元のページへ戻しても、項目は、動かした先のページのファイルが届くと、元のIDのままそのページへ移る（ADR 110の「開発者が決めること」の2）。
// 本文は失われない。動かした端末では、その項目をトランスクルージョンしていた項目は、トランスクルージョンのまま残る。
#[test]
fn an_item_moved_away_that_a_copy_brings_back_goes_to_its_new_page_with_its_id() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = two_devices(dir.path());
    let pa = a.page_in("d/", "a").unwrap();
    let pb = a.doc("b");
    let x = a.add(&pa, "x");
    a.add(&pa, "y");
    let z = a.add(&pa, "z");
    a.add(&pb, "w");
    // An item of a third page shows x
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
    take(&b, B_MD, &a.on_disk(B_MD));

    for _ in 0..3 {
        b.export();
        pause();
        take(&a, A_MD, &b.on_disk(A_MD));
        take(&a, B_MD, &b.on_disk(B_MD));
        take(&a, C_MD, &b.on_disk(C_MD));
        a.export();
        pause();
        take(&b, A_MD, &a.on_disk(A_MD));
        take(&b, B_MD, &a.on_disk(B_MD));
        take(&b, C_MD, &a.on_disk(C_MD));
    }
    for d in [&a, &b] {
        // The move stands and nothing is lost
        assert_eq!(bodies(d, &pb), ["w", "x"]);
        // The x that the first copy made on A, with an id of its own (the open issue #1683)
        assert_eq!(bodies(d, &pa), ["x", "y", "z-B"]);
        // x has the id it had, on the page it moved to
        let moved = d.core.item_service.get_item_by_id(&x).unwrap();
        assert_eq!(moved.page_id, pb);
    }
    assert_eq!(rows(&a, &pa), rows(&b, &pa));
    assert_eq!(rows(&a, &pb), rows(&b, &pb));
    // The item that shows x goes on showing it on the device that moved x
    let shown = a.core.item_service.get_item_by_id(&t).unwrap();
    assert_eq!(shown.transclude_item_id, Some(x.clone()));
    // B deleted x when the file of A came without it, so its transclusion was undone before
    // the copy brought x back: the item holds the text of x as its own (as on main)
    let shown = b.core.item_service.get_item_by_id(&t).unwrap();
    assert_eq!(shown.body, "x");
    assert_eq!(shown.transclude_item_id, None);
}
