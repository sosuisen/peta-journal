//! Case 3 of decision 5 of ADR 115, under the rules as written and under the fixed rules of issue
//! #1795. Each scenario of `scenarios` runs under both; a test states what breaks at the end, after
//! the events stopped and `settle` ran.

mod scenarios;

use scenarios::*;
use sync_model::ids::{DeviceName, EventId, ItemId, PageId};
use sync_model::properties::{Violation, check, oscillations};
use sync_model::rules::RuleSet;

/// What a scenario broke, read from the properties and the observation of oscillations.
#[derive(Debug, Default, PartialEq, Eq)]
struct Broken {
    /// Property 1: the body values lost.
    lost: Vec<EventId>,
    /// Property 2: the devices and items that hold a value older than a change they have seen.
    rolled_back: Vec<(DeviceName, ItemId)>,
    /// Property 3: the devices did not converge after the events stopped.
    not_converged: bool,
    /// The devices differ in the values (bodies and pages) they hold, not only in dots or
    /// vectors.
    values_differ: bool,
    /// Property 5: the devices that hold an item deleted after they saw it.
    came_back: Vec<(DeviceName, ItemId)>,
    /// The devices and items whose held body came back to an earlier one while the events ran.
    oscillating: Vec<(DeviceName, ItemId)>,
}

fn broken(run: &Run) -> Broken {
    let mut broken = Broken::default();
    for violation in check(&run.world) {
        match violation {
            Violation::ValueLost { value, .. } => broken.lost.push(value),
            Violation::RolledBack { device, item, .. } => {
                if !broken.rolled_back.contains(&(device, item)) {
                    broken.rolled_back.push((device, item));
                }
            }
            Violation::NotConverged => broken.not_converged = true,
            Violation::CameBack { device, item, .. } => broken.came_back.push((device, item)),
            Violation::DotReused { dot } => panic!("dot {dot:?} reused"),
        }
    }
    let values = run.world.devices.values().map(|device| {
        let held = device
            .items
            .iter()
            .map(|(&id, item)| (id, item.page, item.body));
        held.collect::<Vec<_>>()
    });
    let values: Vec<_> = values.collect();
    broken.values_differ = values.windows(2).any(|pair| pair[0] != pair[1]);
    let oscillating = oscillations(&run.world).into_iter();
    broken.oscillating = oscillating
        .map(|found| (found.device, found.item))
        .collect();
    broken
}

fn not_converged() -> Broken {
    Broken {
        not_converged: true,
        ..Broken::default()
    }
}

fn page_of(run: &Run, device: DeviceName, item: ItemId) -> PageId {
    run.world.device(device).items[&item].page
}

// 反例3は、書かれたままの決まりでは"bar"と同じ書き出しのYの編集を失い、2台とも巻き戻り、Aの値が行き来する。
#[test]
fn counterexample_3_as_written_loses_both_edits_of_a() {
    let run = counterexample_3(AS_WRITTEN);
    let expected = Broken {
        lost: vec![run.value("bar"), run.value("other")],
        rolled_back: vec![(A, X), (A, Y), (B, X), (B, Y)],
        not_converged: true,
        oscillating: vec![(A, X), (A, Y)],
        ..Broken::default()
    };
    assert_eq!(broken(&run), expected);
}

// 反例3は、直した決まりでは、Bが覚えているv1を古い版として待ち、v3の組で"bar"を採り、何も破れない。
#[test]
fn counterexample_3_fixed_waits_on_the_known_version_and_breaks_nothing() {
    for rules in [FIXED, FIXED_NO_EXPORT] {
        let run = counterexample_3(rules);
        assert_eq!(broken(&run), Broken::default(), "{rules:?}");
        assert_eq!(run.world.device(B).items[&X].body, run.value("bar"));
    }
}

