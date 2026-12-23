//! The real core against a stand-in shell, in every order of the events of a small scenario,
//! and in orders picked by seeds for longer ones (#1658, ADR 106 decision 2).
//!
//! See `README.md` in this folder for what is checked, how to run the long runs, and the holes
//! of main that the runs find.
//!
//! Each test below lists the holes of main it finds, by the issue that tells of them. When a
//! hole is fixed, the test fails: take the issue out of its list.

mod driver;
mod reference;
mod world;

use driver::{by_seed, every_order, seeded, Found, Run, Scenario};
use std::collections::BTreeSet;
use world::Act::{self, *};
use world::{Bounds, Broken, Held, Overtaken};

const TWO: &[(&str, &str)] = &[("a", "A"), ("b", "B")];
const THREE: &[(&str, &str)] = &[("a", "A"), ("b", "B"), ("c", "C")];

/// The real bound: the user types faster than the auto-save, and the server gets and answers
/// the requests in the order the core sent them. Every shell sends the requests one at a
/// time, in one line (`client_core_api::policy::InOrder`, ADR 052).
const IN_ORDER: Bounds = Bounds {
    timers_at_the_end: true,
    arrive_in_order: true,
    late_blur: false,
    move_blur: false,
    save_last: false,
    redraw_blur: false,
    overtaken: Overtaken::First,
    held: Held::Drawn,
};

/// A wide bound: as `IN_ORDER`, but the requests may reach the server in any order. No real
/// shell does this (ADR 052). A hole found only here is not a hole of the real shells.
const ANY_ORDER: Bounds = Bounds {
    timers_at_the_end: true,
    arrive_in_order: false,
    late_blur: false,
    move_blur: false,
    save_last: false,
    redraw_blur: false,
    overtaken: Overtaken::First,
    held: Held::Drawn,
};

/// As `IN_ORDER`, but the blur of the field a click leaves may reach the core at any later
/// time.
const LATE_BLUR: Bounds = Bounds {
    timers_at_the_end: true,
    arrive_in_order: true,
    late_blur: true,
    move_blur: false,
    save_last: false,
    redraw_blur: false,
    overtaken: Overtaken::First,
    held: Held::Drawn,
};

/// The candidate reported on 2026-12-05: a view drawn late moves the field back to an item the
/// user left.
const LATE_VIEW: &str = "new: a late view moves the field";

fn two(acts: Vec<Act>, may_fail: &'static [&'static str], bounds: Bounds) -> Scenario {
    Scenario {
        items: TWO,
        start: "a",
        acts,
        may_fail,
        bounds,
    }
}

fn letters(text: &str) -> Vec<Act> {
    text.chars().map(Letter).collect()
}

/// Runs every order of the scenario, and checks that the runs end and that they find the holes
/// `known` and no other.
fn every_order_finds(case: &Scenario, limit: usize, known: &[&str]) -> Found {
    let found = every_order(case, limit);
    assert!(found.complete, "more than {limit} orders");
    assert_eq!(found.causes(), known, "{}", found.report());
    found
}

// 同じ種で回すと、届けた出来事も、コアの要求も、結果も、同じになる。
#[test]
fn the_same_seed_gives_the_same_run() {
    let case = two(
        vec![Letter('x'), MoveDown, Enter, Letter('y')],
        &[],
        ANY_ORDER,
    );
    for seed in 1..=10 {
        assert_eq!(by_seed(&case, seed), by_seed(&case, seed), "seed {seed}");
    }
}

// すべての順を2回並べると、同じ数の順と、同じ穴が、同じ回で見つかる。
#[test]
fn every_order_twice_gives_the_same_orders_and_holes() {
    let case = two(vec![Letter('x'), Down, Letter('y')], &[], IN_ORDER);
    let once = every_order(&case, 1_000);
    let again = every_order(&case, 1_000);
    assert_eq!(once.runs, again.runs);
    assert_eq!(once.report(), again.report());
}

