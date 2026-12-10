//! The examples of the states that the core has not confirmed, arriving out of order, which
//! every shell runs in its tests (ADR 104, decision 5). Each example is a list of steps. A step
//! `by` the user, the OS or the core is what the test of a shell does to the shell; a step `by`
//! the shell is what the shell must do then. The core makes every value that the core sends
//! here: the tests below drive the core with the harness and write down what it sent.

use crate::app::Event;
use crate::changes::examples::is_current;
use crate::effects::UiOp;
use crate::harness::{item, update_calls, Harness};
use crate::model::{DeferredKey, PageWithItems};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::path::PathBuf;

/// The file of the examples, in the repository.
fn races_file() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tools/shell-check/common/races.json")
}

/// A shell that edits the item `a` and counts the bodies it tells, as ADR 104 decision 1 says,
/// driving the core of the harness. It writes down each step.
struct ToldShell {
    h: Harness,
    /// The text of the field of `a`.
    field: String,
    /// The last number that the shell gave a body of `a`.
    last: u64,
    steps: Vec<Value>,
}

impl ToldShell {
    /// The shell has told the core the body `body` of `a` with the number `told`.
    fn new(body: &str, told: u64) -> ToldShell {
        let mut h = Harness::with_items(vec![item("a", 1, body)]);
        h.edit_item("a");
        let now = h.now_ms;
        h.send(Event::BodyChanged {
            item_id: "a".into(),
            body: body.into(),
            now_ms: now,
            told,
        });
        ToldShell {
            h,
            field: body.into(),
            last: told,
            steps: Vec::new(),
        }
    }

    /// What the shell holds at the start of the example.
    fn start(&self) -> Value {
        json!({ "item": "a", "field": self.field, "last": self.last })
    }

    /// The user types into the field: the field shows `body`, and the shell gives it the next
    /// number, before it tells the core.
    fn user_types(&mut self, body: &str) {
        self.field = body.into();
        self.last += 1;
        self.steps
            .push(json!({ "by": "user", "type": body, "field": self.field, "last": self.last }));
    }

    /// The shell tells the core the text of the field with its number.
    fn shell_tells(&mut self) {
        let now = self.h.now_ms;
        self.h.send(Event::BodyChanged {
            item_id: "a".into(),
            body: self.field.clone(),
            now_ms: now,
            told: self.last,
        });
        self.steps.push(
            json!({ "by": "shell", "tell": { "item": "a", "body": self.field, "told": self.last } }),
        );
    }

    /// The core draws again: the row of `a` as the core shows it now. The shell writes the body
    /// of the row into the field only when the row tells the last number of the shell.
    fn core_draws(&mut self) {
        let view = self.h.view();
        let row = view
            .outline
            .rows
            .iter()
            .find(|row| row.item.id == "a")
            .expect("the row of a is shown");
        let overwrite = row.told == self.last;
        if overwrite {
            self.field = row.item.body.clone();
        }
        self.steps.push(json!({
            "by": "core",
            "row": { "item": "a", "body": row.item.body, "told": row.told },
            "overwrite": overwrite,
            "field": self.field,
        }));
    }

    /// The item leaves the rows and comes back, as a deletion and its undo do. The shell drops
    /// its number then, and so does the core (#1607).
    fn item_comes_back(&mut self) {
        self.h.fire_timers();
        self.h.send(Event::DeleteItem {
            item_id: "a".into(),
        });
        self.h.send(Event::Undo);
        self.last = 0;
    }

    fn example(self, id: &str, start: Value) -> Value {
        json!({ "id": id, "start": start, "steps": self.steps })
    }
}

/// The examples where a row and the bodies that the shell told arrive out of order.
fn told_examples() -> Vec<Value> {
    // A redraw that the core made before the typed body reached it
    let mut shell = ToldShell::new("ab", 2);
    let start = shell.start();
    shell.user_types("abc");
    shell.core_draws();
    shell.shell_tells();
    shell.core_draws();
    let behind = shell.example("a-row-behind-the-typed-body-keeps-the-field", start);

    // A redraw of the body that the shell told last
    let mut shell = ToldShell::new("ab", 2);
    let start = shell.start();
    shell.core_draws();
    let last = shell.example("a-row-at-the-last-number-writes-the-field", start);

    // The core changes the body itself, as an undo does: the number stays, so the shell takes
    // the body of the core
    let mut shell = ToldShell::new("ab", 2);
    let start = shell.start();
    shell.user_types("abc");
    shell.shell_tells();
    shell.h.fire_timers();
    shell.h.send(Event::Undo);
    shell.steps.push(json!({ "by": "user", "undo": true }));
    shell.core_draws();
    let undo = shell.example(
        "a-body-the-core-changed-at-the-last-number-writes-the-field",
        start,
    );

    // The item left the rows and came back before the start: the shell counts again from 1,
    // and a row behind the typing has the number 0
    let mut shell = ToldShell::new("ab", 1);
    shell.item_comes_back();
    let start = shell.start();
    shell.user_types("abc");
    shell.core_draws();
    shell.shell_tells();
    shell.core_draws();
    let back = shell.example(
        "a-row-behind-the-typing-after-the-item-came-back-keeps-the-field",
        start,
    );

    vec![behind, last, undo, back]
}

