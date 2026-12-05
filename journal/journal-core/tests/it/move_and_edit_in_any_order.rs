//! One device moves an item from the page a to the page b, and the other device changes the
//! text of that item. The files of the two pages reach a device in an order nobody chooses:
//! a scan takes them in the order the folder lists them in, and the watcher as they come.
//! The end must not depend on that order (#1661): the text stays, the item is there once,
//! and the two devices end alike.

use hmtid::Hmtid;
use journal_core::domain::model::ItemPosition;

use crate::common::devices::{time_passes, two_devices, Device};

const A: &str = "docs/d/a.md";
const B: &str = "docs/d/b.md";

/// The files of the two pages in the order a device takes them in
type Order = [&'static str; 2];
const LEFT_PAGE_FIRST: Order = [A, B];
const NEW_PAGE_FIRST: Order = [B, A];

struct Pages {
    a: Hmtid,
    b: Hmtid,
    y: Hmtid,
}

/// Two devices that both hold the page a with the items x, y and z, and the page b with w
fn two_devices_with_two_pages(dir: &std::path::Path) -> (Device, Device, Pages) {
    let (first, second) = two_devices(dir);
    let a = first.doc("a");
    first.add(&a, "x");
    let y = first.add(&a, "y");
    first.add(&a, "z");
    let b = first.doc("b");
    first.add(&b, "w");
    second.receive(&first, A);
    second.receive(&first, B);
    time_passes(&[&first, &second]);
    (first, second, Pages { a, b, y })
}

impl Device {
    fn move_to_page(&self, item: &Hmtid, page: &Hmtid) {
        self.core
            .item_service
            .move_items(std::slice::from_ref(item), page, &ItemPosition::Last, None)
            .unwrap();
    }

    /// Gets the files of the two pages from the other device, and takes them in in the order
    /// given
    fn receive_in(&self, order: Order, from: &Device) {
        for file in order {
            self.deliver(from, file);
        }
        for file in order {
            self.sync(file);
        }
    }

    /// What the items of the two pages say, and what the backups of conflicts hold
    fn pages_and_backups(&self, pages: &Pages) -> ([Vec<String>; 2], String) {
        let backups = self.conflicts();
        let kept = backups
            .iter()
            .map(|path| std::fs::read_to_string(path).unwrap_or_default())
            .collect();
        ([self.bodies(&pages.a), self.bodies(&pages.b)], kept)
    }
}

/// The files go to and fro until nothing changes, each time in the order given
fn settle(first: &Device, second: &Device, order: Order) {
    for _ in 0..3 {
        second.receive_in(order, first);
        first.receive_in(order, second);
    }
}

/// Holds the end against what is wanted: the two devices hold the same pages, the item is
/// there once, and the text written into it is in a page, or in a backup of a conflict when
/// the move took the whole item.
fn assert_text_kept_once_and_alike(first: &Device, second: &Device, pages: &Pages) {
    let (of_first, kept_by_first) = first.pages_and_backups(pages);
    let (of_second, kept_by_second) = second.pages_and_backups(pages);
    assert_eq!(of_first, of_second, "the devices end apart");
    let of_the_item: Vec<&String> = of_first
        .iter()
        .flatten()
        .filter(|body| body.starts_with('y'))
        .collect();
    assert_eq!(
        of_the_item.len(),
        1,
        "the item is not there once: {of_first:?}"
    );
    let in_a_page = of_the_item[0] == "y edited";
    let in_a_backup = kept_by_first.contains("y edited") || kept_by_second.contains("y edited");
    assert!(
        in_a_page || in_a_backup,
        "the text is lost: {of_first:?}, backups: {:?} {:?}",
        first.conflicts(),
        second.conflicts()
    );
}

/// The second device takes in the move, and then its user changes the text of the item
fn an_edit_after_the_move_was_taken_in(order: Order) {
    let dir = tempfile::tempdir().unwrap();
    let (first, second, pages) = two_devices_with_two_pages(dir.path());
    first.move_to_page(&pages.y, &pages.b);
    second.receive_in(order, &first);
    second.acts_after(&first);

    let edited = second
        .core
        .item_service
        .update_item(&pages.y, Some("y edited"), None, None);

    assert!(edited.is_ok(), "the edit is refused: {:?}", edited.err());
    settle(&first, &second, order);
    assert_text_kept_once_and_alike(&first, &second, &pages);
    assert_eq!(first.bodies(&pages.b), ["w", "y edited"]);
}

/// Which of the two changes made at the same time has the later date
#[derive(Clone, Copy)]
enum Later {
    Edit,
    Move,
}

/// The second device changes the text of the item while the first moves it, neither seeing
/// the other
fn an_edit_at_the_same_time_as_the_move(order: Order, later: Later) {
    let dir = tempfile::tempdir().unwrap();
    let (first, second, pages) = two_devices_with_two_pages(dir.path());
    match later {
        Later::Edit => {
            first.move_to_page(&pages.y, &pages.b);
            second.acts_after(&first);
            second.write(&pages.y, "y edited");
        }
        Later::Move => {
            second.write(&pages.y, "y edited");
            first.acts_after(&second);
            first.move_to_page(&pages.y, &pages.b);
        }
    }

    // The device whose change is the later gets the files of the other first
    match later {
        Later::Edit => second.receive_in(order, &first),
        Later::Move => first.receive_in(order, &second),
    }
    settle(&first, &second, order);

    assert_text_kept_once_and_alike(&first, &second, &pages);
}

// 項目を別のページへ動かしたあと、それを取り込んだ端末がその項目の文を変えられる。元のページのファイルを先に取り込んだときである。
#[test]
fn an_item_moved_to_another_page_is_edited_after_the_file_of_the_page_it_left_came_first() {
    an_edit_after_the_move_was_taken_in(LEFT_PAGE_FIRST);
}

// 項目を別のページへ動かしたあと、それを取り込んだ端末がその項目の文を変えられる。移動先のページのファイルを先に取り込んだときも同じである。
#[test]
fn an_item_moved_to_another_page_is_edited_after_the_file_of_its_new_page_came_first() {
    an_edit_after_the_move_was_taken_in(NEW_PAGE_FIRST);
}

// 1台が項目を別のページへ動かし、もう1台が同時にその文を変えると、文は残り、項目は1つで、2台は同じになる。文の変更のほうが新しく、元のページのファイルを先に取り込んだときである。
#[test]
fn a_text_changed_after_its_item_moved_to_another_page_stays_when_the_file_of_the_page_it_left_comes_first(
) {
    an_edit_at_the_same_time_as_the_move(LEFT_PAGE_FIRST, Later::Edit);
}

// 1台が項目を別のページへ動かし、もう1台が同時にその文を変えると、文は残り、項目は1つで、2台は同じになる。文の変更のほうが新しく、移動先のページのファイルを先に取り込んだときである。
#[test]
fn a_text_changed_after_its_item_moved_to_another_page_stays_when_the_file_of_its_new_page_comes_first(
) {
    an_edit_at_the_same_time_as_the_move(NEW_PAGE_FIRST, Later::Edit);
}

// 1台が項目の文を変え、もう1台が同時にその項目を別のページへ動かすと、文は残り、項目は1つで、2台は同じになる。移動のほうが新しく、元のページのファイルを先に取り込んだときである。
#[test]
fn a_text_changed_before_its_item_moved_to_another_page_stays_when_the_file_of_the_page_it_left_comes_first(
) {
    an_edit_at_the_same_time_as_the_move(LEFT_PAGE_FIRST, Later::Move);
}

// 1台が項目の文を変え、もう1台が同時にその項目を別のページへ動かすと、文は残り、項目は1つで、2台は同じになる。移動のほうが新しく、移動先のページのファイルを先に取り込んだときである。
#[test]
fn a_text_changed_before_its_item_moved_to_another_page_stays_when_the_file_of_its_new_page_comes_first(
) {
    an_edit_at_the_same_time_as_the_move(NEW_PAGE_FIRST, Later::Move);
}
