//! The real core, a stand-in shell and a fake server in one world, which a driver moves one
//! deliverable event at a time (#1658, ADR 106 decision 2).
//!
//! The stand-in shell follows ADR 104 and ADR 087 as they are written: it holds the keys of the
//! user while a key that may move the edit is on its way or while the last view says that the
//! core holds keys; it overwrites its field only when the row tells its own last number; it
//! answers an order to focus an editor only after the field took the keyboard, and after it put
//! the keys of the order into the field. The core gets what the shell sends in the order it was
//! sent. Every request to the server waits until the driver answers it, in any order.

use super::reference::Reference;
use crate::app::{EditPlace, Event, Model, PetaApp, SelectionKey};
use crate::effects::*;
use crate::harness::{check_sent_bodies, item, op_name, FakeApi};
use crate::model::{BatchOpInput, DeferredKey, Page};
use crate::view::OutlineView;
use crate::RichText;
use crux_core::{App, Command, Request};
use std::collections::{BTreeMap, VecDeque};

/// A line of a trace: a key held by the shell reached the core when it held no keys, and the
/// core ordered no field for it.
pub const DROPPED: &str = "the core drops the key: it holds no keys";
/// A line of a trace: the shell holds a key the core gave back, because the view of a press
/// is not drawn yet (one reading of ADR 104 3a).
pub const HELD_AGAIN: &str = "the shell holds a given-back key again";
/// A line of a trace: an order gives the keyboard to a field after the user clicked outside
/// every field.
pub const REFOCUSED: &str = "an order takes the keyboard after the click outside";
/// A line of a trace: the answer to an order a newer one overtook sends the edit back to the
/// item of the older order (中1 of the review of #1646).
pub const STALE_ANSWER: &str = "the answer to an overtaken order sends the edit back";
/// A line of a trace: a blur hands the held keys to the item the user clicked (ADR 104 3a).
/// The reference, which knows no timing, puts them where the user typed them.
pub const KEYS_TO_CLICKED: &str = "the held keys go to the item clicked";
/// A line of a trace: the keys of an overtaken order go into the field of the newer one (a
/// choice of the stand-in shell; what the real shells do is not known).
pub const OVERTAKEN_KEYS: &str = "the keys of an overtaken order go into the newer field";
/// A line of a trace: the core, which holds no keys, hands a held key back by an order (#1716).
pub const HANDED_BACK_LATE: &str = "a key held after the hold ended comes back by an order";
/// A line of a trace: the shell dropped keys of an overtaken order (#1702).
pub const SHELL_DROPPED: &str = "the shell drops keys of an overtaken order";
/// A line of a trace: the core gets a click while it holds keys.
pub const CLICKED_IN_HOLD: &str = "the core gets a click while it holds keys";
/// A line of a trace: at the end, the shell still gives the keys to the core.
pub const SHELL_STILL_GIVING: &str = "the shell still gives keys at the end";
/// A line of a trace: a new focus request for the field that has the keyboard puts its cursor
/// before the letters typed in it.
pub const CURSOR_BACK: &str = "the view puts the cursor back";
/// A line of a trace, at the end: the core took keys into its hold and gave fewer back.
pub const LET_GO: &str = "the core let held keys go";
/// A line of a trace: the shell put a letter into the field of another item than the user
/// is in.
pub const ELSEWHERE: &str = "the letter goes into the field of another item";

/// After this many lines of trace, a draw that is due comes before anything else.
const FAIR_AFTER: usize = 60;

/// A line of a trace: an order gave back a key that may move the edit, which the shell presses
/// again.
pub const NAMED_GIVEN_BACK: &str = "the order gives back a named key";

/// A line of a trace: a view asked for the cursor in another item than the one the user is in,
/// whose field had the keyboard.
pub const MOVED_AWAY: &str = "the view moves the field away from the user";

/// How far a scenario goes.
#[derive(Clone, Copy, Default)]
pub struct Bounds {
    /// The timers fire only when nothing else can arrive: the user types faster than the
    /// auto-save.
    pub timers_at_the_end: bool,
    /// The server gets and answers the requests in the order the core sent them.
    pub arrive_in_order: bool,
    /// The blur of the field a click leaves reaches the core apart from the click, at any
    /// later time (stickies-win's `FinishEditingLater`).
    pub late_blur: bool,
    /// A row drawn at another place, or among more or fewer rows, is made again, and its
    /// field blurs.
    pub move_blur: bool,
    /// The server answers a save (`UpdateItem`) only when nothing else can arrive. A wide
    /// bound with `arrive_in_order: false`: no real shell lets a later request overtake it.
    pub save_last: bool,
    /// Any other row drawn differently makes the row of the field again, and the field
    /// blurs (stickies-win's `RowView.Leave`).
    pub redraw_blur: bool,
    /// How the shell answers an order that a newer one overtook before its field took the
    /// keyboard.
    pub overtaken: Overtaken,
    pub held: Held,
}

/// Until when the shell keeps giving the keys to the core after it gave one (#1716).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Held {
    /// Until it draws a view that says the core does not hold (ADR 104 decision 3 today).
    #[default]
    Drawn,
    /// Plan 1 of #1716: a key given starts the time of giving, as a key pressed does: the shell
    /// gives keys until it draws a view that counted it (`pressed`).
    Counted,
    /// Plan 2 of #1716: until every key it gave came back in the keys of an order.
    Returned,
}

/// How the shell answers an order overtaken by a newer one. The newer field takes the
/// keyboard, with the keys of both orders, oldest first.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Overtaken {
    /// (ii) The fields take the keyboard order by order, oldest first, and each is answered.
    #[default]
    First,
    /// (i) The overtaken order is never answered.
    Never,
    /// (iii) The overtaken order is answered after the newer one.
    After,
    /// #1702 "drop": the overtaken order is answered at once, and its keys are dropped, as
    /// stickies-win (`FocusOrders.KeyboardTaken`) and the Swift shells after #1633 do.
    Drop,
    /// #1702 "letters only": as `Drop`, but its letters go to the newer field.
    LettersOnly,
}