/// A shell whose field takes the keyboard a moment after the core orders to focus it, driving
/// the core of the harness, as ADR 104 decisions 2 and 3 say. It writes down each step.
struct FocusShell {
    h: Harness,
    /// How many orders to focus an editor the steps hold.
    orders: usize,
    /// The last request to put the cursor in an editor that the steps tell.
    cursor_seq: u64,
    start: Value,
    steps: Vec<Value>,
}

impl FocusShell {
    /// Items `a` and `b`, `a` edited.
    fn new() -> FocusShell {
        FocusShell::with(&[("a", "hello world"), ("b", "body of b")], "a")
    }

    /// The items, with their bodies, `editing` edited.
    fn with(items: &[(&str, &str)], editing: &str) -> FocusShell {
        let mut h = Harness::with_items(items.iter().map(|(id, body)| item(id, 1, body)).collect());
        h.edit_item(editing);
        h.focus_takes_time = true;
        FocusShell {
            h,
            orders: 0,
            cursor_seq: 0,
            start: json!({ "items": items, "editing": editing }),
            steps: Vec::new(),
        }
    }

    /// Something that the shell does not see happens: the user does what only the core hears
    /// of, the server answers, or another client changes the page. The shell only writes it
    /// down. Then the core sends what follows.
    fn happens(&mut self, by: &str, does: &str, then: impl FnOnce(&mut Harness)) {
        self.steps.push(json!({ "by": by, "does": does }));
        then(&mut self.h);
        self.core_sends();
    }

    /// What the core sends: the new orders to focus an editor, then whether it holds keys.
    fn core_sends(&mut self) {
        let orders: Vec<Value> = self
            .h
            .ui
            .iter()
            .filter_map(|op| match op {
                UiOp::FocusEditor {
                    item_id,
                    replay_keys,
                } => Some(json!({
                    "item": item_id,
                    "replayKeys": replay_keys.iter().map(|k| &k.key).collect::<Vec<_>>(),
                })),
                _ => None,
            })
            .collect();
        // Where the core puts the cursor in the editor of an order: the view model tells it,
        // when it asks anew (ADR 104, 3a)
        let request = self.h.model.state.focus_request().cloned();
        for order in &orders[self.orders..] {
            let mut order = order.clone();
            if let Some(request) = &request {
                if request.seq != self.cursor_seq && order["item"] == json!(request.item_id) {
                    if let Some(cursor) = request.cursor {
                        order["cursor"] = json!(cursor);
                    }
                    self.cursor_seq = request.seq;
                }
            }
            self.steps
                .push(json!({ "by": "core", "focusEditor": order }));
        }
        self.orders = orders.len();
        self.steps.push(json!({
            "by": "core",
            "keyRelayHolding": self.h.view().outline.key_relay_holding,
        }));
    }

    /// The user presses Enter in `a`, with the cursor after `hello`.
    fn user_presses_enter(&mut self) {
        let now = self.h.now_ms;
        self.steps
            .push(json!({ "by": "user", "enter": { "item": "a", "cursor": 5 } }));
        self.h.send(Event::EnterPressed {
            item_id: "a".into(),
            cursor: 5,
            now_ms: now,
        });
        self.core_sends();
    }

    /// The user presses `k` while the core holds keys: the shell does not put it into a field,
    /// and gives it to the core.
    fn user_presses_held(&mut self, k: &str) {
        assert!(self.h.view().outline.key_relay_holding);
        self.steps.push(json!({ "by": "user", "key": k }));
        self.steps.push(json!({ "by": "shell", "keyHeld": k }));
        self.h.send(Event::KeyHeld(DeferredKey {
            key: k.into(),
            code: format!("Key{}", k.to_uppercase()),
            shift_key: false,
            ctrl_key: false,
            alt_key: false,
            meta_key: false,
        }));
    }

    /// The field of the oldest order takes the keyboard. The shell puts the keys of the order
    /// into it, and only then answers the order.
    fn os_gives_the_keyboard(&mut self) {
        let replay: Vec<String> = self
            .h
            .ui
            .iter()
            .filter_map(|op| match op {
                UiOp::FocusEditor { replay_keys, .. } => {
                    Some(replay_keys.iter().map(|k| k.key.clone()).collect())
                }
                _ => None,
            })
            .nth(self.answered())
            .expect("an order waits for the keyboard");
        self.steps
            .push(json!({ "by": "os", "keyboardTaken": true }));
        if !replay.is_empty() {
            self.steps
                .push(json!({ "by": "shell", "insertKeys": replay }));
        }
        self.steps
            .push(json!({ "by": "shell", "answer": "focusEditor" }));
        self.h.take_focus_of_the_oldest_order();
        self.core_sends();
    }

    /// The field of the oldest order takes the keyboard, and the shell answers the order, as
    /// [`FocusShell::os_gives_the_keyboard`]. The draw that tells whether the core still holds
    /// keys has not reached the shell yet.
    fn os_gives_the_keyboard_before_the_draw(&mut self) {
        self.steps
            .push(json!({ "by": "os", "keyboardTaken": true }));
        self.steps
            .push(json!({ "by": "shell", "answer": "focusEditor" }));
        self.h.take_focus_of_the_oldest_order();
    }

    /// The user presses `k` before the draw after an answer reached the shell. The shell still
    /// sees the core hold keys, and gives the key to the core, which may have stopped holding.
    fn user_presses_before_the_draw(&mut self, k: &str) {
        self.steps.push(json!({ "by": "user", "key": k }));
        self.steps.push(json!({ "by": "shell", "keyHeld": k }));
        self.h.send(Event::KeyHeld(DeferredKey {
            key: k.into(),
            code: format!("Key{}", k.to_uppercase()),
            shift_key: false,
            ctrl_key: false,
            alt_key: false,
            meta_key: false,
        }));
        self.core_sends();
    }

