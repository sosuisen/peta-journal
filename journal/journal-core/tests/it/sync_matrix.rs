//! The cases of ADR 105 as a test: pairs of changes on two devices, in every order that the
//! changes are made, written and brought to the other device, with the clocks of the devices
//! apart. `docs/adr/adr-105-cases.md` is the table that a run of these cases gave before the
//! clock followed the dates it reads.
//!
//! A case is one pair of changes (41), ordered or at the same time, with the file of each
//! device written before the other file comes or not, one of two orders of arrival, and one
//! clock ahead of the other: 656 cases for the two skews of the table, of which those of
//! three seconds and of five minutes count as one there. Device A makes the first change and
//! device B the second.
//!
//! No result is written down here. Each case is held against the same case run with the
//! clocks together, and against these rules:
//!
//! - Ordered changes: B takes in the change of A before it makes its own. The two devices
//!   then end as they end with the clocks together, whichever clock is ahead (ADR 105,
//!   decisions 1 to 3). This holds while the clocks are less than the limit apart.
//! - Every case: the two devices end alike.
//! - Ordered changes: the change of B, which B made after it took in the change of A, is kept
//!   on both devices, with the clocks together too. The first rule cannot see a case that is
//!   wrong with the clocks together and as wrong with them apart: this one can (#1685).
//!   `later_kept` tells it from the state of each device: a text, a tag, a property or a
//!   name is there; an item deleted is on no page; an item moved is first or last on its
//!   page, or on the other page only; a definition is as B left it; a page deleted is gone.
//!   Not checked: the deletion of a card or of the item A added, and a change B could not
//!   make.
//! - Every case: the text a change wrote into an item or a card that no device holds in the
//!   end is in a `.conflict` file of one of the devices (ADR 105, decision 4). A text that
//!   the user of the other device saw before changing or deleting its item is not lost,
//!   and needs no such file. This holds while the clocks are less than the limit apart:
//!   past it, a device ignores the dates of the other, and an edit can look older than the
//!   item it edits (ADR 105, decision 4, "the cases case ウ misses").
//! - Every case: a device keeps a copy of its own page (`.conflict-local-`) only when a
//!   change of the case lost: a text, or the move of an item whose text the other device
//!   changed at the same time. This holds inside the limit, like the rule before: past it, a device behind
//!   takes in items with dates it ignores, and once its clock has passed those dates, they
//!   count as changed here and not written yet, so a later file that changes them leaves a
//!   copy with nothing lost.
//!
//! Changes at the same time are held to the last three rules only: one of them loses, and
//! which one follows the clocks (ADR 105, "what is not fixed").
//!
//! A device asks the user about the file of a page that went. The test answers "delete", as
//! the user who deleted the page would: with either answer the devices end alike (#1685).
//! A text that goes with a page deleted by this answer is no text the sync lost: the user
//! ordered the deletion on the device that held the text, and no copy is kept (ADR 111,
//! #1685). Such a case must end with the devices alike, the page on neither, and no
//! `.conflict` file.
//!
//! The cases that break a rule for a reason ADR 105 names are listed in `NOT_AS_TOGETHER`,
//! `NOT_ALIKE`, `NOT_KEPT` and `LATER_NOT_KEPT`. A listed case that keeps the rule after all
//! fails too, so the lists cannot go stale.
//!
//! The whole table takes three minutes on four cores, so `cargo test` runs only 14 cases of
//! it: the ordered changes of one item, card or definition with the second device five
//! minutes behind. The whole table is run by hand, and no step of the CI runs it:
//!
//! ```text
//! cargo test -p journal-core --test it sync_matrix -- --ignored
//! ```
//!
//! `JOURNAL_TEST_MATRIX_SKEWS=540000,660000` gives the skews in milliseconds in place of
//! those of the table; a skew of the limit or more is run, printed and held to the second
//! rule only. `JOURNAL_TEST_MATRIX_PRINT=1` with `--nocapture` prints one line a
//! case, tab separated, to make the table again, after one line with the names of the
//! columns (`COLUMNS`). The last two columns are the lost texts, each with the mark of its
//! change and whether a `.conflict` file holds it, and the number of copies the devices kept
//! of their own pages. `scripts/sync-matrix-summary.py` counts the lines, and finds its
//! columns by their names:
//!
//! ```text
//! JOURNAL_TEST_MATRIX_PRINT=1 cargo test -p journal-core --test it sync_matrix -- \
//!     --ignored --nocapture | python3 -I scripts/sync-matrix-summary.py
//! ```
//!
//! The shared folder is `Folder`, which copies what changed, as a cloud folder does. What a
//! real cloud folder does in what order is not tested here. Issue #1657 grows this into a
//! simulation with more devices, longer runs of changes and orders drawn from a seed: the
//! parts to build on are `Change`, `World::apply`, `Folder` and `World::state_of`.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::Path;

use hmtid::Hmtid;
use journal_core::clock::RISE_LIMIT_MILLIS;
use journal_core::domain::model::ItemPosition;
use journal_core::error::AppError;
use journal_core::journal::{AddPropertyDefinitionInput, ChangedBy};

use crate::common::devices::Device;
use crate::common::pages::by_the_client;

