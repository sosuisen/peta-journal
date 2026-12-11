//! Picks the deliverable events one by one: every order for a small scenario, or the orders a
//! seed picks for a longer one. The state of the core cannot be copied, so each run starts the
//! world again and follows the picks so far.

use super::world::{
    Act, Bounds, Broken, Step, World, CLICKED_IN_HOLD, CURSOR_BACK, DROPPED, ELSEWHERE,
    HANDED_BACK_LATE, HELD_AGAIN, KEYS_TO_CLICKED, LET_GO, MOVED_AWAY, NAMED_GIVEN_BACK,
    OVERTAKEN_KEYS, REFOCUSED, SHELL_DROPPED, SHELL_STILL_GIVING, STALE_ANSWER,
};
use std::collections::{BTreeMap, BTreeSet};

/// What a test runs: the items `(id, body)` on the page, the item edited at the start, the acts
/// of the user, and the operations the server may refuse.
#[derive(Clone)]
pub struct Scenario {
    pub items: &'static [(&'static str, &'static str)],
    pub start: &'static str,
    pub acts: Vec<Act>,
    pub may_fail: &'static [&'static str],
    pub bounds: Bounds,
}

/// The steps of one run, as the indices picked among the steps offered.
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub picks: Vec<usize>,
    offered: Vec<usize>,
    pub trace: Vec<String>,
    pub broken: Vec<(Broken, String)>,
    pub bodies: Vec<String>,
}

/// The first run that broke each rule, how many runs it took to find it, and in how many of
/// the runs each rule broke.
#[derive(Default)]
pub struct Found {
    pub runs: usize,
    pub complete: bool,
    /// Keyed by the cause, as `cause` names it.
    pub first: BTreeMap<&'static str, (usize, Run)>,
    /// The runs that broke a rule or more.
    pub broken_runs: usize,
    /// The runs in which a rule broke from each cause, keyed as `first`.
    pub by_cause: BTreeMap<&'static str, usize>,
    /// The runs in which each rule broke.
    pub by_rule: BTreeMap<Broken, usize>,
}

/// The user selected items while keys were held, and the keys pull the edit back (L6 of the
/// review of #1706).
pub const L6: &str = "L6: keys held over a selection pull the edit back";
/// A click while the core holds keys: the keys typed after it go with the order of the edit
/// that moves, not to the item clicked (review of the one rule, #1704).
pub const CLICK_IN_HOLD: &str = "click in hold: keys after the click follow the move";
/// Rule (c) broken with none of the marks of the holes above. #1695 was named here until
/// #1699 fixed it; what is left of it shows with an undo, as #1737.
pub const FOCUS_WITHOUT_EDIT: &str = "(c) the core does not edit the item of the field";
/// A line of a trace: the user selects items.
const SELECTED: &str = "user: ShiftUp";
/// A line of a trace: the user undoes.
const UNDONE: &str = "user: Undo";

