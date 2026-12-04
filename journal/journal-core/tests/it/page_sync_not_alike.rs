//! A page renamed or deleted on one device while a file of the other device is on its way
//! (the shape 3 of #1661). The two devices should end alike.

use hmtid::Hmtid;
use journal_core::domain::model::ItemPosition;

use crate::common::devices::{two_devices, two_devices_made, Device};
use crate::common::pages::by_the_client;

const PAGE: &str = "docs/d/a.md";

/// The page a with one more item y, which both devices hold
fn page_a_with_y(a: &Device, b: &Device) -> (Hmtid, Hmtid) {
    let page = a.page_in("d/", "a").unwrap();
    let item = a
        .core
        .item_service
        .create_item(&page, &ItemPosition::Last, 1, "y");
    let y = item.unwrap().id;
    b.receive(a, PAGE);
    (page, y)
}

fn bodies(device: &Device, page: &Hmtid) -> Vec<String> {
    let items = device
        .core
        .page_service
        .get_page_items(page)
        .unwrap_or_default();
    items
        .into_iter()
        .map(|i| i.body)
        .filter(|b| !b.is_empty())
        .collect()
}

/// A deletes the page a while B edits y, and the deletion comes to B first
fn deleted_on_a_while_edited_on_b(a: &Device, b: &Device) -> Hmtid {
    let (page, y) = page_a_with_y(a, b);
    a.core
        .journal
        .delete_page(page.as_str(), &by_the_client())
        .unwrap();
    b.acts_after(a);
    b.core
        .item_service
        .update_item(&y, Some("y-E2"), None, None)
        .unwrap();
    b.export();
    std::fs::remove_file(b.root.join(PAGE)).unwrap();
    assert_eq!(b.missing(), [PAGE]);
    page
}

/// A renames the page a to a-r1 while B edits y; both write their files
fn renamed_on_a_while_edited_on_b(a: &Device, b: &Device) -> Hmtid {
    let (page, y) = page_a_with_y(a, b);
    a.core
        .journal
        .update_page(
            page.as_str(),
            Some("a-r1"),
            Some("d/"),
            false,
            &by_the_client(),
        )
        .unwrap();
    a.export();
    b.acts_after(a);
    b.core
        .item_service
        .update_item(&y, Some("y-E2"), None, None)
        .unwrap();
    b.export();
    page
}

// 削除と同時に編集した端末が、消えたファイルの確認に「戻す」と答えると、2台とも編集を持つページで一致する。
#[test]
fn a_page_deleted_while_edited_comes_back_on_both_when_the_editor_restores_it() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = two_devices(dir.path());
    let page = deleted_on_a_while_edited_on_b(&a, &b);

    // The answer "restore", as the page of the missing files gives it
    b.core.export.export_page(&page).unwrap();
    a.receive(&b, PAGE);

    assert_eq!(a.page_in("d/", "a"), Some(page.clone()));
    assert_eq!(bodies(&a, &page), bodies(&b, &page));
    assert!(bodies(&a, &page).contains(&"y-E2".to_string()));
    assert!(b.missing().is_empty());
}

// 削除と同時に編集した端末が、消えたファイルの確認に「消す」と答えると、2台ともページを持たずに一致する。
#[test]
fn a_page_deleted_while_edited_is_gone_on_both_when_the_editor_deletes_it() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = two_devices(dir.path());
    let page = deleted_on_a_while_edited_on_b(&a, &b);

    // The answer "delete"
    b.core.page_service.delete_page(&page).unwrap();

    assert_eq!(a.page_in("d/", "a"), None);
    assert_eq!(b.page_in("d/", "a"), None);
    assert!(b.missing().is_empty());
}

// 改名と同時の編集でファイルが行き違っても、2台は改名後の名前の1つのページに編集を持つ。
#[test]
#[ignore = "the shape 3 of #1661: a page renamed on one device and edited on the other ends under two names"]
fn a_page_renamed_while_edited_ends_as_one_page_under_the_new_name() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = two_devices(dir.path());
    let page = renamed_on_a_while_edited_on_b(&a, &b);

    // The file of B comes to A first
    a.receive(&b, PAGE);
    b.receive(&a, "docs/d/a-r1.md");
    if b.root.join(PAGE).exists() && !a.root.join(PAGE).exists() {
        std::fs::remove_file(b.root.join(PAGE)).unwrap();
        b.scan();
    }

    for device in [&a, &b] {
        assert_eq!(device.page_in("d/", "a-r1"), Some(page.clone()));
        assert_eq!(device.page_in("d/", "a"), None);
        assert!(bodies(device, &page).contains(&"y-E2".to_string()));
    }
}

// 待たない端末でも、改名と同時の編集の行き違いは、同じ本文の項目を2つずつ持つページを作らない。
#[test]
#[ignore = "the shape 3 of #1661: after the wait, the file of the old name may come back as a copy"]
fn a_page_renamed_while_edited_does_not_end_as_a_copy_after_the_wait() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = two_devices_made(dir.path(), Device::not_waiting, Device::not_waiting);
    let page = renamed_on_a_while_edited_on_b(&a, &b);

    a.receive(&b, PAGE);
    b.receive(&a, "docs/d/a-r1.md");
    if a.root.join(PAGE).exists() {
        b.receive(&a, PAGE);
    }
    if b.root.join(PAGE).exists() {
        a.receive(&b, PAGE);
    }

    for device in [&a, &b] {
        let pages: Vec<_> = ["a", "a-r1"]
            .into_iter()
            .filter_map(|name| device.page_in("d/", name))
            .collect();
        assert_eq!(pages, [page.clone()], "{:?}", bodies(device, &page));
    }
}
