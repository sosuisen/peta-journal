//! The search of the states of the modes (#1856, decided on 2026-12-10). From Read with no item
//! awaiting its save, it takes every trigger on every state it reaches, breadth first, with the
//! real `transition` and the real `Saves`, and checks the rules below on every step and every
//! state. When a rule is broken, the message has the shortest list of triggers from the first
//! state to the break. No model of the modes is written apart from the code (ADR 106).
//!
//! The page has three items: `a`, its child `a1`, and `b`. A trigger names one of them, or `n`,
//! the new id that the server gives an item it made again (ADR 098): `Renamed` takes an item to
//! `n` only while no mode and no wait holds `n`, as a new id is new. The triggers that select
//! name only the items on the rows. `Context.unsaved` is true or false in the Input mode, and
//! false out of it, as `ops::steps` makes it. Every item awaiting its save awaits the save
//! `SAVE`; the answer to a save is tried with that number and with an older one (ADR 120, 6).
//!
//! The rules:
//! - Every step is one row of the table `TRANSITIONS`.
//! - The four rules of the exit and entry actions (ADR 120, 2), and those of the number of the
//!   time the Input mode was entered (ADR 120, 1): a step into the Input mode takes the next
//!   number, and the item of the Input mode changes only with it, or by a new id.
//! - What a step does to the items awaiting their save (ADR 120, 5): `Exit::Save` parks the
//!   item left with `Context.unsaved`, but not when another page opens; `Exit::Discard` does
//!   not; `SaveLeft` parks an item of the page.
//! - The invariants of the modes that the harness checks after every event
//!   (`modes::broken_invariants_of`): the item of the Input mode never awaits its save.
//! - An item that awaits its save leaves the wait on the answer to its save (`Saved` with its
//!   number), when it is gone (`ItemsGone`), and when another page opens (`PageOpened`), from
//!   every state; the answer to an older save leaves it waiting.
//!
//! A state holds the Input mode with one number entered (`ENTERED`), and a step into the
//! Input mode takes `NEXT_ENTERED`: the rules check the number of the step, and the state after
//! it holds `ENTERED` again. So the states stay finite, as `transition` reads only whether the
//! number stays or changes.
//!
//! It runs with the other tests of the transitions:
//!
//! ```text
//! cd client && cargo test -p client-core --lib outline::transition::tests::explore -- --nocapture
//! ```
//!
//! `--nocapture` shows how many states and steps it went through.

use super::record::mode_text;
use super::{broken_action_rules, broken_save_rules, input, rows_of, NEXT_ENTERED, OLD_SAVE, SAVE};
use crate::modes::broken_invariants_of;
use crate::outline::mode::Mode;
use crate::outline::state::OutlineState;
use crate::outline::transition::{transition, Context, Entry, Exit, Saves, Step, Trigger};
use crate::testing::plain_item;
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};

/// The items on the rows of the page.
const ROWS: [&str; 3] = ["a", "a1", "b"];

/// The new id that the server gives an item it made again.
const NEW_ID: &str = "n";

/// The page: `a` with its child `a1`, and `b`.
fn page() -> OutlineState {
    let mut state = OutlineState::default();
    let _ = state.set_items(vec![
        plain_item("a", 1, ""),
        plain_item("a1", 2, ""),
        plain_item("b", 1, ""),
    ]);
    state
}

/// A state of the search: the mode, and the items awaiting their save.
#[derive(Debug, Clone)]
struct State {
    mode: Mode,
    awaiting: BTreeSet<String>,
}

impl State {
    /// The text that tells two states apart: a selection is written with its items in order.
    fn key(&self) -> String {
        let awaiting: Vec<&str> = self.awaiting.iter().map(String::as_str).collect();
        format!("{} | {}", mode_text(&self.mode), awaiting.join(","))
    }

    /// True when the mode or a wait holds the id.
    fn holds(&self, id: &str) -> bool {
        let in_mode = match &self.mode {
            Mode::Read => false,
            Mode::Input { item_id, .. } => item_id == id,
            Mode::Select(s) => s.anchor() == id || s.cursor() == id || s.selected().contains(id),
        };
        in_mode || self.awaiting.contains(id)
    }

    /// The items awaiting their save, each with the number `SAVE`.
    fn awaiting_saves(&self) -> HashMap<String, u64> {
        (self.awaiting.iter())
            .map(|id| (id.clone(), SAVE))
            .collect()
    }