// 反例3の変形（待つ間にBもXを変える）は、書かれたままの決まりでも、どの性質も破れない。
#[test]
fn counterexample_3_with_a_concurrent_edit_as_written_breaks_nothing() {
    let run = counterexample_3_with_a_concurrent_edit(AS_WRITTEN);
    assert_eq!(broken(&run), Broken::default());
}

// 反例3の変形は、待つ間の書き出しを許すと、値はそろうがベクトルがそろわず、許さなければ何も破れない。
// 待つ間のBの同期情報のファイルが、サーバーでv3の同期情報のファイルを置き換え、v3のページのファイルは組を失う。
#[test]
fn counterexample_3_with_a_concurrent_edit_fixed_converges_only_without_exports_while_waiting() {
    let run = counterexample_3_with_a_concurrent_edit(FIXED);
    assert_eq!(broken(&run), not_converged());
    assert!(run.world.conflict_files.contains(&(X, run.value("bar"))));
    let run = counterexample_3_with_a_concurrent_edit(FIXED_NO_EXPORT);
    assert_eq!(broken(&run), Broken::default());
    assert_eq!(run.world.device(A).items[&X].body, run.value("baz"));
    assert_eq!(run.world.conflict_files, vec![(X, run.value("bar"))]);
}

// レビュー1の指摘1（md1とs3が先に届く）は、書かれたままの決まりでは、md2で足したYとv3の編集を失う。
#[test]
fn v1_with_the_sync_file_of_v3_as_written_loses_the_added_item() {
    let run = page_file_of_v1_with_the_sync_file_of_v3(AS_WRITTEN, false);
    let expected = Broken {
        lost: vec![run.value("edited"), run.value("added")],
        rolled_back: vec![(A, X), (B, X)],
        not_converged: true,
        oscillating: vec![(A, X)],
        ..Broken::default()
    };
    assert_eq!(broken(&run), expected);
}

// レビュー1の指摘1で、取り込みの前に組の待ちが時間切れになると、書かれたままの決まりでは（ただの取り込みとして）何も破れない。
#[test]
fn v1_with_the_sync_file_of_v3_as_written_breaks_nothing_with_a_second_import_first() {
    let run = page_file_of_v1_with_the_sync_file_of_v3(AS_WRITTEN, true);
    assert_eq!(broken(&run), Broken::default());
}

// レビュー1の指摘1は、直した決まりでは、知らないmd1を待ち、組の届いたmd3を採って、何も破れない。
#[test]
fn v1_with_the_sync_file_of_v3_fixed_waits_for_the_pair_and_breaks_nothing() {
    for rules in [FIXED, FIXED_NO_EXPORT] {
        let run = page_file_of_v1_with_the_sync_file_of_v3(rules, false);
        assert_eq!(broken(&run), Broken::default(), "{rules:?}");
    }
}

// レビュー1の指摘1で、md3より先に組の待ちが時間切れになると、直した決まりでは値は失わず、値もそろうが、ベクトルがそろわない。
#[test]
fn v1_with_the_sync_file_of_v3_fixed_keeps_the_values_after_an_early_timeout() {
    for rules in [FIXED, FIXED_NO_EXPORT] {
        let run = page_file_of_v1_with_the_sync_file_of_v3(rules, true);
        assert_eq!(broken(&run), not_converged(), "{rules:?}");
        assert_eq!(run.world.device(B).items[&Y].body, run.value("added"));
    }
}

// レビュー4のF1（とレビュー1の指摘2）は、書かれたままの決まりでは、"new"とYの編集を失い、消したZが2台に戻る。
#[test]
fn two_versions_late_after_a_deletion_as_written_loses_edits_and_brings_back_z() {
    let run = page_file_two_versions_late_after_a_deletion(AS_WRITTEN);
    let expected = Broken {
        lost: vec![run.value("new"), run.value("other")],
        rolled_back: vec![(A, X), (A, Y), (B, X), (B, Y)],
        not_converged: true,
        came_back: vec![(A, Z), (B, Z)],
        oscillating: vec![(A, X), (A, Y), (A, Z)],
        ..Broken::default()
    };
    assert_eq!(broken(&run), expected);
}

