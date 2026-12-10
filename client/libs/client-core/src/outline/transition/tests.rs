use super::*;
use crate::outline::state::OutlineState;
use crate::testing::{item_with, plain_item};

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

/// An arrow of the diagram: the modes before and after, and the numbers on its label. The
/// numbers of transitions taken one after the other, as `T11+T08`, are one entry.
struct Arrow {
    from: ModeKind,
    to: ModeKind,
    numbers: Vec<Vec<String>>,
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
/// come one after the other.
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
            let numbers = label.split("<br/>").flat_map(numbers_in).collect();
            Some(Arrow {
                from: kind_named(from),
                to: kind_named(to),
                numbers,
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

// 状態図の矢印のラベルにある番号は、どれも表にあり、矢印の前のモードから後のモードへ行く遷移である。+でつないだ番号は、続けて通ると前から後へ行く。番号はモードの間の8本の矢印のすべてにある。
#[test]
fn the_numbers_of_the_state_diagram_lead_from_the_mode_before_to_the_mode_after() {
    let arrows = arrows(&diagram());
    let mut wrong = Vec::new();
    for arrow in &arrows {
        for numbers in &arrow.numbers {
            if !leads(numbers, arrow.from, arrow.to) {
                wrong.push(format!("{:?} --> {:?}: {numbers:?}", arrow.from, arrow.to));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    let numbered = arrows.iter().filter(|a| !a.numbers.is_empty()).count();
    assert_eq!(numbered, 8);
}

// ラベルの行からは、番号と、+でつないだ番号だけが読まれ、ほかの語は読まれない。
#[test]
fn the_numbers_are_read_from_a_line_of_a_label() {
    let read = numbers_in("Ctrl+Z [保存待ちがない] T11+T08, T05 / T07 T1 TAB");
    assert_eq!(read, [vec!["T11", "T08"], vec!["T05"], vec!["T07"]]);
}