/// What the user does. The user types blind: each act follows the last one at once, whatever
/// the screen shows.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Letter(char),
    Enter,
    /// Backspace with the cursor at the start of the item.
    BackspaceAtStart,
    Down,
    Up,
    /// A click at the end of the text of an item.
    Click(&'static str),
    Undo,
    /// Moves the edited item below the next one.
    MoveDown,
    /// A click outside every field: the edit ends.
    ClickOutside,
    /// Shift+Up on the first line: the items are selected, and the edit ends.
    ShiftUp,
    /// Delete on the selected items. With no items selected, the key goes nowhere.
    Delete,
}

/// A rule that did not hold, and where.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Broken {
    /// (a) A letter is lost, doubled or in another item than the user typed it into.
    Letters,
    /// (b) The core still holds keys, or an order is never answered, after everything arrived.
    StillHolding,
    /// (c) The field that has the keyboard is not of an item the core edits, after everything
    /// arrived.
    FocusWithoutEdit,
    /// (d) An order to focus an editor came before its number was in the view, or the numbers
    /// and the orders differ after everything arrived.
    OrderWithoutNumber,
    /// (e) The core shows a body that the server does not have.
    ServerDiffers,
    /// (f) Another item than the one whose field has the keyboard is still edited, after
    /// everything arrived.
    LeftOpen,
    /// (g) The last act of the user was a click outside every field, and an item is still
    /// edited after everything arrived.
    EditedAfterOutside,
}

/// What the driver may deliver next.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// The next act of the user.
    User,
    /// The core gets the oldest thing the shell sent.
    CoreGets,
    /// The shell draws the view the core has now.
    ShellDraws,
    /// The field of the oldest order the shell got takes the keyboard.
    KeyboardTaken,
    /// The server answers a waiting request, or refuses it.
    ServerAnswers { request: usize, ok: bool },
    /// The oldest timer fires.
    TimerFires,
    /// The core gets the oldest blur of a field a click left (`Bounds::late_blur`).
    LateBlur,
}

enum Sent {
    Event(Event),
    /// The answer to the order of this number (counted from 1).
    Answer(Request<UiOp>, u64),
}

struct Field {
    item_id: String,
    text: String,
    /// In characters.
    cursor: usize,
}

struct Order {
    request: Request<UiOp>,
    item_id: Option<String>,
    keys: Vec<DeferredKey>,
    /// The number of the order, counted from 1.
    index: u64,
    /// The number of the view's `focus_order` when the core gave the order.
    number: u64,
}

/// The stand-in shell.
#[derive(Default)]
struct Shell {
    /// The blurs of the fields clicks left, not sent yet (`Bounds::late_blur`).
    /// Each waits for the core to get the `EditRequested` of its click, sent as this number.
    late: VecDeque<(u64, Event)>,
    drawn: Option<OutlineView<RichText>>,
    field: Option<Field>,
    /// The last number the shell gave the body of each item (ADR 104 decision 1).
    told: BTreeMap<String, u64>,
    /// The last text the shell told for each item: a field opened again shows it, and not the
    /// row, while the row does not tell the last number yet.
    own: BTreeMap<String, String>,
    outbox: VecDeque<(u64, Sent)>,
    sent: u64,
    /// The number of the sent press whose view the shell has not drawn yet: the shell holds
    /// the keys of the user until then (ADR 104 decision 3).
    pressing: Option<u64>,
    /// The last key given to the core, while no view that counted it is drawn
    /// (`Held::Counted`). Unlike `pressing`, it does not hold the keys an order gives back:
    /// they are older than the keys given.
    giving: Option<u64>,
    /// The keys given to the core that no order has given back yet (`Held::Returned`).
    held_out: usize,
    focus_seq: u64,
    orders: VecDeque<Order>,
}

pub struct World {
    app: PetaApp<RichText>,
    model: Model,
    root: Command<Effect, Event>,
    api: FakeApi,
    waiting: Vec<Request<ApiOp>>,
    timers: Vec<Request<TimerOp>>,
    /// The body the server has for each item.
    server: BTreeMap<String, String>,
    may_fail: Vec<&'static str>,
    /// The bounds of the scenario.
    pub bounds: Bounds,
    /// The view of the core now, made again after each step.
    view: OutlineView<RichText>,
    shell: Shell,
    acts: VecDeque<Act>,
    reference: Option<Reference>,
    core_got: u64,
    orders_given: u64,
    /// The keys the core took into its hold, and the keys its orders gave back.
    keys_held: usize,
    /// The item of each order to focus an editor, by its number less one.
    ordered: Vec<Option<String>>,
    /// The last act of the user was a click outside every field.
    outside_last: bool,
    keys_given: usize,
    numbers_before: u64,
    now_ms: u64,
    pub trace: Vec<String>,
    pub broken: Vec<(Broken, String)>,
}