    /// The state after `step`, with the Input mode of the number `ENTERED`, and the number
    /// `SAVE` for every item awaiting its save.
    fn after(&self, step: &Step) -> State {
        let mut awaiting = self.awaiting_saves();
        step.saves.clone().apply_to(&mut awaiting, SAVE);
        let mode = match &step.mode {
            Mode::Input { item_id, .. } => input(item_id),
            mode => mode.clone(),
        };
        State {
            mode,
            awaiting: awaiting.into_keys().collect(),
        }
    }
}

/// A trigger taken in the search, with `Context.unsaved`.
#[derive(Debug, Clone)]
struct Taken {
    trigger: Trigger,
    unsaved: bool,
}

/// The triggers tried on `state`.
fn triggers_on(state: &State) -> Vec<Trigger> {
    use Trigger::*;
    let mut triggers = vec![
        PageUndo,
        DragEnd,
        EndSelection,
        ClickOutside,
        PageOpened,
        NewDay,
        Cursor,
        Replayed {
            edit: None,
            writes: false,
        },
        Replayed {
            edit: None,
            writes: true,
        },
        StepSelection { down: false },
        StepSelection { down: true },
        ExtendSelection { down: false },
        ExtendSelection { down: true },
    ];
    let ids: Vec<String> = ROWS
        .iter()
        .chain([&NEW_ID])
        .map(|id| id.to_string())
        .collect();
    for (i, item) in ids.iter().enumerate() {
        let item = item.clone();
        triggers.extend([
            Edit { item: item.clone() },
            EditEnded { item: item.clone() },
            Saved {
                item: item.clone(),
                save: SAVE,
            },
            Saved {
                item: item.clone(),
                save: OLD_SAVE,
            },
            SaveLeft { item: item.clone() },
            Replayed {
                edit: Some(item.clone()),
                writes: false,
            },
            Replayed {
                edit: Some(item.clone()),
                writes: true,
            },
            ItemsGone {
                ids: HashSet::from([item.clone()]),
            },
        ]);
        for other in &ids[i + 1..] {
            triggers.push(ItemsGone {
                ids: HashSet::from([item.clone(), other.clone()]),
            });
        }
        if !state.holds(NEW_ID) && item != NEW_ID {
            triggers.push(Renamed {
                old: item.clone(),
                new: NEW_ID.into(),
            });
        }
    }
    for item in ROWS.map(str::to_string) {
        triggers.extend([
            SeenRow { item: item.clone() },
            UrlItem { item: item.clone() },
            StartFromEditor { item: item.clone() },
            StartDrag { item: item.clone() },
            DragTo { item },
        ]);
    }
    triggers
}

/// The values of `Context.unsaved` on `state`: both in the Input mode, false out of it.
fn unsaved_values(state: &State) -> &'static [bool] {
    match state.mode {
        Mode::Input { .. } => &[false, true],
        _ => &[false],
    }
}

/// What the search found: the states, how it reached each, and the rules broken.
struct Search {
    states: Vec<State>,
    /// For each state but the first: the state before it, and the trigger taken.
    reached_by: Vec<Option<(usize, Taken)>>,
    steps: usize,
    broken: Vec<String>,
}

impl Search {
    /// The triggers from the first state to the state `at`, in order.
    fn way_to(&self, mut at: usize) -> Vec<String> {
        let mut way = Vec::new();
        while let Some((before, taken)) = &self.reached_by[at] {
            let unsaved = if taken.unsaved { " (unsaved)" } else { "" };
            way.push(format!("{:?}{unsaved}", taken.trigger));
            at = *before;
        }
        way.reverse();
        way
    }

    /// Writes that `rule` broke at the state `at`, with the way to it.
    fn break_at(&mut self, at: usize, rule: String) {
        let way = self.way_to(at).join(" -> ");
        let state = self.states[at].key();
        self.broken
            .push(format!("{rule}\n  at {state}\n  by [{way}]"));
    }
}

/// The rules of a step from the state `at` on `taken`, and of the state after it.
fn check_step(search: &mut Search, at: usize, taken: &Taken, step: &Step, after: &State) {
    let before = search.states[at].clone();
    let trigger = &taken.trigger;
    let unsaved = if taken.unsaved { " (unsaved)" } else { "" };
    let what = |rule: &str| format!("{rule}: {trigger:?}{unsaved} -> {}", after.key());
    let awaiting = !before.awaiting.is_empty();
    if rows_of(&before.mode, trigger, awaiting, step).len() != 1 {
        search.break_at(at, what("the step is not one row of the table"));
    }
    for rule in broken_action_rules(&before.mode, trigger, step, NEXT_ENTERED) {
        search.break_at(at, what(&rule));
    }
    let on_page = |id: &str| ROWS.contains(&id);
    for rule in broken_save_rules(&before.mode, trigger, step, taken.unsaved, &on_page) {
        search.break_at(at, what(&rule));
    }
    for invariant in broken_invariants_of(&after.mode, &after.awaiting_saves()) {
        search.break_at(at, what(&format!("{invariant:?}")));
    }
}

