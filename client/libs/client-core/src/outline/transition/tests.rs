use super::*;
use crate::outline::state::OutlineState;
use crate::testing::{item_with, plain_item};
use std::collections::HashMap;

mod explore;
mod record;

/// The ids of the items of the page.
const IDS: [&str; 6] = ["a", "a1", "a2", "b", "c", "c1"];

/// An id that is on no row.
const GONE: &str = "z";

/// The number of the time the Input mode was entered, in the modes tried (ADR 120, 1): the
/// table has one value of it, as `transition` reads only whether it stays or changes.
pub(super) const ENTERED: u64 = 1;

/// `Context.next_entered` of the contexts tried: the number that a step into the Input mode
/// gives.
pub(super) const NEXT_ENTERED: u64 = ENTERED + 1;

/// The number of the save that an item awaits, in the states tried: `transition` reads only
/// whether the number of an answer is that one or an older one (ADR 120, 6).
pub(super) const SAVE: u64 = 1;

/// The number of an older save, whose answer comes after the item awaits a later one.
pub(super) const OLD_SAVE: u64 = 0;

/// The Input mode on the item, entered at the time `ENTERED`.
pub(super) fn input(item: &str) -> Mode {
    Mode::Input {
        item_id: item.to_string(),
        entered: ENTERED,
    }
}

/// The page of the record of the modes (`tests::mode_records`): `a` with its children `a1`
/// and `a2`, `b`, and `c` folded over its child `c1`.
fn page() -> OutlineState {
    let mut state = OutlineState::default();
    let _ = state.set_items(vec![
        plain_item("a", 1, ""),
        plain_item("a1", 2, ""),
        plain_item("a2", 2, ""),
        plain_item("b", 1, ""),
        item_with("c", 1, |i| i.collapsed = true),
        plain_item("c1", 2, ""),
    ]);
    state
}

/// The ids that a trigger names: those of the page, and one gone.
fn named_ids() -> Vec<String> {
    IDS.iter().chain([&GONE]).map(|id| id.to_string()).collect()
}

/// Every trigger made of the ids of the page: a set of ids gone has up to two of them, and a
/// renamed item takes the id `n`.
fn all_triggers() -> Vec<Trigger> {
    use Trigger::*;
    let ids = named_ids();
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
        ItemsGone {
            ids: HashSet::new(),
        },
    ];
    for (i, id) in ids.iter().enumerate() {
        let item = id.clone();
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
            SeenRow { item: item.clone() },
            UrlItem { item: item.clone() },
            StartFromEditor { item: item.clone() },
            StartDrag { item: item.clone() },
            DragTo { item: item.clone() },
            Renamed {
                old: item.clone(),
                new: "n".into(),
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
    }
    triggers
}

/// Read, Input on each item of the page, and every Select that triggers reach from them.
fn reachable_modes(state: &OutlineState) -> Vec<Mode> {
    let mut modes = vec![Mode::Read];
    modes.extend(IDS.iter().map(|id| input(id)));
    let triggers = all_triggers();
    let mut next = 0;
    while next < modes.len() {
        let mode = modes[next].clone();
        next += 1;
        for context in contexts(state) {
            for trigger in &triggers {
                let Some(step) = transition(&mode, trigger, &context) else {
                    continue;
                };
                if matches!(step.mode, Mode::Select(_)) && !modes.contains(&step.mode) {
                    modes.push(step.mode);
                }
            }
        }
    }
    modes
}

fn context_of(state: &OutlineState, awaiting_save: bool, unsaved: bool) -> Context<'_> {
    Context {
        rows: state.visible_items(),
        items: state.items(),
        awaiting_save,
        unsaved,
        next_entered: NEXT_ENTERED,
    }
}

/// The contexts of the page: with and without an item awaiting its save, and with and without
/// text to save in the item of the Input mode.
fn contexts(state: &OutlineState) -> Vec<Context<'_>> {
    let both = [false, true];
    (both.iter())
        .flat_map(|awaiting| both.map(|unsaved| context_of(state, *awaiting, unsaved)))
        .collect()
}

fn mode_kind(mode: &Mode) -> ModeKind {
    match mode {
        Mode::Read => ModeKind::Read,
        Mode::Select(_) => ModeKind::Select,
        Mode::Input { .. } => ModeKind::Input,
    }
}