    /// How many orders the shell answered: one for each `answer` step.
    fn answered(&self) -> usize {
        self.steps
            .iter()
            .filter(|step| step.get("answer").is_some())
            .count()
    }

    fn example(self, id: &str) -> Value {
        json!({ "id": id, "start": self.start, "steps": self.steps })
    }
}

/// The examples where an order to focus an editor and the keys the shell held arrive out of
/// order.
fn focus_examples() -> Vec<Value> {
    let mut shell = FocusShell::new();
    shell.user_presses_enter();
    shell.os_gives_the_keyboard();
    let none = shell.example("no-keys-end-the-hold-at-the-answer");

    let mut shell = FocusShell::new();
    shell.user_presses_enter();
    shell.user_presses_held("x");
    shell.os_gives_the_keyboard();
    shell.os_gives_the_keyboard();
    let before = shell.example("keys-held-before-the-keyboard-come-back-after-it");

    let mut shell = FocusShell::new();
    shell.user_presses_enter();
    shell.user_presses_held("x");
    shell.os_gives_the_keyboard();
    shell.user_presses_held("y");
    shell.os_gives_the_keyboard();
    shell.os_gives_the_keyboard();
    let after = shell.example("keys-held-after-an-answer-come-back-with-the-next-order");

    let mut shell = FocusShell::new();
    shell.user_presses_enter();
    shell.os_gives_the_keyboard_before_the_draw();
    shell.user_presses_before_the_draw("x");
    shell.os_gives_the_keyboard();
    let late = shell.example("a-key-held-after-the-hold-ended-comes-back-with-an-order");

    let mut examples = vec![none, before, after, late];
    examples.extend(handed_back_examples());
    examples
}

/// The examples where the edit does not move after all, and the core hands the held keys back
/// (ADR 104, 3a).
fn handed_back_examples() -> Vec<Value> {
    let backspace = |h: &mut Harness| {
        h.send(Event::BackspaceAtStart {
            item_id: "b".into(),
        })
    };
    let pressed = "presses Backspace at the start of b";

    let mut shell = FocusShell::new();
    shell.h.hold("ApplyBatch");
    shell.h.api.fail_next("ApplyBatch", "offline");
    shell.user_presses_enter();
    shell.user_presses_held("x");
    shell.happens("server", "refuses the split", Harness::release_held);
    shell.os_gives_the_keyboard();
    let split = shell.example("keys-held-for-a-refused-split-come-back-where-enter-was");

    let mut shell = FocusShell::with(&[("a", "hello world"), ("b", "body of b")], "b");
    shell.h.hold("ApplyBatch");
    shell.h.api.fail_next("ApplyBatch", "offline");
    shell.happens("user", pressed, backspace);
    shell.user_presses_held("x");
    shell.happens("server", "refuses the join", Harness::release_held);
    shell.os_gives_the_keyboard();
    let join = shell.example("keys-held-for-a-refused-join-come-back-where-backspace-was");

    let mut shell = FocusShell::new();
    shell.h.hold("MoveItems");
    shell.h.api.fail_next("MoveItems", "offline");
    shell.happens("user", "moves a down", |h| {
        h.send(Event::MoveDown {
            item_id: "a".into(),
        })
    });
    shell.user_presses_held("x");
    shell.happens("server", "refuses the move", Harness::release_held);
    shell.os_gives_the_keyboard();
    let moved = shell.example("keys-held-for-a-refused-move-come-back-to-the-item");

    let mut shell = FocusShell::with(&[("a", "hello world"), ("b", "body of b")], "b");
    shell.h.confirm = false;
    shell.h.api.answer_next(
        "TranscludedItems",
        Ok(crate::effects::ApiOutput::ItemIds(vec!["b".into()])),
    );
    shell.h.hold("TranscludedItems");
    shell.happens("user", pressed, backspace);
    shell.user_presses_held("x");
    shell.happens(
        "user",
        "answers No to the question whether to join a transcluded item",
        Harness::release_held,
    );
    shell.os_gives_the_keyboard();
    let no = shell.example("keys-held-while-a-join-is-asked-come-back-at-a-no");

    let mut shell = FocusShell::with(&[("a", "hello world"), ("b", "body of b")], "b");
    shell.h.hold("TranscludedItems");
    shell.happens("user", pressed, backspace);
    shell.user_presses_held("x");
    shell.happens("server", "tells that another client deleted a", |h| {
        h.model.state.delete_item("a");
        h.release_held();
    });
    shell.os_gives_the_keyboard();
    let gone =
        shell.example("keys-held-for-a-join-with-an-item-gone-come-back-where-backspace-was");

    let mut shell = FocusShell::with(&[("a", "```"), ("b", "code")], "b");
    shell.h.hold("TranscludedItems");
    shell.happens("user", pressed, backspace);
    shell.user_presses_held("x");
    shell.happens(
        "server",
        "tells that no item is transcluded: the join would leave a block open",
        Harness::release_held,
    );
    shell.os_gives_the_keyboard();
    let unclosed =
        shell.example("keys-held-for-a-join-into-an-open-block-come-back-where-backspace-was");

    vec![split, join, moved, no, gone, unclosed]
}