// 種で回した数（決まりが破れた回、穴ごとの回、決まりごとの回）は、種ごとに1回ずつ回して数えた数と等しい。
#[test]
fn the_counts_of_seeded_runs_equal_the_counts_of_the_runs_one_by_one() {
    let case = two(vec![Letter('x'), Down], &["UpdateItem"], IN_ORDER);
    let found = seeded(&case, 1, 50);
    let runs: Vec<Run> = (1..=50).map(|seed| by_seed(&case, seed)).collect();
    let runs_where = |broke: &dyn Fn(&Run) -> bool| runs.iter().filter(|run| broke(run)).count();
    assert!(found.broken_runs > 0);
    assert_eq!(found.broken_runs, runs_where(&|run| !run.broken.is_empty()));
    for (cause_of, count) in &found.by_cause {
        let by_hand = runs_where(&|run| {
            (run.broken.iter()).any(|(rule, _)| driver::cause(rule, run) == *cause_of)
        });
        assert_eq!(*count, by_hand, "{cause_of}");
    }
    for (rule, count) in &found.by_rule {
        let by_hand = runs_where(&|run| run.broken.iter().any(|(broken, _)| broken == rule));
        assert_eq!(*count, by_hand, "{rule:?}");
    }
    // Every cause and every rule that broke is counted, not only those the counts name
    let causes_by_hand: BTreeSet<&str> = (runs.iter())
        .flat_map(|run| (run.broken.iter()).map(move |(rule, _)| driver::cause(rule, run)))
        .collect();
    let rules_by_hand: BTreeSet<&Broken> = (runs.iter())
        .flat_map(|run| run.broken.iter().map(|(rule, _)| rule))
        .collect();
    assert_eq!(
        found.by_cause.keys().cloned().collect::<BTreeSet<_>>(),
        causes_by_hand
    );
    assert_eq!(found.by_rule.keys().collect::<BTreeSet<_>>(), rules_by_hand);
    assert_eq!(
        found.by_cause.keys().cloned().collect::<Vec<_>>(),
        found.causes()
    );
}

// 1つの項目に打つだけなら、どの順で届いても、どの決まりも破れない。
#[test]
fn typing_into_one_item_breaks_no_rule_in_any_order() {
    let found = every_order_finds(&two(letters("xyz"), &[], IN_ORDER), 1_000, &[]);
    assert!(found.runs > 10);
}

// Enterのあとに打った文字は、どの順で届いても、新しい項目に入る（#1610の形は、今のmainでは出ない）。
#[test]
fn letters_typed_after_enter_go_into_the_new_item_in_any_order() {
    let case = two(vec![Letter('x'), Enter, Letter('y')], &[], IN_ORDER);
    every_order_finds(&case, 2_000, &[]);
}

// 打った項目から下の矢印で出て打った文字は、どの順で届いても、下の項目に入る（矢印がすぐに編集を移すので、#1670は出ない。ADR 120、決定5）。
#[test]
fn letters_typed_after_an_arrow_from_a_typed_item_go_into_the_item_below_in_any_order() {
    let case = two(vec![Letter('x'), Down, Letter('y')], &[], IN_ORDER);
    every_order_finds(&case, 1_000, &[]);
}

// 打った項目を出て、保存の答えの前に戻ると、どの順で届いても、その項目は編集中のままである（#1699で直った）。
#[test]
fn an_item_clicked_again_before_its_save_returns_stays_edited_in_any_order() {
    let case = two(vec![Letter('x'), Click("b"), Click("a")], &[], IN_ORDER);
    every_order_finds(&case, 2_000, &[]);
}

// 打った項目を矢印で出て、その保存が断られても、打った文は失われない（mainでは#1696で落ちる）。矢印がすぐに編集を移すので、断られた項目は、クリックで出たときと同じく、保存待ちのまま残る（ADR 120、決定5と10。失敗の扱いは#1696で決める）。
#[test]
fn the_text_of_an_item_left_is_kept_when_its_save_is_refused_in_any_order() {
    let case = two(vec![Letter('x'), Down], &["UpdateItem"], IN_ORDER);
    every_order_finds(
        &case,
        1_000,
        &["#1696", "#1696: a refused save leaves its item awaiting"],
    );
}

// 打った項目を出て、その保存が届く前に取り消しても、種で選んだどの順でも、サーバーは見えている本文を持ち、取り消した項目だけが編集中である（mainでは#1697と#1737で落ちる。#1737は、矢印がすぐに編集を移すので出ない）。
#[test]
fn an_undo_while_the_save_of_the_item_left_is_on_its_way_leaves_the_server_with_the_shown_text_in_seeded_orders(
) {
    let found = seeded(&undo_while_the_save_is_on_its_way(), 1, 200);
    assert_eq!(found.causes(), UNDO_HOLES, "{}", found.report());
}

// 打った項目を出て、その保存が届く前に取り消しても、どの順で届いても、サーバーは見えている本文を持ち、取り消した項目だけが編集中である（mainでは#1697と#1737で落ちる。#1737は、矢印がすぐに編集を移すので出ない）。
#[test]
#[ignore = "long: about 30s; run with --ignored"]
fn an_undo_while_the_save_of_the_item_left_is_on_its_way_leaves_the_server_with_the_shown_text_in_any_order(
) {
    every_order_finds(&undo_while_the_save_is_on_its_way(), 20_000, UNDO_HOLES);
}

