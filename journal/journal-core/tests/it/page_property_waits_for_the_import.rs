//! A property given to a page while a file of the other device is on its way reaches the
//! other device (#1756). The walk of the sync simulation that seemed to leave the two
//! devices apart (seed 1604, 27 events) comes down to these steps:
//!
//! 1. A changes the page and writes its file.
//! 2. B gives the page a property, after that.
//! 3. The file of A comes into the folder of B.
//! 4. B is to write the page: it waits, as the file was not taken in.
//! 5. B takes the file in. Nothing B shows changes: the file brings nothing B lacks.
//! 6. B writes the page, with the property, and the file reaches A.
//!
//! The simulation stopped after step 5, as a round had changed nothing that it looks at,
//! and found the property on B alone. The page still waits in the queue of B there, and
//! step 6 follows on a real device.

use hmtid::Hmtid;
use journal_core::domain::model::ItemPosition;

use crate::common::devices::{two_devices, Device};

const PAGE: &str = "docs/d/a.md";

fn note_of(device: &Device, page: &Hmtid) -> Option<String> {
    let (scalars, _) = device.core.page_service.page_properties(page).unwrap();
    let mut values = scalars.into_values().flatten();
    values
        .find(|(key, _)| key == "note")
        .map(|(_, value)| value)
}

// ページにプロパティを付けたあと、相手のファイルが届いて書き出しが待たされても、取り込みのあとの書き出しでプロパティはファイルに書かれ、相手に届く（#1756）。
#[test]
fn a_page_property_given_before_a_file_came_is_written_after_the_file_is_taken_in() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = two_devices(dir.path());
    let page = a.page_in("d/", "a").unwrap();
    for device in [&a, &b] {
        device.define("note", "text", true);
    }
    let items = &a.core.item_service;
    let x = items
        .create_item(&page, &ItemPosition::Last, 1, "x")
        .unwrap()
        .id;
    b.receive(&a, PAGE);
    // A writes the page again, with a later date and the same text
    a.acts_after(&b);
    items.update_item(&x, Some("x1"), None, None).unwrap();
    items.update_item(&x, Some("x"), None, None).unwrap();
    a.export();
    b.acts_after(&a);
    let pages = &b.core.page_service;
    pages.set_property(&page, "note", "text", "of b").unwrap();
    b.deliver(&a, PAGE);

    // B waits for the import of the file, and does not write over it
    b.export();
    assert_eq!(b.on_disk(PAGE), a.on_disk(PAGE));
    assert!(b.core.export.waits(&page));

    // B takes the file in, keeps its property, and the page still waits to be written
    b.scan();
    assert_eq!(note_of(&b, &page).as_deref(), Some("of b"));
    assert!(b.core.export.waits(&page));
    assert_eq!(b.on_disk(PAGE), a.on_disk(PAGE));

    b.export();
    assert!(b.on_disk(PAGE).contains("note: of b"));
    assert!(!b.core.export.waits(&page));
    a.receive(&b, PAGE);
    assert_eq!(note_of(&a, &page).as_deref(), Some("of b"));
    assert_eq!(b.conflicts(), [] as [String; 0]);
    assert_eq!(a.conflicts(), [] as [String; 0]);
}