/// The example where the shell tells a body with the old id of an item that the core has just
/// given a new id (#1612): the core saves it on the new id, and its row tells the number.
fn renamed_examples() -> Vec<Value> {
    let mut h = Harness::with_items(vec![item("a", 1, "a"), item("b", 1, "")]);
    h.edit_item("b");
    let tell = |h: &mut Harness, body: &str, told: u64| {
        let now = h.now_ms;
        h.send(Event::BodyChanged {
            item_id: "b".into(),
            body: body.into(),
            now_ms: now,
            told,
        });
    };
    tell(&mut h, "ab", 2);
    h.api.answer_next(
        "GetPageById",
        Ok(crate::effects::ApiOutput::Page(PageWithItems {
            items: vec![item("a", 1, "a")],
            ..Default::default()
        })),
    );
    h.send(Event::Sse(crate::effects::SseEvent::Message(
        r#"{"type":"pagesUpdated","pageId":"page1","source":"file"}"#.into(),
    )));
    let new_id = h.model.edits.renamed["b"].clone();
    let mut steps = vec![json!({ "by": "core", "renamed": { "from": "b", "to": new_id } })];
    tell(&mut h, "abc", 3);
    steps.push(json!({ "by": "shell", "tell": { "item": "b", "body": "abc", "told": 3 } }));
    h.fire_timers();
    let saved: Vec<Value> = update_calls(&h.api)
        .into_iter()
        .map(|(id, body)| json!({ "item": id, "body": body }))
        .collect();
    let view = h.view();
    let row = view.outline.rows.iter().find(|row| row.item.id == new_id);
    let row = row.expect("the row of the new id is shown");
    steps.push(json!({
        "by": "core",
        "saved": saved,
        "row": { "item": row.item.id, "body": row.item.body, "told": row.told },
    }));
    let start = json!({ "items": [["a", "a"], ["b", "ab"]], "editing": "b", "last": 2 });
    vec![json!({
        "id": "a-body-told-with-the-old-id-goes-to-the-new-id",
        "start": start,
        "steps": steps,
    })]
}

/// A move between items that the user makes with a key.
#[derive(Clone, Copy)]
enum Move {
    Up,
    Down,
    Enter,
    Backspace,
}

impl Move {
    /// The name of the move in the examples.
    fn name(self) -> &'static str {
        match self {
            Move::Up => "arrowUp",
            Move::Down => "arrowDown",
            Move::Enter => "enter",
            Move::Backspace => "backspace",
        }
    }

    /// The event that the shell sends for the move in `item_id` with the cursor at `cursor`.
    fn event(self, item_id: &str, cursor: usize, now_ms: u64) -> Event {
        let item_id = item_id.to_string();
        match self {
            Move::Up => Event::NavigateUp { item_id, cursor },
            Move::Down => Event::NavigateDown { item_id, cursor },
            Move::Enter => Event::EnterPressed {
                item_id,
                cursor,
                now_ms,
            },
            Move::Backspace => Event::BackspaceAtStart { item_id },
        }
    }
}

/// A shell that moves the edit between the items `a` and `b` and types right after, driving
/// the core of the harness, as ADR 104 decisions 2 and 3 say. Its field shows the item that
/// the core asks to edit, and takes the keyboard a moment after the core orders to focus it.
/// It writes down each step.
struct MoveShell {
    h: Harness,
    /// How many orders to focus an editor the steps hold.
    orders: usize,
    /// The last request to edit an item that the shell applied.
    seq: Option<u64>,
    /// The item of the field.
    item: String,
    /// The text of the field.
    field: String,
    /// The cursor in the field, in characters.
    cursor: usize,
    /// The number of the last key press that the shell numbered (ADR 104, decision 3).
    pressed: u64,
    /// The number of the last key press that the view showed.
    seen: u64,
    start: Value,
    steps: Vec<Value>,
}

impl MoveShell {
    /// Items `a` and `b`; the shell edits `editing` with the cursor at `cursor`.
    fn new(editing: &str, cursor: usize) -> MoveShell {
        MoveShell::with(&[("a", "hello world"), ("b", "body of b")], editing, cursor)
    }

    /// The items `items`; the shell edits `editing` with the cursor at `cursor`.
    fn with(items: &[(&str, &str)], editing: &str, cursor: usize) -> MoveShell {
        let mut h = Harness::with_items(items.iter().map(|(id, body)| item(id, 1, body)).collect());
        h.edit_item(editing);
        h.focus_takes_time = true;
        let field = items.iter().find(|(id, _)| *id == editing).unwrap().1;
        // The field took the keyboard as the edit began: the shell carried out that request
        let seq = h.view().outline.focus_request.map(|request| request.seq);
        MoveShell {
            h,
            orders: 0,
            seq,
            item: editing.into(),
            field: field.into(),
            cursor,
            pressed: 0,
            seen: 0,
            start: json!({ "items": items, "editing": editing, "cursor": cursor }),
            steps: Vec::new(),
        }
    }