const UNDO_HOLES: &[&str] = &["#1697"];

/// The save of the item left may reach the server after the undo: a wide bound.
fn undo_while_the_save_is_on_its_way() -> Scenario {
    two(vec![Letter('x'), Down, Undo], &[], ANY_ORDER)
}

// 項目を動かす間に押したEnterと文字は、種で選んだどの順でも、新しい項目に入る（#1610と#1636の形は、今のmainでは出ない）。
#[test]
fn enter_and_a_letter_typed_while_an_item_moves_go_into_a_new_item_in_seeded_orders() {
    let case = two(vec![MoveDown, Enter, Letter('y')], &[], IN_ORDER);
    let found = seeded(&case, 1, 100);
    assert_eq!(found.causes(), [] as [&str; 0], "{}", found.report());
}

// 長い筋書きを、種で選んだ順で回すと、知っている穴と、報告した候補のほかは見つからない。
#[test]
#[ignore = "long: about a minute; run with --ignored"]
fn long_scenarios_in_seeded_orders_find_no_hole_beyond_the_known_ones() {
    const REPORTED: &[&str] = &[LATE_VIEW, "new: saves overtake"];
    let lists = long_lists();
    let mut unknown = Vec::new();
    for acts in lists {
        for bounds in [IN_ORDER, ANY_ORDER, Bounds::default()] {
            let case = Scenario {
                items: THREE,
                start: "b",
                acts: acts.clone(),
                may_fail: &[],
                bounds,
            };
            let found = seeded(&case, 1, 1_500);
            println!("{acts:?}: {:?}", found.causes());
            for cause in found.causes() {
                if cause.starts_with("new") && !REPORTED.contains(&cause) {
                    unknown.push(found.report());
                }
            }
        }
    }
    assert!(unknown.is_empty(), "{}", unknown.join("\n"));
}

// 打った項目を出て、戻り、入力欄の外をクリックすると、種で選んだどの順でも、どの項目も編集中のまま残らない（mainでは遅れたviewで落ちる）。
#[test]
fn no_item_stays_edited_after_a_click_outside_in_seeded_orders() {
    let found = seeded(&click_back_and_outside(), 1, 300);
    assert_eq!(found.causes(), CLICK_OUTSIDE_HOLES, "{}", found.report());
}

// 打った項目を出て、戻り、入力欄の外をクリックすると、どの順で届いても、どの項目も編集中のまま残らない（mainでは遅れたviewで落ちる）。
#[test]
#[ignore = "long: about 30s; run with --ignored"]
fn no_item_stays_edited_after_a_click_outside_in_any_order() {
    every_order_finds(&click_back_and_outside(), 20_000, CLICK_OUTSIDE_HOLES);
}

const CLICK_OUTSIDE_HOLES: &[&str] = &[LATE_VIEW];

/// The longer scenarios: three items, five acts, from the middle item.
fn long_lists() -> Vec<Vec<Act>> {
    vec![
        vec![Letter('x'), Enter, Letter('y'), Down, Letter('z')],
        vec![Letter('x'), Up, Letter('y'), Enter, Letter('z')],
        vec![Enter, Enter, Letter('y'), BackspaceAtStart, Letter('z')],
        vec![
            Letter('x'),
            Click("c"),
            Letter('y'),
            Click("a"),
            Letter('z'),
        ],
        vec![Letter('x'), MoveDown, Letter('y'), Up, Letter('z')],
        vec![Letter('x'), Down, Undo, Letter('y'), Enter],
    ]
}

fn click_back_and_outside() -> Scenario {
    two(
        vec![Letter('x'), Click("b"), Click("a"), ClickOutside],
        &[],
        IN_ORDER,
    )
}

