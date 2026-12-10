use super::*;
use crate::outline::state::OutlineState;
use crate::testing::{item_with, plain_item};

mod legacy;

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

/// The sets of items awaiting their save that the modes are tried with.
fn awaiting_sets() -> Vec<HashSet<String>> {
    [vec![], vec!["b"], vec!["a1", "c1"], vec![GONE]]
        .into_iter()
        .map(|ids| ids.into_iter().map(str::to_string).collect())
        .collect()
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

/// Every mode, set of items awaiting their save and trigger to try: an item that takes the keys
/// never awaits its save as well.
fn all_cases(state: &OutlineState) -> Vec<(Mode, HashSet<String>, Trigger)> {
    let triggers = all_triggers();
    let mut cases = Vec::new();
    for mode in reachable_modes(state) {
        for awaiting in awaiting_sets() {
            let input = match &mode {
                Mode::Input { item_id } => Some(item_id),
                _ => None,
            };
            if input.is_some_and(|id| awaiting.contains(id)) {
                continue;
            }
            for trigger in &triggers {
                cases.push((mode.clone(), awaiting.clone(), trigger.clone()));
            }
        }
    }
    cases
}

// どのモードと保存待ちの項目とTriggerの組でも、transitionの結果を当てたモードと保存待ちの項目は、前のメソッドとその呼び出し元のガードが作ったものと同じである。ガードだけのTriggerでは、起きるかどうかも同じである。
#[test]
fn transition_does_what_the_methods_did() {
    let state = page();
    let mut differences = Vec::new();
    for (mode, awaiting, trigger) in all_cases(&state) {
        let mut legacy = legacy::Legacy {
            mode: mode.clone(),
            awaiting_save: awaiting.clone(),
            rows: state.visible_items(),
            items: state.items(),
        };
        let went_on = legacy.run(&trigger);
        let context = context_of(&state, !awaiting.is_empty());
        let step = transition(&mode, &trigger, &context);
        let guard_only = matches!(trigger, Trigger::PageUndo | Trigger::NewDay);
        let mut new_awaiting = awaiting.clone();
        let new_mode = match step.clone() {
            Some(step) => {
                step.saves.apply_to(&mut new_awaiting);
                step.mode
            }
            None => mode.clone(),
        };
        let same = new_mode == legacy.mode
            && new_awaiting == legacy.awaiting_save
            && (!guard_only || went_on == step.is_some());
        if !same {
            differences.push(format!("{mode:?} {awaiting:?} {trigger:?}: {step:?}"));
        }
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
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