/// What a broken rule of a run comes from, by the issue of the known hole whose mark the
/// trace has; "new: ..." when it has none of them.
pub fn cause(rule: &Broken, run: &Run) -> &'static str {
    let has = |mark: &str| run.trace.iter().any(|line| line.contains(mark));
    match rule {
        Broken::OrderWithoutNumber => "#1700",
        _ if has(STALE_ANSWER) => "中1: a stale answer sends the edit back",
        Broken::EditedAfterOutside | Broken::FocusWithoutEdit | Broken::LeftOpen
            if has(SELECTED) =>
        {
            L6
        }
        Broken::StillHolding if has(SHELL_STILL_GIVING) => "(h) the shell still gives keys",
        // The keys typed after the click go with the order of the move, to the item it made
        Broken::Letters | Broken::FocusWithoutEdit | Broken::LeftOpen
            if has(CLICKED_IN_HOLD) && has(ELSEWHERE) && !has(KEYS_TO_CLICKED) =>
        {
            CLICK_IN_HOLD
        }
        Broken::FocusWithoutEdit | Broken::LeftOpen if has(MOVED_AWAY) || has(REFOCUSED) => {
            "new: a late view moves the field"
        }
        Broken::FocusWithoutEdit | Broken::LeftOpen if has(ELSEWHERE) && has(NAMED_GIVEN_BACK) => {
            "#1704"
        }
        Broken::FocusWithoutEdit | Broken::LeftOpen if has(ELSEWHERE) => "#1670",
        // The save answered after the undo moves the edit to the item below (#1737)
        Broken::FocusWithoutEdit | Broken::LeftOpen if has(UNDONE) => "#1737",
        Broken::FocusWithoutEdit => FOCUS_WITHOUT_EDIT,
        Broken::Letters if has(DROPPED) => "#1610",
        Broken::Letters if has(LET_GO) => "#1613",
        Broken::Letters if has(SELECTED) && !has(HANDED_BACK_LATE) => L6,
        Broken::Letters if has(MOVED_AWAY) => "new: a late view moves the field",
        Broken::Letters if has(ELSEWHERE) && has(NAMED_GIVEN_BACK) => "#1704",
        Broken::Letters if has(ELSEWHERE) => "#1670",
        Broken::ServerDiffers if has("server refuses") => "#1696",
        Broken::ServerDiffers if has(UNDONE) => "#1697",
        Broken::Letters if has(HANDED_BACK_LATE) && !has(KEYS_TO_CLICKED) => "#1716",
        Broken::Letters | Broken::ServerDiffers if has(NAMED_GIVEN_BACK) => "#1636",
        Broken::Letters if has(CURSOR_BACK) => "new: an order puts the cursor back",
        Broken::Letters if has(SHELL_DROPPED) => {
            "#1702: the shell drops keys of an overtaken order"
        }
        Broken::Letters if has(OVERTAKEN_KEYS) => "model: keys of an overtaken order",
        Broken::Letters if has(KEYS_TO_CLICKED) => "3a: held keys go to the item clicked",
        Broken::Letters if has(HELD_AGAIN) => "model: a given-back key held again",
        Broken::Letters => "new: letters",
        Broken::ServerDiffers => "new: saves overtake",
        Broken::StillHolding if has(NAMED_GIVEN_BACK) => "#1636",
        Broken::StillHolding => "new: still holding",
        // The refused save is not answered: its item awaits it, and stays edited (ADR 120, 10)
        Broken::LeftOpen if has("server refuses") => {
            "#1696: a refused save leaves its item awaiting"
        }
        Broken::LeftOpen => "(f) an item left stays edited",
        // Only a field given back after the click outside explains an item still edited
        Broken::EditedAfterOutside if has(REFOCUSED) => "new: a late view moves the field",
        Broken::EditedAfterOutside => "(g) an item stays edited after a click outside",
    }
}

impl Found {
    pub fn causes(&self) -> Vec<&'static str> {
        self.first.keys().cloned().collect()
    }

    /// One line of counts: the runs that broke a rule, then, for each cause, the runs that
    /// broke a rule from it and the first of them, then the runs that broke each rule.
    pub fn counts(&self) -> String {
        let causes: Vec<String> = (self.by_cause.iter())
            .map(|(cause_of, count)| {
                let at = self.first.get(cause_of).map_or(0, |(at, _)| *at);
                format!("{cause_of} in {count} (first at {at})")
            })
            .collect();
        let rules: Vec<String> = (self.by_rule.iter())
            .map(|(rule, count)| format!("{rule:?} {count}"))
            .collect();
        format!(
            "broken in {} of {} | {} | rules: {}",
            self.broken_runs,
            self.runs,
            causes.join(", "),
            rules.join(", ")
        )
    }

    /// The first failing run of each rule, for a failing test.
    pub fn report(&self) -> String {
        let mut text = String::new();
        for (cause_of, (at, run)) in &self.first {
            text.push_str(&format!(
                "\n{cause_of}, first at run {at} of {}: {}\npicks {:?}\n  {}\n",
                self.runs,
                run.broken
                    .iter()
                    .filter(|(rule, _)| cause(rule, run) == *cause_of)
                    .map(|(rule, m)| format!("{rule:?}: {m}"))
                    .next()
                    .unwrap_or_default(),
                run.picks,
                run.trace.join("\n  ")
            ));
        }
        text
    }
}