// レビュー4のF1は、直した決まりでは、何も破れず、Zは消えたままである。
#[test]
fn two_versions_late_after_a_deletion_fixed_breaks_nothing() {
    for rules in [FIXED, FIXED_NO_EXPORT] {
        let run = page_file_two_versions_late_after_a_deletion(rules);
        assert_eq!(broken(&run), Broken::default(), "{rules:?}");
        assert!(!run.world.device(B).items.contains_key(&Z));
    }
}

// レビュー3の指摘1（交互に書き、自分の書き出しv2の上にs3が先に届く）は、書かれたままの決まりでは、Aの編集を失う。
#[test]
fn alternating_writers_as_written_lose_the_edit_of_a() {
    let run = alternating_writers_with_the_sync_file_first(AS_WRITTEN);
    let expected = Broken {
        lost: vec![run.value("by_a")],
        rolled_back: vec![(A, X), (B, X)],
        not_converged: true,
        oscillating: vec![(A, X)],
        ..Broken::default()
    };
    assert_eq!(broken(&run), expected);
}

// レビュー3の指摘1は、直した決まりでは、Bが自分の書いたv2を古い版として待ち、何も破れない。
#[test]
fn alternating_writers_fixed_break_nothing() {
    for rules in [FIXED, FIXED_NO_EXPORT] {
        let run = alternating_writers_with_the_sync_file_first(rules);
        assert_eq!(broken(&run), Broken::default(), "{rules:?}");
    }
}

// レビュー5の指摘2（競合コピーが見えない）は、書かれたままの決まりでは、模型では値を失わないが、Aの値が一度Bの値へ行き来し、ベクトルがそろわない。
#[test]
fn copies_out_of_sight_as_written_oscillate_without_losing_a_value() {
    for timeout_first in [false, true] {
        let run = concurrent_exports_with_the_copies_out_of_sight(AS_WRITTEN, timeout_first);
        let expected = Broken {
            not_converged: true,
            oscillating: vec![(A, X)],
            ..Broken::default()
        };
        assert_eq!(broken(&run), expected);
        assert_eq!(run.world.device(C).items[&X].body, run.value("by_a"));
    }
}

// レビュー5の指摘2は、直した決まりで待つ間の書き出しを許さなければ何も破れず、許すとベクトルだけがそろわない。
#[test]
fn copies_out_of_sight_fixed_converge_only_without_exports_while_waiting() {
    let run = concurrent_exports_with_the_copies_out_of_sight(FIXED, false);
    assert_eq!(broken(&run), not_converged());
    let run = concurrent_exports_with_the_copies_out_of_sight(FIXED_NO_EXPORT, false);
    assert_eq!(broken(&run), Broken::default());
}

// レビュー5の指摘2で、コピーより先に組の待ちが時間切れになると、直した決まりでは値は失わないが、ベクトルがそろわない。
#[test]
fn copies_out_of_sight_fixed_keep_the_values_after_an_early_timeout() {
    for rules in [FIXED, FIXED_NO_EXPORT] {
        let run = concurrent_exports_with_the_copies_out_of_sight(rules, true);
        assert_eq!(broken(&run), not_converged(), "{rules:?}");
        assert_eq!(run.world.device(C).items[&X].body, run.value("by_a"));
    }
}

// レビュー5の指摘1（移動と、書き出していない本文の編集）は、書かれたままの決まりでは、Aの編集が.conflictのファイルに回り、2台とも巻き戻る。
#[test]
fn late_sync_file_after_a_move_as_written_rolls_back_both_devices() {
    for timeout_first in [false, true] {
        let run = late_sync_file_after_a_move_against_an_unexported_edit(AS_WRITTEN, timeout_first);
        let expected = Broken {
            rolled_back: vec![(A, X), (B, X)],
            not_converged: true,
            oscillating: vec![(A, X)],
            ..Broken::default()
        };
        assert_eq!(broken(&run), expected);
        assert!(run.world.conflict_files.contains(&(X, run.value("by_a"))));
    }
}

