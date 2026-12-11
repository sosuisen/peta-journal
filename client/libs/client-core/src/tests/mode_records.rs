//! The record of how the modes of the outline behave now (ADR 119, the first step): lists of
//! events sent to a small page, with what the view shows after each event. The later steps of
//! ADR 119 change how the core holds the modes, not what it does, so the same lists have to make
//! the same record. The record has only what the view shows, not the mode the model holds
//! (`crate::modes::shown_mode`): how the model holds it is what the later steps change.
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

use crate::app::{EditPlace, Event, Route, SelectionKey};
use crate::changes::examples::is_current;
use crate::effects::ApiOutput;
use crate::harness::{item, Harness};
use crate::model::{DocPage, Page, PageWithItems};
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

/// The page of the harness, as the server has it.
fn shown_page() -> Page {
    Page {
        id: "page1".into(),
        name: "test-page".into(),
        page_type: "doc".into(),
        ..Default::default()
    }
}

/// What the user, the shell or the server does next. A step that the user takes on an item
/// (a click, a selection, a drag, the mouse entering it) is not sent for an item that is not seen, as one under a
/// folded item: the shell sends none. A field that loses the focus (`Finish`, `Blur`) is sent
/// for any item, a folded one too, so the core also meets the end of an edit it did not begin.
#[derive(Debug, Clone)]
enum Step {
    /// The user presses the body of an item (`EditRequested`).
    Click(&'static str),
    /// The user types a letter at the end of the item edited now, if there is one.
    Type,
    /// The field of an item loses the focus (`EditFinished`).
    Finish(&'static str),
    /// The field of an item loses the focus, with the app focused (`EditorBlurred`).
    Blur(&'static str),
    /// The window loses the focus while an item is edited (`EditorBlurred` with the app not
    /// focused, then `AppLostFocus`).
    LeaveWindow,
    /// The window gets the focus again (`AppGotFocus`).
    BackToWindow,
    /// Enter at the end of the item edited now splits it (`EnterPressed`, then `SplitDone`).
    Enter,
    /// Up or Down out of the item edited now (`NavigateUp`, `NavigateDown`), which moves the
    /// edit at once.
    Navigate { down: bool },
    /// Backspace at the start of the item edited now joins it to the item above
    /// (`BackspaceAtStart`).
    BackspaceAtStart,
    /// The server keeps its answers to the requests of the operation from now on: the saves of
    /// the items (`UpdateItem`), or the batches of a split or a join (`ApplyBatch`).
    Hold(&'static str),
    /// The server gives the answers it kept, and answers at once from now on. The editors of
    /// the saved items close then (`EditorClosed`), and a split edits its new item (`SplitDone`).
    Release,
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
    /// The page is read again, as after a change of its file (`ReloadShownPage`, then
    /// `PageReplaced`). The server has the items as they are shown.
    Reload,
    /// The page is opened again on a URL that names an item (`Route` with a fragment).
    OpenAt(&'static str),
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
    let held = proptest::sample::select(vec!["UpdateItem", "ApplyBatch"]);
    prop_oneof![
        3 => id().prop_map(Step::Click),
        3 => Just(Step::Type),
        2 => id().prop_map(Step::Finish),
        1 => id().prop_map(Step::Blur),
        1 => Just(Step::LeaveWindow),
        1 => Just(Step::BackToWindow),
        2 => Just(Step::Enter),
        2 => any::<bool>().prop_map(|down| Step::Navigate { down }),
        1 => Just(Step::BackspaceAtStart),
        2 => held.prop_map(Step::Hold),
        2 => Just(Step::Release),
        4 => key.prop_map(Step::Key),
        2 => id().prop_map(Step::SelectSeen),
        1 => id().prop_map(Step::ShiftSelect),
        1 => id().prop_map(Step::DragOut),
        1 => id().prop_map(Step::MouseEnter),
        1 => Just(Step::MouseUp),
        1 => Just(Step::ClickOutside),
        1 => Just(Step::UndoInEditor),
        1 => Just(Step::Reload),
        1 => id().prop_map(Step::OpenAt),
    ]
}

/// The number of lists that proptest draws, and the number of steps in each.
const DRAWN_LISTS: usize = 80;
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
/// page do nothing meanwhile; the same keys after the save; a drag into a selection; a split
/// whose answer comes in the middle of a drag (ADR 119, "起きた問題" 2); a move to the next
/// item with the save of the item left kept; the window left and come back to.
fn written_lists() -> Vec<Vec<Step>> {
    use SelectionKey::*;
    use Step::*;
    vec![
        vec![
            Click("b"),
            Type,
            Hold("UpdateItem"),
            Finish("b"),
            SelectSeen("a"),
            Key(Undo),
            Release,
            SelectSeen("a"),
            Key(Escape),
            Key(Undo),
        ],
        vec![
            Click("a"),
            Type,
            Hold("UpdateItem"),
            Click("b"),
            ShiftSelect("b"),
            Release,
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
        vec![
            Click("a"),
            Hold("ApplyBatch"),
            Enter,
            DragOut("a"),
            MouseEnter("b"),
            Release,
            MouseEnter("a1"),
            MouseUp,
        ],
        vec![
            Click("a"),
            Type,
            Hold("UpdateItem"),
            Navigate { down: true },
            SelectSeen("b"),
            Release,
            Navigate { down: true },
        ],
        vec![
            Click("b"),
            Type,
            LeaveWindow,
            BackToWindow,
            Type,
            Reload,
            OpenAt("a"),
        ],
    ]
}

/// The item edited now: the item the view asks to focus, while it is edited.
fn edited(h: &Harness) -> Option<String> {
    let id = h.view().outline.focus_request.map(|r| r.item_id)?;
    h.model.state.is_editing(&id).then_some(id)
}

/// The text of the item edited now with a letter typed at its end, and where the cursor is then.
fn typed_into(h: &Harness, id: &str) -> Option<(String, usize)> {
    let item = h.model.state.get_item_by_id(id)?;
    let body = format!("{}x", item.body);
    let cursor = body.chars().count();
    Some((body, cursor))
}

/// The server answers the next read of the page with the items as they are shown.
fn serves_the_shown_items(h: &mut Harness) {
    let items = h
        .model
        .state
        .items()
        .iter()
        .map(|i| (**i).clone())
        .collect();
    h.api.answer_next(
        "GetPageById",
        Ok(ApiOutput::Page(PageWithItems {
            page: shown_page(),
            items,
            transcluded_trees: Default::default(),
        })),
    );
}

/// The event of a step on an item, or none when the item is not seen.
fn on_seen(h: &Harness, id: &str, event: impl FnOnce(String) -> Event) -> Option<Event> {
    h.model
        .state
        .get_visible_item(id)
        .map(|_| event(id.to_string()))
}

/// The event that a step sends to the core of the harness, after what the step does to the
/// harness itself. None when the step sends no event.
fn event_of(h: &mut Harness, step: &Step) -> Option<Event> {
    match step {
        Step::Click(id) => on_seen(h, id, |item_id| Event::EditRequested {
            item_id,
            place: EditPlace::Unplaced,
        }),
        Step::Type => {
            let id = edited(h)?;
            let (body, cursor) = typed_into(h, &id)?;
            Some(Event::Typed {
                item_id: id,
                body,
                cursor,
                now_ms: h.now_ms,
                told: 0,
            })
        }
        Step::Finish(id) => Some(Event::EditFinished {
            item_id: id.to_string(),
        }),
        Step::Blur(id) => Some(Event::EditorBlurred {
            item_id: id.to_string(),
            cursor: 0,
            app_focused: true,
        }),
        Step::LeaveWindow => {
            if let Some(item_id) = edited(h) {
                h.send(Event::EditorBlurred {
                    item_id,
                    cursor: 0,
                    app_focused: false,
                });
            }
            Some(Event::AppLostFocus)
        }
        Step::BackToWindow => Some(Event::AppGotFocus),
        Step::Enter => {
            let id = edited(h)?;
            let cursor = h.model.state.get_item_by_id(&id)?.body.chars().count();
            Some(Event::EnterPressed {
                item_id: id,
                cursor,
                now_ms: h.now_ms,
            })
        }
        Step::Navigate { down } => {
            let item_id = edited(h)?;
            Some(match down {
                true => Event::NavigateDown { item_id, cursor: 0 },
                false => Event::NavigateUp { item_id, cursor: 0 },
            })
        }
        Step::BackspaceAtStart => Some(Event::BackspaceAtStart {
            item_id: edited(h)?,
        }),
        Step::Hold(name) => {
            h.hold(name);
            None
        }
        Step::Release => {
            h.release_held();
            None
        }
        Step::Key(key) => Some(Event::SelectionKey(*key)),
        Step::SelectSeen(id) => on_seen(h, id, |item_id| Event::SelectItem { item_id }),
        Step::ShiftSelect(id) => on_seen(h, id, |item_id| Event::ShiftSelect { item_id }),
        Step::DragOut(id) => on_seen(h, id, |item_id| Event::DragBeyondBounds { item_id }),
        Step::MouseEnter(id) => on_seen(h, id, |item_id| Event::ItemMouseEnter { item_id }),
        Step::MouseUp => Some(Event::SelectionMouseUp),
        Step::ClickOutside => Some(Event::SelectionClickOutside),
        Step::UndoInEditor => Some(Event::Undo),
        Step::Reload => {
            serves_the_shown_items(h);
            Some(Event::ReloadShownPage)
        }
        Step::OpenAt(id) => {
            h.api.answer_next(
                "GetOrCreateDoc",
                Ok(ApiOutput::DocPage(DocPage {
                    page: shown_page(),
                    items: Vec::new(),
                    created: false,
                })),
            );
            serves_the_shown_items(h);
            Some(Event::Route {
                route: Route::Page {
                    name: "test-page".into(),
                    fragment: Some(id.to_string()),
                },
                today: "2026-02-10".into(),
            })
        }
    }
}

/// What the view shows now, with the orders to the shell since `ui_seen`, on one line: whether
/// the view is in selection mode, each row with `*` when edited and `+` when selected, the item
/// the view asks to focus, and the orders.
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
        "selection_mode={} rows=[{}] focus={focus} ui=[{}]",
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
        if let Some(event) = event_of(&mut h, step) {
            h.send(event);
        }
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
