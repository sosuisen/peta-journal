//! The record of every step that `transition` takes on the page of the tests: the mode before,
//! whether an item awaits its save, the trigger, and all of the step. The test of the table
//! compares kinds only; this record holds what the step holds as well: the ends and the items
//! of a selection, whether a drag goes on, the ids that the items awaiting their save gain and
//! lose, and the exit and entry actions (ADR 120, 2).
//!
//! The record is `client/libs/client-core/records/transitions.json`. Check it with
//!
//! ```text
//! cd client && cargo test -p client-core --lib outline::transition
//! ```
//!
//! and write it again, after a change that is meant to change the transitions, with
//!
//! ```text
//! cd client && PETA_WRITE_EXAMPLES=1 cargo test -p client-core --lib outline::transition::tests::record
//! ```

use super::{all_triggers, context_of, page, reachable_modes};
use crate::changes::examples::is_current;
use crate::outline::mode::Mode;
use crate::outline::transition::{transition, Saves, Trigger};
use serde_json::json;
use std::path::PathBuf;

/// The file of the record, in the repository.
fn records_file() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("records/transitions.json")
}

/// Ids in the order of their names, so that a set is written the same at every run.
fn sorted<'a>(ids: impl IntoIterator<Item = &'a String>) -> String {
    let mut ids: Vec<&str> = ids.into_iter().map(String::as_str).collect();
    ids.sort_unstable();
    ids.join(",")
}

fn mode_text(mode: &Mode) -> String {
    match mode {
        Mode::Read => "Read".into(),
        Mode::Input { item_id } => format!("Input({item_id})"),
        Mode::Select(s) => format!(
            "Select(anchor {}, cursor {}, {}, [{}])",
            s.anchor(),
            s.cursor(),
            if s.is_dragging() { "dragging" } else { "still" },
            sorted(s.selected())
        ),
    }
}

fn trigger_text(trigger: &Trigger) -> String {
    match trigger {
        Trigger::ItemsGone { ids } => format!("ItemsGone([{}])", sorted(ids)),
        _ => format!("{trigger:?}"),
    }
}

fn saves_text(saves: &Saves) -> String {
    match saves {
        Saves::Release(ids) => format!("Release([{}])", sorted(ids)),
        _ => format!("{saves:?}"),
    }
}

// 決まったページで、届くどのモードと保存待ちのあるなしとTriggerの組でも、transitionが取る遷移の全部（後のモードの中身と、保存待ちの項目への操作の中身）は、記録のファイルと同じである。`PETA_WRITE_EXAMPLES=1`を付けて回すと、書き直す。
#[test]
fn the_record_of_the_transitions_is_current() {
    let state = page();
    let mut steps = Vec::new();
    for mode in reachable_modes(&state) {
        for awaiting_save in [false, true] {
            let context = context_of(&state, awaiting_save);
            for trigger in all_triggers() {
                let Some(step) = transition(&mode, &trigger, &context) else {
                    continue;
                };
                let awaiting = if awaiting_save {
                    "awaiting"
                } else {
                    "none awaiting"
                };
                steps.push(format!(
                    "{} | {awaiting} | {} -> {} | {} | exit {:?} | entry {:?}",
                    mode_text(&mode),
                    trigger_text(&trigger),
                    mode_text(&step.mode),
                    saves_text(&step.saves),
                    step.exit,
                    step.entry
                ));
            }
        }
    }
    is_current(&records_file(), "steps", json!(steps)).unwrap();
}