// レビュー5の指摘1は、直した決まりで組を待っても、場合1の本当の競合が項目の日付（Bの移動）で決まり、Aが巻き戻る。
// Aの編集は.conflictのファイルに残るので、失われはしない。
#[test]
fn late_sync_file_after_a_move_fixed_still_rolls_back_a_by_the_item_date() {
    for rules in [FIXED, FIXED_NO_EXPORT] {
        let run = late_sync_file_after_a_move_against_an_unexported_edit(rules, false);
        let expected = Broken {
            rolled_back: vec![(A, X)],
            not_converged: true,
            oscillating: vec![(A, X)],
            ..Broken::default()
        };
        assert_eq!(broken(&run), expected, "{rules:?}");
        assert!(run.world.conflict_files.contains(&(X, run.value("by_a"))));
    }
}

// レビュー5の指摘1で、組より先に時間切れになると、直した決まりでも2台とも巻き戻る（値は.conflictのファイルに残る）。
#[test]
fn late_sync_file_after_a_move_fixed_rolls_back_both_after_an_early_timeout() {
    for rules in [FIXED, FIXED_NO_EXPORT] {
        let run = late_sync_file_after_a_move_against_an_unexported_edit(rules, true);
        let expected = Broken {
            rolled_back: vec![(A, X), (B, X)],
            not_converged: true,
            oscillating: vec![(A, X)],
            ..Broken::default()
        };
        assert_eq!(broken(&run), expected, "{rules:?}");
        assert!(run.world.conflict_files.contains(&(X, run.value("by_a"))));
    }
}

// レビュー2の指摘6（ほかのエディターが畳みだけを変える）は、模型では行の日付が畳みの日付なので、どちらの決まりでも何も破れない。
#[test]
fn another_editor_touching_an_item_breaks_nothing_under_either_rules() {
    for rules in [AS_WRITTEN, FIXED, FIXED_NO_EXPORT] {
        let run = another_editor_touches_an_item(rules);
        assert_eq!(broken(&run), Broken::default(), "{rules:?}");
        assert_eq!(run.world.device(B).items[&X].body, run.value("by_a"));
    }
}

// レビュー3の指摘6（移動のあとのほかのエディターの編集）は、書かれたままの決まりではAの移動が.conflictなしに消え、直した決まりでは残る。
// 位置は性質の外なので、どちらも性質は破れない。
#[test]
fn another_editor_edit_undoes_the_move_only_as_written() {
    let run = another_editor_edits_while_the_item_moves(AS_WRITTEN);
    assert_eq!(broken(&run), Broken::default());
    assert_eq!((page_of(&run, A, X), page_of(&run, B, X)), (P, P));
    for rules in [FIXED, FIXED_NO_EXPORT] {
        let run = another_editor_edits_while_the_item_moves(rules);
        assert_eq!(broken(&run), Broken::default(), "{rules:?}");
        assert_eq!((page_of(&run, A, X), page_of(&run, B, X)), (Q, Q));
        assert_eq!(run.world.device(A).items[&X].body, run.value("by_editor"));
    }
}

// レビュー2の指摘7（前の版が、消した項目の残るページに項目を足す）は、どちらの決まりでも、消したXが2台に戻る。
// 直した決まりの規則3は、DBに無い項目を足すので、消した印が無ければ消したものと見分けられない。
#[test]
fn an_old_version_brings_back_the_deleted_item_under_either_rules() {
    for rules in [AS_WRITTEN, FIXED, FIXED_NO_EXPORT] {
        let run = an_old_version_adds_an_item_to_a_page_with_a_deleted_item(rules);
        let expected = Broken {
            not_converged: true,
            came_back: vec![(A, X), (B, X)],
            oscillating: vec![(A, X), (B, X)],
            ..Broken::default()
        };
        assert_eq!(broken(&run), expected, "{rules:?}");
        assert_eq!(run.world.device(A).items[&Y].body, run.value("added"));
    }
}