impl World {
    /// Items `(id, body)` on a page, the edit in the field of `start` with the cursor at its
    /// end, everything drawn and nothing waiting.
    pub fn new(
        items: &[(&str, &str)],
        start: &str,
        acts: &[Act],
        may_fail: &[&'static str],
    ) -> World {
        let mut model = Model::default();
        let shown = items.iter().map(|(id, body)| item(id, 1, body)).collect();
        let _ = crate::ops::steps::set_items(&mut model, shown);
        model.screen = crate::app::Screen::Page(crate::app::PageState {
            page_name: "test-page".into(),
            page: Some(Page {
                id: "page1".into(),
                name: "test-page".into(),
                page_type: "doc".into(),
                ..Default::default()
            }),
            ..Default::default()
        });
        let undoes = acts.contains(&Act::Undo);
        let mut world = World {
            app: PetaApp::default(),
            model,
            root: Command::done(),
            api: FakeApi::default(),
            waiting: Vec::new(),
            timers: Vec::new(),
            server: items
                .iter()
                .map(|(id, body)| (id.to_string(), body.to_string()))
                .collect(),
            may_fail: may_fail.to_vec(),
            bounds: Bounds::default(),
            view: PetaApp::<RichText>::default()
                .view(&Model::default())
                .outline,
            shell: Shell::default(),
            acts: acts.iter().cloned().collect(),
            reference: (!undoes).then(|| Reference::new(items, start)),
            core_got: 0,
            orders_given: 0,
            keys_held: 0,
            ordered: Vec::new(),
            outside_last: false,
            keys_given: 0,
            numbers_before: 0,
            now_ms: 1_000_000,
            trace: Vec::new(),
            broken: Vec::new(),
        };
        let len = items
            .iter()
            .find(|(id, _)| *id == start)
            .unwrap()
            .1
            .chars()
            .count();
        world.core(Event::EditRequested {
            item_id: start.into(),
            place: EditPlace::Markdown(len),
        });
        world.draw();
        world.shell.field = Some(Field {
            item_id: start.into(),
            text: items.iter().find(|(id, _)| *id == start).unwrap().1.into(),
            cursor: len,
        });
        world.numbers_before = world.number();
        world.trace.clear();
        world
    }

    /// What may be delivered now, always in the same order.
    pub fn steps(&self) -> Vec<Step> {
        let mut steps = Vec::new();
        if !self.acts.is_empty() {
            steps.push(Step::User);
        }
        if !self.shell.outbox.is_empty() {
            steps.push(Step::CoreGets);
        }
        if (self.shell.late.front()).is_some_and(|(after, _)| self.core_got >= *after) {
            steps.push(Step::LateBlur);
        }
        // A view that counts a key pressed or given is a new view, even when nothing else in it
        // changed: the core counts the key in `pressed` (#1716 plan 1, #1672)
        let counted = |number: Option<u64>| number.is_some_and(|n| self.core_got >= n);
        if self.shell.drawn.as_ref() != Some(&self.view)
            || counted(self.shell.pressing)
            || counted(self.shell.giving)
        {
            steps.push(Step::ShellDraws);
            // Fairness: a shell draws in time. Without this, a shell that never draws holds a
            // key given back again and again, and the run never ends
            if self.trace.len() > FAIR_AFTER {
                return steps.split_off(steps.len() - 1);
            }
        }
        // The field takes the keyboard once the view of its order is drawn: the shell puts the
        // cursor where that view says, and then plays the keys (ADR 087)
        if let Some(order) = self.shell.orders.front() {
            let drawn_number = (self.shell.drawn.as_ref())
                .and_then(|view| view.focus_order.as_ref())
                .map_or(0, |order| order.number);
            if self.drawn_target(order.item_id.as_deref()).is_some() && drawn_number >= order.number
            {
                steps.push(Step::KeyboardTaken);
            }
        }
        let answerable = if self.bounds.arrive_in_order {
            self.waiting.len().min(1)
        } else {
            self.waiting.len()
        };
        for (n, request) in self.waiting.iter().enumerate().take(answerable) {
            if self.bounds.save_last && op_name(&request.operation) == "UpdateItem" {
                continue;
            }
            steps.push(Step::ServerAnswers {
                request: n,
                ok: true,
            });
            if self.may_fail.contains(&op_name(&request.operation)) {
                steps.push(Step::ServerAnswers {
                    request: n,
                    ok: false,
                });
            }
        }
        if !self.timers.is_empty() && (!self.bounds.timers_at_the_end || steps.is_empty()) {
            steps.push(Step::TimerFires);
        }
        if steps.is_empty() {
            if let Some(n) =
                (self.waiting.iter()).position(|r| op_name(&r.operation) == "UpdateItem")
            {
                steps.push(Step::ServerAnswers {
                    request: n,
                    ok: true,
                });
            }
        }
        steps
    }

    pub fn deliver(&mut self, step: &Step) {
        match step {
            Step::User => {
                let act = self.acts.pop_front().unwrap();
                self.trace.push(format!("user: {act:?}"));
                if let Some(reference) = &mut self.reference {
                    reference.act(&act);
                }
                self.user(act);
            }
            Step::LateBlur => {
                let (_, event) = self.shell.late.pop_front().unwrap();
                self.trace
                    .push(format!("core gets the late {}", short(&event)));
                self.core(event);
            }
            Step::CoreGets => {
                let (number, sent) = self.shell.outbox.pop_front().unwrap();
                self.core_got = number;
                match sent {
                    Sent::Event(event) => {
                        self.trace.push(format!("core gets {}", short(&event)));
                        let unheld = matches!(event, Event::KeyHeld(_))
                            && !self.model.key_relay.is_holding();
                        let orders = self.orders_given;
                        let blur = matches!(event, Event::EditFinished { .. });
                        if matches!(event, Event::EditRequested { .. })
                            && self.model.key_relay.is_holding()
                        {
                            self.trace.push(format!("  {CLICKED_IN_HOLD}"));
                        }
                        let given = self.keys_given;
                        if matches!(event, Event::KeyHeld(_)) && !unheld {
                            self.keys_held += 1;
                        }
                        self.core(event);
                        // ADR 104 3a: the keys held when the user leaves go to the item edited
                        if blur && self.keys_given > given {
                            self.trace.push(format!("  {KEYS_TO_CLICKED}"));
                        }
                        // #1716: a key held after the hold ended comes back by an order, while
                        // the keys typed after it went into the field at once
                        if unheld && self.orders_given > orders {
                            self.trace.push(format!("  {HANDED_BACK_LATE}"));
                        }
                        // A core that gives the key back at once orders a field for it
                        if unheld && self.orders_given == orders {
                            self.trace.push(format!("  {DROPPED}"));
                        }
                    }
                    Sent::Answer(mut request, index) => {
                        self.trace.push("core gets the answer to an order".into());
                        let latest = self.orders_given;
                        let _ = request.resolve(UiOutput::Done);
                        self.pump();
                        // 中1 of the review of #1646: the answer to an order that a newer one
                        // overtook sends the edit back to the item of the older order
                        let older = &self.ordered[index as usize - 1];
                        // ADR 104 3a: the keys of the answer go to the item the user clicked
                        let clicked = self
                            .trace
                            .iter()
                            .any(|line| line.starts_with("user: Click("));
                        if clicked && self.ordered.len() > latest as usize {
                            let next = &self.ordered[latest as usize];
                            if next != older && index == latest {
                                self.trace.push(format!("  {KEYS_TO_CLICKED}"));
                            }
                        }
                        let newer = &self.ordered[latest as usize - 1];
                        let sent_back = (latest as usize..self.ordered.len())
                            .any(|n| &self.ordered[n] == older);
                        if index < latest && older != newer && sent_back {
                            self.trace.push(format!("  {STALE_ANSWER}: to {older:?}"));
                        }
                    }
                }
            }
            Step::ShellDraws => {
                self.trace.push("shell draws".into());
                self.draw();
            }
            Step::KeyboardTaken => self.keyboard_taken(),
            Step::ServerAnswers { request, ok } => self.server_answers(*request, *ok),
            Step::TimerFires => {
                self.trace.push("a timer fires".into());
                let mut timer = self.timers.remove(0);
                let _ = timer.resolve(TimerOutput::Fired);
                self.pump();
            }
        }
    }

    /// Checks what must hold when everything arrived.
    pub fn check_the_end(&mut self) {
        let edited: Vec<String> = self
            .model
            .state
            .editing_item_ids()
            .iter()
            .cloned()
            .collect();
        if self.outside_last && !edited.is_empty() {
            let message = format!("{edited:?} still edited, the user clicked outside");
            self.broke(Broken::EditedAfterOutside, message);
        }
        if self.keys_held > self.keys_given {
            let line = format!(
                "  {LET_GO}: {} held, {} given back",
                self.keys_held, self.keys_given
            );
            self.trace.push(line);
        }
        let numbers = self.number() - self.numbers_before;
        if numbers != self.orders_given {
            let message = format!(
                "{} orders to focus an editor, the view has number {numbers}",
                self.orders_given
            );
            self.broke(Broken::OrderWithoutNumber, message);
        }
        // (h) Once all is quiet, the shell gives no more keys to the core. While the core
        // holds, or an order waits, the shell rightly gives them: that is "still holding"
        let quiet = !self.model.key_relay.is_holding() && self.shell.orders.is_empty();
        if quiet && self.holds_keys() {
            self.trace.push(format!("  {SHELL_STILL_GIVING}"));
            let why = format!(
                "the shell still gives keys: pressing={:?} giving={:?} held_out={} view says holding={}",
                self.shell.pressing,
                self.shell.giving,
                self.shell.held_out,
                (self.shell.drawn.as_ref()).is_some_and(|view| view.key_relay_holding)
            );
            self.broke(Broken::StillHolding, why);
        }
        if self.model.key_relay.is_holding() || !self.shell.orders.is_empty() {
            self.broke(
                Broken::StillHolding,
                format!(
                    "holding={} orders left={}",
                    self.model.key_relay.is_holding(),
                    self.shell.orders.len()
                ),
            );
        }
        let bodies: Vec<String> = self.bodies();
        if let Some(reference) = &self.reference {
            if bodies != reference.bodies() {
                let message = format!(
                    "the core has {bodies:?}, the user typed {:?}",
                    reference.bodies()
                );
                self.broke(Broken::Letters, message);
            }
        }
        // (c) and (f): the core edits the item whose field has the keyboard, and no other
        let field = self.shell.field.as_ref().map(|f| f.item_id.clone());
        let mut edited: Vec<String> = self
            .model
            .state
            .editing_item_ids()
            .iter()
            .cloned()
            .collect();
        edited.sort();
        if let Some(field) = &field {
            if !edited.contains(field) {
                let message =
                    format!("the field of {field} has the keyboard, the core edits {edited:?}");
                self.broke(Broken::FocusWithoutEdit, message);
            }
        }
        let left: Vec<&String> = edited
            .iter()
            .filter(|id| Some(*id) != field.as_ref())
            .collect();
        if !left.is_empty() {
            let message = format!("{left:?} still edited, the keyboard is in {field:?}");
            self.broke(Broken::LeftOpen, message);
        }
        let differ: Vec<String> = (self.model.state.items().iter())
            .filter(|it| self.server.get(&it.id) != Some(&it.body))
            .map(|it| {
                format!(
                    "item {} shows {:?}, the server has {:?}",
                    it.id,
                    it.body,
                    self.server.get(&it.id)
                )
            })
            .collect();
        for message in differ {
            self.broke(Broken::ServerDiffers, message);
        }
    }

    pub fn bodies(&self) -> Vec<String> {
        self.model
            .state
            .items()
            .iter()
            .map(|it| it.body.clone())
            .collect()
    }

    fn broke(&mut self, rule: Broken, message: String) {
        self.broken.push((rule, message));
    }

    fn number(&self) -> u64 {
        self.model
            .state
            .focus_order()
            .map_or(0, |order| order.number)
    }

    // --- the core ---------------------------------------------------------------------------

    fn core(&mut self, event: Event) {
        self.now_ms += 1;
        self.model.clock_ms = self.now_ms;
        let cmd = self.app.update(event, &mut self.model);
        self.root.spawn(|ctx| cmd.into_future(ctx));
        self.pump();
    }

    fn pump(&mut self) {
        loop {
            let events: Vec<Event> = self.root.events().collect();
            if !events.is_empty() {
                for event in events {
                    self.model.clock_ms = self.now_ms;
                    let cmd = self.app.update(event, &mut self.model);
                    self.root.spawn(|ctx| cmd.into_future(ctx));
                }
                continue;
            }
            let effects: Vec<Effect> = self.root.effects().collect();
            if effects.is_empty() {
                break;
            }
            for effect in effects {
                self.handle(effect);
            }
        }
        self.view = self.app.view(&self.model).outline;
    }

    fn handle(&mut self, effect: Effect) {
        match effect {
            Effect::Render(_) | Effect::Sse(_) | Effect::Close(_) | Effect::Notice(_) => {}
            Effect::Api(request) => {
                check_sent_bodies(&request.operation);
                self.trace
                    .push(format!("  core sends {}", op_name(&request.operation)));
                self.waiting.push(request);
            }
            Effect::Timer(mut request) => match request.operation {
                TimerOp::Start { .. } => self.timers.push(request),
                TimerOp::Cancel { id } => {
                    if let Some(pos) = self.timers.iter().position(
                        |t| matches!(t.operation, TimerOp::Start { id: i, .. } if i == id),
                    ) {
                        let mut timer = self.timers.remove(pos);
                        let _ = timer.resolve(TimerOutput::Cancelled);
                    }
                    let _ = request.resolve(TimerOutput::Cancelled);
                }
            },
            Effect::Ui(mut request) => {
                match request.operation.clone() {
                    UiOp::FocusEditor {
                        item_id,
                        replay_keys,
                        ..
                    } => {
                        self.orders_given += 1;
                        self.keys_given += replay_keys.len();
                        let numbers = self.number() - self.numbers_before;
                        self.trace.push(format!(
                        "  core orders {item_id:?} focused with {:?} (order {}, number {numbers})",
                        replay_keys.iter().map(|k| k.key.as_str()).collect::<Vec<_>>(),
                        self.orders_given
                    ));
                        // An order may come after a later number: one step may order twice
                        if numbers < self.orders_given {
                            let message = format!(
                                "order {} to focus {item_id:?}, the view has number {numbers}",
                                self.orders_given
                            );
                            self.broke(Broken::OrderWithoutNumber, message);
                            // Count from here, so that one missing number is reported once
                            self.numbers_before = self.number() - self.orders_given;
                        }
                        self.ordered.push(item_id.clone());
                        self.shell.orders.push_back(Order {
                            request,
                            item_id,
                            keys: replay_keys,
                            index: self.orders_given,
                            number: self.number(),
                        });
                    }
                    op => {
                        let answer = match op {
                            UiOp::Confirm(_) | UiOp::ConfirmDestructive(_) => UiOutput::Bool(true),
                            UiOp::LocalNow => UiOutput::Now {
                                local: LocalDateTimeDto {
                                    year: 2026,
                                    month: 2,
                                    day: 10,
                                    hour: 9,
                                    minute: 5,
                                },
                                now_ms: self.now_ms,
                            },
                            _ => UiOutput::Done,
                        };
                        let _ = request.resolve(answer);
                    }
                }
            }
            Effect::Navigate(mut request) => {
                let _ = request.resolve(());
            }
        }
    }

    // --- the server -------------------------------------------------------------------------

    fn server_answers(&mut self, n: usize, ok: bool) {
        let mut request = self.waiting.remove(n);
        let op = request.operation.clone();
        let name = op_name(&op);
        self.trace.push(format!(
            "server {} {name}",
            if ok { "answers" } else { "refuses" }
        ));
        if !ok {
            self.api.fail_next(name, "offline");
        }
        let state = &self.model.state;
        let answer = self.api.answer(
            &op,
            &|id| state.get_item_by_id(id).map(|it| (*it).clone()),
            &|| state.items().iter().map(|it| (**it).clone()).collect(),
        );
        if let Ok(output) = &answer {
            self.server_keeps(&op, output);
        }
        let _ = request.resolve(answer);
        self.pump();
    }

    fn server_keeps(&mut self, op: &ApiOp, output: &ApiOutput) {
        match output {
            ApiOutput::Item(it) => {
                self.server.insert(it.id.clone(), it.body.clone());
            }
            ApiOutput::Items(items) => {
                for it in items {
                    self.server.insert(it.id.clone(), it.body.clone());
                }
            }
            ApiOutput::Batched(batched) => {
                for it in &batched.items {
                    self.server.insert(it.id.clone(), it.body.clone());
                }
            }
            _ => {}
        }
        match op {
            ApiOp::DeleteItems { item_ids } => {
                for id in item_ids {
                    self.server.remove(id);
                }
            }
            ApiOp::ApplyBatch { ops } => {
                for op in ops {
                    if let BatchOpInput::Delete { id, .. } = op {
                        self.server.remove(id);
                    }
                }
            }
            _ => {}
        }
    }

    // --- the stand-in shell -----------------------------------------------------------------

    fn send(&mut self, event: Event) -> u64 {
        self.shell.sent += 1;
        self.trace.push(format!("  shell sends {}", short(&event)));
        self.shell
            .outbox
            .push_back((self.shell.sent, Sent::Event(event)));
        self.shell.sent
    }

    fn holds_keys(&self) -> bool {
        (self.bounds.held == Held::Returned && self.shell.held_out > 0)
            || self.shell.pressing.is_some()
            || self.shell.giving.is_some()
            || self
                .shell
                .drawn
                .as_ref()
                .is_some_and(|view| view.key_relay_holding)
    }

    fn user(&mut self, act: Act) {
        // The user leaves every field: by a click outside, or by selecting items
        if matches!(act, Act::ClickOutside | Act::ShiftUp) {
            self.outside_last = true;
        } else if matches!(act, Act::Click(_)) {
            self.outside_last = false;
        }
        if let Act::Click(item_id) = act {
            self.click(item_id);
            return;
        }
        if act == Act::ClickOutside {
            if let Some(field) = self.shell.field.take() {
                self.send(Event::EditFinished {
                    item_id: field.item_id,
                });
            }
            return;
        }
        if self.holds_keys() {
            self.give(key_of(&act));
            return;
        }
        if self.shell.field.is_none() {
            self.select_key(&act);
            return;
        }
        match act {
            Act::Letter(letter) => self.type_letter(letter),
            named => self.press(&named),
        }
    }

    /// A key with no field that has the keyboard: on the items selected in the view drawn, an
    /// undo, a move or a delete goes to the core as a key of the selection; any other key goes
    /// nowhere.
    fn select_key(&mut self, act: &Act) {
        let selecting = (self.shell.drawn.as_ref()).is_some_and(|view| view.selection_mode);
        let key = match act {
            Act::Undo => Some(SelectionKey::Undo),
            Act::MoveDown => Some(SelectionKey::MoveDown),
            Act::Delete => Some(SelectionKey::Delete),
            _ => None,
        };
        match key.filter(|_| selecting) {
            Some(key) => {
                let number = self.send(Event::SelectionKey(key));
                self.shell.pressing = Some(number);
            }
            None => self
                .trace
                .push("  no field has the keyboard: the key goes nowhere".into()),
        }
    }

    /// Gives a key to the core, and keeps giving the next ones as long as `bounds.held` says.
    fn give(&mut self, key: DeferredKey) {
        let number = self.send(Event::KeyHeld(key));
        match self.bounds.held {
            Held::Drawn => {}
            Held::Counted => self.shell.giving = Some(number),
            Held::Returned => self.shell.held_out += 1,
        }
    }

    fn type_letter(&mut self, letter: char) {
        let meant = self.reference.as_ref().and_then(|r| r.edited_id());
        let field = self.shell.field.as_ref().unwrap();
        if meant.as_ref().is_some_and(|meant| meant != &field.item_id) {
            let line = format!("  {ELSEWHERE}: {}, not {}", field.item_id, meant.unwrap());
            self.trace.push(line);
        }
        let field = self.shell.field.as_mut().unwrap();
        let at = byte_at(&field.text, field.cursor);
        field.text.insert(at, letter);
        field.cursor += 1;
        self.shell
            .own
            .insert(field.item_id.clone(), field.text.clone());
        let told = self.shell.told.entry(field.item_id.clone()).or_insert(0);
        *told += 1;
        let event = Event::Typed {
            item_id: field.item_id.clone(),
            body: field.text.clone(),
            cursor: field.cursor,
            now_ms: self.now_ms,
            told: *told,
        };
        self.send(event);
    }

    /// Sends the event of a key that may move the edit, and holds the keys after it until the
    /// shell draws the view of it.
    fn press(&mut self, act: &Act) {
        let field = self.shell.field.as_ref().unwrap();
        let item_id = field.item_id.clone();
        let cursor = field.cursor;
        // The model has Backspace only at the start, as the reference has: elsewhere it would
        // delete a letter, which neither knows
        if *act == Act::BackspaceAtStart && cursor != 0 {
            self.trace
                .push("  Backspace is not at the start: the model does nothing".into());
            return;
        }
        let event = match act {
            Act::Enter => Event::EnterPressed {
                item_id,
                cursor,
                now_ms: self.now_ms,
            },
            Act::BackspaceAtStart => Event::BackspaceAtStart { item_id },
            Act::Down => Event::NavigateDown { item_id, cursor },
            Act::Up => Event::NavigateUp { item_id, cursor },
            Act::Undo => Event::Undo,
            Act::MoveDown => Event::MoveDown { item_id },
            Act::ShiftUp => Event::ShiftSelect { item_id },
            Act::Delete => {
                self.trace
                    .push("  Delete is not at the end: the model does nothing".into());
                return;
            }
            Act::Letter(_) | Act::Click(_) | Act::ClickOutside => unreachable!(),
        };
        let number = self.send(event);
        self.shell.pressing = Some(number);
        // The items are selected: the field closes, and no field has the keyboard
        if *act == Act::ShiftUp {
            self.shell.field = None;
        }
    }

    /// The field of the item takes the keyboard at the click; the field left loses it.
    fn click(&mut self, item_id: &'static str) {
        let Some(text) = self.field_text(item_id) else {
            self.trace
                .push("  the item is not drawn: the click hits nothing".into());
            return;
        };
        let left = self.shell.field.take().map(|field| field.item_id);
        let len = text.chars().count();
        self.shell.field = Some(Field {
            item_id: item_id.into(),
            text,
            cursor: len,
        });
        let requested = self.send(Event::EditRequested {
            item_id: item_id.into(),
            place: EditPlace::Markdown(len),
        });
        if let Some(left) = left.filter(|left| left != item_id) {
            let blur = Event::EditFinished { item_id: left };
            if self.bounds.late_blur {
                self.trace
                    .push(format!("    shell will send {}", short(&blur)));
                self.shell.late.push_back((requested, blur));
            } else {
                self.send(blur);
            }
        }
    }

    fn draw(&mut self) {
        let view = self.view.clone();
        // A row drawn at another place is made again: its field loses the keyboard
        let at =
            |view: &OutlineView<RichText>, id: &str| view.rows.iter().position(|r| r.item.id == id);
        let blurs = self.bounds.move_blur || self.bounds.redraw_blur;
        if let (true, Some(field), Some(drawn)) = (blurs, &self.shell.field, &self.shell.drawn) {
            let before = at(drawn, &field.item_id);
            let other_rows = drawn.rows.len() != view.rows.len()
                || (self.bounds.redraw_blur
                    && (drawn.rows.iter())
                        .filter(|row| row.item.id != field.item_id)
                        .any(|row| !view.rows.contains(row)));
            if before.is_some() && (at(&view, &field.item_id) != before || other_rows) {
                let item_id = field.item_id.clone();
                self.trace.push(format!(
                    "  the row of {item_id} is drawn again: its field blurs"
                ));
                self.shell.field = None;
                self.send(Event::EditFinished { item_id });
            }
        }
        if let Some(pressed) = self.shell.pressing {
            if self.core_got >= pressed {
                self.shell.pressing = None;
            }
        }
        if let Some(given) = self.shell.giving {
            if self.core_got >= given {
                self.shell.giving = None;
            }
        }
        // The numbers of the items gone from the rows are dropped (ADR 104 decision 1)
        let shown = |id: &String| view.rows.iter().any(|row| &row.item.id == id);
        self.shell.told.retain(|id, _| shown(id));
        self.shell.own.retain(|id, _| shown(id));
        if let Some(request) = &view.focus_request {
            if request.seq > self.shell.focus_seq {
                self.shell.focus_seq = request.seq;
                let same = self.shell.field.as_ref().map(|f| f.item_id.as_str())
                    == Some(request.item_id.as_str());
                if !same {
                    let meant = self.reference.as_ref().and_then(|r| r.edited_id());
                    let field = self.shell.field.as_ref().map(|f| f.item_id.clone());
                    // The field is where the user is, or the user left every field
                    // Keys on their way may still move the edit where the user is
                    let keys_on_way = self.model.key_relay.is_holding()
                        || (self.shell.outbox.iter())
                            .any(|(_, sent)| matches!(sent, Sent::Event(Event::KeyHeld(_))))
                        || self.shell.orders.iter().any(|order| !order.keys.is_empty());
                    let left = field.is_none() || (meant.is_some() && meant == field);
                    if field.is_none() && self.outside_last {
                        self.trace.push(format!("  {REFOCUSED}"));
                    } else if left && !keys_on_way {
                        self.trace.push(format!(
                            "  {MOVED_AWAY}: to {}, from {}",
                            request.item_id,
                            field.as_deref().unwrap_or("no field")
                        ));
                    }
                    let body = self.text_of(&view, &request.item_id).unwrap_or_default();
                    self.shell.field = Some(Field {
                        item_id: request.item_id.clone(),
                        cursor: body.chars().count(),
                        text: body,
                    });
                }
                if let (Some(field), Some(cursor)) = (&mut self.shell.field, request.cursor) {
                    if same && cursor < field.cursor {
                        let line = format!("  {CURSOR_BACK}: from {} to {cursor}", field.cursor);
                        self.trace.push(line);
                    }
                    field.cursor = cursor;
                }
            }
        }
        if let Some(field) = &mut self.shell.field {
            if let Some(row) = view.rows.iter().find(|row| row.item.id == field.item_id) {
                let mine = self.shell.told.get(&field.item_id).copied().unwrap_or(0);
                if row.told == mine && field.text != row.item.body {
                    field.text = row.item.body.clone();
                }
            }
            field.cursor = field.cursor.min(field.text.chars().count());
        }
        self.shell.drawn = Some(view);
    }

    /// The row an order goes to, as the shell has drawn it: the first row when the order
    /// names none.
    fn drawn_target(&self, item_id: Option<&str>) -> Option<(String, String)> {
        let view = self.shell.drawn.as_ref()?;
        let row = match item_id {
            Some(id) => view.rows.iter().find(|row| row.item.id == id)?,
            None => view.rows.first()?,
        };
        Some((row.item.id.clone(), row.item.body.clone()))
    }

    fn field_text(&self, item_id: &str) -> Option<String> {
        self.text_of(self.shell.drawn.as_ref()?, item_id)
    }

    /// The text a field of the item opens with: the body of the row when the row tells the
    /// last number the shell gave, and the last text the shell told when not (ADR 104
    /// decision 1).
    fn text_of(&self, view: &OutlineView<RichText>, item_id: &str) -> Option<String> {
        let row = view.rows.iter().find(|row| row.item.id == item_id)?;
        let mine = self.shell.told.get(item_id).copied().unwrap_or(0);
        match self.shell.own.get(item_id) {
            Some(own) if row.told != mine => Some(own.clone()),
            _ => Some(row.item.body.clone()),
        }
    }

    /// The field of the oldest order takes the keyboard. The shell puts the keys of the order
    /// into it, presses the named ones, and then answers (ADR 087, ADR 104 decisions 2, 3a).
    fn keyboard_taken(&mut self) {
        let mut order = self.shell.orders.pop_front().unwrap();
        let mut overtaken = Vec::new();
        if self.bounds.overtaken != Overtaken::First {
            // Only an order whose row is drawn can take the keyboard
            while (self.shell.orders.front())
                .is_some_and(|next| self.drawn_target(next.item_id.as_deref()).is_some())
            {
                let mut next = self.shell.orders.pop_front().unwrap();
                let mode = self.bounds.overtaken;
                let before = order.keys.len();
                if matches!(mode, Overtaken::Drop | Overtaken::LettersOnly) {
                    let letters = mode == Overtaken::LettersOnly;
                    order
                        .keys
                        .retain(|key| letters && matches!(act_of(key), Act::Letter(_)));
                }
                if order.keys.len() < before {
                    self.trace.push(format!("  {SHELL_DROPPED}"));
                }
                if !order.keys.is_empty() {
                    self.trace.push(format!("  {OVERTAKEN_KEYS}"));
                }
                let mut keys = std::mem::take(&mut order.keys);
                keys.append(&mut next.keys);
                next.keys = keys;
                let old = std::mem::replace(&mut order, next);
                overtaken.push((old.request, old.index));
            }
            if !overtaken.is_empty() {
                self.trace.push(format!(
                    "  {} overtaken orders: {:?}",
                    overtaken.len(),
                    self.bounds.overtaken
                ));
            }
        }
        // The shells that drop answer the overtaken order at once, before the newer one
        if matches!(
            self.bounds.overtaken,
            Overtaken::Drop | Overtaken::LettersOnly
        ) {
            for (request, index) in std::mem::take(&mut overtaken) {
                self.shell.sent += 1;
                let number = self.shell.sent;
                self.trace.push("  shell answers an overtaken order".into());
                self.shell
                    .outbox
                    .push_back((number, Sent::Answer(request, index)));
            }
        }
        if self.shell.field.is_none() && self.outside_last {
            self.trace.push(format!("  {REFOCUSED}"));
        }
        let (target, _) = self.drawn_target(order.item_id.as_deref()).unwrap();
        let body = self.field_text(&target).unwrap();
        self.trace
            .push(format!("the field of {target} takes the keyboard"));
        let same = self.shell.field.as_ref().map(|f| f.item_id.as_str()) == Some(target.as_str());
        if !same {
            let cursor = self
                .shell
                .drawn
                .as_ref()
                .and_then(|view| view.focus_request.as_ref())
                .filter(|request| request.item_id == target)
                .and_then(|request| request.cursor)
                .unwrap_or(body.chars().count());
            self.shell.field = Some(Field {
                item_id: target,
                cursor: cursor.min(body.chars().count()),
                text: body,
            });
        }
        // A key given back acts as the user typed it (ADR 104 3a): after a named key, the keys
        // wait again until the view of that key is drawn. The view that says the core holds
        // does not hold them: they are the keys the core gave back
        if order
            .keys
            .iter()
            .any(|key| !matches!(act_of(key), Act::Letter(_)))
        {
            self.trace.push(format!("  {NAMED_GIVEN_BACK}"));
        }
        self.shell.held_out = self.shell.held_out.saturating_sub(order.keys.len());
        for key in order.keys {
            if self.shell.pressing.is_some() {
                self.trace.push(format!("  {HELD_AGAIN}"));
                self.give(key);
                continue;
            }
            match act_of(&key) {
                Act::Letter(letter) => self.type_letter(letter),
                named => self.press(&named),
            }
        }
        self.shell.sent += 1;
        let number = self.shell.sent;
        self.trace.push("  shell sends the answer".into());
        self.shell
            .outbox
            .push_back((number, Sent::Answer(order.request, order.index)));
        if self.bounds.overtaken == Overtaken::After {
            for (request, index) in overtaken {
                self.shell.sent += 1;
                let number = self.shell.sent;
                self.trace.push("  shell answers an overtaken order".into());
                self.shell
                    .outbox
                    .push_back((number, Sent::Answer(request, index)));
            }
        }
    }
}

fn byte_at(text: &str, chars: usize) -> usize {
    text.char_indices()
        .nth(chars)
        .map_or(text.len(), |(at, _)| at)
}

fn key_of(act: &Act) -> DeferredKey {
    let (key, ctrl) = match act {
        Act::Letter(letter) => (letter.to_string(), false),
        Act::Enter => ("Enter".into(), false),
        Act::BackspaceAtStart => ("Backspace".into(), false),
        Act::Down => ("ArrowDown".into(), false),
        Act::Up => ("ArrowUp".into(), false),
        Act::Undo => ("z".into(), true),
        Act::MoveDown => ("ArrowDown".into(), false),
        Act::ShiftUp => ("ArrowUp".into(), false),
        Act::Delete => ("Delete".into(), false),
        Act::Click(_) | Act::ClickOutside => unreachable!("a click is no key"),
    };
    let alt = matches!(act, Act::MoveDown);
    DeferredKey {
        code: key.clone(),
        key,
        shift_key: alt || matches!(act, Act::ShiftUp),
        ctrl_key: ctrl,
        alt_key: alt,
        meta_key: false,
    }
}

fn act_of(key: &DeferredKey) -> Act {
    match (key.key.as_str(), key.ctrl_key, key.alt_key) {
        ("Enter", ..) => Act::Enter,
        ("Backspace", ..) => Act::BackspaceAtStart,
        ("ArrowDown", _, true) => Act::MoveDown,
        ("ArrowDown", ..) => Act::Down,
        ("ArrowUp", ..) if key.shift_key => Act::ShiftUp,
        ("ArrowUp", ..) => Act::Up,
        ("z", true, _) => Act::Undo,
        ("Delete", ..) => Act::Delete,
        (letter, ..) => Act::Letter(letter.chars().next().unwrap()),
    }
}

/// An event as one short line of a trace.
fn short(event: &Event) -> String {
    match event {
        Event::Typed {
            item_id,
            body,
            told,
            ..
        } => format!("Typed({item_id}, {body:?}, told {told})"),
        Event::KeyHeld(key) => format!("KeyHeld({})", key.key),
        Event::EditorFocused { item_id, .. } => format!("EditorFocused({item_id:?})"),
        other => {
            let text = format!("{other:?}");
            text.chars().take(60).collect()
        }
    }
}