/// Every scenario of the tests above, with its bound: what a branch with a fix is measured by.
fn every_scenario() -> Vec<(&'static str, Scenario, Option<u64>)> {
    vec![
        ("letters only", two(letters("xyz"), &[], IN_ORDER), None),
        (
            "x Enter y",
            two(vec![Letter('x'), Enter, Letter('y')], &[], IN_ORDER),
            None,
        ),
        (
            "x Down y",
            two(vec![Letter('x'), Down, Letter('y')], &[], IN_ORDER),
            None,
        ),
        (
            "x click b, a",
            two(vec![Letter('x'), Click("b"), Click("a")], &[], IN_ORDER),
            None,
        ),
        ("x click b, a, outside", click_back_and_outside(), None),
        (
            "x Down, refused",
            two(vec![Letter('x'), Down], &["UpdateItem"], IN_ORDER),
            None,
        ),
        (
            "x Down undo",
            two(vec![Letter('x'), Down, Undo], &[], ANY_ORDER),
            None,
        ),
        (
            "x Down undo, in order",
            two(vec![Letter('x'), Down, Undo], &[], IN_ORDER),
            None,
        ),
        (
            "move Enter y",
            two(vec![MoveDown, Enter, Letter('y')], &[], IN_ORDER),
            Some(100),
        ),
        (
            "move undo y",
            two(vec![MoveDown, Undo, Letter('y')], &[], IN_ORDER),
            Some(20),
        ),
        (
            "x click b, outside",
            two(vec![Letter('x'), Click("b"), ClickOutside], &[], IN_ORDER),
            None,
        ),
        (
            "x click b, y, click a, outside",
            two(
                vec![
                    Letter('x'),
                    Click("b"),
                    Letter('y'),
                    Click("a"),
                    ClickOutside,
                ],
                &[],
                IN_ORDER,
            ),
            Some(3000),
        ),
        // The holes the reviews of #1699 found, with the blur of a click late
        (
            "x click b, a, outside, late blur",
            two(
                vec![Letter('x'), Click("b"), Click("a"), ClickOutside],
                &[],
                LATE_BLUR,
            ),
            Some(3000),
        ),
        (
            "x click b, a, move, outside, late blur",
            two(
                vec![Letter('x'), Click("b"), Click("a"), MoveDown, ClickOutside],
                &[],
                LATE_BLUR,
            ),
            Some(3000),
        ),
        (
            "x click b, a, move, outside, late blur, move blur",
            two(
                vec![Letter('x'), Click("b"), Click("a"), MoveDown, ClickOutside],
                &[],
                Bounds {
                    move_blur: true,
                    ..LATE_BLUR
                },
            ),
            Some(3000),
        ),
        // The answers may come in any order: the save of a may come last
        (
            "x click b, a, move, outside, any order, late blur, move blur",
            two(
                vec![Letter('x'), Click("b"), Click("a"), MoveDown, ClickOutside],
                &[],
                Bounds {
                    arrive_in_order: false,
                    move_blur: true,
                    ..LATE_BLUR
                },
            ),
            Some(5000),
        ),
        (
            "x click b, a, move, outside, save last, late blur, move blur",
            two(
                vec![Letter('x'), Click("b"), Click("a"), MoveDown, ClickOutside],
                &[],
                Bounds {
                    arrive_in_order: false,
                    move_blur: true,
                    save_last: true,
                    ..LATE_BLUR
                },
            ),
            Some(3000),
        ),
        (
            "x click b, y, save last, late blur, move blur",
            two(
                vec![Letter('x'), Click("b"), Letter('y')],
                &[],
                Bounds {
                    arrive_in_order: false,
                    move_blur: true,
                    save_last: true,
                    ..LATE_BLUR
                },
            ),
            Some(3000),
        ),
        (
            "x click b, y, save last, late blur, redraw blur",
            two(
                vec![Letter('x'), Click("b"), Letter('y')],
                &[],
                Bounds {
                    arrive_in_order: false,
                    redraw_blur: true,
                    save_last: true,
                    ..LATE_BLUR
                },
            ),
            Some(3000),
        ),
        (
            "x click b, y, any order, late blur, move blur",
            two(
                vec![Letter('x'), Click("b"), Letter('y')],
                &[],
                Bounds {
                    arrive_in_order: false,
                    move_blur: true,
                    ..LATE_BLUR
                },
            ),
            Some(3000),
        ),
        (
            "x Enter, click a, y, move blur",
            two(
                vec![Letter('x'), Enter, Click("a"), Letter('y')],
                &[],
                Bounds {
                    move_blur: true,
                    ..LATE_BLUR
                },
            ),
            Some(3000),
        ),
        // L6 of the review of #1706: the user selects items while the keys are held
        (
            "Enter ShiftUp x",
            two(vec![Enter, ShiftUp, Letter('x')], &[], IN_ORDER),
            Some(300),
        ),
        // The keys go nowhere once the items are selected; the user goes on typing after it
        (
            "Enter ShiftUp x, click a, y z",
            two(
                vec![
                    Enter,
                    ShiftUp,
                    Letter('x'),
                    Click("a"),
                    Letter('y'),
                    Letter('z'),
                ],
                &[],
                IN_ORDER,
            ),
            Some(1000),
        ),
        // Two orders before the first field takes the keyboard: the second overtakes it
        (
            "Enter Enter y",
            two(vec![Enter, Enter, Letter('y')], &[], IN_ORDER),
            Some(1000),
        ),
        (
            "Enter y, click b, z",
            two(
                vec![Enter, Letter('y'), Click("b"), Letter('z')],
                &[],
                IN_ORDER,
            ),
            Some(1000),
        ),
        // The shapes of the review of #1646 (中1, 中2, 中3)
        (
            "Enter x, click b, y",
            two(
                vec![Enter, Letter('x'), Click("b"), Letter('y')],
                &[],
                IN_ORDER,
            ),
            Some(300),
        ),
        (
            "Enter Up x",
            two(vec![Enter, Up, Letter('x')], &[], IN_ORDER),
            Some(300),
        ),
        (
            "Enter, Backspace at start, y",
            two(vec![Enter, BackspaceAtStart, Letter('y')], &[], IN_ORDER),
            Some(300),
        ),
        // The keys of a selection while the save of the item left is on its way (ADR 120, 10)
        (
            "x ShiftUp undo",
            two(vec![Letter('x'), ShiftUp, Undo], &[], IN_ORDER),
            None,
        ),
        (
            "x ShiftUp move",
            two(vec![Letter('x'), ShiftUp, MoveDown], &[], IN_ORDER),
            None,
        ),
        (
            "x ShiftUp delete",
            two(vec![Letter('x'), ShiftUp, Delete], &[], IN_ORDER),
            None,
        ),
    ]
}