/// The function of the steps: `transition`, or a broken one in the tests of the checks.
type StepOf = fn(&Mode, &Trigger, &Context) -> Option<Step>;

/// The rule of the ways out of a wait for a save, on the state `at`, with the steps of
/// `transition`.
fn check_ways_out(search: &mut Search, at: usize, context: &Context, transition: StepOf) {
    let state = search.states[at].clone();
    for item in &state.awaiting {
        let ways = [
            Trigger::Saved {
                item: item.clone(),
                save: SAVE,
            },
            Trigger::ItemsGone {
                ids: HashSet::from([item.clone()]),
            },
            Trigger::PageOpened,
        ];
        for way in ways {
            let out = transition(&state.mode, &way, context).map(|step| state.after(&step));
            if !out.is_some_and(|out| !out.awaiting.contains(item)) {
                search.break_at(at, format!("{item} does not leave its wait on {way:?}"));
            }
        }
        let older = Trigger::Saved {
            item: item.clone(),
            save: OLD_SAVE,
        };
        let out = transition(&state.mode, &older, context).map(|step| state.after(&step));
        if !out.is_some_and(|out| out.awaiting.contains(item)) {
            search.break_at(at, format!("{item} leaves its wait on {older:?}"));
        }
    }
}

/// A search that has reached only `first`.
fn search_from(first: State) -> Search {
    Search {
        states: vec![first],
        reached_by: vec![None],
        steps: 0,
        broken: Vec::new(),
    }
}

/// Searches every state that the triggers reach from Read with no item awaiting its save.
fn search() -> Search {
    let page = page();
    let first = State {
        mode: Mode::Read,
        awaiting: BTreeSet::new(),
    };
    let mut search = search_from(first.clone());
    let mut seen = HashMap::from([(first.key(), 0)]);
    let mut queue = VecDeque::from([0]);
    while let Some(at) = queue.pop_front() {
        let state = search.states[at].clone();
        let context = |unsaved| Context {
            rows: page.visible_items(),
            items: page.items(),
            awaiting_save: !state.awaiting.is_empty(),
            unsaved,
            next_entered: NEXT_ENTERED,
        };
        check_ways_out(&mut search, at, &context(false), transition);
        for &unsaved in unsaved_values(&state) {
            for trigger in triggers_on(&state) {
                let Some(step) = transition(&state.mode, &trigger, &context(unsaved)) else {
                    continue;
                };
                search.steps += 1;
                let after = state.after(&step);
                let taken = Taken { trigger, unsaved };
                check_step(&mut search, at, &taken, &step, &after);
                if seen.contains_key(&after.key()) {
                    continue;
                }
                seen.insert(after.key(), search.states.len());
                queue.push_back(search.states.len());
                search.states.push(after);
                search.reached_by.push(Some((at, taken)));
            }
        }
    }
    search
}

// 読むモードで保存待ちのない状態から、本物のtransitionで届くすべての状態とすべての遷移で、表の行、ADR 120の決定2の4つの決まり、決定5の保存待ちの決まり、モードの不変条件（Inputの項目が保存待ちでないこと）、保存待ちの項目がその保存の答えと消えることとページを開くことで保存待ちを出て、古い保存の答えでは出ないこと、が成り立つ。破れたら、初めの状態からいちばん短いTriggerの並びを出す。
#[test]
fn every_state_that_the_triggers_reach_keeps_the_rules_of_the_modes() {
    let started = std::time::Instant::now();
    let search = search();
    println!(
        "explored {} states and {} steps in {:?}",
        search.states.len(),
        search.steps,
        started.elapsed()
    );
    assert!(search.broken.is_empty(), "{}", search.broken.join("\n"));
}

