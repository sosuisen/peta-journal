use super::*;
use crate::outline::state::OutlineState;
use crate::testing::{item_with, plain_item};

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
        Replayed { edit: None },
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
            Saved { item: item.clone() },
            Replayed {
                edit: Some(item.clone()),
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
    if !leaves && step.exit != Exit::None {
        broken.push("a step that stays in or out of the Input mode has an exit action".into());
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

// 決定2の決まりを破る遷移は、破れとして見つかる。Inputを出て出口の動作がない、出ないのに出口の動作がある、Inputに入ってFocusがない、ReadでCursorがある。idの付け替えは、同じ項目のInputのままである。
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

// Inputの項目の保存の答え（T31）でReadに出るのは、今の振る舞いを守るために残した仮の行である（ADR 120、D5）。決定6では、保存の答えでモードは変わらない。この行は、4つ目のPRで、保存の番号とともになくす。
#[test]
fn a_saved_input_item_leaves_input_only_by_the_provisional_row_kept_for_now() {
    let state = page();
    let saved_a = Trigger::Saved { item: "a".into() };
    let step = transition(&input("a"), &saved_a, &context_of(&state, false, false));
    assert_eq!(
        step,
        Some(Step {
            mode: Mode::Read,
            saves: Saves::Release(vec!["a".into()]),
            exit: Exit::Save,
            entry: Entry::None,
        })
    );
    let provisional: Vec<&Transition> = (TRANSITIONS.iter())
        .filter(|row| row.number == "T31")
        .collect();
    assert_eq!(provisional.len(), 1);
    assert_eq!(
        (provisional[0].from, provisional[0].to),
        (ModeKind::Input, ModeKind::Read)
    );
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