// 筋書きごとに、見つかった穴と、最初の回と、並べた数と時間を出す。直しのブランチを測るのに使う。
#[test]
#[ignore = "prints; run with --ignored --nocapture"]
fn print_the_holes_of_every_scenario() {
    let modes = match std::env::var("SIS_OVERTAKEN").as_deref() {
        Ok("all") => vec![
            Overtaken::First,
            Overtaken::Never,
            Overtaken::After,
            Overtaken::Drop,
            Overtaken::LettersOnly,
        ],
        Ok("never") => vec![Overtaken::Never],
        Ok("after") => vec![Overtaken::After],
        Ok("drop") => vec![Overtaken::Drop],
        Ok("letters") => vec![Overtaken::LettersOnly],
        _ => vec![Overtaken::First],
    };
    // SIS_LONG: the longer scenarios too, in the real bound, by 1500 seeds
    let mut scenarios = every_scenario();
    if std::env::var("SIS_LONG").is_ok() {
        for acts in long_lists() {
            let name: &'static str = format!("long {acts:?}").leak();
            let case = Scenario {
                items: THREE,
                start: "b",
                acts,
                may_fail: &[],
                bounds: IN_ORDER,
            };
            scenarios.push((name, case, Some(1_500)));
        }
    }
    for mode in modes {
        println!("MODE {mode:?}");
        for (name, mut case, seeds) in scenarios.iter().map(|(n, c, s)| (*n, c.clone(), *s)) {
            case.bounds.overtaken = mode;
            // SIS_HELD: until when the shell gives keys after it gave one (#1716)
            match std::env::var("SIS_HELD").as_deref() {
                Ok("counted") => case.bounds.held = Held::Counted,
                Ok("returned") => case.bounds.held = Held::Returned,
                _ => {}
            }
            // SIS_ONLY: the scenarios whose name has one of the words, split by "|"
            if let Ok(only) = std::env::var("SIS_ONLY") {
                if !only.split('|').any(|word| name.contains(word)) {
                    continue;
                }
            }
            // SIS_SEEDS: at least this many seeds for a scenario run by seeds
            let at_least = std::env::var("SIS_SEEDS").ok().and_then(|n| n.parse().ok());
            let seeds = seeds.map(|n| at_least.map_or(n, |m: u64| n.max(m)));
            let start = std::time::Instant::now();
            let found = match seeds {
                None => every_order(&case, 20_000),
                Some(n) => seeded(&case, 1, n),
            };
            println!(
                "SCENARIO {name} | {} {}{} | {:?} | {}",
                if seeds.is_some() { "seeds" } else { "orders" },
                found.runs,
                if found.complete { "" } else { " (did not end)" },
                start.elapsed(),
                found.counts()
            );
            println!("{}", found.report());
            // Every order did not end: the seeds still tell what a branch changes
            if !found.complete {
                let start = std::time::Instant::now();
                let found = seeded(&case, 1, 3000);
                println!(
                    "SCENARIO {name} | seeds 3000 (orders did not end) | {:?} | {}",
                    start.elapsed(),
                    found.counts()
                );
                println!("{}", found.report());
            }
        }
    }
}