fn trigger_name(trigger: &Trigger) -> &'static str {
    match trigger {
        Trigger::Edit { .. } => "Edit",
        Trigger::EditEnded { .. } => "EditEnded",
        Trigger::Saved { .. } => "Saved",
        Trigger::SaveLeft { .. } => "SaveLeft",
        Trigger::Replayed { .. } => "Replayed",
        Trigger::PageUndo => "PageUndo",
        Trigger::SeenRow { .. } => "SeenRow",
        Trigger::UrlItem { .. } => "UrlItem",
        Trigger::StartFromEditor { .. } => "StartFromEditor",
        Trigger::StartDrag { .. } => "StartDrag",
        Trigger::DragTo { .. } => "DragTo",
        Trigger::DragEnd => "DragEnd",
        Trigger::StepSelection { .. } => "StepSelection",
        Trigger::ExtendSelection { .. } => "ExtendSelection",
        Trigger::EndSelection => "EndSelection",
        Trigger::ClickOutside => "ClickOutside",
        Trigger::PageOpened => "PageOpened",
        Trigger::NewDay => "NewDay",
        Trigger::Cursor => "Cursor",
        Trigger::ItemsGone { .. } => "ItemsGone",
        Trigger::Renamed { .. } => "Renamed",
    }
}

fn saves_name(saves: &Saves) -> &'static str {
    match saves {
        Saves::Keep => "Keep",
        Saves::Park(_) => "Park",
        Saves::Release(_) => "Release",
        Saves::ParkAndRelease { .. } => "ParkAndRelease",
        Saves::ReleaseAll => "ReleaseAll",
        Saves::ReleaseAllAndPark(_) => "ReleaseAllAndPark",
        Saves::Settle { .. } => "Settle",
        Saves::Rename { .. } => "Rename",
    }
}

/// The rows of the table that the step of `trigger` from `mode` is.
fn rows_of(mode: &Mode, trigger: &Trigger, awaiting_save: bool, step: &Step) -> Vec<Transition> {
    let guard_holds = |guard: Guard| guard == Guard::Always || !awaiting_save;
    (TRANSITIONS.iter().copied())
        .filter(|row| row.from == mode_kind(mode) && row.trigger == trigger_name(trigger))
        .filter(|row| row.to == mode_kind(&step.mode) && row.saves == saves_name(&step.saves))
        .filter(|row| row.exit == step.exit && row.entry == step.entry)
        .filter(|row| guard_holds(row.guard))
        .collect()
}

// どのモードとTriggerと保存待ちのあるなしの組でも、transitionが取る遷移は、番号の表のちょうど1行に当たる。表のどの行にも、当たる組がある。
#[test]
fn every_step_is_one_row_of_the_table_and_every_row_is_taken() {
    let state = page();
    let mut missing = Vec::new();
    let mut taken = HashSet::new();
    for mode in reachable_modes(&state) {
        for context in contexts(&state) {
            let awaiting_save = context.awaiting_save;
            for trigger in all_triggers() {
                let Some(step) = transition(&mode, &trigger, &context) else {
                    continue;
                };
                match rows_of(&mode, &trigger, awaiting_save, &step)[..] {
                    [row] => {
                        taken.insert(row);
                    }
                    _ => missing.push(format!("{mode:?} {context:?} {trigger:?}: {step:?}")),
                }
            }
        }
    }
    assert!(missing.is_empty(), "{}", missing.join("\n"));
    let untaken: Vec<&Transition> = TRANSITIONS.iter().filter(|r| !taken.contains(r)).collect();
    assert!(untaken.is_empty(), "{untaken:?}");
}

