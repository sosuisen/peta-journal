use super::*;
use crate::outline::state::OutlineState;
use crate::testing::{item_with, plain_item};

mod record;

/// The ids of the items of the page.
const IDS: [&str; 6] = ["a", "a1", "a2", "b", "c", "c1"];

/// An id that is on no row.
const GONE: &str = "z";

/// The page of the record of the modes (`tests::mode_records`): `a` with its children `a1`
/// and `a2`, `b`, and `c` folded over its child `c1`.
fn page() -> OutlineState {
    let mut state = OutlineState::default();
    state.set_items(vec![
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
            EditOver { item: item.clone() },
            SaveStarted { item: item.clone() },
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
    modes.extend(IDS.iter().map(|id| Mode::Input {
        item_id: id.to_string(),
    }));
    let triggers = all_triggers();
    let mut next = 0;
    while next < modes.len() {
        let mode = modes[next].clone();
        next += 1;
        for awaiting_save in [false, true] {
            let context = context_of(state, awaiting_save);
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

fn context_of(state: &OutlineState, awaiting_save: bool) -> Context<'_> {
    Context {
        rows: state.visible_items(),
        items: state.items(),
        awaiting_save,
    }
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
        Trigger::EditOver { .. } => "EditOver",
        Trigger::SaveStarted { .. } => "SaveStarted",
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
        for awaiting_save in [false, true] {
            let context = context_of(&state, awaiting_save);
            for trigger in all_triggers() {
                let Some(step) = transition(&mode, &trigger, &context) else {
                    continue;
                };
                match rows_of(&mode, &trigger, awaiting_save, &step)[..] {
                    [row] => {
                        taken.insert(row);
                    }
                    _ => missing.push(format!("{mode:?} {awaiting_save} {trigger:?}: {step:?}")),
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
    let (free, held) = (context_of(&state, false), context_of(&state, true));
    let mut wrong = Vec::new();
    for mode in reachable_modes(&state) {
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
