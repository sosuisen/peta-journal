//! More than one sync-info file paired with the page file (issue #1797), under the variants of
//! `PairRule`: P0 reads the first only, P1 joins the vectors, P2 merges each as a version. Every
//! scenario runs with M2 (`MoveRule::NewDotsOnEntry`), the fixed case 3 and the dates of the dots.

mod scenarios;

use scenarios::moves::{Setup, code, every_move_scenario};
use scenarios::pairs::every_pair_scenario;
use scenarios::*;
use sync_model::rules::DateSource::DotDate;
use sync_model::rules::{MoveRule, PairRule};

/// The variants, P0 to P2.
const PAIR_RULES: [PairRule; 3] = [
    PairRule::FirstOnly,
    PairRule::JoinVectors,
    PairRule::EachAsVersion,
];

fn setup(pairs: PairRule) -> Setup {
    Setup {
        rules: FIXED,
        dates: DotDate,
        moves: MoveRule::NewDotsOnEntry,
        pairs,
    }
}

/// Every scenario of the cross-page move, then the scenarios of paired files.
fn every_scenario(pairs: PairRule) -> Vec<(&'static str, Run)> {
    let mut runs = every_move_scenario(setup(pairs));
    runs.extend(every_pair_scenario(setup(pairs)));
    runs
}

/// Per scenario, the codes of P0, P1 and P2.
fn matrix() -> Vec<String> {
    let runs = PAIR_RULES.map(every_scenario);
    (0..runs[0].len())
        .map(|index| {
            let codes: Vec<String> = runs.iter().map(|runs| code(&runs[index].1)).collect();
            format!("{} | {}", runs[0][index].0, codes.join(" "))
        })
        .collect()
}

/// The matrix: `scenario | P0 P1 P2`, in the codes of `scenarios::moves::code`.
const EXPECTED: &str = "
counterexample 1 | - - -
counterexample 1, concurrent edit | S - -
review 5-1 (#1796) | S - -
review 5-1 (#1796), timeout | RSO RO RO
review 2-2 | - - -
review 3-2 | S - -
review 3-2 reverse | - - -
review 3-2 reverse, clock behind | - - -
review 2-3, left page first | - - -
review 4-F8, target page first | - - -
review 4-F2, move then delete | O O O
review 1-4, target first | - - -
review 1-4, target first, clock ahead | - - -
review 5-5 | S - -
there and back | O O O
there and back, edit | SO O O
two moves | S - -
move and delete | CSO CO CO
plain move, left first | O O O
plain move, target first | - - -
carried dot | - - -
concurrent deletes | S - -
concurrent adds | - - -
later edit after an unseen dot | S S S
third device sees one paired file first | - - -
";

// 組になる同期情報のファイルの扱いごとに、各場面で何が壊れるかは、表のとおりである。
#[test]
fn every_scenario_breaks_what_the_pair_matrix_says() {
    let actual = matrix();
    let expected: Vec<&str> = EXPECTED.trim().lines().collect();
    assert_eq!(actual, expected);
}

// 見ていないドットを持つファイルと組になったあとの編集は、どの扱いでも失われず、消した項目も戻らず、ベクトルだけがそろわない。
#[test]
fn a_later_edit_after_an_unseen_dot_keeps_every_value() {
    for pairs in PAIR_RULES {
        let run = scenarios::pairs::later_edit_after_an_unseen_dot(setup(pairs));
        let broken = broken(&run);
        assert!(
            broken.lost.is_empty() && broken.came_back.is_empty(),
            "{pairs:?}"
        );
        assert!(!broken.values_differ, "{pairs:?}");
        for device in [A, B] {
            let items = &run.world.device(device).items;
            assert_eq!(items[&X].body, run.value("later"), "{pairs:?}");
            assert!(!items.contains_key(&Z), "{pairs:?}");
        }
    }
}

// 同じ中身のページのファイルを2台が書き出すと、P0ではベクトルがそろわず、P1とP2ではそろう。
#[test]
fn joined_vectors_converge_after_concurrent_deletes() {
    let codes = PAIR_RULES.map(|pairs| code(&scenarios::pairs::concurrent_deletes(setup(pairs))));
    assert_eq!(codes, ["S", "-", "-"]);
}