    /// What the core sends: the new orders to focus an editor, a new request to edit an item,
    /// then whether it holds keys. The field shows the item of a new request.
    fn core_sends(&mut self) {
        let orders: Vec<Value> = self
            .h
            .ui
            .iter()
            .filter_map(|op| match op {
                UiOp::FocusEditor {
                    item_id,
                    replay_keys,
                } => Some(json!({
                    "item": item_id,
                    "replayKeys": replay_keys.iter().map(|k| &k.key).collect::<Vec<_>>(),
                })),
                _ => None,
            })
            .collect();
        for order in &orders[self.orders..] {
            self.steps
                .push(json!({ "by": "core", "focusEditor": order }));
        }
        self.orders = orders.len();
        let view = self.h.view();
        if let Some(request) = view.outline.focus_request {
            if self.seq != Some(request.seq) {
                self.seq = Some(request.seq);
                let row = view
                    .outline
                    .rows
                    .iter()
                    .find(|row| row.item.id == request.item_id)
                    .expect("the row of the edited item is shown");
                self.item = request.item_id.clone();
                self.field = row.item.body.clone();
                self.cursor = request.cursor.unwrap_or(0);
                self.steps.push(json!({
                    "by": "core",
                    "edit": { "item": self.item, "body": self.field, "cursor": self.cursor },
                }));
            }
        }
        if view.outline.pressed != self.seen {
            self.seen = view.outline.pressed;
            self.steps
                .push(json!({ "by": "core", "pressed": self.seen }));
        }
        self.steps.push(json!({
            "by": "core",
            "keyRelayHolding": view.outline.key_relay_holding,
        }));
    }

    /// The user presses the key of `how` in the field.
    fn user_moves(&mut self, how: Move) {
        let now = self.h.now_ms;
        self.steps.push(
            json!({ "by": "user", how.name(): { "item": self.item, "cursor": self.cursor } }),
        );
        self.h.send(how.event(&self.item, self.cursor, now));
        self.core_sends();
    }

    /// Puts `keys` into the field at its cursor.
    fn insert(&mut self, keys: &[String]) {
        for k in keys {
            let at = self
                .field
                .char_indices()
                .nth(self.cursor)
                .map_or(self.field.len(), |(i, _)| i);
            self.field.insert_str(at, k);
            self.cursor += k.chars().count();
        }
    }

    /// The user presses `k`. While the core holds keys, the shell gives it to the core;
    /// otherwise the field takes it.
    fn user_types(&mut self, k: &str) {
        self.steps.push(json!({ "by": "user", "key": k }));
        if self.h.view().outline.key_relay_holding {
            self.steps.push(json!({ "by": "shell", "keyHeld": k }));
            self.h.send(Event::KeyHeld(letter(k)));
        } else {
            self.insert(&[k.to_string()]);
            self.steps.push(json!({ "by": "shell", "insertKeys": [k] }));
        }
    }

    /// The user presses the key of `how` in the field, and types `k` before the view of the
    /// core comes. The shell numbers the press; until a view shows that number, it gives the
    /// keys to the core (ADR 104, decision 3). The core takes the press, then the key.
    fn user_moves_and_types_before_the_view(&mut self, how: Move, k: &str) {
        let now = self.h.now_ms;
        self.pressed += 1;
        self.steps.push(
            json!({ "by": "user", how.name(): { "item": self.item, "cursor": self.cursor } }),
        );
        self.steps
            .push(json!({ "by": "shell", "press": self.pressed }));
        self.steps.push(json!({ "by": "user", "key": k }));
        self.steps.push(json!({ "by": "shell", "keyHeld": k }));
        self.h.send(how.event(&self.item, self.cursor, now));
        self.h.send(Event::Pressed {
            pressed: self.pressed,
        });
        self.h.send(Event::KeyHeld(letter(k)));
        self.core_sends();
    }

    /// The user moves the cursor in the field without typing. The shell tells the core nothing.
    fn user_moves_the_cursor(&mut self, to: usize) {
        self.cursor = to;
        self.steps.push(json!({ "by": "user", "cursor": to }));
    }

    /// The Markdown file of the page changes on disk: the server has `items` now. The shell does
    /// not see it; the core reads the page again. When the row of the field comes with another
    /// body, the shell writes the field with it, as the numbers are equal: the shell has told
    /// no body. The cursor stays, inside the new body (ADR 104, decision 1).
    fn the_file_changes(&mut self, items: &[(&str, &str)]) {
        self.steps
            .push(json!({ "by": "server", "does": "the file of the page changed" }));
        self.h.api.answer_next(
            "GetPageById",
            Ok(crate::effects::ApiOutput::Page(
                crate::model::PageWithItems {
                    items: items.iter().map(|(id, body)| item(id, 1, body)).collect(),
                    ..Default::default()
                },
            )),
        );
        self.h.send(Event::Sse(crate::effects::SseEvent::Message(
            r#"{"type":"pagesUpdated","pageId":"page1","source":"file"}"#.into(),
        )));
        self.core_sends();
        let view = self.h.view();
        let row = view
            .outline
            .rows
            .iter()
            .find(|row| row.item.id == self.item)
            .expect("the row of the field is shown");
        if row.item.body != self.field {
            self.steps.push(json!({
                "by": "core",
                "row": { "item": self.item, "body": row.item.body, "told": row.told },
            }));
            assert_eq!(row.told, 0, "the shell told no body");
            self.field = row.item.body.clone();
            self.cursor = self.cursor.min(self.field.chars().count());
        }
    }