// 交互に編集が続き、毎回同期情報のファイルが先に届くと、書かれたままの決まりでは、最後のBの編集を失う。
#[test]
fn edits_in_turns_as_written_lose_the_last_edit() {
    let run = edits_in_turns_with_the_sync_file_first(AS_WRITTEN);
    let expected = Broken {
        lost: vec![run.value("b3")],
        rolled_back: vec![(A, X), (B, X)],
        not_converged: true,
        ..Broken::default()
    };
    assert_eq!(broken(&run), expected);
}

// 交互に編集が続いても、直した決まりでは、何も破れず、最後の編集にそろう。
#[test]
fn edits_in_turns_fixed_break_nothing() {
    for rules in [FIXED, FIXED_NO_EXPORT] {
        let run = edits_in_turns_with_the_sync_file_first(rules);
        assert_eq!(broken(&run), Broken::default(), "{rules:?}");
        assert_eq!(run.world.device(A).items[&X].body, run.value("b3"));
    }
}

/// Every scenario under the given rules, by name.
fn every_scenario(rules: RuleSet) -> Vec<(&'static str, Run)> {
    vec![
        ("counterexample 3", counterexample_3(rules)),
        (
            "with a concurrent edit",
            counterexample_3_with_a_concurrent_edit(rules),
        ),
        (
            "v1 and s3",
            page_file_of_v1_with_the_sync_file_of_v3(rules, false),
        ),
        (
            "v1 and s3, timeout",
            page_file_of_v1_with_the_sync_file_of_v3(rules, true),
        ),
        (
            "after a deletion",
            page_file_two_versions_late_after_a_deletion(rules),
        ),
        (
            "alternating",
            alternating_writers_with_the_sync_file_first(rules),
        ),
        (
            "copies",
            concurrent_exports_with_the_copies_out_of_sight(rules, false),
        ),
        (
            "copies, timeout",
            concurrent_exports_with_the_copies_out_of_sight(rules, true),
        ),
        (
            "move",
            late_sync_file_after_a_move_against_an_unexported_edit(rules, false),
        ),
        (
            "move, timeout",
            late_sync_file_after_a_move_against_an_unexported_edit(rules, true),
        ),
        ("touch", another_editor_touches_an_item(rules)),
        (
            "edit and move",
            another_editor_edits_while_the_item_moves(rules),
        ),
        (
            "old version",
            an_old_version_adds_an_item_to_a_page_with_a_deleted_item(rules),
        ),
        ("turns", edits_in_turns_with_the_sync_file_first(rules)),
    ]
}

// 直した決まりは、どの場面でも、値を失わない。
#[test]
fn the_fixed_rules_lose_no_value_in_any_scenario() {
    for rules in [FIXED, FIXED_NO_EXPORT, FIXED_ONE_HASH] {
        for (name, run) in every_scenario(rules) {
            assert_eq!(broken(&run).lost, vec![], "{name} under {rules:?}");
            assert!(!broken(&run).values_differ, "{name} under {rules:?}");
        }
    }
}

// 端末が覚えるハッシュをページごとに最新の1つにしても、どの場面でも、破れる性質は変わらない。
// ローカルのページのファイルは、端末が最後に書いたか取り込んだ版か、それより新しい版だからである。
#[test]
fn one_remembered_hash_breaks_the_same_properties_as_all() {
    let all = every_scenario(FIXED);
    let one = every_scenario(FIXED_ONE_HASH);
    for ((name, all), (_, one)) in all.iter().zip(&one) {
        assert_eq!(broken(all), broken(one), "{name}");
    }
}
