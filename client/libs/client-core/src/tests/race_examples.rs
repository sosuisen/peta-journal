//! The examples of the states that the core has not confirmed, arriving out of order, which
//! every shell runs in its tests (ADR 104, decision 5). Each example is a list of steps. A step
//! `by` the user, the OS or the core is what the test of a shell does to the shell; a step `by`
//! the shell is what the shell must do then. The core makes every value that the core sends
//! here: the tests below drive the core with the harness and write down what it sent.

use crate::app::Event;
use crate::changes::examples::is_current;
use crate::effects::UiOp;
use crate::harness::{item, Harness};
use crate::model::DeferredKey;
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
        h.model.state.add_editing_item("a");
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

    vec![behind, last, undo]
}

/// A shell whose field takes the keyboard a moment after the core orders to focus it, driving
/// the core of the harness, as ADR 104 decisions 2 and 3 say. It writes down each step.
struct FocusShell {
    h: Harness,
    /// How many orders to focus an editor the steps hold.
    orders: usize,
    steps: Vec<Value>,
}

impl FocusShell {
    /// Items `a` and `b`, `a` edited.
    fn new() -> FocusShell {
        let mut h =
            Harness::with_items(vec![item("a", 1, "hello world"), item("b", 1, "body of b")]);
        h.model.state.add_editing_item("a");
        h.focus_takes_time = true;
        FocusShell {
            h,
            orders: 0,
            steps: Vec::new(),
        }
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
        for order in &orders[self.orders..] {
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

    /// How many orders the shell answered: one for each `answer` step.
    fn answered(&self) -> usize {
        self.steps
            .iter()
            .filter(|step| step.get("answer").is_some())
            .count()
    }

    fn example(self, id: &str) -> Value {
        json!({
            "id": id,
            "start": { "items": [["a", "hello world"], ["b", "body of b"]], "editing": "a" },
            "steps": self.steps,
        })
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

    vec![none, before, after]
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
    start: Value,
    steps: Vec<Value>,
}

impl MoveShell {
    /// Items `a` and `b`; the shell edits `editing` with the cursor at `cursor`.
    fn new(editing: &str, cursor: usize) -> MoveShell {
        let items = [("a", "hello world"), ("b", "body of b")];
        let mut h = Harness::with_items(items.iter().map(|(id, body)| item(id, 1, body)).collect());
        h.model.state.add_editing_item(editing);
        h.focus_takes_time = true;
        let field = items.iter().find(|(id, _)| *id == editing).unwrap().1;
        MoveShell {
            h,
            orders: 0,
            seq: None,
            item: editing.into(),
            field: field.into(),
            cursor,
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
            self.h.send(Event::KeyHeld(DeferredKey {
                key: k.into(),
                code: format!("Key{}", k.to_uppercase()),
                shift_key: false,
                ctrl_key: false,
                alt_key: false,
                meta_key: false,
            }));
        } else {
            self.insert(&[k.to_string()]);
            self.steps.push(json!({ "by": "shell", "insertKeys": [k] }));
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

/// The examples, as the file holds them.
fn races() -> (Value, Value, Value) {
    (
        Value::Array(told_examples()),
        Value::Array(focus_examples()),
        Value::Array(move_examples()),
    )
}

// 例のファイルの`told`と`focus`と`move`の節は、今のコアが作る例と同じである。`PETA_WRITE_EXAMPLES=1`を付けて回すと、書き直す。
#[test]
fn the_race_examples_are_current() {
    let (told, focus, moves) = races();
    is_current(&races_file(), "told", told).unwrap();
    is_current(&races_file(), "focus", focus).unwrap();
    is_current(&races_file(), "move", moves).unwrap();
}

// 例のidは、節の中で重ならない。シェルは、回した例をidで数える。
#[test]
fn the_race_examples_have_ids_of_their_own() {
    let (told, focus, moves) = races();
    for part in [told, focus, moves] {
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
    let (told, _, _) = races();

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

// コアが自分で本文を変えると、番号は変わらず、シェルはコアの本文で入力欄を書き換える。
#[test]
fn a_body_the_core_changed_keeps_the_number_and_writes_the_field() {
    let (told, _, _) = races();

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
    let (_, focus, _) = races();

    let steps = steps(&focus, "keys-held-before-the-keyboard-come-back-after-it");

    let orders: Vec<&Value> = steps
        .iter()
        .filter_map(|step| step.get("focusEditor"))
        .collect();
    assert_eq!(
        orders,
        [
            &json!({"item": "inserted1", "replayKeys": []}),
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

/// The field that the shell must end with in the example `id` of the part `move`.
fn end_of_move(id: &str) -> Value {
    let (_, _, moves) = races();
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