    /// The field of the oldest order takes the keyboard. The shell puts the keys of the order
    /// into it, and only then answers the order.
    fn os_gives_the_keyboard(&mut self) {
        let answered = self
            .steps
            .iter()
            .filter(|step| step.get("answer").is_some())
            .count();
        let replay: Vec<String> = self
            .h
            .ui
            .iter()
            .filter_map(|op| match op {
                UiOp::FocusEditor { replay_keys, .. } => {
                    Some(replay_keys.iter().map(|k| k.key.clone()).collect())
                }
                _ => None,
            })
            .nth(answered)
            .expect("an order waits for the keyboard");
        self.steps
            .push(json!({ "by": "os", "keyboardTaken": true }));
        if !replay.is_empty() {
            self.insert(&replay);
            self.steps
                .push(json!({ "by": "shell", "insertKeys": replay }));
        }
        self.steps
            .push(json!({ "by": "shell", "answer": "focusEditor" }));
        self.h.take_focus_of_the_oldest_order();
        self.core_sends();
    }

    /// The example, with the field that the shell must end with.
    fn example(mut self, id: &str) -> Value {
        self.steps.push(json!({
            "by": "shell",
            "end": { "item": self.item, "field": self.field, "cursor": self.cursor },
        }));
        json!({ "id": id, "start": self.start, "steps": self.steps })
    }
}

/// The key `k` pressed alone, as the shell gives it to the core.
fn letter(k: &str) -> DeferredKey {
    DeferredKey {
        key: k.into(),
        code: format!("Key{}", k.to_uppercase()),
        shift_key: false,
        ctrl_key: false,
        alt_key: false,
        meta_key: false,
    }
}

/// The examples where the user types after a key that can move the edit, before the view of
/// the core comes (#1614).
fn pressed_examples() -> Vec<Value> {
    let mut shell = MoveShell::new("a", 5);
    shell.user_moves_and_types_before_the_view(Move::Enter, "x");
    shell.os_gives_the_keyboard();
    shell.os_gives_the_keyboard();
    let enter = shell.example("a-key-before-the-view-after-enter-goes-to-the-new-item");

    let mut shell = MoveShell::with(
        &[
            (
                "a", ">>>
ab",
            ),
            ("b", "body of b"),
        ],
        "a",
        5,
    );
    shell.user_moves_and_types_before_the_view(Move::Enter, "x");
    shell.os_gives_the_keyboard();
    let open_block = shell
        .example("a-key-before-the-view-after-enter-in-an-unclosed-block-goes-after-the-new-line");

    let mut shell = MoveShell::new("a", 5);
    shell.user_moves_and_types_before_the_view(Move::Down, "x");
    shell.os_gives_the_keyboard();
    let down = shell.example("a-key-before-the-view-after-arrow-down-goes-to-the-item-below");

    vec![enter, open_block, down]
}

/// The examples where the file of the page changes while the user edits an item and has not
/// typed into it (#1614).
fn reload_examples() -> Vec<Value> {
    let mut shell = MoveShell::new("a", 5);
    shell.user_moves_the_cursor(2);
    shell.the_file_changes(&[("a", "hello big world"), ("b", "body of b")]);
    let inside = shell.example("a-reload-writes-the-untouched-field-and-keeps-the-cursor");

    let mut shell = MoveShell::new("a", 5);
    shell.user_moves_the_cursor(9);
    shell.the_file_changes(&[("a", "hey"), ("b", "body of b")]);
    let shorter = shell.example("a-reload-to-a-shorter-body-puts-the-cursor-at-its-end");

    vec![inside, shorter]
}

/// The examples where the user moves between items and types right after.
fn move_examples() -> Vec<Value> {
    let mut shell = MoveShell::new("a", 5);
    shell.user_moves(Move::Down);
    shell.user_types("x");
    let down = shell.example("a-key-after-arrow-down-goes-to-the-item-below");

    let mut shell = MoveShell::new("b", 4);
    shell.user_moves(Move::Up);
    shell.user_types("x");
    let up = shell.example("a-key-after-arrow-up-goes-to-the-item-above");

    let mut shell = MoveShell::new("a", 5);
    shell.user_moves(Move::Enter);
    shell.user_types("x");
    shell.os_gives_the_keyboard();
    shell.os_gives_the_keyboard();
    let enter = shell.example("a-key-after-enter-goes-to-the-new-item");

    let mut shell = MoveShell::new("b", 0);
    shell.user_moves(Move::Backspace);
    shell.user_types("x");
    shell.os_gives_the_keyboard();
    shell.os_gives_the_keyboard();
    let join = shell.example("a-key-after-backspace-goes-to-the-joined-item");

    vec![down, up, enter, join]
}

/// The parts of the examples, as the file holds them.
struct Races {
    told: Value,
    focus: Value,
    renamed: Value,
    moves: Value,
    pressed: Value,
    reload: Value,
}

/// The examples, as the file holds them.
fn races() -> Races {
    Races {
        told: Value::Array(told_examples()),
        focus: Value::Array(focus_examples()),
        renamed: Value::Array(renamed_examples()),
        moves: Value::Array(move_examples()),
        pressed: Value::Array(pressed_examples()),
        reload: Value::Array(reload_examples()),
    }
}

// 例のファイルの`told`と`focus`と`renamed`と`move`と`pressed`と`reload`の節は、今のコアが作る例と同じである。`PETA_WRITE_EXAMPLES=1`を付けて回すと、書き直す。
#[test]
fn the_race_examples_are_current() {
    let races = races();
    is_current(&races_file(), "told", races.told).unwrap();
    is_current(&races_file(), "focus", races.focus).unwrap();
    is_current(&races_file(), "renamed", races.renamed).unwrap();
    is_current(&races_file(), "move", races.moves).unwrap();
    is_current(&races_file(), "pressed", races.pressed).unwrap();
    is_current(&races_file(), "reload", races.reload).unwrap();
}

