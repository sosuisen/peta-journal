//! Where the date of a true conflict comes from: the date of the item (`ItemDate`, the model before
//! and journal-core today) or the date of each dot (`DotDate`). Each scenario runs under both, and
//! under the rules as written and the fixed case 3 where case 3 takes part.

mod scenarios;

use scenarios::*;
use sync_model::ids::{DeviceName, EventId, ItemId};
use sync_model::rules::DateSource::{DotDate, ItemDate};

fn body(run: &Run, device: DeviceName, item: ItemId) -> EventId {
    run.world.device(device).items[&item].body
}

/// The values of the `.conflict` files, without repeats, in order.
fn kept(run: &Run) -> Vec<EventId> {
    let mut values: Vec<EventId> = run.world.conflict_files.iter().map(|&(_, v)| v).collect();
    values.sort();
    values.dedup();
    values
}

// レビュー3の指摘4の順（並行な本文の編集のあと、Aが別の軸を変える）は、項目の日付では、Aの移動の日付でAの先の編集が勝ち、2台ともそれにそろう。
// どの性質も破れず、Bの後の編集は.conflictのファイルに残る。
#[test]
fn another_axis_lets_the_earlier_edit_win_by_the_item_date() {
    for rules in [AS_WRITTEN, FIXED] {
        let run = concurrent_edits_then_another_axis(rules, ItemDate, false);
        assert_eq!(broken(&run), Broken::default(), "{rules:?}");
        assert_eq!(body(&run, A, X), run.value("by_a"));
        assert_eq!(body(&run, B, X), run.value("by_a"));
        assert_eq!(kept(&run), vec![run.value("by_a"), run.value("by_b")]);
    }
}

// 同じ順は、ドットの日付では、Bの後の編集が2台で勝ち、Aの編集が.conflictのファイルに残る。
// Bの値は、Xが別のページへ移る間に一度DBから消えて戻る（行き来の観測）。
#[test]
fn another_axis_lets_the_later_edit_win_by_the_dot_date() {
    for rules in [AS_WRITTEN, FIXED] {
        let run = concurrent_edits_then_another_axis(rules, DotDate, false);
        let expected = Broken {
            oscillating: vec![(B, X)],
            ..Broken::default()
        };
        assert_eq!(broken(&run), expected, "{rules:?}");
        assert_eq!(body(&run, A, X), run.value("by_b"));
        assert_eq!(body(&run, B, X), run.value("by_b"));
        assert_eq!(kept(&run), vec![run.value("by_a")]);
    }
}

// Bの時計が遅れていると、同じ順は、どちらの日付でも、時刻の上で先のAの編集が勝ち、値はそろうがドットがそろわない。
#[test]
fn another_axis_with_a_clock_behind_lets_a_win_under_either_date() {
    for rules in [AS_WRITTEN, FIXED] {
        for dates in [ItemDate, DotDate] {
            let run = concurrent_edits_then_another_axis(rules, dates, true);
            let expected = Broken {
                not_converged: true,
                oscillating: vec![(B, X)],
                ..Broken::default()
            };
            assert_eq!(broken(&run), expected, "{rules:?} {dates:?}");
            assert_eq!(body(&run, B, X), run.value("by_a"));
            assert_eq!(kept(&run), vec![run.value("by_b")]);
        }
    }
}

// 2台の編集の日付が等しいと、項目の日付では、どちらも自分の値を残して、値がそろわない。2つの値は両方とも.conflictのファイルにある。
#[test]
fn equal_dates_keep_both_values_apart_by_the_item_date() {
    for rules in [AS_WRITTEN, FIXED] {
        let run = concurrent_edits_with_a_clock(rules, ItemDate, -1);
        let expected = Broken {
            not_converged: true,
            values_differ: true,
            ..Broken::default()
        };
        assert_eq!(broken(&run), expected, "{rules:?}");
        assert_eq!(body(&run, A, X), run.value("by_a"));
        assert_eq!(body(&run, B, X), run.value("by_b"));
        assert_eq!(kept(&run), vec![run.value("by_a"), run.value("by_b")]);
    }
}