// 保存待ちがあると止まる遷移は、表のガードがNoSaveAwaitedの行であり、保存待ちがあってもなくても起きる遷移は、Alwaysの行である。保存待ちがないと止まる遷移はない。
#[test]
fn the_guard_of_a_row_is_whether_a_save_awaited_holds_the_step_back() {
    let state = page();
    let mut wrong = Vec::new();
    let pairs = [false, true].map(|unsaved| {
        let free = context_of(&state, false, unsaved);
        (free, context_of(&state, true, unsaved))
    });
    let tries = reachable_modes(&state)
        .into_iter()
        .flat_map(|mode| pairs.map(|pair| (mode.clone(), pair)));
    for (mode, (free, held)) in tries {
        for trigger in all_triggers() {
            let with_none = transition(&mode, &trigger, &free);
            let with_some = transition(&mode, &trigger, &held);
            let expected = match (&with_none, &with_some) {
                (None, None) => continue,
                (None, Some(_)) => {
                    wrong.push(format!("{mode:?} {trigger:?}: only with a save awaited"));
                    continue;
                }
                (Some(step), None) => (step, Guard::NoSaveAwaited),
                (Some(step), Some(_)) => (step, Guard::Always),
            };
            let (step, guard) = expected;
            let rows = rows_of(&mode, &trigger, false, step);
            let guards: Vec<Guard> = rows.iter().map(|row| row.guard).collect();
            if guards != [guard] {
                wrong.push(format!("{mode:?} {trigger:?}: {guard:?} {guards:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The number of the time the Input mode was entered, in the Input mode.
fn entered_of(mode: &Mode) -> Option<u64> {
    match mode {
        Mode::Input { entered, .. } => Some(*entered),
        _ => None,
    }
}

/// True when the step from `before` to `after` leaves the Input mode `before`: the mode after
/// is no Input, or the Input entered another time (ADR 120, 1).
pub(super) fn leaves_input(before: &Mode, after: &Mode) -> bool {
    entered_of(before).is_some_and(|left| entered_of(after) != Some(left))
}

/// True when the step from `before` to `after` enters the Input mode: it ends in the Input
/// mode, and starts out of it or leaves it.
pub(super) fn enters_input(before: &Mode, after: &Mode) -> bool {
    let from_input = matches!(before, Mode::Input { .. });
    entered_of(after).is_some() && (!from_input || leaves_input(before, after))
}

/// What is wrong with the number of the time the Input mode was entered, in the step from
/// `before` on `trigger` to `after` (ADR 120, 1): a step into the Input mode takes
/// `next_entered`, and the item of the Input mode changes only with it, or by a new id that
/// the server gave the item (`Renamed`).
fn broken_entered_rules(
    before: &Mode,
    trigger: &Trigger,
    after: &Mode,
    next_entered: u64,
) -> Vec<String> {
    let mut broken = Vec::new();
    if enters_input(before, after) && entered_of(after) != Some(next_entered) {
        broken.push("a step into the Input mode does not take the next number".to_string());
    }
    let (Mode::Input { item_id: left, .. }, Mode::Input { item_id, .. }) = (before, after) else {
        return broken;
    };
    let renamed = matches!(trigger, Trigger::Renamed { old, new } if old == left && new == item_id);
    if !leaves_input(before, after) && item_id != left && !renamed {
        broken.push("the item of the Input mode changes, but not the number entered".into());
    }
    broken
}

/// What is wrong with the exit action and the entry action of the step from `before` on
/// `trigger`, by the four rules of ADR 120, 2, and with the number of the time the Input mode
/// was entered, when `next_entered` is the number that a step into it takes. Empty for a step
/// that keeps them.
pub(super) fn broken_action_rules(
    before: &Mode,
    trigger: &Trigger,
    step: &Step,
    next_entered: u64,
) -> Vec<String> {
    let after = &step.mode;
    let mut broken = broken_entered_rules(before, trigger, after, next_entered);
    let leaves = leaves_input(before, after);
    if leaves && step.exit == Exit::None {
        broken.push("a step out of the Input mode has no exit action".to_string());
    }
    let discards_in_place = step.exit == Exit::Discard && replay_writes_the_item(before, trigger);
    if !leaves && step.exit != Exit::None && !discards_in_place {
        broken.push("a step that stays in or out of the Input mode has an exit action".into());
    }
    let drops_the_typing = discard_is_due(before, trigger);
    if step.exit == Exit::Discard && !drops_the_typing {
        broken.push("a step that neither replays over nor loses the item discards it".into());
    }
    if drops_the_typing && step.exit != Exit::Discard && writes_over(trigger) {
        broken.push("a replay that writes the item of the Input mode does not discard it".into());
    }
    let enters = enters_input(before, after);
    if enters && step.entry != Entry::Focus {
        broken.push("a step into the Input mode does not ask for the focus".into());
    }
    if !enters && step.entry == Entry::Focus {
        broken.push("a step that does not enter the Input mode asks for the focus".into());
    }
    if !matches!(after, Mode::Input { .. }) && step.entry != Entry::None {
        broken.push("a step out of the Input mode has an entry action".into());
    }
    broken
}

/// True when the step from `before` on `trigger` may drop the typed text of the item of the
/// Input mode, unsaved (ADR 120, 5 and 9): a replay writes it, or it goes from the outline.
fn discard_is_due(before: &Mode, trigger: &Trigger) -> bool {
    let Mode::Input { item_id, .. } = before else {
        return false;
    };
    match trigger {
        Trigger::Replayed { writes, .. } => *writes,
        Trigger::ItemsGone { ids } => ids.contains(item_id),
        _ => false,
    }
}

/// True for a replay that writes the item of the Input mode.
fn writes_over(trigger: &Trigger) -> bool {
    matches!(trigger, Trigger::Replayed { writes: true, .. })
}

/// True when the trigger is an undo or a redo that writes the item of the Input mode `before`
/// and puts the cursor back into it: the one step that drops the typed text without leaving
/// the Input mode (ADR 120, 2 and 9).
fn replay_writes_the_item(before: &Mode, trigger: &Trigger) -> bool {
    let Mode::Input { item_id, .. } = before else {
        return false;
    };
    matches!(trigger, Trigger::Replayed { edit: Some(item), writes: true } if item == item_id)
}

/// The items awaiting their save after `saves`, from none, with the number `SAVE`.
pub(super) fn parked_by(saves: &Saves) -> HashMap<String, u64> {
    let mut awaiting = HashMap::new();
    saves.clone().apply_to(&mut awaiting, SAVE);
    awaiting
}

/// What is wrong with what the step from `before` on `trigger` does to the items awaiting their
/// save, by ADR 120, 5: an exit action `Save` makes the item left await its save when it has
/// text to save (`unsaved`), but not when another page opens; `Discard` does not; and the save
/// of an item that is not the item of the Input mode (`SaveLeft`) makes it await its save while
/// it is on the page (`on_page`).
pub(super) fn broken_save_rules(
    before: &Mode,
    trigger: &Trigger,
    step: &Step,
    unsaved: bool,
    on_page: &dyn Fn(&str) -> bool,
) -> Vec<String> {
    let parked = parked_by(&step.saves);
    let mut broken = Vec::new();
    if let Mode::Input { item_id: left, .. } = before {
        let expected = match step.exit {
            Exit::Save => unsaved && *trigger != Trigger::PageOpened,
            Exit::Discard | Exit::None => false,
        };
        if parked.contains_key(left) != expected {
            broken.push(format!("the item left awaits its save: {}", !expected));
        }
    }
    if let Trigger::SaveLeft { item } = trigger {
        if parked.contains_key(item) != on_page(item) {
            broken.push("an item saved apart awaits its save only on the page".into());
        }
    }
    broken
}

// どのモードとTriggerと保存待ちのあるなしと保存の要る本文のあるなしの組でも、出口の動作がSaveの遷移は、保存の要る本文があるときだけ（ページを開くときを除く）出た項目を保存待ちに入れ、Discardの遷移は入れない。Inputでない項目の保存（SaveLeft）は、その項目がページにあるときだけ、保存待ちに入れる（ADR 120、決定5）。
#[test]
fn every_exit_with_a_save_parks_the_item_left_only_with_text_to_save() {
    let state = page();
    let on_page = |id: &str| IDS.contains(&id);
    let mut broken = Vec::new();
    for mode in reachable_modes(&state) {
        for context in contexts(&state) {
            for trigger in all_triggers() {
                let Some(step) = transition(&mode, &trigger, &context) else {
                    continue;
                };
                for rule in broken_save_rules(&mode, &trigger, &step, context.unsaved, &on_page) {
                    broken.push(format!(
                        "{mode:?} {context:?} {trigger:?}: {rule}: {step:?}"
                    ));
                }
            }
        }
    }
    assert!(broken.is_empty(), "{}", broken.join("\n"));
}

// 保存待ちの決まりを破る遷移は、破れとして見つかる。保存の要る本文があるのに出た項目を入れないSave、本文がないのに入れるSave、ページを開くのに入れるSave、入れるDiscard、ページの項目を入れないSaveLeftである。
#[test]
fn a_step_that_breaks_a_rule_of_the_saves_awaited_is_found() {
    let step = |saves: Saves, exit: Exit| Step {
        mode: Mode::Read,
        saves,
        exit,
        entry: Entry::None,
    };
    let on_page = |_: &str| true;
    let broken = |trigger: &Trigger, step: &Step, unsaved: bool| {
        broken_save_rules(&input("a"), trigger, step, unsaved, &on_page).len()
    };
    let ended = Trigger::EditEnded { item: "a".into() };
    let park_a = Saves::Park("a".into());
    let keep = Saves::Keep;
    assert_eq!(broken(&ended, &step(park_a.clone(), Exit::Save), true), 0);
    assert_eq!(broken(&ended, &step(keep.clone(), Exit::Save), true), 1);
    assert_eq!(broken(&ended, &step(park_a.clone(), Exit::Save), false), 1);
    let opened = Trigger::PageOpened;
    assert_eq!(broken(&opened, &step(park_a.clone(), Exit::Save), true), 1);
    assert_eq!(broken(&ended, &step(park_a, Exit::Discard), true), 1);
    let left = Trigger::SaveLeft { item: "b".into() };
    let none = broken_save_rules(&Mode::Read, &left, &step(keep, Exit::None), false, &on_page);
    assert_eq!(none.len(), 1);
}

// どのモードとTriggerと保存待ちのあるなしの組でも、transitionの遷移は、ADR 120の決定2の4つの決まりを守る。Inputを出る遷移は、出口の動作（SaveかDiscard）を返し、出ない遷移は返さない。Inputに入る遷移はFocusを返し、入らない遷移は、後がInputならNoneかCursorを、ReadかSelectならNoneを返す。
#[test]
fn every_step_out_of_the_input_mode_exits_and_every_step_into_it_asks_for_the_focus() {
    let state = page();
    let mut broken = Vec::new();
    for mode in reachable_modes(&state) {
        for context in contexts(&state) {
            for trigger in all_triggers() {
                let Some(step) = transition(&mode, &trigger, &context) else {
                    continue;
                };
                for rule in broken_action_rules(&mode, &trigger, &step, NEXT_ENTERED) {
                    broken.push(format!("{mode:?} {trigger:?}: {rule}: {step:?}"));
                }
            }
        }
    }
    assert!(broken.is_empty(), "{}", broken.join("\n"));
}

// 決定2の決まりを破る遷移は、破れとして見つかる。Inputを出て出口の動作がない、出ないのに出口の動作がある、Inputに入ってFocusがない、ReadでCursorがある。idの付け替えは、同じ項目のInputのままである。Inputの項目を書き換えてカーソルをその項目に戻す取り消しだけは、Inputを出ずにDiscardを返してよい（決定9）。Discardは、Inputの項目を書き換える取り消しと、Inputの項目が消えるときだけで、Inputの項目を書き換える取り消しは、出ても出なくてもDiscardである（決定5と9）。
#[test]
fn a_step_that_breaks_a_rule_of_the_actions_is_found() {
    let entered = |id: &str| Mode::Input {
        item_id: id.to_string(),
        entered: NEXT_ENTERED,
    };
    let edit_b = Trigger::Edit { item: "b".into() };
    let step = |mode: Mode, exit: Exit, entry: Entry| Step {
        mode,
        saves: Saves::Keep,
        exit,
        entry,
    };
    let broken = |before: &Mode, trigger: &Trigger, step: &Step| {
        broken_action_rules(before, trigger, step, NEXT_ENTERED).len()
    };
    let kept = step(entered("b"), Exit::Save, Entry::Focus);
    assert_eq!(broken(&input("a"), &edit_b, &kept), 0);
    let no_exit = step(entered("b"), Exit::None, Entry::Focus);
    assert_eq!(broken(&input("a"), &edit_b, &no_exit), 1);
    let exit_kept = step(input("a"), Exit::Save, Entry::None);
    let edit_a = Trigger::Edit { item: "a".into() };
    assert_eq!(broken(&input("a"), &edit_a, &exit_kept), 1);
    let no_focus = step(entered("b"), Exit::None, Entry::Cursor);
    assert_eq!(broken(&Mode::Read, &edit_b, &no_focus), 1);
    let cursor_in_read = step(Mode::Read, Exit::None, Entry::Cursor);
    assert_eq!(broken(&Mode::Read, &Trigger::PageUndo, &cursor_in_read), 1);
    let renamed = Trigger::Renamed {
        old: "a".into(),
        new: "b".into(),
    };
    let same_item = step(input("b"), Exit::None, Entry::None);
    assert_eq!(broken(&input("a"), &renamed, &same_item), 0);
    let replayed = |writes| Trigger::Replayed {
        edit: Some("a".into()),
        writes,
    };
    let discarded = step(input("a"), Exit::Discard, Entry::Cursor);
    assert_eq!(broken(&input("a"), &replayed(true), &discarded), 0);
    assert_eq!(broken(&input("a"), &replayed(false), &discarded), 2);
    let kept_typing = step(input("a"), Exit::None, Entry::Cursor);
    assert_eq!(broken(&input("a"), &replayed(true), &kept_typing), 1);
    let written_away = Trigger::Replayed {
        edit: None,
        writes: true,
    };
    let saved_away = step(Mode::Read, Exit::Save, Entry::None);
    assert_eq!(broken(&input("a"), &written_away, &saved_away), 1);
    let discarded_away = step(Mode::Read, Exit::Discard, Entry::None);
    assert_eq!(broken(&input("a"), &written_away, &discarded_away), 0);
    let ended = Trigger::EditEnded { item: "a".into() };
    assert_eq!(broken(&input("a"), &ended, &discarded_away), 1);
    let gone = Trigger::ItemsGone {
        ids: HashSet::from(["a".to_string()]),
    };
    assert_eq!(broken(&input("a"), &gone, &discarded_away), 0);
}

// Inputに入る遷移が、Contextの次の番号を取らないこと、Inputの項目が、番号を変えずに（idの付け替えのほかで）変わることは、破れとして見つかる（ADR 120、決定1）。
#[test]
fn a_step_that_breaks_a_rule_of_the_number_entered_is_found() {
    let edit_b = Trigger::Edit { item: "b".into() };
    let step = |mode: Mode, exit: Exit, entry: Entry| Step {
        mode,
        saves: Saves::Keep,
        exit,
        entry,
    };
    let old_number = |id: &str| Mode::Input {
        item_id: id.to_string(),
        entered: ENTERED + 5,
    };
    let into_input = step(old_number("b"), Exit::None, Entry::Focus);
    assert_eq!(
        broken_action_rules(&Mode::Read, &edit_b, &into_input, NEXT_ENTERED).len(),
        1
    );
    let item_changed = step(input("b"), Exit::None, Entry::None);
    assert_eq!(
        broken_action_rules(&input("a"), &edit_b, &item_changed, NEXT_ENTERED).len(),
        1
    );
}

// Inputに入る遷移は、Contextの次の番号でInputになり、同じ項目のEdit、Replayed、Cursor、idの付け替えは、入った回の番号を保つ（ADR 120、決定1）。
#[test]
fn a_step_into_the_input_mode_takes_the_next_number_and_a_step_within_it_keeps_it() {
    let state = page();
    let context = context_of(&state, false, false);
    let entered = |mode: &Mode, trigger: Trigger| {
        let step = transition(mode, &trigger, &context).unwrap();
        entered_of(&step.mode)
    };
    let edit = |id: &str| Trigger::Edit { item: id.into() };
    assert_eq!(entered(&Mode::Read, edit("a")), Some(NEXT_ENTERED));
    assert_eq!(entered(&input("a"), edit("b")), Some(NEXT_ENTERED));
    assert_eq!(entered(&input("a"), edit("a")), Some(ENTERED));
    let replayed = Trigger::Replayed {
        edit: Some("a".into()),
        writes: true,
    };
    assert_eq!(entered(&input("a"), replayed), Some(ENTERED));
    assert_eq!(entered(&input("a"), Trigger::Cursor), Some(ENTERED));
    let renamed = Trigger::Renamed {
        old: "a".into(),
        new: "n".into(),
    };
    assert_eq!(entered(&input("a"), renamed), Some(ENTERED));
}

// カーソルだけを動かすTrigger（決定4）は、Inputでは、モードも保存待ちも変えずにCursorを返し、ReadとSelectでは起きない。
#[test]
fn the_cursor_moves_only_in_the_input_mode() {
    let state = page();
    let context = context_of(&state, true, true);
    let step = transition(&input("a"), &Trigger::Cursor, &context);
    assert_eq!(
        step,
        Some(Step {
            mode: input("a"),
            saves: Saves::Keep,
            exit: Exit::None,
            entry: Entry::Cursor,
        })
    );
    assert_eq!(transition(&Mode::Read, &Trigger::Cursor, &context), None);
}

// 保存の答えは、どのモードでも、モードを変えない。保存待ちの項目は、その保存の番号の答えでだけ、保存待ちを出る。古い保存の答えでは、出ない（ADR 120、決定6）。
#[test]
fn the_answer_to_a_save_changes_no_mode_and_settles_only_its_own_save() {
    let state = page();
    let context = context_of(&state, true, false);
    let saved = |save| Trigger::Saved {
        item: "a".into(),
        save,
    };
    let step = transition(&input("a"), &saved(SAVE), &context).unwrap();
    assert_eq!(step.mode, input("a"));
    assert_eq!((step.exit, step.entry), (Exit::None, Entry::None));
    let step = transition(&Mode::Read, &saved(SAVE), &context).unwrap();
    assert_eq!(step.mode, Mode::Read);
    let awaiting = |answer: u64| {
        let mut awaiting = HashMap::from([("a".to_string(), SAVE)]);
        let step = transition(&Mode::Read, &saved(answer), &context).unwrap();
        step.saves.apply_to(&mut awaiting, SAVE + 1);
        awaiting
    };
    assert!(awaiting(SAVE).is_empty());
    assert_eq!(awaiting(OLD_SAVE), HashMap::from([("a".to_string(), SAVE)]));
}

// 保存待ちに入る項目は、そのときの新しい番号を持つ。保存待ちの項目がもう一度入ると、番号は新しいものに替わる。idの付け替えは、番号を保つ（ADR 120、決定6）。
#[test]
fn an_item_parked_takes_the_new_number_and_a_rename_keeps_it() {
    let mut awaiting = HashMap::from([("a".to_string(), 3)]);
    Saves::Park("a".into()).apply_to(&mut awaiting, 7);
    assert_eq!(awaiting, HashMap::from([("a".to_string(), 7)]));
    let renamed = Saves::Rename {
        old: "a".into(),
        new: "n".into(),
    };
    renamed.apply_to(&mut awaiting, 8);
    assert_eq!(awaiting, HashMap::from([("n".to_string(), 7)]));
    Saves::ReleaseAllAndPark("b".into()).apply_to(&mut awaiting, 9);
    assert_eq!(awaiting, HashMap::from([("b".to_string(), 9)]));
}

// Inputの項目から別の項目の編集へ移ると、出た項目は保存に出て、保存の要る本文があるときだけ保存待ちに入る（ADR 120、決定5）。
#[test]
fn an_edit_of_another_item_parks_the_item_left_only_with_text_to_save() {
    let state = page();
    let edit_b = Trigger::Edit { item: "b".into() };
    let step = |unsaved| transition(&input("a"), &edit_b, &context_of(&state, false, unsaved));
    let clean = step(false).unwrap();
    assert_eq!(clean.saves, Saves::Release(vec!["b".into()]));
    assert_eq!((clean.exit, clean.entry), (Exit::Save, Entry::Focus));
    let typed = step(true).unwrap();
    let parked = Saves::ParkAndRelease {
        park: "a".into(),
        release: "b".into(),
    };
    assert_eq!(typed.saves, parked);
}

// Inputの項目でない項目の編集の終わりでは、何も起きない。保存待ちの項目も、保存待ちを出ない（ADR 120、決定6）。
#[test]
fn the_end_of_the_edit_of_another_item_does_nothing() {
    let state = page();
    let context = context_of(&state, true, false);
    let ended = Trigger::EditEnded { item: "b".into() };
    assert_eq!(transition(&input("a"), &ended, &context), None);
    assert_eq!(transition(&Mode::Read, &ended, &context), None);
}

// Inputから選択を始めると、出た項目は保存に出て、保存の要る本文があるときだけ保存待ちに入り、ほかの保存待ちは残る（ADR 120、決定10）。
#[test]
fn a_selection_from_the_input_mode_parks_the_item_left_with_text_to_save() {
    let state = page();
    for start in [
        Trigger::StartFromEditor { item: "a".into() },
        Trigger::StartDrag { item: "a".into() },
    ] {
        let step = |unsaved| transition(&input("a"), &start, &context_of(&state, true, unsaved));
        let typed = step(true).unwrap();
        assert!(matches!(typed.mode, Mode::Select(_)));
        assert_eq!(typed.saves, Saves::Park("a".into()));
        assert_eq!(typed.exit, Exit::Save);
        assert_eq!(step(false).unwrap().saves, Saves::Keep);
    }
}

// Inputの項目を書き換える取り消しは、打った本文を保存せずに手放す（Discard）。カーソルがその項目に戻るときも、Inputのまま手放す。書き換えない取り消しは、ほかの項目へ出るなら保存に出し、出ないなら何もしない（ADR 120、決定9）。
#[test]
fn a_replay_that_writes_the_item_discards_its_text_and_one_that_does_not_saves_it_when_it_leaves() {
    let state = page();
    let context = context_of(&state, false, true);
    let replayed = |item: &str, writes| Trigger::Replayed {
        edit: Some(item.into()),
        writes,
    };
    let step = |trigger: Trigger| transition(&input("a"), &trigger, &context).unwrap();
    let back_written = step(replayed("a", true));
    assert_eq!(
        (back_written.mode, back_written.exit, back_written.entry),
        (input("a"), Exit::Discard, Entry::Cursor)
    );
    assert_eq!(step(replayed("a", false)).exit, Exit::None);
    let out_written = step(replayed("b", true));
    assert_eq!(
        (out_written.exit, out_written.saves),
        (Exit::Discard, Saves::ReleaseAll)
    );
    let out = step(replayed("b", false));
    assert_eq!(
        (out.exit, out.saves),
        (Exit::Save, Saves::ReleaseAllAndPark("a".into()))
    );
}

// Inputでない項目の保存（SaveLeft）は、モードを変えず、ページの項目なら保存待ちに入れ、ほかのページの項目なら入れない。Inputの項目には起きない（ADR 120、決定5）。
#[test]
fn a_save_of_another_item_parks_it_on_the_page_only() {
    let state = page();
    let context = context_of(&state, false, false);
    let left = |item: &str| Trigger::SaveLeft { item: item.into() };
    let step = transition(&input("a"), &left("b"), &context).unwrap();
    assert_eq!(
        (step.mode, step.saves),
        (input("a"), Saves::Park("b".into()))
    );
    let elsewhere = transition(&Mode::Read, &left(GONE), &context).unwrap();
    assert_eq!(elsewhere.saves, Saves::Keep);
    assert_eq!(transition(&input("a"), &left("a"), &context), None);
}

// 試すモードには、Read、各項目のInputのほか、ドラッグ中のものとそうでないもの、範囲を広げたもののSelectが入る。
#[test]
fn the_modes_tried_take_in_drags_and_extended_selections() {
    let state = page();
    let modes = reachable_modes(&state);
    let selections: Vec<&Selection> = modes
        .iter()
        .filter_map(|mode| match mode {
            Mode::Select(selection) => Some(selection),
            _ => None,
        })
        .collect();
    assert!(selections.iter().any(|s| s.is_dragging()));
    assert!(selections.iter().any(|s| !s.is_dragging()));
    assert!(selections.iter().any(|s| s.selected().len() > 3));
}

/// The state diagram of `docs/edit-modes-web.md`.
fn diagram() -> String {
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../docs/edit-modes-web.md"
    );
    let text = std::fs::read_to_string(file).unwrap();
    let start = text.find("```mermaid").unwrap();
    let end = start + text[start..].find("\n```\n").unwrap();
    text[start..end].to_string()
}

/// The lines of the labels that have no number, as they change none of the mode, the
/// selection and the items awaiting their save.
const LINES_WITHOUT_A_NUMBER: [&str; 1] = ["項目の上下移動、インデント"];

/// How a label writes the guard of a line.
const GUARD_WRITTEN: &str = "[保存待ちがない]";

/// An arrow of the diagram: the modes before and after, and the lines of its label.
struct Arrow {
    from: ModeKind,
    to: ModeKind,
    lines: Vec<String>,
}

fn kind_named(name: &str) -> ModeKind {
    match name {
        "Read" => ModeKind::Read,
        "Select" => ModeKind::Select,
        "Input" => ModeKind::Input,
        _ => panic!("no mode {name}"),
    }
}

/// The numbers in a line of a label: `T` and two digits, joined by `+` when the transitions
/// come one after the other. Each entry is one way that the line goes.
fn numbers_in(line: &str) -> Vec<Vec<String>> {
    let is_number =
        |n: &str| n.len() == 3 && n.starts_with('T') && n[1..].chars().all(|c| c.is_ascii_digit());
    line.split_whitespace()
        .map(|word| word.trim_end_matches(','))
        .filter(|word| word.split('+').all(is_number))
        .map(|word| word.split('+').map(str::to_string).collect())
        .collect()
}

/// The arrows between two modes, with a label.
fn arrows(diagram: &str) -> Vec<Arrow> {
    diagram
        .lines()
        .filter_map(|line| {
            let (modes, label) = line.trim().split_once(": ")?;
            let (from, to) = modes.split_once(" --> ")?;
            Some(Arrow {
                from: kind_named(from),
                to: kind_named(to),
                lines: label.split("<br/>").map(str::to_string).collect(),
            })
        })
        .collect()
}

/// True when the transitions `numbers`, one after the other, can take `from` to `to`.
fn leads(numbers: &[String], from: ModeKind, to: ModeKind) -> bool {
    let Some((first, rest)) = numbers.split_first() else {
        return from == to;
    };
    (TRANSITIONS.iter())
        .filter(|row| row.number == first && row.from == from)
        .any(|row| leads(rest, row.to, to))
}

/// The guard of the transition `number` from `from`, if the table has it.
fn guard_of(number: &str, from: ModeKind) -> Option<Guard> {
    (TRANSITIONS.iter())
        .find(|row| row.number == number && row.from == from)
        .map(|row| row.guard)
}

/// What is wrong with a line of the label of an arrow: a way that does not lead from the mode
/// before to the mode after, a guard written that the table does not have or the other way
/// round, or no number.
fn faults_of(arrow: &Arrow, line: &str) -> Vec<String> {
    let ways = numbers_in(line);
    if ways.is_empty() && !LINES_WITHOUT_A_NUMBER.contains(&line) {
        return vec![format!("{line}: no number")];
    }
    let written = line.contains(GUARD_WRITTEN);
    let mut faults = Vec::new();
    for numbers in &ways {
        if !leads(numbers, arrow.from, arrow.to) {
            faults.push(format!("{line}: {numbers:?} does not lead there"));
        }
        let guarded = guard_of(&numbers[0], arrow.from) == Some(Guard::NoSaveAwaited);
        if guarded != written {
            faults.push(format!(
                "{line}: the guard of {} is not as written",
                numbers[0]
            ));
        }
    }
    faults
}

// 状態図の矢印のラベルの行には、どれも番号があり（名前を挙げた、モードを変えない行を除く）、番号は表にあって、矢印の前のモードから後のモードへ行く遷移である。+でつないだ番号は、続けて通ると前から後へ行く。行に書いたガード条件は、1つ目の番号の表のガードと同じである。
#[test]
fn the_numbers_of_the_state_diagram_lead_from_the_mode_before_to_the_mode_after() {
    let arrows = arrows(&diagram());
    let faults: Vec<String> = (arrows.iter())
        .flat_map(|arrow| arrow.lines.iter().flat_map(|line| faults_of(arrow, line)))
        .collect();
    assert!(faults.is_empty(), "{}", faults.join("\n"));
    assert!(!arrows.is_empty());
}

// ラベルの行からは、番号と、+でつないだ番号だけが読まれ、ほかの語は読まれない。
#[test]
fn the_numbers_are_read_from_a_line_of_a_label() {
    let read = numbers_in("Ctrl+Z [保存待ちがない] T11+T08, T05 / T07 T1 TAB");
    assert_eq!(read, [vec!["T11", "T08"], vec!["T05"], vec!["T07"]]);
}

// 番号のない行、書いたガード条件が表と違う行、矢印の前後へ行かない番号は、誤りとして見つかる。
#[test]
fn a_line_without_a_number_or_with_a_wrong_guard_or_mode_is_found() {
    let arrow = Arrow {
        from: ModeKind::Read,
        to: ModeKind::Select,
        lines: Vec::new(),
    };
    assert_eq!(
        faults_of(&arrow, "↓ / ↑ [保存待ちがない] T12"),
        Vec::<String>::new()
    );
    assert_eq!(faults_of(&arrow, "↓ / ↑").len(), 1);
    assert_eq!(faults_of(&arrow, "↓ / ↑ T12").len(), 1);
    assert_eq!(faults_of(&arrow, "Esc [保存待ちがない] T16").len(), 1);
    assert_eq!(faults_of(&arrow, "本文を押す T01").len(), 1);
}