// 例のidは、節の中で重ならない。シェルは、回した例をidで数える。
#[test]
fn the_race_examples_have_ids_of_their_own() {
    let races = races();
    for part in [
        races.told,
        races.focus,
        races.renamed,
        races.moves,
        races.pressed,
        races.reload,
    ] {
        let examples = part.as_array().unwrap();
        let ids: BTreeSet<&str> = examples
            .iter()
            .map(|example| example["id"].as_str().unwrap())
            .collect();
        assert_eq!(ids.len(), examples.len());
    }
}

/// The steps of the example `id` of `part`.
fn steps(part: &Value, id: &str) -> Vec<Value> {
    part.as_array()
        .unwrap()
        .iter()
        .find(|example| example["id"] == id)
        .unwrap()["steps"]
        .as_array()
        .unwrap()
        .clone()
}

// 打った本文より古い行が届くと、シェルは入力欄を書き換えない。番号を伝えたあとの行で書き換える。
#[test]
fn a_row_behind_the_typed_body_keeps_the_field_until_the_shell_told_it() {
    let told = races().told;

    let rows: Vec<(Value, Value)> = steps(&told, "a-row-behind-the-typed-body-keeps-the-field")
        .iter()
        .filter(|step| step["by"] == "core")
        .map(|step| (step["row"].clone(), step["overwrite"].clone()))
        .collect();

    assert_eq!(
        rows,
        [
            (json!({"item": "a", "body": "ab", "told": 2}), json!(false)),
            (json!({"item": "a", "body": "abc", "told": 3}), json!(true)),
        ]
    );
}

// 項目が行から消えて戻ると、シェルもコアも番号を捨てる。シェルが1から数え直しても、打った本文より古い行は番号0なので、入力欄を書き換えない（#1607）。
#[test]
fn a_row_behind_the_typing_after_the_item_came_back_keeps_the_field() {
    let told = races().told;

    let rows: Vec<(Value, Value)> = steps(
        &told,
        "a-row-behind-the-typing-after-the-item-came-back-keeps-the-field",
    )
    .iter()
    .filter(|step| step["by"] == "core")
    .map(|step| (step["row"].clone(), step["overwrite"].clone()))
    .collect();

    assert_eq!(
        rows,
        [
            (json!({"item": "a", "body": "ab", "told": 0}), json!(false)),
            (json!({"item": "a", "body": "abc", "told": 1}), json!(true)),
        ]
    );
}

// コアが自分で本文を変えると、番号は変わらず、シェルはコアの本文で入力欄を書き換える。
#[test]
fn a_body_the_core_changed_keeps_the_number_and_writes_the_field() {
    let told = races().told;

    let last = steps(
        &told,
        "a-body-the-core-changed-at-the-last-number-writes-the-field",
    )
    .last()
    .unwrap()
    .clone();

    assert_eq!(last["row"]["told"], 3);
    assert_eq!(last["overwrite"], true);
    assert_eq!(last["field"], "ab");
}

// 預けたキーは、入力欄がキーボードを取ったあとの注文で戻り、その注文に答えるまで、コアは預かり続ける。
#[test]
fn held_keys_come_back_only_after_the_field_took_the_keyboard() {
    let focus = races().focus;

    let steps = steps(&focus, "keys-held-before-the-keyboard-come-back-after-it");

    let orders: Vec<&Value> = steps
        .iter()
        .filter_map(|step| step.get("focusEditor"))
        .collect();
    assert_eq!(
        orders,
        [
            &json!({"item": "inserted1", "cursor": 0, "replayKeys": []}),
            &json!({"item": "inserted1", "replayKeys": ["x"]}),
        ]
    );
    let taken = steps
        .iter()
        .position(|step| step.get("keyboardTaken").is_some())
        .unwrap();
    let replayed = steps
        .iter()
        .position(|step| step["focusEditor"]["replayKeys"] == json!(["x"]))
        .unwrap();
    assert!(taken < replayed);
    assert_eq!(steps.last().unwrap()["keyRelayHolding"], false);
}

// 預かりが終わったあと、シェルがまだ知らずに預けたキーは、捨てられず、編集中の項目への注文で戻る（#1610）。
#[test]
fn a_key_held_after_the_hold_ended_comes_back_with_an_order() {
    let focus = races().focus;

    let steps = steps(
        &focus,
        "a-key-held-after-the-hold-ended-comes-back-with-an-order",
    );

    let orders: Vec<&Value> = steps
        .iter()
        .filter_map(|step| step.get("focusEditor"))
        .collect();
    assert_eq!(
        orders,
        [
            &json!({"item": "inserted1", "cursor": 0, "replayKeys": []}),
            &json!({"item": "inserted1", "replayKeys": ["x"]}),
        ]
    );
    assert!(steps.contains(&json!({"by": "shell", "insertKeys": ["x"]})));
    assert_eq!(steps.last().unwrap()["keyRelayHolding"], false);
}

// 新しいidになった直後に、シェルが古いidで本文を伝えても、コアは新しいidに保存し、その行は伝えた番号を持つ（#1612）。
#[test]
fn a_body_told_with_the_old_id_is_saved_and_told_on_the_new_id() {
    let renamed = races().renamed;

    let steps = steps(&renamed, "a-body-told-with-the-old-id-goes-to-the-new-id");

    let last = steps.last().unwrap();
    assert_eq!(last["saved"], json!([{"item": "new1", "body": "abc"}]));
    assert_eq!(
        last["row"],
        json!({"item": "new1", "body": "abc", "told": 3})
    );
}