// 探索は、Inputの項目と別の項目の保存待ちが並ぶ状態、選択の状態、新しいidの項目の状態、保存待ちのある選択の状態に届く。届かなければ、探索が決まりを試していない。
#[test]
fn the_search_reaches_waits_selections_and_new_ids() {
    let search = search();
    let reached = |found: &dyn Fn(&State) -> bool| search.states.iter().any(found);
    assert!(reached(
        &|s| matches!(s.mode, Mode::Input { .. }) && !s.awaiting.is_empty()
    ));
    assert!(reached(
        &|s| matches!(&s.mode, Mode::Select(sel) if sel.is_dragging())
    ));
    assert!(reached(&|s| s.awaiting.len() >= 2));
    assert!(reached(&|s| s.holds(NEW_ID)));
    assert!(reached(
        &|s| matches!(s.mode, Mode::Select(_)) && !s.awaiting.is_empty()
    ));
}

// 決まりが破れた所は、初めの状態からそこまでのTriggerの並びとともに書かれる。
#[test]
fn a_broken_rule_is_written_with_the_way_to_it() {
    let mut search = search();
    let edit = Taken {
        trigger: Trigger::Edit { item: "a".into() },
        unsaved: false,
    };
    let input = State {
        mode: input("a"),
        awaiting: BTreeSet::new(),
    };
    search.states.push(input);
    search.reached_by.push(Some((0, edit)));
    let at = search.states.len() - 1;

    search.break_at(at, "a rule".into());

    let written = search.broken.last().unwrap();
    assert!(written.starts_with("a rule\n  at Input(a #1) | \n  by [Edit { item: \"a\" }]"));
}

// 表にない遷移、入口の動作のない入る遷移、保存待ちのInputの項目は、遷移の確かめで破れとして見つかる。
#[test]
fn a_step_out_of_the_table_into_an_awaited_input_item_is_found_broken() {
    let mut search = search_from(State {
        mode: Mode::Read,
        awaiting: BTreeSet::new(),
    });
    let taken = Taken {
        trigger: Trigger::Edit { item: "a".into() },
        unsaved: false,
    };
    let input_a = Mode::Input {
        item_id: "a".into(),
        entered: NEXT_ENTERED,
    };
    let step = Step {
        mode: input_a.clone(),
        saves: Saves::Park("a".into()),
        exit: Exit::None,
        entry: Entry::None,
    };
    let after = State {
        mode: input("a"),
        awaiting: BTreeSet::from(["a".to_string()]),
    };

    check_step(&mut search, 0, &taken, &step, &after);

    let found = |rule: &str| search.broken.iter().any(|b| b.starts_with(rule));
    assert!(found("the step is not one row of the table"));
    assert!(found("a step into the Input mode"));
    assert!(found("InputItemAwaitsSave"));
}

// 保存の答え、消えること、ページを開くことで保存待ちを出ない遷移は、出口の確かめで破れとして見つかる。
#[test]
fn a_wait_that_a_way_out_keeps_is_found_broken() {
    let page = page();
    let context = Context {
        rows: page.visible_items(),
        items: page.items(),
        awaiting_save: true,
        unsaved: false,
        next_entered: NEXT_ENTERED,
    };
    let mut search = search_from(State {
        mode: Mode::Read,
        awaiting: BTreeSet::from(["b".to_string()]),
    });
    let kept: StepOf = |mode, _, _| {
        Some(Step {
            mode: mode.clone(),
            saves: Saves::Keep,
            exit: Exit::None,
            entry: Entry::None,
        })
    };

    check_ways_out(&mut search, 0, &context, kept);

    assert_eq!(search.broken.len(), 3, "{}", search.broken.join("\n"));
    assert!(search.broken[0].starts_with("b does not leave its wait on Saved"));
}

// 保存の番号を見ずに、どの保存の答えでも保存待ちを出る遷移は、古い保存の答えで出る破れとして見つかる（ADR 120、決定6）。
#[test]
fn a_wait_that_an_older_answer_ends_is_found_broken() {
    let page = page();
    let context = Context {
        rows: page.visible_items(),
        items: page.items(),
        awaiting_save: true,
        unsaved: false,
        next_entered: NEXT_ENTERED,
    };
    let mut search = search_from(State {
        mode: Mode::Read,
        awaiting: BTreeSet::from(["b".to_string()]),
    });
    let any_answer: StepOf = |mode, _, _| {
        Some(Step {
            mode: mode.clone(),
            saves: Saves::ReleaseAll,
            exit: Exit::None,
            entry: Entry::None,
        })
    };

    check_ways_out(&mut search, 0, &context, any_answer);

    assert_eq!(search.broken.len(), 1, "{}", search.broken.join("\n"));
    assert!(search.broken[0].starts_with("b leaves its wait on Saved"));
}
