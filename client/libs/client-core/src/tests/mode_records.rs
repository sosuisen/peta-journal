//! The record of how the modes of the outline behave now (ADR 119, the first step): lists of
//! events sent to a small page, with what the view shows after each event. The later steps of
//! ADR 119 change how the core holds the modes, not what it does, so the same lists have to make
//! the same record.
//!
//! The record is `client/libs/client-core/records/modes.json`. Check it with
//!
//! ```text
//! cd client && cargo test -p client-core --lib tests::mode_records
//! ```
//!
//! and write it again, after a change that is meant to change the behavior, with
//!
//! ```text
//! cd client && PETA_WRITE_EXAMPLES=1 cargo test -p client-core --lib tests::mode_records
//! ```
//!
//! The harness checks the invariants of the modes after every event here too (`crate::modes`).
//!
//! Most lists are drawn by proptest from a fixed seed, so they are the same at every run. A few
//! lists are written by hand, for what the drawn lists might miss.

use crate::app::{EditPlace, Event, SelectionKey};
use crate::changes::examples::is_current;
use crate::harness::{item, Harness};
use crate::modes::shown_mode;
use crate::testing::item_with;
use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::{Config, RngAlgorithm, TestRng, TestRunner};
use serde_json::{json, Value};
use std::path::PathBuf;

/// The file of the record, in the repository.
fn records_file() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("records/modes.json")
}

/// The ids of the items of the page.
const IDS: [&str; 6] = ["a", "a1", "a2", "b", "c", "c1"];

/// The page: `a` with its children `a1` and `a2`, `b`, and `c` folded over its child `c1`.
fn page() -> Harness {
    Harness::with_items(vec![
        item("a", 1, "body of a"),
        item("a1", 2, "body of a1"),
        item("a2", 2, "body of a2"),
        item("b", 1, "body of b"),
        item_with("c", 1, |i| {
            i.body = "body of c".into();
            i.collapsed = true;
        }),
        item("c1", 2, "body of c1"),
    ])
}