// 2台の編集の日付が等しいと、ドットの日付では、端末名の後のBが勝ち、2台はそろう。
#[test]
fn equal_dates_are_decided_by_the_device_name_by_the_dot_date() {
    for rules in [AS_WRITTEN, FIXED] {
        let run = concurrent_edits_with_a_clock(rules, DotDate, -1);
        assert_eq!(broken(&run), Broken::default(), "{rules:?}");
        assert_eq!(body(&run, A, X), run.value("by_b"));
        assert_eq!(kept(&run), vec![run.value("by_a")]);
    }
}

// 時計が遅れた端末の、時刻の上で後の編集は、どちらの日付でも負けて.conflictのファイルに回る。性質は破れない。
#[test]
fn a_clock_behind_loses_the_later_edit_under_either_date() {
    for rules in [AS_WRITTEN, FIXED] {
        for dates in [ItemDate, DotDate] {
            let run = concurrent_edits_with_a_clock(rules, dates, -10);
            assert_eq!(broken(&run), Broken::default(), "{rules:?} {dates:?}");
            assert_eq!(body(&run, B, X), run.value("by_a"));
            assert_eq!(kept(&run), vec![run.value("by_b")]);
        }
    }
}

// レビュー5の指摘1は、書かれたままの決まりでは、どちらの日付でも2台とも巻き戻る。場合3は、ページのファイルの行の日付しか持たない。
#[test]
fn late_sync_file_as_written_rolls_back_under_either_date() {
    for dates in [ItemDate, DotDate] {
        for timeout_first in [false, true] {
            let run = late_sync_file_after_a_move_dated(AS_WRITTEN, dates, timeout_first);
            let expected = Broken {
                rolled_back: vec![(A, X), (B, X)],
                not_converged: true,
                oscillating: vec![(A, X)],
                ..Broken::default()
            };
            assert_eq!(broken(&run), expected, "{dates:?} {timeout_first}");
            assert_eq!(kept(&run), vec![run.value("by_a")]);
        }
    }
}

// レビュー5の指摘1は、直した決まりで組を待てば、ドットの日付では巻き戻らない。
// ただし、Aの編集のドットはQの番号なので、AはPを書き出さず、Bは古い本文のままで、値がそろわない。
#[test]
fn late_sync_file_fixed_by_the_dot_date_keeps_the_edit_on_a_only() {
    let run = late_sync_file_after_a_move_dated(FIXED, DotDate, false);
    let expected = Broken {
        not_converged: true,
        values_differ: true,
        ..Broken::default()
    };
    assert_eq!(broken(&run), expected);
    assert_eq!(body(&run, A, X), run.value("by_a"));
    assert_ne!(body(&run, B, X), run.value("by_a"));
    assert_eq!(run.world.conflict_files.len(), 1);
    assert!(!kept(&run).contains(&run.value("by_a")));
}

// レビュー5の指摘1は、直した決まりで組を待っても、項目の日付では、Bの移動の日付でAが巻き戻る。
#[test]
fn late_sync_file_fixed_by_the_item_date_rolls_back_a() {
    let run = late_sync_file_after_a_move_dated(FIXED, ItemDate, false);
    let expected = Broken {
        rolled_back: vec![(A, X)],
        not_converged: true,
        oscillating: vec![(A, X)],
        ..Broken::default()
    };
    assert_eq!(broken(&run), expected);
    assert_eq!(kept(&run), vec![run.value("by_a")]);
}

// レビュー5の指摘1で組より先に時間切れになると、直した決まりでも、どちらの日付でも2台とも巻き戻る。ほかのエディターの編集とみなした側は、行の日付しか持たない。
#[test]
fn late_sync_file_fixed_after_an_early_timeout_rolls_back_under_either_date() {
    for dates in [ItemDate, DotDate] {
        let run = late_sync_file_after_a_move_dated(FIXED, dates, true);
        let expected = Broken {
            rolled_back: vec![(A, X), (B, X)],
            not_converged: true,
            oscillating: vec![(A, X)],
            ..Broken::default()
        };
        assert_eq!(broken(&run), expected, "{dates:?}");
        assert_eq!(kept(&run), vec![run.value("by_a")]);
    }
}