/// Runs the world once, following `picks` and then `pick` for the steps after them.
pub fn run(scenario: &Scenario, picks: &[usize], mut pick: impl FnMut(usize) -> usize) -> Run {
    let mut world = World::new(
        scenario.items,
        scenario.start,
        &scenario.acts,
        scenario.may_fail,
    );
    world.bounds = scenario.bounds;
    let mut taken = Vec::new();
    let mut offered = Vec::new();
    loop {
        let steps: Vec<Step> = world.steps();
        if steps.is_empty() {
            break;
        }
        assert!(
            taken.len() < 400,
            "a run of more than 400 steps, picks {taken:?}, ending:\n  {}",
            world.trace[world.trace.len().saturating_sub(40)..].join("\n  ")
        );
        let n = match picks.get(taken.len()) {
            Some(&n) => {
                assert!(
                    n < steps.len(),
                    "the same picks offer other steps: the run is not deterministic"
                );
                n
            }
            None => pick(steps.len()),
        };
        taken.push(n);
        offered.push(steps.len());
        world.deliver(&steps[n]);
    }
    world.check_the_end();
    Run {
        picks: taken,
        offered,
        bodies: world.bodies(),
        trace: world.trace,
        broken: world.broken,
    }
}

/// Runs every order of the scenario, depth first, up to `limit` runs.
pub fn every_order(scenario: &Scenario, limit: usize) -> Found {
    let mut found = Found::default();
    let mut picks: Vec<usize> = Vec::new();
    while found.runs < limit {
        let one = run(scenario, &picks, |_| 0);
        found.runs += 1;
        note(&mut found, &one);
        // The next order: the last step that offered more than the one taken takes the next one
        let Some(depth) = (0..one.picks.len())
            .rev()
            .find(|&d| one.picks[d] + 1 < one.offered[d])
        else {
            found.complete = true;
            break;
        };
        picks = one.picks[..depth].to_vec();
        picks.push(one.picks[depth] + 1);
    }
    found
}

/// Runs `runs` orders picked by the seeds `first..first + runs`.
pub fn seeded(scenario: &Scenario, first: u64, runs: u64) -> Found {
    let mut found = Found {
        complete: true,
        ..Found::default()
    };
    for seed in first..first + runs {
        let one = by_seed(scenario, seed);
        found.runs += 1;
        note(&mut found, &one);
    }
    found
}

pub fn by_seed(scenario: &Scenario, seed: u64) -> Run {
    let mut rng = Rng::new(seed);
    run(scenario, &[], |n| rng.below(n))
}

fn note(found: &mut Found, one: &Run) {
    for (rule, _) in &one.broken {
        found
            .first
            .entry(cause(rule, one))
            .or_insert_with(|| (found.runs, one.clone()));
    }
    // A run counts once for a cause or a rule, however often it broke it
    let causes: BTreeSet<&'static str> = (one.broken.iter())
        .map(|(rule, _)| cause(rule, one))
        .collect();
    let rules: BTreeSet<&Broken> = one.broken.iter().map(|(rule, _)| rule).collect();
    if !rules.is_empty() {
        found.broken_runs += 1;
    }
    for cause_of in causes {
        *found.by_cause.entry(cause_of).or_default() += 1;
    }
    for rule in rules {
        *found.by_rule.entry(rule.clone()).or_default() += 1;
    }
}

/// A small generator with a seed (xorshift64*), so that a seed gives the same run on every
/// machine.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    pub fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33) as usize % n
    }
}

mod tests {
    use super::*;

    fn broken_twice(rule: Broken) -> Run {
        Run {
            picks: Vec::new(),
            offered: Vec::new(),
            trace: Vec::new(),
            broken: vec![(rule.clone(), "once".into()), (rule, "again".into())],
            bodies: Vec::new(),
        }
    }

    // 1つの回で同じ決まりが2度破れても、その回は、決まりにも穴にも1回と数える。
    #[test]
    fn a_run_that_breaks_a_rule_twice_counts_once() {
        let run = broken_twice(Broken::Letters);
        let mut found = Found::default();
        note(&mut found, &run);
        found.runs += 1;
        note(&mut found, &run);
        assert_eq!(found.broken_runs, 2);
        assert_eq!(found.by_rule, BTreeMap::from([(Broken::Letters, 2)]));
        let cause_of = cause(&Broken::Letters, &run);
        assert_eq!(found.by_cause, BTreeMap::from([(cause_of, 2)]));
    }
}
