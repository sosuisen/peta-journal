//! The cross-page move of ADR 115 (issue #1797), under the rules as written and the candidates M1
//! to M4 (`MoveRule`), with case 3 as written and fixed, and with the date of the item and of the
//! dot. Each scenario of `scenarios::moves` runs under every combination; a test states what breaks
//! at the end, after the events stopped and `settle` ran.

mod scenarios;

use scenarios::moves::*;
use scenarios::*;
use sync_model::ids::{DeviceName, EventId, ItemId};
use sync_model::rules::DateSource::{self, DotDate, ItemDate};
use sync_model::rules::{MoveRule, PairRule, RuleSet};

/// The rows of the matrix: case 3 as written and fixed, each with both dates.
const ROWS: [(&str, RuleSet, DateSource); 4] = [
    ("as written, item date", AS_WRITTEN, ItemDate),
    ("as written, dot date", AS_WRITTEN, DotDate),
    ("fixed, item date", FIXED, ItemDate),
    ("fixed, dot date", FIXED, DotDate),
];

/// Per scenario and row, the codes of the rules of moves in the order of `MOVE_RULES`: as written,
/// M1, M2, M3, M4.
fn matrix() -> Vec<String> {
    let mut lines = Vec::new();
    for (row, rules, dates) in ROWS {
        let runs = MOVE_RULES.map(|moves| {
            every_move_scenario(Setup {
                rules,
                dates,
                moves,
                pairs: PairRule::FirstOnly,
            })
        });
        for index in 0..runs[0].len() {
            let codes: Vec<String> = runs.iter().map(|runs| code(&runs[index].1)).collect();
            lines.push(format!(
                "{} | {row} | {}",
                runs[0][index].0,
                codes.join(" ")
            ));
        }
    }
    lines
}