/// What the user, the shell or the server does next.
#[derive(Debug, Clone)]
enum Step {
    /// The user presses the body of an item (`EditRequested`).
    Click(&'static str),
    /// The user types a letter into the field of the item focused now, if there is one.
    Type,
    /// The field of an item loses the focus (`EditFinished`).
    Finish(&'static str),
    /// The field of an item loses the focus, with the app focused (`EditorBlurred`).
    Blur(&'static str),
    /// The server keeps its answers to the saves of the items from now on.
    HoldSaves,
    /// The server gives the answers it kept, and answers at once from now on. The editors of
    /// the saved items close then (`EditorClosed`).
    ReleaseSaves,
    /// A key of a selection, or of the page (`SelectionKey`).
    Key(SelectionKey),
    /// Down or Up on the page, with the item at the edge of the screen (`SelectItem`).
    SelectSeen(&'static str),
    /// Shift with an arrow out of the field of an item (`ShiftSelect`).
    ShiftSelect(&'static str),
    /// The mouse drags out of the field of an item (`DragBeyondBounds`).
    DragOut(&'static str),
    /// The mouse, with its button held, enters an item (`ItemMouseEnter`).
    MouseEnter(&'static str),
    /// The mouse button is released (`SelectionMouseUp`).
    MouseUp,
    /// The user clicks outside the items (`SelectionClickOutside`).
    ClickOutside,
    /// Ctrl+Z in the field of an item (`Event::Undo`).
    UndoInEditor,
}

/// Any step on the page.
fn any_step() -> impl Strategy<Value = Step> {
    let id = || proptest::sample::select(IDS.to_vec());
    let key = proptest::sample::select(vec![
        SelectionKey::Up,
        SelectionKey::Down,
        SelectionKey::Edit,
        SelectionKey::Escape,
        SelectionKey::ExtendUp,
        SelectionKey::ExtendDown,
        SelectionKey::Undo,
        SelectionKey::Redo,
        SelectionKey::Delete,
    ]);
    prop_oneof![
        3 => id().prop_map(Step::Click),
        3 => Just(Step::Type),
        2 => id().prop_map(Step::Finish),
        1 => id().prop_map(Step::Blur),
        1 => Just(Step::HoldSaves),
        1 => Just(Step::ReleaseSaves),
        4 => key.prop_map(Step::Key),
        2 => id().prop_map(Step::SelectSeen),
        1 => id().prop_map(Step::ShiftSelect),
        1 => id().prop_map(Step::DragOut),
        1 => id().prop_map(Step::MouseEnter),
        1 => Just(Step::MouseUp),
        1 => Just(Step::ClickOutside),
        1 => Just(Step::UndoInEditor),
    ]
}

/// The number of lists that proptest draws, and the number of steps in each.
const DRAWN_LISTS: usize = 60;
const STEPS: usize = 24;

/// The lists of steps that proptest draws from the fixed seed.
fn drawn_lists() -> Vec<Vec<Step>> {
    let rng = TestRng::from_seed(RngAlgorithm::ChaCha, &[7; 32]);
    let mut runner = TestRunner::new_with_rng(Config::default(), rng);
    let list = proptest::collection::vec(any_step(), STEPS);
    (0..DRAWN_LISTS)
        .map(|_| list.new_tree(&mut runner).unwrap().current())
        .collect()
}

/// The lists written by hand: an item awaits its save in Read, and Down, Up and Ctrl+Z on the
/// page do nothing meanwhile; the same keys after the save; a drag into a selection.
fn written_lists() -> Vec<Vec<Step>> {
    use SelectionKey::*;
    use Step::*;
    vec![
        vec![
            Click("b"),
            Type,
            HoldSaves,
            Finish("b"),
            SelectSeen("a"),
            Key(Undo),
            ReleaseSaves,
            SelectSeen("a"),
            Key(Escape),
            Key(Undo),
        ],
        vec![
            Click("a"),
            Type,
            HoldSaves,
            Click("b"),
            ShiftSelect("b"),
            ReleaseSaves,
            Key(Edit),
        ],
        vec![
            Click("a"),
            DragOut("a"),
            MouseEnter("b"),
            MouseUp,
            ClickOutside,
            Key(Down),
            Key(Escape),
        ],
    ]
}

/// Sends a step to the core of the harness.
fn send(h: &mut Harness, step: &Step) {
    let event = match step {
        Step::Click(id) => Event::EditRequested {
            item_id: id.to_string(),
            place: EditPlace::Unplaced,
        },
        Step::Type => {
            let Some(id) = h.view().outline.focus_request.map(|r| r.item_id) else {
                return;
            };
            let Some(item) = h.model.state.get_item_by_id(&id) else {
                return;
            };
            let body = format!("{}x", item.body);
            Event::Typed {
                item_id: id,
                cursor: body.chars().count(),
                body,
                now_ms: h.now_ms,
                told: 0,
            }
        }
        Step::Finish(id) => Event::EditFinished {
            item_id: id.to_string(),
        },
        Step::Blur(id) => Event::EditorBlurred {
            item_id: id.to_string(),
            cursor: 0,
            app_focused: true,
        },
        Step::HoldSaves => return h.hold("UpdateItem"),
        Step::ReleaseSaves => return h.release_held(),
        Step::Key(key) => Event::SelectionKey(*key),
        Step::SelectSeen(id) => Event::SelectItem {
            item_id: id.to_string(),
        },
        Step::ShiftSelect(id) => Event::ShiftSelect {
            item_id: id.to_string(),
        },
        Step::DragOut(id) => Event::DragBeyondBounds {
            item_id: id.to_string(),
        },
        Step::MouseEnter(id) => Event::ItemMouseEnter {
            item_id: id.to_string(),
        },
        Step::MouseUp => Event::SelectionMouseUp,
        Step::ClickOutside => Event::SelectionClickOutside,
        Step::UndoInEditor => Event::Undo,
    };
    h.send(event);
}

/// What the view shows now, with the orders to the shell since `ui_seen`, on one line: the mode,
/// whether the view is in selection mode, each row with `*` when edited and `+` when selected,
/// the item the view asks to focus, and the orders.
fn shown(h: &Harness, ui_seen: usize) -> String {
    let view = h.view().outline;
    let rows: Vec<String> = view
        .rows
        .iter()
        .map(|row| {
            let edited = if row.is_editing { "*" } else { "" };
            let selected = if row.is_selected { "+" } else { "" };
            format!("{}{edited}{selected}", row.item.id)
        })
        .collect();
    let focus = view.focus_request.map_or("-".to_string(), |r| r.item_id);
    let orders: Vec<String> = h.ui[ui_seen..].iter().map(|op| format!("{op:?}")).collect();
    format!(
        "{:?} selection_mode={} rows=[{}] focus={focus} ui=[{}]",
        shown_mode(&h.model),
        view.selection_mode,
        rows.join(" "),
        orders.join(", ")
    )
}

/// The record of a list of steps: each step, then what the view shows after it.
fn record(steps: &[Step]) -> Value {
    let mut h = page();
    let mut lines = vec![format!("start: {}", shown(&h, 0))];
    for step in steps {
        let ui_seen = h.ui.len();
        send(&mut h, step);
        lines.push(format!("{step:?}: {}", shown(&h, ui_seen)));
    }
    json!(lines)
}

// 決まった出来事の列を送ったときの、1つごとのviewの要点は、記録のファイルと同じである。`PETA_WRITE_EXAMPLES=1`を付けて回すと、書き直す。
#[test]
fn the_record_of_the_modes_is_current() {
    let lists: Vec<Value> = written_lists()
        .iter()
        .chain(drawn_lists().iter())
        .map(|steps| record(steps))
        .collect();

    is_current(&records_file(), "lists", json!(lists)).unwrap();
}
