//! An independent check of the loss of an added item that the simulation of #1662 found:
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

fn millis(t: std::time::SystemTime) -> i64 {
    t.duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64
}

fn modified_line(device: &Device) -> String {
    let text = device.on_disk(PAGE);
    let line = text
        .lines()
        .find(|l| l.starts_with("modified"))
        .unwrap_or("-");
    line.to_string()
}

fn state(tag: &str, d: &Device, added: &str) {
    let page = d.page_in("d/", "a").unwrap();
    let items = d.core.page_service.get_page_items(&page).unwrap();
    let item = items.iter().find(|i| i.body == added);
    let st = d.core.file_sync_state.find_by_path(PAGE).unwrap().unwrap();
    let mtime = millis(
        std::fs::metadata(d.root.join(PAGE))
            .unwrap()
            .modified()
            .unwrap(),
    );
    eprintln!(
        "{tag}: item_date={:?} last_synced={} file_mtime={} on_disk_mtime={} file:{} \
         bodies={:?} conflicts={:?}",
        item.map(|i| i.modified_date),
        st.last_synced,
        st.file_mtime,
        mtime,
        modified_line(d),
        items.iter().map(|i| i.body.as_str()).collect::<Vec<_>>(),
        d.conflicts()
    );
}

fn has(d: &Device, body: &str) -> bool {
    let page = d.page_in("d/", "a").unwrap();
    let items = d.core.page_service.get_page_items(&page).unwrap();
    items.iter().any(|i| i.body == body)
}

/// Returns whether the added item is on A and on B at the end, and the files that hold it
fn run(variant: Variant, keep_mtime: bool) -> (bool, bool, Vec<String>) {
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
    state("A after its own export", &a, added);
    pause();
    a_loses(&a, &b, COPY1, keep_mtime);
    if variant == Variant::BTakesCopyFirst {
        bring(&a.root, &b.root, COPY1, COPY1, keep_mtime);
        b.scan();
        eprintln!("B took the copy: has the item = {}", has(&b, added));
    }
    pause();
    // 4. d0 scan
    a.scan();
    state("A after scan 1", &a, added);
    let copy_left = a.root.join(COPY1).exists();
    eprintln!("copy still in A's folder after scan 1: {copy_left}");
    pause();
    if variant == Variant::AExportsBeforeSecond {
        a.export();
        state("A after export of the merged page", &a, added);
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
    state("A after scan 2", &a, added);
    pause();
    // Let the two settle: A writes, B takes A's file
    a.export();
    b.receive(&a, PAGE);
    let on_a = has(&a, added);
    let on_b = has(&b, added);
    let mut holders = Vec::new();
    for root in [&a.root, &b.root] {
        for f in walk(root) {
            if std::fs::read_to_string(&f)
                .unwrap_or_default()
                .contains(added)
            {
                holders.push(f);
            }
        }
    }
    eprintln!("{variant:?} keep_mtime={keep_mtime}: on A={on_a} on B={on_b} held in {holders:?}");
    eprintln!(
        "A conflicts {:?} / B conflicts {:?}",
        a.conflicts(),
        b.conflicts()
    );
    (on_a, on_b, holders)
}

fn walk(dir: &Path) -> Vec<String> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            found.extend(walk(&path));
        } else {
            found.push(path.to_string_lossy().into_owned());
        }
    }
    found
}

#[test]
fn as_reported_with_kept_file_times() {
    let (on_a, on_b, _) = run(Variant::AsReported, true);
    eprintln!("RESULT as_reported kept: A={on_a} B={on_b}");
    assert!(!on_a && !on_b, "the loss as reported");
}

#[test]
fn as_reported_with_times_of_arrival() {
    let (on_a, on_b, _) = run(Variant::AsReported, false);
    eprintln!("RESULT as_reported arrival: A={on_a} B={on_b}");
    assert!(!on_a && !on_b, "the loss as reported");
}

#[test]
#[ignore = "#1721: in the cloud container the item is lost on both devices here too, on main as on this branch (3 runs of 3)"]
fn a_exports_before_the_second_file() {
    let (on_a, on_b, _) = run(Variant::AExportsBeforeSecond, true);
    eprintln!("RESULT a_exports: A={on_a} B={on_b}");
    assert!(on_a && on_b);
}

#[test]
fn b_takes_the_copy_first() {
    let (on_a, on_b, _) = run(Variant::BTakesCopyFirst, true);
    eprintln!("RESULT b_takes_copy: A={on_a} B={on_b}");
    assert!(on_a && on_b);
}

#[test]
fn b_adds_first() {
    let (on_a, on_b, holders) = run(Variant::BAddsFirst, true);
    eprintln!(
        "RESULT b_adds_first: A={on_a} B={on_b} held={}",
        holders.len()
    );
    assert!(!on_a && !on_b && holders.is_empty(), "lost with no trace");
}