/// An item the changes are about: x, y and z of the page a, w of the page b, three cards of
/// the atlas, and the item the first change adds
#[derive(Clone, Copy, Debug, PartialEq)]
enum Item {
    X,
    Y,
    Z,
    W,
    C1,
    C2,
    C3,
    New,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Page {
    A,
    B,
    Atlas,
}

/// One change a user makes on a device
#[derive(Clone, Copy, Debug, PartialEq)]
enum Change {
    Body(Item),
    Delete(Item),
    MoveFirst(Item),
    MoveLast(Item),
    MoveToPageB(Item),
    Add(Page),
    Tag(Page),
    Property(Page, &'static str),
    Define(&'static str, bool),
    Undefine(&'static str),
    Rename(Page),
    DeletePage(Page),
}

/// The pairs of changes, by the names the table gives them: the first change, the second,
/// and what the two have in common
fn pairs() -> Vec<(&'static str, Change, Change)> {
    use Change::*;
    vec![
        ("body/body same-item", Body(Item::Y), Body(Item::Y)),
        ("body/body other-item", Body(Item::X), Body(Item::Y)),
        ("body/body other-page", Body(Item::X), Body(Item::W)),
        ("body/delete same-item", Body(Item::Y), Delete(Item::Y)),
        ("delete/body same-item", Delete(Item::Y), Body(Item::Y)),
        ("body/delete other-item", Body(Item::X), Delete(Item::Y)),
        ("delete/body other-item", Delete(Item::X), Body(Item::Y)),
        ("delete/delete same-item", Delete(Item::Y), Delete(Item::Y)),
        ("add/add same-page", Add(Page::A), Add(Page::A)),
        ("add/body other-item", Add(Page::A), Body(Item::Y)),
        ("body/add other-item", Body(Item::Y), Add(Page::A)),
        ("add/body the-new-item", Add(Page::A), Body(Item::New)),
        ("add/delete the-new-item", Add(Page::A), Delete(Item::New)),
        ("move/body same-item", MoveFirst(Item::Y), Body(Item::Y)),
        ("body/move same-item", Body(Item::Y), MoveFirst(Item::Y)),
        ("move/move same-item", MoveFirst(Item::Y), MoveLast(Item::Y)),
        (
            "move/move other-item",
            MoveFirst(Item::Z),
            MoveLast(Item::X),
        ),
        ("move/delete same-item", MoveFirst(Item::Y), Delete(Item::Y)),
        ("delete/move same-item", Delete(Item::Y), MoveFirst(Item::Y)),
        (
            "move-to-page/body same-item",
            MoveToPageB(Item::Y),
            Body(Item::Y),
        ),
        (
            "body/move-to-page same-item",
            Body(Item::Y),
            MoveToPageB(Item::Y),
        ),
        ("tags/tags same-page", Tag(Page::A), Tag(Page::A)),
        (
            "prop/prop same-key",
            Property(Page::A, "note"),
            Property(Page::A, "note"),
        ),
        (
            "prop/prop other-key",
            Property(Page::A, "note"),
            Property(Page::A, "memo"),
        ),
        ("tags/body same-page", Tag(Page::A), Body(Item::Y)),
        ("body/tags same-page", Body(Item::Y), Tag(Page::A)),
        ("tags/tags other-page", Tag(Page::A), Tag(Page::B)),
        (
            "define/define same-key",
            Define("level_n", true),
            Define("level_n", false),
        ),
        (
            "define/undefine same-key",
            Define("level_n", true),
            Undefine("level_n"),
        ),
        (
            "undefine/define same-key",
            Undefine("score_n"),
            Define("score_n", true),
        ),
        (
            "undefine/undefine other-key",
            Undefine("score_n"),
            Undefine("rank_n"),
        ),
        ("atlas body/body same-card", Body(Item::C1), Body(Item::C1)),
        ("atlas body/body other-card", Body(Item::C1), Body(Item::C2)),
        ("atlas add/add", Add(Page::Atlas), Add(Page::Atlas)),
        (
            "atlas body/delete same-card",
            Body(Item::C1),
            Delete(Item::C1),
        ),
        (
            "atlas delete/body same-card",
            Delete(Item::C1),
            Body(Item::C1),
        ),
        ("rename/body same-page", Rename(Page::A), Body(Item::Y)),
        ("body/rename same-page", Body(Item::Y), Rename(Page::A)),
        ("rename/rename same-page", Rename(Page::A), Rename(Page::A)),
        (
            "delete-page/body same-page",
            DeletePage(Page::A),
            Body(Item::Y),
        ),
        (
            "body/delete-page same-page",
            Body(Item::Y),
            DeletePage(Page::A),
        ),
    ]
}

/// Which file comes to the other device first, once both changes are made
#[derive(Clone, Copy, Debug, PartialEq)]
enum Arrival {
    /// Ordered changes: the file of B comes to A, then the file of A to B. Changes at the
    /// same time: the file of A comes to B, then the file of B to A
    Straight,
    /// Ordered changes: A changes one more item that the pair is not about, its file comes to
    /// B, then the file of B to A. Changes at the same time: the file of B comes to A first
    Crossed,
}

/// One case of the table
#[derive(Clone, Copy, Debug)]
struct Case {
    pair: &'static str,
    first: Change,
    second: Change,
    /// B takes in the change of A before it makes its own
    ordered: bool,
    /// Each device writes its file right after its change, before a file comes
    written_first: bool,
    arrival: Arrival,
    /// How far the clocks are apart, in milliseconds
    skew: i64,
    /// The clock of B, which makes the second change, is the one ahead
    second_ahead: bool,
}

impl Case {
    fn is(&self, pair: &str, ordered: bool, written_first: bool, arrival: Arrival) -> bool {
        (self.pair, self.ordered, self.written_first, self.arrival)
            == (pair, ordered, written_first, arrival)
    }
}

impl fmt::Display for Case {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}, {}, {}, {:?}, the second device {} by {} ms",
            self.pair,
            if self.ordered {
                "ordered"
            } else {
                "at the same time"
            },
            if self.written_first {
                "written first"
            } else {
                "not written first"
            },
            self.arrival,
            if self.second_ahead { "ahead" } else { "behind" },
            self.skew
        )
    }
}

/// The ordered cases that end otherwise than with the clocks together, though the skew is
/// inside the limit: with the clocks together the later change of B is lost, and with B
/// ahead it stays. ADR 105 names both under "what is not fixed". They are in #1661.
///
/// - The tags and the properties of a page are taken whole from the newer page, so a later
///   write of another item on A takes the later tag or property of B away. ADR 108 accepts
///   this loss: the four entries of the tags and the properties of a page stay listed.
/// - An item moved to another page stays on the old page too when an older file comes.
const NOT_AS_TOGETHER: [(&str, bool); 5] = [
    ("body/tags same-page", false),
    ("tags/tags same-page", false),
    ("prop/prop same-key", false),
    ("prop/prop other-key", false),
    ("body/move-to-page same-item", false),
];

fn is_not_as_together(case: &Case) -> bool {
    let listed = NOT_AS_TOGETHER
        .iter()
        .any(|(pair, written_first)| case.is(pair, true, *written_first, Arrival::Crossed))
        || case.is("body/move-to-page same-item", true, true, Arrival::Crossed);
    listed && case.second_ahead && case.skew > 0
}

/// The cases in which the two devices do not end alike, with the clocks together or apart.
/// ADR 105 names them under "what is not fixed": a page renamed on one device while a file
/// of the other device is on its way. The devices hold the page under two names (#1684).
const NOT_ALIKE: [(&str, bool, bool, Arrival); 6] = [
    ("rename/body same-page", false, true, Arrival::Crossed),
    ("body/rename same-page", true, true, Arrival::Crossed),
    ("body/rename same-page", false, true, Arrival::Straight),
    ("rename/rename same-page", true, true, Arrival::Crossed),
    ("rename/rename same-page", false, true, Arrival::Straight),
    ("rename/rename same-page", false, true, Arrival::Crossed),
];

fn is_not_alike(case: &Case) -> bool {
    NOT_ALIKE
        .iter()
        .any(|(pair, ordered, written_first, arrival)| {
            case.is(pair, *ordered, *written_first, *arrival)
        })
}

/// The ordered cases in which the change of B is lost on a device, with the clocks together
/// too: the pair, whether each device writes first, and whether the change stays when the
/// clock of B is ahead. In all of them a later file of A comes first (`Arrival::Crossed`).
///
/// - The tags and the properties of a page are taken whole from the newer page file, so a
///   later write of another item on A takes the later tag or property of B away. ADR 108
///   accepts this loss (#1682 is closed as accepted). With the clock of B ahead, the page of
///   B is the newer one, in some of them.
/// - The name of a page is taken whole from the newer page file too, and two renames leave
///   the page under two names (#1684).
/// - An item B moved to another page comes back to the old page with the later file of A,
///   and is on both pages then (#1683; ADR 110, decisions 1 and 2, for the item on two
///   pages). With the clock of B ahead the move stays.
/// - A page B deleted comes back with the later file of A, which B takes in as a new page.
///   The developer accepted this on 2026-12-06: B deleted the page before the edit A made
///   of another item reached it; journey 2, step 10 (`docs/folder-sync-journeys.md`) keeps
///   the edit; nothing is lost, and the user can delete the page again.
const LATER_NOT_KEPT: [(&str, bool, bool); 14] = [
    ("body/tags same-page", false, true),
    ("tags/tags same-page", false, true),
    ("prop/prop same-key", false, true),
    ("prop/prop same-key", true, false),
    ("prop/prop other-key", false, true),
    ("prop/prop other-key", true, false),
    ("body/rename same-page", false, false),
    ("body/rename same-page", true, false),
    ("rename/rename same-page", false, false),
    ("rename/rename same-page", true, false),
    ("body/move-to-page same-item", false, true),
    ("body/move-to-page same-item", true, true),
    ("body/delete-page same-page", false, false),
    ("body/delete-page same-page", true, false),
];

fn is_later_not_kept(case: &Case) -> bool {
    let b_ahead = case.skew > 0 && case.second_ahead;
    LATER_NOT_KEPT
        .iter()
        .any(|(pair, written_first, kept_when_ahead)| {
            case.is(pair, true, *written_first, Arrival::Crossed) && !(*kept_when_ahead && b_ahead)
        })
}

/// The items of page a and of page b in the state of a device (`World::state_of`), as each
/// says
fn items_in(state: &str) -> [Vec<&str>; 2] {
    fn of(page: &str) -> Vec<&str> {
        let inside = page.split_once('[').map_or("", |(_, rest)| rest);
        let inside = inside.split_once(']').map_or("", |(items, _)| items);
        inside.split(',').filter(|item| !item.is_empty()).collect()
    }
    let mut pages = state.split(" | ");
    [
        of(pages.next().unwrap_or_default()),
        of(pages.next().unwrap_or_default()),
    ]
}

/// Whether the state of a device holds the change of B. None for a change that is not
/// checked: the deletion of a card or of the item A added.
///
/// An item is known by its name, whatever a change wrote after it (`y`, `y-E1`). An item
/// moved to page b must be there and not on page a: left on both, the move is undone
/// (#1683).
fn later_kept(change: Change, state: &str) -> Option<bool> {
    let [on_a, on_b] = items_in(state);
    let is = |item: Item| {
        let name = format!("{item:?}").to_lowercase();
        move |said: &&str| *said == name || said.starts_with(&format!("{name}-E"))
    };
    let kept = match change {
        Change::Body(item) => state.contains(&format!("{}-E2", format!("{item:?}").to_lowercase())),
        Change::Add(Page::Atlas) => state.contains("n2"),
        Change::Add(_) => state.contains("N2"),
        Change::Tag(_) => state.contains("t2"),
        Change::Property(_, key) => state.contains(&format!("{key}=v2")),
        Change::Rename(_) => state.contains("a-r2"),
        Change::Delete(item @ (Item::X | Item::Y | Item::Z | Item::W)) => {
            !on_a.iter().chain(&on_b).any(is(item))
        }
        Change::Delete(_) => return None,
        Change::MoveFirst(item) => on_a.first().is_some_and(is(item)),
        Change::MoveLast(item) => on_a.last().is_some_and(is(item)),
        Change::MoveToPageB(item) => on_b.iter().any(is(item)) && !on_a.iter().any(is(item)),
        Change::Define(key, page) => {
            state.contains(&format!("{key}:{}", if page { "page" } else { "item" }))
        }
        Change::Undefine(key) => state.contains(&format!("{key}:none")),
        Change::DeletePage(Page::A) => state.starts_with("GONE["),
        Change::DeletePage(_) => return None,
    };
    Some(kept)
}

/// The cases in which a text is lost and no `.conflict` file holds it: an item is edited on
/// one device and moved to another page on the other at the same time, and the move is the
/// later of the two by the dates. The device that moved the item takes the item in the file
/// of the old page for an item of another page and refuses it (`of_another_page`). ADR 105
/// keeps a file whose edit a later change or a deletion refuses (decision 4), and names no
/// item moved to another page. The device that edited the item drops it afterwards as an
/// item the other device deleted, once it wrote its file. They are in #1661.
const NOT_KEPT: [(&str, bool, Arrival); 6] = [
    ("body/move-to-page same-item", false, Arrival::Straight),
    ("body/move-to-page same-item", true, Arrival::Straight),
    ("body/move-to-page same-item", true, Arrival::Crossed),
    ("move-to-page/body same-item", false, Arrival::Crossed),
    ("move-to-page/body same-item", true, Arrival::Straight),
    ("move-to-page/body same-item", true, Arrival::Crossed),
];

fn is_not_kept(case: &Case) -> bool {
    let listed = NOT_KEPT
        .iter()
        .any(|(pair, written_first, arrival)| case.is(pair, false, *written_first, *arrival));
    // The second change is made a second after the first, so it is the later one unless the
    // clock of the second device is behind
    let second_is_later = case.second_ahead || case.skew == 0;
    let move_is_second = matches!(case.second, Change::MoveToPageB(_));
    listed && move_is_second == second_is_later
}

/// The pairs in which one device moves an item within its page and the other changes the
/// text of that item. At the same time, the later of the two takes the whole item, so the
/// move is lost when the text is the later: no text is gone, and the page as it was is kept
const MOVE_AND_TEXT: [&str; 2] = ["move/body same-item", "body/move same-item"];

/// The first change wrote a text that the second change replaces or deletes: in an ordered
/// case the second device took the text in before, so its user saw it
fn second_is_of_the_text_of_first(case: &Case) -> bool {
    let item_of_first = match case.first {
        Change::Body(item) => item,
        Change::Add(_) => Item::New,
        _ => return false,
    };
    matches!(case.second, Change::Body(item) | Change::Delete(item) if item == item_of_first)
}

/// The shared folder of the two devices: it brings what one device wrote to the folder of
/// the other, as a cloud folder does, when the test says so
#[derive(Default)]
struct Folder {
    /// The files of each device as the folder last brought them over
    brought: [BTreeMap<String, Vec<u8>>; 2],
    /// The names of the files each device has had, to tell a file it deleted from one it
    /// never had
    had: [BTreeSet<String>; 2],
    /// Each file as both devices last had it alike
    alike: BTreeMap<String, Vec<u8>>,
}

/// The files of the folder of a device by their paths, without the backups of conflicts,
/// which a device never takes in
fn files_of(root: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(dir: &Path, root: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, root, out);
                continue;
            }
            let rel = path.strip_prefix(root).unwrap().to_string_lossy();
            if !rel.contains(".conflict") {
                out.insert(rel.into_owned(), std::fs::read(&path).unwrap_or_default());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

struct World {
    a: Device,
    b: Device,
    page_a: Hmtid,
    page_b: Hmtid,
    atlas: Hmtid,
    items: BTreeMap<&'static str, Hmtid>,
    /// The item the first change added, if it added one
    added: RefCell<Option<Hmtid>>,
    folder: RefCell<Folder>,
    written_first: bool,
}

impl World {
    /// Two devices that hold the same pages, items, cards and definitions, twenty minutes
    /// after they were made. The clock of one is ahead from the start
    fn new(dir: &Path, case: &Case) -> World {
        let (a_ahead, b_ahead) = if case.second_ahead {
            (0, case.skew)
        } else {
            (case.skew, 0)
        };
        let a = Device::with_clock_ahead_by(&dir.join("a"), a_ahead);
        let b = Device::with_clock_ahead_by(&dir.join("b"), b_ahead);
        let page_a = a.doc("a");
        let page_b = a.doc("b");
        a.doc("index_atlas");
        let atlas = a.atlas_id();
        let mut items = BTreeMap::new();
        for (name, page, body) in [
            ("x", &page_a, "x"),
            ("y", &page_a, "y"),
            ("z", &page_a, "z"),
            ("w", &page_b, "w"),
            ("c1", &atlas, "[[d/c1]]"),
            ("c2", &atlas, "[[d/c2]]"),
            ("c3", &atlas, "[[d/c3]]"),
        ] {
            items.insert(name, a.add(page, body));
        }
        a.define("score_n", "number", false);
        a.define("rank_n", "number", false);
        a.define("note", "text", true);
        a.define("memo", "text", true);
        let world = World {
            a,
            b,
            page_a,
            page_b,
            atlas,
            items,
            added: RefCell::new(None),
            folder: RefCell::new(Folder::default()),
            written_first: case.written_first,
        };
        for _ in 0..2 {
            world.a_to_b();
            world.b_to_a();
        }
        world.time_passes(20 * 60_000);
        world
    }

    fn time_passes(&self, millis: i64) {
        self.a.clock.advance(millis);
        self.b.clock.advance(millis);
    }

    /// Answers "delete" to the question about the file of a page of the changes that went, as
    /// the server does for the user (`pending_submit`). The files of tag pages stay asked.
    /// Gives the pages it deleted, each with what its items said on the device right before.
    fn answer_delete(&self) -> Vec<(Hmtid, Vec<String>)> {
        let mut deleted = Vec::new();
        for device in [&self.a, &self.b] {
            let missing = device
                .core
                .file_sync_state
                .find_missing()
                .unwrap_or_default();
            for file in missing {
                if [&self.page_a, &self.page_b].contains(&&file.page_id) {
                    let pages = &device.core.page_service;
                    let items = pages.get_page_items(&file.page_id).unwrap_or_default();
                    pages.delete_page(&file.page_id).unwrap();
                    let bodies = items.into_iter().map(|item| item.body).collect();
                    deleted.push((file.page_id, bodies));
                }
            }
        }
        deleted
    }

    /// Whether a device holds the page still
    fn holds(&self, page: &Hmtid) -> bool {
        let there =
            |device: &Device| matches!(device.core.page_service.get_page(page), Ok(Some(_)));
        there(&self.a) || there(&self.b)
    }

    fn a_to_b(&self) {
        self.bring(&self.a, &self.b, 0);
    }

    fn b_to_a(&self) {
        self.bring(&self.b, &self.a, 1);
    }

    /// The folder brings what `from` wrote since the last time to `to`, which takes it in.
    /// A file that `to` wrote too meanwhile stays beside it as a conflicted copy, under the
    /// name Dropbox gives one.
    fn bring(&self, from: &Device, to: &Device, slot: usize) {
        from.export();
        let now = files_of(&from.root);
        {
            let mut folder = self.folder.borrow_mut();
            for (rel, content) in &now {
                if folder.brought[slot].get(rel) == Some(content) {
                    continue;
                }
                let target = to.root.join(rel);
                if self.written_first && rel.ends_with(".md") {
                    if let Ok(theirs) = std::fs::read(&target) {
                        if &theirs != content && folder.alike.get(rel) != Some(&theirs) {
                            let copy = format!(
                                "{} (PC{}'s conflicted copy 2026-11-05).md",
                                rel.trim_end_matches(".md"),
                                1 - slot
                            );
                            std::fs::write(to.root.join(copy), theirs).unwrap();
                        }
                    }
                }
                folder.alike.insert(rel.clone(), content.clone());
                std::fs::create_dir_all(target.parent().unwrap()).unwrap();
                let time_before = std::fs::metadata(&target).and_then(|m| m.modified());
                std::fs::write(&target, content).unwrap();
                // This helper brings a file with a later time than the device wrote its own:
                // that is what it assumes of a cloud folder, not what was checked of a real
                // one. Here a file can come within the same tick of the file system, with
                // the same size, and the scan skips a file whose size and time, to the
                // millisecond, are those of its record, without a look at its content
                // (`unchanged_on_disk` in `reconcile_service.rs`): it would take the file for
                // the one it wrote. So the file is dated later, and the table does not see
                // what a real folder does there: issue #1733. A
                // file written long before keeps the time of this write: dated back to just
                // after the old one, it would look older than the change it brings
                if let Ok(before) = time_before {
                    let file = std::fs::File::options().write(true).open(&target).unwrap();
                    let written = file.metadata().and_then(|m| m.modified()).unwrap();
                    let later = written.max(before + std::time::Duration::from_millis(5));
                    file.set_modified(later).unwrap();
                }
            }
            // What the sender had in its folder and has no more, it deleted
            for rel in &folder.had[slot] {
                if !now.contains_key(rel) {
                    let _ = std::fs::remove_file(to.root.join(rel));
                }
            }
            folder.had[slot] = now.keys().cloned().collect();
            folder.brought[slot] = now;
        }
        to.core.reconcile.scan();
        let after = files_of(&to.root).into_keys();
        self.folder.borrow_mut().had[1 - slot].extend(after);
    }

    fn id_of(&self, item: Item) -> Result<Hmtid, String> {
        let name = match item {
            Item::New => return self.added.borrow().clone().ok_or("no item added".into()),
            other => format!("{other:?}").to_lowercase(),
        };
        Ok(self.items[name.as_str()].clone())
    }

    fn page(&self, page: Page) -> &Hmtid {
        match page {
            Page::A => &self.page_a,
            Page::B => &self.page_b,
            Page::Atlas => &self.atlas,
        }
    }

    /// The device makes the change. What it writes is marked with `mark`, to tell the
    /// changes of the two devices apart in the end. A change the device refuses is no
    /// failure: after a deletion that came in, say, the item is not there to change.
    fn apply(&self, device: &Device, change: Change, mark: &str) -> Result<(), String> {
        let result = self.change(device, change, mark);
        if self.written_first {
            device.export();
        }
        result.map_err(|e| format!("{e:?}").chars().take(60).collect())
    }

    fn change(&self, device: &Device, change: Change, mark: &str) -> Result<(), AppError> {
        let items = &device.core.item_service;
        let pages = &device.core.page_service;
        let journal = &device.core.journal;
        let no_item = |e: String| AppError::NotFound(e);
        match change {
            Change::Body(item) => {
                let name = format!("{item:?}").to_lowercase();
                let body = match item {
                    Item::C1 | Item::C2 | Item::C3 => format!("[[d/{name}-E{mark}]]"),
                    _ => format!("{name}-E{mark}"),
                };
                let id = self.id_of(item).map_err(no_item)?;
                items.update_item(&id, Some(&body), None, None)?;
            }
            Change::Delete(item) => items.delete_item(&self.id_of(item).map_err(no_item)?)?,
            Change::MoveFirst(item) | Change::MoveLast(item) | Change::MoveToPageB(item) => {
                let (page, position) = match change {
                    Change::MoveFirst(_) => (&self.page_a, ItemPosition::First),
                    Change::MoveLast(_) => (&self.page_a, ItemPosition::Last),
                    _ => (&self.page_b, ItemPosition::Last),
                };
                let id = self.id_of(item).map_err(no_item)?;
                items.move_items(&[id], page, &position, None)?;
            }
            Change::Add(page) => {
                let body = match page {
                    Page::Atlas => format!("[[d/n{mark}]]"),
                    _ => format!("N{mark}"),
                };
                let item = items.create_item(self.page(page), &ItemPosition::Last, 1, &body)?;
                if mark == "1" {
                    *self.added.borrow_mut() = Some(item.id);
                }
            }
            Change::Tag(page) => {
                pages.set_property(self.page(page), "tags", "tags", &format!("t{mark}"))?;
            }
            Change::Property(page, key) => {
                pages.set_property(self.page(page), key, "text", &format!("v{mark}"))?;
            }
            Change::Define(key, page) => {
                journal.add_property_definition(AddPropertyDefinitionInput {
                    key: Some(key.to_string()),
                    value_type: Some("number".to_string()),
                    page: Some(page),
                })?;
            }
            Change::Undefine(key) => {
                journal.delete_property_definition(key, &ChangedBy::Mcp)?;
            }
            Change::Rename(page) => {
                let name = format!("a-r{mark}");
                let id = self.page(page).as_str();
                journal.update_page(id, Some(&name), Some("d/"), false, &by_the_client())?;
            }
            Change::DeletePage(page) => {
                journal.delete_page(self.page(page).as_str(), &by_the_client())?;
            }
        }
        Ok(())
    }

    /// All that the changes can touch, as the device holds it: the names, items, tags and
    /// properties of the pages, the cards and the definitions. No id and no date is in it,
    /// so two devices that hold the same give the same.
    fn state_of(&self, device: &Device) -> String {
        let pages = &device.core.page_service;
        let bodies = |page: &Hmtid| {
            let items = pages.get_page_items(page).unwrap_or_default();
            let bodies = items.into_iter().map(|i| i.body).filter(|b| !b.is_empty());
            bodies.collect::<Vec<_>>().join(",")
        };
        let name = |page: &Hmtid| {
            let page = pages.get_page(page).ok().flatten();
            page.map_or("GONE".to_string(), |p| p.name)
        };
        let tags = |page: &Hmtid| pages.page_tags(page).unwrap_or_default().join(",");
        let properties = pages
            .page_properties(&self.page_a)
            .map(|(scalars, _)| {
                let of_page = scalars.into_values().flatten();
                of_page.map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>()
            })
            .unwrap_or_default()
            .join(",");
        let definition = |key: &str| {
            let found = device.core.properties.find_definition(key).ok().flatten();
            found.map_or("none", |d| if d.page { "page" } else { "item" })
        };
        format!(
            "{}[{}] tags[{}] props[{}] | {}[{}] tags[{}] | atlas[{}] | score_n:{} rank_n:{} \
             level_n:{}",
            name(&self.page_a),
            bodies(&self.page_a),
            tags(&self.page_a),
            properties,
            name(&self.page_b),
            bodies(&self.page_b),
            tags(&self.page_b),
            bodies(&self.atlas).replace("[[d/", "").replace("]]", ""),
            definition("score_n"),
            definition("rank_n"),
            definition("level_n"),
        )
    }
}

/// How a case ended
#[derive(Debug, PartialEq)]
struct End {
    a: String,
    b: String,
    /// The backups of conflicts in the folder of each device
    backups: [usize; 2],
    /// The backups among them that are copies of the page of the device itself
    local_backups: usize,
    /// The conflicted copies no device took in
    copies_left: usize,
    /// The changes a device refused
    refused: String,
    /// The files each device holds as deleted, to ask the user about. They are printed and
    /// not held against a rule: the file of a tag page that went with its last tag on one
    /// device is such a file on the other.
    missing: [usize; 2],
    /// The texts that are lost: what a change wrote into an item or a card, and no device
    /// holds in the end. Each is the mark of its change, and whether a backup of a conflict
    /// on either device holds the text. A text the user of the other device saw before
    /// changing or deleting its item is not among them.
    lost: Vec<(String, bool)>,
    /// The marks of the changes whose text went with a page that the answer "delete" of the
    /// user deleted, and that no device holds in the end. They are not among `lost`
    /// (ADR 111, #1685).
    deleted_by_answer: Vec<String>,
    /// The pages the answer deleted that a device holds in the end all the same
    answered_pages_left: usize,
}

/// Tells the texts the changes wrote that no device holds in the end into those the sync
/// lost, each with whether a backup of a conflict holds it, and those that went with a page
/// the user deleted by the answer to the question about its file: the marks of their
/// changes. Only a text that an item of such a page held right before the answer deleted
/// the page is of the second kind (ADR 111, #1685).
fn lost_and_deleted_by_answer(
    written: Vec<(String, String)>,
    ends: [&str; 2],
    kept: &[String],
    answered: &[String],
) -> (Vec<(String, bool)>, Vec<String>) {
    let gone = written
        .into_iter()
        .filter(|(_, text)| ends.iter().all(|end| !end.contains(text.as_str())));
    let (by_answer, lost): (Vec<_>, Vec<_>) = gone.partition(|(_, text)| answered.contains(text));
    let in_a_backup = |text: &str| kept.iter().any(|line| line.contains(text));
    (
        lost.into_iter()
            .map(|(mark, text)| (mark, in_a_backup(&text)))
            .collect(),
        by_answer.into_iter().map(|(mark, _)| mark).collect(),
    )
}

/// The text the change writes into an item or a card, if it writes one
fn text_of(change: Change, mark: &str) -> Option<String> {
    match change {
        Change::Body(item) => Some(format!("{}-E{mark}", format!("{item:?}").to_lowercase())),
        Change::Add(Page::Atlas) => Some(format!("n{mark}")),
        Change::Add(_) => Some(format!("N{mark}")),
        _ => None,
    }
}

/// The lines of the backups of conflicts of the device that hold what items and cards say:
/// no front matter and no line of ids and dates
fn kept_lines(device: &Device) -> Vec<String> {
    let backups = device.conflicts();
    let backups = backups.iter().filter(|path| path.contains(".conflict-"));
    let texts = backups.map(|path| std::fs::read_to_string(path).unwrap_or_default());
    let lines = texts.flat_map(|text| {
        let body = text
            .splitn(3, "---\n")
            .last()
            .unwrap_or_default()
            .to_string();
        let lines = body.lines().filter(|line| !line.starts_with("<!--"));
        lines.map(str::to_string).collect::<Vec<_>>()
    });
    lines.collect()
}

fn count_files(device: &Device, part_of_name: &str) -> usize {
    let conflicts = device.conflicts();
    conflicts
        .iter()
        .filter(|p| p.contains(part_of_name))
        .count()
}

fn run(case: &Case) -> End {
    let dir = tempfile::tempdir().unwrap();
    let w = World::new(dir.path(), case);
    let mut refused = Vec::new();
    let mut written = Vec::new();
    let mut make = |device: &Device, change: Change, mark: &str| match w.apply(device, change, mark)
    {
        Ok(()) => written.extend(text_of(change, mark).map(|text| (mark.to_string(), text))),
        Err(e) => refused.push(format!("{mark}: {e}")),
    };
    make(&w.a, case.first, "1");
    if case.ordered {
        w.a_to_b();
    }
    w.time_passes(1_000);
    make(&w.b, case.second, "2");
    match (case.ordered, case.arrival) {
        (true, Arrival::Straight) | (false, Arrival::Crossed) => {
            w.b_to_a();
            w.a_to_b();
        }
        (true, Arrival::Crossed) => {
            let other = if case.pair.starts_with("atlas") {
                Item::C3
            } else {
                Item::Z
            };
            make(&w.a, Change::Body(other), "U");
            w.a_to_b();
            w.b_to_a();
        }
        (false, Arrival::Straight) => {
            w.a_to_b();
            w.b_to_a();
        }
    }
    // The files go to and fro until nothing changes, also once the clock that is behind has
    // passed the dates the other gave
    for _ in 0..3 {
        w.a_to_b();
        w.b_to_a();
    }
    w.time_passes(case.skew + 60_000);
    let answered = w.answer_delete();
    for _ in 0..2 {
        w.a_to_b();
        w.b_to_a();
    }
    let (a, b) = (w.state_of(&w.a), w.state_of(&w.b));
    let kept = [kept_lines(&w.a), kept_lines(&w.b)].concat();
    let seen_and_replaced = case.ordered && second_is_of_the_text_of_first(case);
    let written = written
        .into_iter()
        .filter(|(mark, _)| !(seen_and_replaced && mark == "1"))
        .collect();
    let bodies: Vec<String> = answered.iter().flat_map(|(_, b)| b.clone()).collect();
    let (lost, deleted_by_answer) = lost_and_deleted_by_answer(written, [&a, &b], &kept, &bodies);
    End {
        a,
        b,
        lost,
        deleted_by_answer,
        answered_pages_left: answered.iter().filter(|(page, _)| w.holds(page)).count(),
        backups: [
            count_files(&w.a, ".conflict-"),
            count_files(&w.b, ".conflict-"),
        ],
        local_backups: count_files(&w.a, ".conflict-local-")
            + count_files(&w.b, ".conflict-local-"),
        copies_left: count_files(&w.a, "conflicted copy") + count_files(&w.b, "conflicted copy"),
        refused: refused.join("; "),
        missing: [&w.a, &w.b].map(|d| d.core.file_sync_state.find_missing().map_or(0, |m| m.len())),
    }
}

/// The skews of the table, in milliseconds, unless the environment gives others
fn skews() -> Vec<i64> {
    let Ok(given) = std::env::var("JOURNAL_TEST_MATRIX_SKEWS") else {
        return vec![3_000, 300_000];
    };
    given
        .split(',')
        .map(|s| s.trim().parse().unwrap())
        .collect()
}

/// The names of the columns of a printed line, in their order. The line `H` carries them,
/// and `scripts/sync-matrix-summary.py` finds its columns by these names: a column may be
/// added or moved here without a change there, a name it reads may not be changed.
const COLUMNS: [&str; 16] = [
    "pair",
    "order",
    "second",
    "arrival",
    "skew",
    "written_first",
    "a",
    "b",
    "backups_a",
    "backups_b",
    "copies_left",
    "refused",
    "missing_a",
    "missing_b",
    "lost",
    "local_backups",
];

/// The case and its end as the columns of a printed line
fn row(case: &Case, end: &End) -> [String; COLUMNS.len()] {
    let order = if case.ordered {
        "ordered"
    } else {
        "concurrent"
    };
    let second = if case.second_ahead { "ahead" } else { "behind" };
    [
        case.pair.to_string(),
        order.to_string(),
        second.to_string(),
        format!("{:?}", case.arrival),
        case.skew.to_string(),
        (case.written_first as u8).to_string(),
        end.a.to_string(),
        end.b.to_string(),
        end.backups[0].to_string(),
        end.backups[1].to_string(),
        end.copies_left.to_string(),
        end.refused.to_string(),
        end.missing[0].to_string(),
        end.missing[1].to_string(),
        format!("{:?}", end.lost),
        end.local_backups.to_string(),
    ]
}

fn print(case: &Case, end: &End) {
    static HEADER: std::sync::Once = std::sync::Once::new();
    if std::env::var("JOURNAL_TEST_MATRIX_PRINT").is_ok() {
        HEADER.call_once(|| println!("H\t{}", COLUMNS.join("\t")));
        println!("R\t{}", row(case, end).join("\t"));
    }
}

/// Holds the case against the rules, with the end of the same case with the clocks together.
/// Gives what breaks a rule, in words.
fn broken_rules(case: &Case, end: &End, together: &End) -> Vec<String> {
    let mut broken = Vec::new();
    let alike = end.a == end.b;
    if alike == is_not_alike(case) {
        broken.push(format!(
            "{case}: the devices end {}\n  A: {}\n  B: {}",
            if alike {
                "alike, though listed in NOT_ALIKE"
            } else {
                "apart"
            },
            end.a,
            end.b
        ));
    }
    let inside_the_limit = case.skew < RISE_LIMIT_MILLIS;
    // A change B could not make, as of an item A deleted, has nothing to keep
    let made = !end.refused.contains("2: ");
    let on_both = later_kept(case.second, &end.a).zip(later_kept(case.second, &end.b));
    if let (true, true, true, Some((on_a, on_b))) = (case.ordered, made, inside_the_limit, on_both)
    {
        let kept = on_a && on_b;
        if kept == is_later_not_kept(case) {
            broken.push(format!(
                "{case}: the change of B ({:?}) is {}
  A: {}
  B: {}",
                case.second,
                if kept {
                    "kept, though listed in LATER_NOT_KEPT"
                } else {
                    "lost"
                },
                end.a,
                end.b
            ));
        }
    }
    let all_kept = end.lost.iter().all(|(_, kept)| *kept);
    if inside_the_limit && all_kept == is_not_kept(case) {
        broken.push(format!(
            "{case}: {}: {:?}\n  A: {}\n  B: {}",
            if all_kept {
                "no text is lost without a .conflict file, though listed in NOT_KEPT"
            } else {
                "a lost text is in no .conflict file (the mark of its change, kept)"
            },
            end.lost,
            end.a,
            end.b
        ));
    }
    // ADR 111, #1685: a text that went with a page the user deleted by the answer is not
    // held against the rule above. In its place: the deletion is whole, and leaves no copy
    if !end.deleted_by_answer.is_empty()
        && (!alike || end.answered_pages_left > 0 || end.backups != [0, 0])
    {
        broken.push(format!(
            "{case}: a text went with a page deleted by the answer of the user ({:?}), and the \
             devices end apart, or one holds the page or a .conflict file ({} pages, {:?} \
             files)\n  A: {}\n  B: {}",
            end.deleted_by_answer, end.answered_pages_left, end.backups, end.a, end.b
        ));
    }
    let move_lost = !case.ordered && MOVE_AND_TEXT.contains(&case.pair);
    if inside_the_limit && end.local_backups > 0 && end.lost.is_empty() && !move_lost {
        broken.push(format!(
            "{case}: a device keeps a copy of its own page, and nothing is lost\n  A: {}\n  B: {}",
            end.a, end.b
        ));
    }
    if case.ordered && case.skew > 0 && inside_the_limit {
        let as_together = (&end.a, &end.b) == (&together.a, &together.b);
        if as_together == is_not_as_together(case) {
            broken.push(format!(
                "{case}: the devices end {}\n  A: {}\n  B: {}\n  together A: {}\n  together B: {}",
                if as_together {
                    "as with the clocks together, though listed in NOT_AS_TOGETHER"
                } else {
                    "otherwise than with the clocks together"
                },
                end.a,
                end.b,
                together.a,
                together.b
            ));
        }
    }
    broken
}

/// Runs the cases of the pairs chosen, each with the clocks together and apart, and fails
/// with every broken rule at once
fn check(chosen: impl Fn(usize, &str) -> bool, only_the_ordered_behind: bool) {
    let mut broken = Vec::new();
    let mut cases = 0;
    for (n, (pair, first, second)) in pairs().into_iter().enumerate() {
        if !chosen(n, pair) {
            continue;
        }
        for written_first in [false, true] {
            for ordered in [true, false] {
                for arrival in [Arrival::Straight, Arrival::Crossed] {
                    let in_the_short_run = ordered && !written_first && arrival == Arrival::Crossed;
                    if only_the_ordered_behind && !in_the_short_run {
                        continue;
                    }
                    let mut case = Case {
                        pair,
                        first,
                        second,
                        ordered,
                        written_first,
                        arrival,
                        skew: 0,
                        second_ahead: true,
                    };
                    let together = run(&case);
                    print(&case, &together);
                    broken.extend(broken_rules(&case, &together, &together));
                    for skew in skews() {
                        for second_ahead in [true, false] {
                            if only_the_ordered_behind && (second_ahead || skew != 300_000) {
                                continue;
                            }
                            case.skew = skew;
                            case.second_ahead = second_ahead;
                            let end = run(&case);
                            print(&case, &end);
                            broken.extend(broken_rules(&case, &end, &together));
                            cases += 1;
                        }
                    }
                }
            }
        }
    }
    assert!(cases > 0);
    assert!(broken.is_empty(), "{}", broken.join("\n"));
}

/// The pairs whose second change is of what the first change touched: the ones a device
/// behind lost before ADR 105
fn is_of_one_target(pair: &str) -> bool {
    ["same-item", "the-new-item", "same-card", "same-key"]
        .iter()
        .any(|target| pair.ends_with(target))
}

/// One half of the cases `cargo test` runs: the ordered changes of one target, not written
/// first, with the second device five minutes behind and one more file of the first device
/// coming first. In this order the change of the device behind went without a backup.
fn ordered_and_behind(of_two: usize) {
    check(|n, pair| n % 2 == of_two && is_of_one_target(pair), true);
}

// 時計が5分遅れた端末が、相手の変更を取り込んだあとで同じ項目・カード・定義を変えると、相手の別の書き出しが先に届いても、2台は、時計が合っているときと同じ結果になる。
#[test]
fn a_change_after_taking_in_by_a_device_behind_ends_as_with_the_clocks_together_0() {
    ordered_and_behind(0);
}

// 同じ。組の残りの半分。
#[test]
fn a_change_after_taking_in_by_a_device_behind_ends_as_with_the_clocks_together_1() {
    ordered_and_behind(1);
}

/// One part in eight of the whole table, so that eight threads share it
fn part(of_eight: usize) {
    check(|n, _| n % 8 == of_eight, false);
}

// 全ケース表（ADR 105の付録）。時間がかかるので、手で回す。
#[test]
#[ignore = "the whole table takes minutes: cargo test -p journal-core --test it sync_matrix -- --ignored"]
fn the_whole_table_part_0() {
    part(0);
}

#[test]
#[ignore = "see the_whole_table_part_0"]
fn the_whole_table_part_1() {
    part(1);
}

#[test]
#[ignore = "see the_whole_table_part_0"]
fn the_whole_table_part_2() {
    part(2);
}

#[test]
#[ignore = "see the_whole_table_part_0"]
fn the_whole_table_part_3() {
    part(3);
}

#[test]
#[ignore = "see the_whole_table_part_0"]
fn the_whole_table_part_4() {
    part(4);
}

#[test]
#[ignore = "see the_whole_table_part_0"]
fn the_whole_table_part_5() {
    part(5);
}

#[test]
#[ignore = "see the_whole_table_part_0"]
fn the_whole_table_part_6() {
    part(6);
}

#[test]
#[ignore = "see the_whole_table_part_0"]
fn the_whole_table_part_7() {
    part(7);
}

/// The case of the pair, with the clocks together
fn case_of(pair: &str, ordered: bool, written_first: bool, arrival: Arrival) -> Case {
    let (pair, first, second) = pairs().into_iter().find(|(p, ..)| *p == pair).unwrap();
    Case {
        pair,
        first,
        second,
        ordered,
        written_first,
        arrival,
        skew: 0,
        second_ahead: true,
    }
}

fn texts(of: &[(&str, &str)]) -> Vec<(String, String)> {
    of.iter()
        .map(|(mark, text)| (mark.to_string(), text.to_string()))
        .collect()
}

// 利用者が確認に「消す」と答えて消えたページの文は、同期が失った文に数えない（ADR 111、#1685）。
#[test]
fn a_text_that_went_with_a_page_deleted_by_the_answer_is_not_a_lost_text() {
    let answered = ["y-E1".to_string(), "z".to_string()];

    let (lost, by_answer) =
        lost_and_deleted_by_answer(texts(&[("1", "y-E1")]), ["x", "x"], &[], &answered);

    assert_eq!(lost, []);
    assert_eq!(by_answer, ["1"]);
}

// 答えで消えたページにはなかった文が、どの端末にもなければ、失われた文として数える。答えでページが消えた場合でも同じ。
#[test]
fn a_text_gone_that_the_page_deleted_by_the_answer_did_not_hold_is_a_lost_text() {
    let answered = ["y".to_string(), "z".to_string()];
    let kept = ["- w-E2".to_string()];

    let (lost, by_answer) = lost_and_deleted_by_answer(
        texts(&[("1", "y-E1"), ("2", "w-E2"), ("U", "z-EU")]),
        ["x", "x z-EU"],
        &kept,
        &answered,
    );

    assert_eq!(lost, [("1".to_string(), false), ("2".to_string(), true)]);
    assert_eq!(by_answer, [] as [&str; 0]);
}

// ページを答えで消していない場合に、控えのない失われた文があれば、表の決まりは破れたままである。
#[test]
fn a_lost_text_in_no_conflict_file_breaks_the_rule_when_no_answer_deleted_its_page() {
    let case = case_of("body/delete-page same-page", false, true, Arrival::Crossed);
    let mut end = run(&case);
    assert_eq!(broken_rules(&case, &end, &end), [] as [&str; 0]);

    end.lost = vec![("1".to_string(), false)];
    end.deleted_by_answer.clear();

    let broken = broken_rules(&case, &end, &end).join("\n");
    assert!(
        broken.contains("a lost text is in no .conflict file"),
        "{broken}"
    );
}

// 見ていない編集のあるページを、利用者が確認に「消す」と答えて消すと、2台は同じになり、どちらにもページはなく、.conflict ファイルも残らない（ADR 111、#1685）。
#[test]
fn a_page_with_an_edit_the_other_device_never_saw_goes_whole_by_the_answer_and_leaves_no_copy() {
    for (pair, ordered, arrival) in [
        ("body/delete-page same-page", true, Arrival::Straight),
        ("body/delete-page same-page", false, Arrival::Crossed),
        ("delete-page/body same-page", false, Arrival::Straight),
    ] {
        let case = case_of(pair, ordered, true, arrival);

        let end = run(&case);

        let mark = if pair.starts_with("body") { "1" } else { "2" };
        assert_eq!(end.deleted_by_answer, [mark], "{case}");
        assert_eq!(end.lost, [], "{case}");
        assert_eq!(end.a, end.b, "{case}");
        assert!(end.a.starts_with("GONE[]"), "{case}: {}", end.a);
        assert_eq!(end.answered_pages_left, 0, "{case}");
        assert_eq!(end.backups, [0, 0], "{case}");
        assert_eq!(broken_rules(&case, &end, &end), [] as [&str; 0], "{case}");
    }
}

// 答えで消したはずのページが残る、.conflict ファイルが残る、2台が違う、のどれでも、表の決まりは破れる。
#[test]
fn a_page_deleted_by_the_answer_that_stays_or_leaves_a_copy_breaks_the_rule() {
    let case = case_of("body/delete-page same-page", false, true, Arrival::Crossed);
    let whole = run(&case);
    let broken = |change: fn(&mut End)| {
        let mut end = run(&case);
        change(&mut end);
        broken_rules(&case, &end, &whole).join("\n")
    };

    assert!(broken(|end| end.answered_pages_left = 1).contains("deleted by the answer"));
    assert!(broken(|end| end.backups = [0, 1]).contains("deleted by the answer"));
    assert!(broken(|end| end.b.push('x')).contains("deleted by the answer"));
}

// 答えで消えたページの文として外すのは、項目の文がまるごと同じときだけである。その文を含むだけの別の項目では外さない。
#[test]
fn a_text_that_is_only_a_part_of_an_item_of_the_page_deleted_by_the_answer_is_a_lost_text() {
    let answered = ["x y-E2 and more".to_string()];

    let (lost, by_answer) =
        lost_and_deleted_by_answer(texts(&[("2", "y-E2")]), ["x", "x"], &[], &answered);

    assert_eq!(lost, [("2".to_string(), false)]);
    assert_eq!(by_answer, [] as [&str; 0]);
}

const START: &str = "a[x,y,z] tags[] props[] | b[w] tags[] | atlas[c1,c2,c3] | score_n:page \
                     rank_n:item level_n:none";

// Bが項目を別のページへ移したことは、項目が移った先のページにだけあるときに、残ったと数える。元のページにもあれば、残っていない。
#[test]
fn a_move_to_another_page_is_kept_when_the_item_is_on_that_page_only() {
    let moved = Change::MoveToPageB(Item::Y);

    assert_eq!(
        later_kept(
            moved,
            &START
                .replace("a[x,y,z]", "a[x,z]")
                .replace("b[w]", "b[w,y-E1]")
        ),
        Some(true)
    );
    assert_eq!(
        later_kept(
            moved,
            &START
                .replace("a[x,y,z]", "a[x,y-E1,z-EU]")
                .replace("b[w]", "b[w,y-E1]")
        ),
        Some(false)
    );
    assert_eq!(later_kept(moved, START), Some(false));
    assert_eq!(
        later_kept(moved, &START.replace("a[x,y,z]", "a[x,z]")),
        Some(false)
    );
}

// Bの削除、ページの中の移動、定義の変更、ページの削除も、端末の状態から、残ったかどうかを見る。
#[test]
fn a_delete_a_move_in_the_page_a_definition_and_a_page_deleted_are_seen_in_the_state() {
    let without_y = START.replace("a[x,y,z]", "a[x,z]");
    assert_eq!(later_kept(Change::Delete(Item::Y), &without_y), Some(true));
    assert_eq!(
        later_kept(Change::Delete(Item::Y), &START.replace(",y,", ",y-E1,")),
        Some(false)
    );
    assert_eq!(later_kept(Change::Delete(Item::New), START), None);
    assert_eq!(later_kept(Change::Delete(Item::C1), START), None);

    let first = START.replace("a[x,y,z]", "a[y-E1,x,z]");
    let last = START.replace("a[x,y,z]", "a[x,z,y]");
    assert_eq!(later_kept(Change::MoveFirst(Item::Y), &first), Some(true));
    assert_eq!(later_kept(Change::MoveFirst(Item::Y), &last), Some(false));
    assert_eq!(later_kept(Change::MoveLast(Item::Y), &last), Some(true));
    assert_eq!(later_kept(Change::MoveLast(Item::Y), START), Some(false));

    assert_eq!(
        later_kept(
            Change::Define("level_n", true),
            &START.replace("level_n:none", "level_n:page")
        ),
        Some(true)
    );
    assert_eq!(
        later_kept(
            Change::Define("level_n", false),
            &START.replace("level_n:none", "level_n:page")
        ),
        Some(false)
    );
    assert_eq!(later_kept(Change::Undefine("score_n"), START), Some(false));
    assert_eq!(later_kept(Change::Undefine("level_n"), START), Some(true));

    assert_eq!(
        later_kept(
            Change::DeletePage(Page::A),
            &START.replace("a[x,y,z]", "GONE[]")
        ),
        Some(true)
    );
    assert_eq!(later_kept(Change::DeletePage(Page::A), START), Some(false));
}

// Aが編集した項目を、Bが取り込んでから別のページへ移す。Aの別の書き出しが先に届くと、移動は戻り、項目は両方のページに残る（#1683）。表の決まりは、これを見つける。
#[test]
fn a_move_to_another_page_that_an_older_file_undoes_is_caught_as_a_later_change_not_kept() {
    for written_first in [false, true] {
        let case = case_of(
            "body/move-to-page same-item",
            true,
            written_first,
            Arrival::Crossed,
        );

        let end = run(&case);

        assert_eq!(
            later_kept(case.second, &end.a),
            Some(false),
            "{case}: {}",
            end.a
        );
        assert!(is_later_not_kept(&case), "{case}");
        assert_eq!(broken_rules(&case, &end, &end), [] as [&str; 0], "{case}");
    }
}