/// The matrix: `scenario | row | as written, M1, M2, M3, M4`. The codes are those of `code`: L
/// lost, R rolled back, C came back, V values differ, T values equal but an item's dots or dates
/// differ, S only the vectors differ, O oscillation, D dot reused, E endless, `-` nothing.
const EXPECTED: &str = "
counterexample 1 | as written, item date | - RO RO RO -
counterexample 1, concurrent edit | as written, item date | LS LS S S LS
review 5-1 (#1796) | as written, item date | RSO RSO RSO RSO RSO
review 5-1 (#1796), timeout | as written, item date | RSO RSO RSO RSO RSO
review 2-2 | as written, item date | RVO RO RO RO RVO
review 3-2 | as written, item date | V LRSO RSO RSO V
review 3-2 reverse | as written, item date | - - - - -
review 3-2 reverse, clock behind | as written, item date | RV RV - T RV
review 2-3, left page first | as written, item date | V RO RO RO V
review 4-F8, target page first | as written, item date | V RO RO RO V
review 4-F2, move then delete | as written, item date | CVO O O O O
review 1-4, target first | as written, item date | - - - - -
review 1-4, target first, clock ahead | as written, item date | V V - T T
review 5-5 | as written, item date | V LRSO RSO RSO V
there and back | as written, item date | O O O O O
there and back, edit | as written, item date | VO VO VOE TO VO
two moves | as written, item date | S S S S S
move and delete | as written, item date | CSO CSO CSO CSO CSO
plain move, left first | as written, item date | O O O O O
plain move, target first | as written, item date | - - - - -
carried dot | as written, item date | - - - - L
counterexample 1 | as written, dot date | - RVO - - -
counterexample 1, concurrent edit | as written, dot date | LS LS S S LS
review 5-1 (#1796) | as written, dot date | RSO RSO RSO RSO RSO
review 5-1 (#1796), timeout | as written, dot date | RSO RSO RSO RSO RSO
review 2-2 | as written, dot date | RVO RVO - - RVO
review 3-2 | as written, dot date | V LRSO S S V
review 3-2 reverse | as written, dot date | - - - - -
review 3-2 reverse, clock behind | as written, dot date | RV RV - T RV
review 2-3, left page first | as written, dot date | V V - - V
review 4-F8, target page first | as written, dot date | V V - - V
review 4-F2, move then delete | as written, dot date | CVO O O O O
review 1-4, target first | as written, dot date | - T - - -
review 1-4, target first, clock ahead | as written, dot date | V V - T T
review 5-5 | as written, dot date | V LRSO S S V
there and back | as written, dot date | O O O O O
there and back, edit | as written, dot date | O O SO SO O
two moves | as written, dot date | S S S S S
move and delete | as written, dot date | CSO CSO CSO CSO CSO
plain move, left first | as written, dot date | O O O O O
plain move, target first | as written, dot date | - - - - -
carried dot | as written, dot date | - - - - L
counterexample 1 | fixed, item date | - RO RO RO -
counterexample 1, concurrent edit | fixed, item date | LS LS S S LS
review 5-1 (#1796) | fixed, item date | RSO RSO RSO RSO RSO
review 5-1 (#1796), timeout | fixed, item date | RSO RSO RSO RSO RSO
review 2-2 | fixed, item date | RVO RO RO RO RVO
review 3-2 | fixed, item date | V LRSO RSO RSO V
review 3-2 reverse | fixed, item date | - - - - -
review 3-2 reverse, clock behind | fixed, item date | RV RV - T RV
review 2-3, left page first | fixed, item date | V RO RO RO V
review 4-F8, target page first | fixed, item date | V RO RO RO V
review 4-F2, move then delete | fixed, item date | CVO O O O O
review 1-4, target first | fixed, item date | - - - - -
review 1-4, target first, clock ahead | fixed, item date | V V - T T
review 5-5 | fixed, item date | V LRSO RSO RSO V
there and back | fixed, item date | O O O O O
there and back, edit | fixed, item date | VO VO VOE TO VO
two moves | fixed, item date | S S S S S
move and delete | fixed, item date | CSO CSO CSO CSO CSO
plain move, left first | fixed, item date | O O O O O
plain move, target first | fixed, item date | - - - - -
carried dot | fixed, item date | - - - - L
counterexample 1 | fixed, dot date | - RVO - - -
counterexample 1, concurrent edit | fixed, dot date | LS LS S S LS
review 5-1 (#1796) | fixed, dot date | V V S S V
review 5-1 (#1796), timeout | fixed, dot date | RSO RSO RSO RSO RSO
review 2-2 | fixed, dot date | RVO RVO - - RVO
review 3-2 | fixed, dot date | V LRSO S S V
review 3-2 reverse | fixed, dot date | - - - - -
review 3-2 reverse, clock behind | fixed, dot date | RV RV - T RV
review 2-3, left page first | fixed, dot date | V V - - V
review 4-F8, target page first | fixed, dot date | V V - - V
review 4-F2, move then delete | fixed, dot date | CVO O O O O
review 1-4, target first | fixed, dot date | - T - - -
review 1-4, target first, clock ahead | fixed, dot date | V V - T T
review 5-5 | fixed, dot date | V LRSO S S V
there and back | fixed, dot date | O O O O O
there and back, edit | fixed, dot date | O O SO SO O
two moves | fixed, dot date | S S S S S
move and delete | fixed, dot date | CSO CSO CSO CSO CSO
plain move, left first | fixed, dot date | O O O O O
plain move, target first | fixed, dot date | - - - - -
carried dot | fixed, dot date | - - - - L
";

// どの場面も、どの決まりの組み合わせでも、破れる性質は、表のとおりである。
#[test]
fn every_scenario_breaks_what_the_matrix_says() {
    let actual = matrix();
    let expected: Vec<&str> = EXPECTED.trim().lines().collect();
    assert_eq!(actual.len(), expected.len());
    for (actual, expected) in actual.iter().zip(expected) {
        assert_eq!(actual, expected);
    }
}

fn dot_date(moves: MoveRule) -> Setup {
    Setup {
        rules: FIXED,
        dates: DotDate,
        moves,
        pairs: PairRule::FirstOnly,
    }
}

/// A scenario under one setup.
type Scenario = fn(Setup) -> Run;

fn body(run: &Run, device: DeviceName, item: ItemId) -> EventId {
    run.world.device(device).items[&item].body
}

// #1796の場面（移動と、書き出していない本文の編集）は、ドットの日付で、M1までは値がそろわず、M2とM3では2台ともAの編集にそろう。
#[test]
fn late_sync_file_after_a_move_converges_on_the_edit_from_m2() {
    for moves in [MoveRule::AsWritten, MoveRule::NewDots] {
        let run = late_sync_file_after_a_move_with(dot_date(moves), false);
        assert!(broken(&run).values_differ, "{moves:?}");
        assert_ne!(body(&run, B, X), run.value("by_a"), "{moves:?}");
    }
    for moves in [MoveRule::NewDotsOnEntry, MoveRule::SourceVector] {
        let run = late_sync_file_after_a_move_with(dot_date(moves), false);
        assert_eq!(code(&run), "S", "{moves:?}");
        assert_eq!(body(&run, B, X), run.value("by_a"), "{moves:?}");
        assert_eq!(body(&run, A, X), run.value("by_a"), "{moves:?}");
    }
}

// 反例1は、書かれたままの決まりでは表の順で助かるが、M1だけでは、移動元の番号のAのドットが移動先のベクトルに含まれ、Aが巻き戻る。
#[test]
fn counterexample_1_rolls_back_a_under_new_dots_alone() {
    let run = counterexample_1(dot_date(MoveRule::NewDots));
    assert_eq!(broken(&run).rolled_back, vec![(A, X)]);
    assert_eq!(body(&run, A, X), run.value("old"));
    for moves in [MoveRule::AsWritten, MoveRule::NewDotsOnEntry] {
        let run = counterexample_1(dot_date(moves));
        assert_eq!(code(&run), "-", "{moves:?}");
        assert_eq!(body(&run, B, X), run.value("edited"), "{moves:?}");
    }
}

// レビュー3の指摘2とレビュー5の指摘5は、M1だけではBの編集を失い、M2では2台ともBの編集にそろう。
// 移動先のベクトルの番号が、移動元のページで付いたBの編集の番号を覆う。
#[test]
fn an_edit_numbered_for_the_left_page_is_lost_under_new_dots_alone() {
    let scenarios: [(Scenario, ItemId); 2] = [
        (move_over_an_unexported_edit_of_the_left_page, Y),
        (move_hides_an_edit_numbered_below_the_target_vector, X),
    ];
    for (scenario, item) in scenarios {
        let run = scenario(dot_date(MoveRule::NewDots));
        assert_eq!(broken(&run).lost, vec![run.value("by_b")]);
        let run = scenario(dot_date(MoveRule::NewDotsOnEntry));
        assert_eq!(code(&run), "S");
        assert_eq!(body(&run, A, item), run.value("by_b"));
        assert_eq!(body(&run, B, item), run.value("by_b"));
    }
}

// M4（ベクトルがページのすべてのドットを含む）では、運ばれた移動元のドットが、移動先で見ていない編集を見たことにし、Bの編集を失う。
#[test]
fn a_vector_raised_by_a_carried_dot_loses_an_unseen_edit() {
    let run = carried_dot_covers_an_unseen_edit(dot_date(MoveRule::VectorHoldsDots));
    assert_eq!(broken(&run).lost, vec![run.value("by_b")]);
    let run = carried_dot_covers_an_unseen_edit(dot_date(MoveRule::AsWritten));
    assert_eq!(code(&run), "-");
}

// レビュー1の指摘4で、Bの時計が進んでいると、M1まではBからXが消え、M2では2台が同じページのXにそろう。
#[test]
fn a_position_with_a_later_date_keeps_the_item_from_m2() {
    for moves in [MoveRule::AsWritten, MoveRule::NewDots] {
        let run = move_seen_by_the_target_first(dot_date(moves), true);
        assert!(!run.world.device(B).items.contains_key(&X), "{moves:?}");
    }
    let run = move_seen_by_the_target_first(dot_date(MoveRule::NewDotsOnEntry), true);
    assert_eq!(code(&run), "-");
    assert!(run.world.device(B).items.contains_key(&X));
}

// レビュー4のF2（移して消す）は、書かれたままの決まりではXが戻り、移動で全軸にドットを付ける決まりでは戻らない。
#[test]
fn a_deletion_after_a_move_holds_with_new_dots() {
    let run = move_then_delete(dot_date(MoveRule::AsWritten));
    assert_eq!(broken(&run).came_back, vec![(B, X)]);
    for moves in [
        MoveRule::NewDots,
        MoveRule::NewDotsOnEntry,
        MoveRule::SourceVector,
    ] {
        let run = move_then_delete(dot_date(moves));
        assert_eq!(broken(&run).came_back, vec![], "{moves:?}");
        assert!(!run.world.device(B).items.contains_key(&X), "{moves:?}");
    }
}

// M2は、項目の日付では、行って戻る移動と編集で、2台が同じ日付の位置を互いに付け直し続け、止まらない。
#[test]
fn m2_by_the_item_date_never_settles_a_move_back_against_an_edit() {
    let setup = Setup {
        rules: FIXED,
        dates: ItemDate,
        moves: MoveRule::NewDotsOnEntry,
        pairs: PairRule::FirstOnly,
    };
    let run = move_there_and_back(setup, true);
    assert!(broken(&run).endless);
    let run = move_there_and_back(dot_date(MoveRule::NewDotsOnEntry), true);
    assert!(!broken(&run).endless);
}