/// The field that the shell must end with in the example `id` of the part `move`.
fn end_of_move(id: &str) -> Value {
    let moves = races().moves;
    steps(&moves, id).last().unwrap()["end"].clone()
}

// 上下の矢印で移った直後に打ったキーは、移った先の項目の、コアが言うカーソルの位置に入る。
#[test]
fn a_key_after_an_arrow_goes_where_the_core_put_the_cursor() {
    assert_eq!(
        end_of_move("a-key-after-arrow-down-goes-to-the-item-below"),
        json!({"item": "b", "field": "body xof b", "cursor": 6})
    );
    assert_eq!(
        end_of_move("a-key-after-arrow-up-goes-to-the-item-above"),
        json!({"item": "a", "field": "hellxo world", "cursor": 5})
    );
}

// Enterで分けた直後に打ったキーは、コアが預かり、新しい項目の先頭に入る。
#[test]
fn a_key_after_enter_goes_to_the_start_of_the_new_item() {
    assert_eq!(
        end_of_move("a-key-after-enter-goes-to-the-new-item"),
        json!({"item": "inserted1", "field": "x world", "cursor": 1})
    );
}

// Backspaceで結んだ直後に打ったキーは、コアが預かり、結んだ所に入る。
#[test]
fn a_key_after_backspace_goes_to_the_join() {
    assert_eq!(
        end_of_move("a-key-after-backspace-goes-to-the-joined-item"),
        json!({"item": "a", "field": "hello worldxbody of b", "cursor": 12})
    );
}

// サーバーが分割を断ると、預かったキーは、Enterを押した項目の、押した所への注文で戻る。シェルは、入力欄がキーボードを取ってからキーを入れて答える（ADR 104、3a）。
#[test]
fn keys_held_for_a_refused_split_come_back_where_enter_was() {
    let focus = races().focus;

    let steps = steps(
        &focus,
        "keys-held-for-a-refused-split-come-back-where-enter-was",
    );

    let orders: Vec<&Value> = steps
        .iter()
        .filter_map(|step| step.get("focusEditor"))
        .collect();
    assert_eq!(
        orders,
        [&json!({"item": "a", "cursor": 5, "replayKeys": ["x"]})]
    );
    assert!(steps.contains(&json!({"by": "shell", "insertKeys": ["x"]})));
    assert_eq!(steps.last().unwrap()["keyRelayHolding"], false);
}

/// The field that the shell must end with in the example `id` of the part `pressed`.
fn end_of_pressed(id: &str) -> Value {
    let pressed = races().pressed;
    steps(&pressed, id).last().unwrap()["end"].clone()
}

// Enterの直後、コアのviewが届く前に打ったキーは、シェルが預け、新しい項目の先頭に入る。シェルは、Enterの番号以上の`pressed`を見るまで預ける（ADR 104 決定3、#1614）。
#[test]
fn a_key_before_the_view_after_enter_goes_to_the_new_item() {
    assert_eq!(
        end_of_pressed("a-key-before-the-view-after-enter-goes-to-the-new-item"),
        json!({"item": "inserted1", "field": "x world", "cursor": 1})
    );
}

// 閉じていないブロックの中のEnterでは、コアは改行を足すだけで預からない。viewの前に打ったキーは、コアが同じ項目に返し、改行のあとに入る（ADR 104 決定3「返したキーを入れる順」）。
#[test]
fn a_key_before_the_view_after_enter_in_an_unclosed_block_goes_after_the_new_line() {
    assert_eq!(
        end_of_pressed(
            "a-key-before-the-view-after-enter-in-an-unclosed-block-goes-after-the-new-line"
        ),
        json!({"item": "a", "field": ">>>\na\nxb", "cursor": 7})
    );
}

// 下の矢印では、コアは預からない。viewの前に打ったキーは、コアが移った先の項目に返し、コアが置いたカーソルの位置に入る（ADR 104 決定3）。
#[test]
fn a_key_before_the_view_after_an_arrow_goes_to_the_item_moved_to() {
    assert_eq!(
        end_of_pressed("a-key-before-the-view-after-arrow-down-goes-to-the-item-below"),
        json!({"item": "b", "field": "body xof b", "cursor": 6})
    );
}

/// The field that the shell must end with in the example `id` of the part `reload`.
fn end_of_reload(id: &str) -> Value {
    let reload = races().reload;
    steps(&reload, id).last().unwrap()["end"].clone()
}

// 打っていない編集中の項目の本文が、ファイルの読み直しで変わると、シェルは行の本文で入力欄を書き換える。カーソルは、利用者が動かした位置のままである（ADR 104 決定1、#1614）。
#[test]
fn a_reload_writes_the_untouched_field_and_keeps_the_cursor_of_the_user() {
    assert_eq!(
        end_of_reload("a-reload-writes-the-untouched-field-and-keeps-the-cursor"),
        json!({"item": "a", "field": "hello big world", "cursor": 2})
    );
}

// 読み直した本文が、カーソルの位置より短いと、シェルはカーソルを本文の末尾に置く（ADR 104 決定1）。
#[test]
fn a_reload_to_a_shorter_body_puts_the_cursor_at_its_end() {
    assert_eq!(
        end_of_reload("a-reload-to-a-shorter-body-puts-the-cursor-at-its-end"),
        json!({"item": "a", "field": "hey", "cursor": 3})
    );
}
