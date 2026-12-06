//! One device moves an item from the page a to the page b, and the other device changes the
//! text of that item. The files of the two pages reach a device in an order nobody chooses:
//! a scan takes them in the order the folder lists them in, and the watcher as they come.
//! No text may be lost in either order (#1661). What still depends on the order, or ends
//! otherwise than wanted, is stated here as it is, each with its issue, so that a change of
//! it shows.

use hmtid::Hmtid;
use journal_core::clock::Clock;
use journal_core::domain::model::ItemPosition;

use crate::common::devices::{time_passes, two_devices, two_devices_made, Device};

const A: &str = "docs/d/a.md";
const B: &str = "docs/d/b.md";

/// The files of the two pages in the order a device takes them in
type Order = [&'static str; 2];
const LEFT_PAGE_FIRST: Order = [A, B];
const NEW_PAGE_FIRST: Order = [B, A];

struct Pages {
    a: Hmtid,
    b: Hmtid,
    x: Hmtid,
    y: Hmtid,
}

/// Two devices that both hold the page a with the items x, y and z, and the page b with w
fn two_devices_with_two_pages(dir: &std::path::Path) -> (Device, Device, Pages) {
    with_two_pages(two_devices(dir))
}

/// Gives the two devices the page a with the items x, y and z, and the page b with w
fn with_two_pages((first, second): (Device, Device)) -> (Device, Device, Pages) {
    let a = first.doc("a");
    let x = first.add(&a, "x");
    let y = first.add(&a, "y");
    first.add(&a, "z");
    let b = first.doc("b");
    first.add(&b, "w");
    second.receive(&first, A);
    second.receive(&first, B);
    time_passes(&[&first, &second]);
    (first, second, Pages { a, b, x, y })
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

/// What the two devices hold in the end: the same pages, and one text of backups each
fn end(first: &Device, second: &Device, pages: &Pages) -> ([Vec<String>; 2], [String; 2]) {
    let (of_first, kept_by_first) = first.pages_and_backups(pages);
    let (of_second, kept_by_second) = second.pages_and_backups(pages);
    assert_eq!(of_first, of_second, "the devices end apart");
    (of_first, [kept_by_first, kept_by_second])
}

fn texts(page_a: &[&str], page_b: &[&str]) -> [Vec<String>; 2] {
    [page_a, page_b].map(|page| page.iter().map(|body| body.to_string()).collect())
}

/// The second device takes in the move, and then its user changes the text of the item.
/// Gives what the edit came to
fn an_edit_after_the_move_was_taken_in(
    order: Order,
) -> (Device, Device, Pages, Result<(), String>, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let (first, second, pages) = two_devices_with_two_pages(dir.path());
    first.move_to_page(&pages.y, &pages.b);
    second.receive_in(order, &first);
    second.acts_after(&first);

    let edited = second
        .core
        .item_service
        .update_item(&pages.y, Some("y edited"), None, None)
        .map(|_| ())
        .map_err(|e| format!("{e:?}"));

    settle(&first, &second, order);
    (first, second, pages, edited, dir)
}

/// Which of the two changes made at the same time has the later date
#[derive(Clone, Copy)]
enum Later {
    Edit,
    Move,
}

/// The second device changes the text of the item while the first moves it, neither seeing
/// the other
fn an_edit_at_the_same_time_as_the_move(
    order: Order,
    later: Later,
) -> (Device, Device, Pages, tempfile::TempDir) {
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
    (first, second, pages, dir)
}

/// The move is the later change, so it takes the item as it was: the page b holds the item
/// once with the text before the edit, and the device that moved it keeps the text of the
/// edit in a backup of the file that brought it (ADR 105, decision 4).
fn the_move_takes_the_item_and_the_text_is_kept_in_a_backup(order: Order) {
    let (first, second, pages, _dir) = an_edit_at_the_same_time_as_the_move(order, Later::Move);

    let (held, [kept_by_first, kept_by_second]) = end(&first, &second, &pages);
    assert_eq!(held, texts(&["x", "z"], &["w", "y"]));
    assert!(
        kept_by_first.contains("y edited"),
        "the text is lost: {:?}",
        first.conflicts()
    );
    assert_eq!(kept_by_second, "");
}

/// The edit is the later change. The text stays on the page the item left, and the item
/// that moved is on the page b too, with a new id on the device that edited: the item is
/// there twice, and no text is lost (ADR 110, decisions 1 and 2; #1683 is to keep the id).
fn the_item_is_there_twice_and_no_text_is_lost(order: Order) {
    let (first, second, pages, _dir) = an_edit_at_the_same_time_as_the_move(order, Later::Edit);

    let (held, _) = end(&first, &second, &pages);
    assert_eq!(held, texts(&["x", "y edited", "z"], &["w", "y"]));
}

// 項目を別のページへ動かしたあと、それを取り込んだ端末がその項目の文を変えられる。元のページのファイルを先に取り込んだときである。
#[test]
fn an_item_moved_to_another_page_is_edited_after_the_file_of_the_page_it_left_came_first() {
    let (first, second, pages, edited, _dir) = an_edit_after_the_move_was_taken_in(LEFT_PAGE_FIRST);

    assert_eq!(edited, Ok(()));
    let (held, _) = end(&first, &second, &pages);
    assert_eq!(held, texts(&["x", "z"], &["w", "y edited"]));
}

// 今の形（#1661、#1683）: 移動先のページのファイルを先に取り込むと、項目は新しいidになり、元のidへの編集は「Item not found」で断られる。文は書かれていないので、失われる文はない。
#[test]
fn an_edit_of_an_item_moved_to_another_page_is_refused_after_the_file_of_its_new_page_came_first() {
    let (first, second, pages, edited, _dir) = an_edit_after_the_move_was_taken_in(NEW_PAGE_FIRST);

    let refused = edited.expect_err("the edit is made now: #1661 and #1683 changed");
    assert!(refused.contains("Item not found"), "{refused}");
    let (held, _) = end(&first, &second, &pages);
    assert_eq!(held, texts(&["x", "z"], &["w", "y"]));
}

// 今の形（ADR 110の決定1と2）: 1台が項目を別のページへ動かし、もう1台がそのあとの日付で同時にその文を変えると、項目は2つになり、文は失われない。元のページのファイルを先に取り込んだときである。
#[test]
fn an_item_edited_after_it_moved_to_another_page_is_there_twice_when_the_file_of_the_page_it_left_comes_first(
) {
    the_item_is_there_twice_and_no_text_is_lost(LEFT_PAGE_FIRST);
}

// 今の形（ADR 110の決定1と2）: 1台が項目を別のページへ動かし、もう1台がそのあとの日付で同時にその文を変えると、項目は2つになり、文は失われない。移動先のページのファイルを先に取り込んだときも同じである。
#[test]
fn an_item_edited_after_it_moved_to_another_page_is_there_twice_when_the_file_of_its_new_page_comes_first(
) {
    the_item_is_there_twice_and_no_text_is_lost(NEW_PAGE_FIRST);
}

// 1台が項目の文を変え、もう1台がそのあとの日付で同時にその項目を別のページへ動かすと、移動が項目を取り、変えた文は動かした端末の.conflictに残る（#1661）。元のページのファイルを先に取り込んだときである。
#[test]
fn a_text_changed_before_its_item_moved_to_another_page_is_kept_in_a_backup_when_the_file_of_the_page_it_left_comes_first(
) {
    the_move_takes_the_item_and_the_text_is_kept_in_a_backup(LEFT_PAGE_FIRST);
}

// 1台が項目の文を変え、もう1台がそのあとの日付で同時にその項目を別のページへ動かすと、移動が項目を取り、変えた文は動かした端末の.conflictに残る（#1661）。移動先のページのファイルを先に取り込んだときも同じである。
#[test]
fn a_text_changed_before_its_item_moved_to_another_page_is_kept_in_a_backup_when_the_file_of_its_new_page_comes_first(
) {
    the_move_takes_the_item_and_the_text_is_kept_in_a_backup(NEW_PAGE_FIRST);
}

// 項目の行を、手でidごと別のページのファイルに写しても、これまでどおり新しい項目になる。元の項目は元のページに残り、.conflictはできない。同じ文でも、違う文でも同じである。
#[test]
fn a_line_copied_by_hand_to_the_file_of_another_page_is_a_new_item_and_leaves_no_backup() {
    for pasted in ["y", "y pasted"] {
        let dir = tempfile::tempdir().unwrap();
        let (first, second, pages) = two_devices_with_two_pages(dir.path());
        let mut file = first.file(B);
        file.push_str(&format!("\n<!-- @ {} idx=\"a9\" -->\n{pasted}\n", pages.y));
        std::fs::write(first.root.join(B), file).unwrap();

        first.sync(B);
        settle(&first, &second, LEFT_PAGE_FIRST);

        let (held, kept) = end(&first, &second, &pages);
        assert_eq!(held, texts(&["x", "y", "z"], &["w", pasted]));
        assert_eq!(kept, [String::new(), String::new()]);
        let on_a = first.core.item_service.get_item_by_id(&pages.y).unwrap();
        assert_eq!(on_a.page_id, pages.a);
    }
}

/// The first device moves the item to the page b, and `then` does more on it. The second
/// device changes the text of another item of the page a at the same time, dated before the
/// move, and never touches the item that moved. Nothing is lost, so no backup is kept.
fn no_backup_when_the_other_device_left_the_moved_item_alone(
    order: Order,
    then: impl Fn(&Device, &Pages),
    page_b: &[&str],
) {
    let dir = tempfile::tempdir().unwrap();
    let (first, second, pages) = two_devices_with_two_pages(dir.path());
    second.write(&pages.x, "x edited");
    first.acts_after(&second);
    first.move_to_page(&pages.y, &pages.b);
    then(&first, &pages);

    first.receive_in(order, &second);
    settle(&first, &second, order);

    let (held, kept) = end(&first, &second, &pages);
    assert_eq!(held, texts(&["x edited", "z"], page_b));
    assert_eq!(kept, [String::new(), String::new()]);
    assert_eq!(first.conflicts(), Vec::<String>::new());
    assert_eq!(second.conflicts(), Vec::<String>::new());
}

// 1台が項目を別のページへ動かしただけで、もう1台は同時に別の項目の文を変えただけなら、失われるものはなく、.conflictはできない。2つのファイルのどちらを先に取り込んでも同じである。
#[test]
fn a_move_to_another_page_alone_leaves_no_backup_when_the_other_device_edits_another_item() {
    for order in [LEFT_PAGE_FIRST, NEW_PAGE_FIRST] {
        no_backup_when_the_other_device_left_the_moved_item_alone(order, |_, _| {}, &["w", "y"]);
    }
}

// 項目を別のページへ動かしただけの端末が、動かしたあとのページをファイルに書き出していても、もう1台のファイルにある同じ文の項目のために.conflictはできない。2つのファイルのどちらを先に取り込んでも同じである。
#[test]
fn a_move_to_another_page_that_was_written_leaves_no_backup_for_the_same_text() {
    for order in [LEFT_PAGE_FIRST, NEW_PAGE_FIRST] {
        no_backup_when_the_other_device_left_the_moved_item_alone(
            order,
            |first, _| first.export(),
            &["w", "y"],
        );
    }
}

// 1台が項目を別のページへ動かしてからその文を変え、もう1台は同時に別の項目の文を変えただけなら、もう1台のファイルにある項目は元の文のままで、失われるものはなく、.conflictはできない。2つのファイルのどちらを先に取り込んでも同じである。
#[test]
fn an_item_edited_after_its_move_leaves_no_backup_when_the_other_device_edits_another_item() {
    for order in [LEFT_PAGE_FIRST, NEW_PAGE_FIRST] {
        no_backup_when_the_other_device_left_the_moved_item_alone(
            order,
            |first, pages| first.write(&pages.y, "y edited after move"),
            &["w", "y edited after move"],
        );
    }
}

// 項目を動かした端末が、動かしたあとのページをファイルに書き出してから、もう1台の前の日付の編集を受け取っても、変えた文は.conflictに残る。2つのファイルのどちらを先に取り込んでも同じである。
#[test]
fn a_text_changed_before_its_item_moved_is_kept_in_a_backup_also_after_the_move_was_written() {
    for order in [LEFT_PAGE_FIRST, NEW_PAGE_FIRST] {
        let dir = tempfile::tempdir().unwrap();
        let (first, second, pages) = two_devices_with_two_pages(dir.path());
        second.write(&pages.y, "y edited");
        first.acts_after(&second);
        first.move_to_page(&pages.y, &pages.b);
        first.export();
        time_passes(&[&first, &second]);

        first.receive_in(order, &second);
        settle(&first, &second, order);

        let (held, [kept_by_first, _]) = end(&first, &second, &pages);
        assert_eq!(held, texts(&["x", "z"], &["w", "y"]));
        assert!(
            kept_by_first.contains("y edited"),
            "the text is lost: {:?}",
            first.conflicts()
        );
    }
}

// 今の形（#1661、#1683）: 項目を動かした端末が、そのあと文を変えてファイルに書き出すと、もう1台のファイルにある元のままの項目を、もう1台の編集と見分けられない。失わないほうに倒し、何も失われていなくても.conflictを1つ残す。
#[test]
fn an_item_edited_and_written_after_its_move_leaves_a_backup_though_nothing_is_lost() {
    for order in [LEFT_PAGE_FIRST, NEW_PAGE_FIRST] {
        let dir = tempfile::tempdir().unwrap();
        let (first, second, pages) = two_devices_with_two_pages(dir.path());
        second.write(&pages.x, "x edited");
        first.acts_after(&second);
        first.move_to_page(&pages.y, &pages.b);
        first.write(&pages.y, "y edited after move");
        first.export();
        time_passes(&[&first, &second]);

        first.receive_in(order, &second);
        settle(&first, &second, order);

        let (held, _) = end(&first, &second, &pages);
        assert_eq!(
            held,
            texts(&["x edited", "z"], &["w", "y edited after move"])
        );
        assert_eq!(first.conflicts().len(), 1, "{:?}", first.conflicts());
        assert_eq!(second.conflicts(), Vec::<String>::new());
    }
}

// 2台の時計がどちらも最後に見た日付より遅れていて（#1662）、動かした端末の編集と、もう1台の編集が同じ日付になっても、もう1台の文は失われない。動かした端末が自分の文をファイルに書き出したあとでも、違う文は.conflictに残る。2つのファイルのどちらを先に取り込んでも同じである。
#[test]
fn a_text_changed_at_the_same_date_as_the_edit_of_the_device_that_moved_the_item_is_kept() {
    for order in [LEFT_PAGE_FIRST, NEW_PAGE_FIRST] {
        let dir = tempfile::tempdir().unwrap();
        // The clocks stand still, so each change is dated one millisecond after the last
        // date its device gave or saw, as with a clock behind
        let stopped = Device::with_stopped_clock;
        let (first, second, pages) = with_two_pages(two_devices_made(dir.path(), stopped, stopped));
        let date_of = |device: &Device, item: &Hmtid| {
            let item = device.core.item_service.get_item_by_id(item).unwrap();
            item.modified_date
        };
        first.move_to_page(&pages.y, &pages.b);
        second.write(&pages.x, "x edited");
        second.clock.advance(10_000);
        second.write(&pages.y, "y other");
        second.export();
        // The clock of the device that moved the item reaches the date the other gave
        first
            .clock
            .advance(date_of(&second, &pages.y) - first.clock.now_millis());
        first.write(&pages.y, "y mover");
        first.export();
        first.add(&pages.a, "added");
        let (of_first, of_second) = (date_of(&first, &pages.y), date_of(&second, &pages.y));
        assert_eq!(of_first, of_second, "the dates are apart");

        first.receive_in(order, &second);
        settle(&first, &second, order);

        let (held, [kept_by_first, kept_by_second]) = end(&first, &second, &pages);
        let on_a_page = held.iter().flatten().any(|body| body == "y other");
        assert!(
            on_a_page || kept_by_first.contains("y other") || kept_by_second.contains("y other"),
            "the text is lost: {held:?}, backups: {:?} {:?}",
            first.conflicts(),
            second.conflicts()
        );
    }
}

// 今の形（#1661、#1683）: 項目の文を変えてファイルに書き出してから別のページへ動かした端末も、もう1台のファイルにある元のままの項目を、もう1台の編集と見分けられない。もう1台がその項目に触っていなくても、.conflictを1つ残す。
#[test]
fn an_item_edited_and_written_before_its_move_leaves_a_backup_though_nothing_is_lost() {
    for order in [LEFT_PAGE_FIRST, NEW_PAGE_FIRST] {
        let dir = tempfile::tempdir().unwrap();
        let (first, second, pages) = two_devices_with_two_pages(dir.path());
        second.write(&pages.x, "x edited");
        first.acts_after(&second);
        first.write(&pages.y, "y edited before move");
        first.export();
        time_passes(&[&first, &second]);
        first.move_to_page(&pages.y, &pages.b);

        first.receive_in(order, &second);
        settle(&first, &second, order);

        let (held, _) = end(&first, &second, &pages);
        assert_eq!(
            held,
            texts(&["x edited", "z"], &["w", "y edited before move"])
        );
        assert_eq!(first.conflicts().len(), 1, "{:?}", first.conflicts());
        assert_eq!(second.conflicts(), Vec::<String>::new());
    }
}
