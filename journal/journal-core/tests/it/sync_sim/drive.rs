//! The driver: every order of a small scenario, orders drawn from a seed for long runs, the
//! same events again, and the shortest list of events that still breaks a rule.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Instant;

use super::check::{check, Broken};
use super::events::{on, print, user, Act, Change, Event, Item, Pg};
use super::world::{Setup, Template, World, TICK};

/// What each device does in a scenario, in its order. The driver puts the acts of the
/// devices, their exports and scans, and the ups and downs of the cloud in every order.
#[derive(Clone, Debug)]
pub struct Scenario {
    pub setup: Setup,
    pub scripts: Vec<Vec<Act>>,
    /// The events a run may take before it counts as not coming to rest
    pub bound: usize,
    /// Runs every order, also those that only swap two events that are apart. For the test
    /// that the orders left out give no other end.
    pub every_order: bool,
    /// The runs after which the search stops, though orders are left. It is then no proof
    /// for the scenario, and the report says so.
    pub most_runs: usize,
}

/// One run: its events up to the rest, and the rules it broke
#[derive(Clone, Debug)]
pub struct Run {
    pub events: Vec<Event>,
    pub broken: Vec<Broken>,
    /// What the devices hold at the end, without ids and dates, when the scenario keeps it
    pub end: Option<String>,
}

/// All runs of a scenario: how many, how long they took, and for each sort of broken rule
/// how many runs broke it and the shortest of them
#[derive(Debug, Default)]
pub struct Found {
    pub runs: usize,
    pub seconds: f64,
    /// The orders that were not run to their end, as they only swap events that are apart
    pub same_as_another: usize,
    /// The ends the runs came to, when they are kept (`keep_ends`)
    pub ends: BTreeSet<String>,
    /// The search stopped at `most_runs` with orders left
    pub stopped: bool,
    pub broken: BTreeMap<String, (usize, Run)>,
}

impl Found {
    fn add(&mut self, run: Run) {
        self.runs += 1;
        self.ends.extend(run.end.clone());
        for b in &run.broken {
            let entry = self
                .broken
                .entry(b.kind.clone())
                .or_insert_with(|| (0, run.clone()));
            entry.0 += 1;
            if run.events.len() < entry.1.events.len() {
                entry.1 = run.clone();
            }
        }
    }

    fn join(&mut self, other: Found) {
        self.runs += other.runs;
        self.same_as_another += other.same_as_another;
        self.stopped |= other.stopped;
        self.ends.extend(other.ends);
        for (kind, (count, run)) in other.broken {
            let entry = self.broken.entry(kind).or_insert_with(|| (0, run.clone()));
            entry.0 += count;
            if run.events.len() < entry.1.events.len() {
                entry.1 = run;
            }
        }
    }

    pub fn kinds(&self) -> Vec<&str> {
        self.broken.keys().map(String::as_str).collect()
    }

    /// The count of the runs and, for each sort of broken rule, the shortest run
    pub fn report(&self, name: &str) -> String {
        let mut out = format!(
            "{name}: {} runs in {:.1} s ({} more orders only swap events that are apart){}\n",
            self.runs,
            self.seconds,
            self.same_as_another,
            if self.stopped {
                ", STOPPED with orders left"
            } else {
                ""
            }
        );
        for (kind, (count, run)) in &self.broken {
            let detail = run.broken.iter().find(|b| &b.kind == kind).unwrap();
            out += &format!(
                "  {kind}: {count} runs. The shortest, {} events:\n    {}\n    {}\n",
                run.events.len(),
                print(&run.events).replace('\n', "; "),
                detail.detail.replace('\n', "\n    "),
            );
        }
        out
    }
}

/// Brings the world to rest and holds it against the rules
fn end(mut world: World, came_to_rest: bool) -> Run {
    let events = world.trace.clone();
    let settled = came_to_rest && world.settle();
    Run {
        events,
        broken: check(&world, settled),
        end: Some(world.end()),
    }
}

/// Runs the scenario along the choices given, and along the first choice from there on.
/// `widths` gets how many events there were to choose from at each step.
///
/// Orders that only swap two events that are apart (`World::apart`) give the same end, so
/// one of them is run: an event that was chosen before at a step sleeps in the runs of the
/// later choices of that step, for as long as the events chosen are apart from it. A run
/// that has only sleeping events left is another run in another order, and gives `None`.
pub fn run_along(
    scenario: &Scenario,
    template: &Template,
    choices: &mut Vec<usize>,
    widths: &mut Vec<usize>,
) -> Option<Run> {
    let mut world = template.world();
    let mut done = vec![0; scenario.scripts.len()];
    let mut asleep: Vec<Event> = Vec::new();
    widths.clear();
    let mut came_to_rest = true;
    loop {
        let mut options = Vec::new();
        for (d, script) in scenario.scripts.iter().enumerate() {
            if let Some(act) = script.get(done[d]) {
                options.push((on(d, act.clone()), true));
            }
        }
        options.extend(world.to_do(false, true).into_iter().map(|e| (e, false)));
        if options.is_empty() {
            break;
        }
        let awake: Vec<&(Event, bool)> = if scenario.every_order {
            options.iter().collect()
        } else {
            options
                .iter()
                .filter(|(e, _)| !asleep.contains(e))
                .collect()
        };
        let step = widths.len();
        if step >= scenario.bound {
            came_to_rest = false;
            break;
        }
        widths.push(awake.len());
        if awake.is_empty() {
            return None;
        }
        if step == choices.len() {
            choices.push(0);
        }
        let (event, scripted) = awake[choices[step]];
        asleep.extend(awake[..choices[step]].iter().map(|(e, _)| e.clone()));
        asleep.retain(|e| world.apart(e, event));
        world.apply(event);
        if *scripted {
            done[event.device] += 1;
        }
    }
    Some(end(world, came_to_rest))
}

/// The next choices after these, in the order of a search that goes deep first. Choices
/// below `keep` stay. False when there are no more.
fn next(choices: &mut Vec<usize>, widths: &[usize], keep: usize) -> bool {
    choices.truncate(widths.len());
    while choices.len() > keep {
        let last = choices.pop().unwrap();
        if last + 1 < widths[choices.len()] {
            choices.push(last + 1);
            return true;
        }
    }
    false
}

/// Every run of the scenario that starts with the choices given
fn explore_under(
    scenario: &Scenario,
    template: &Template,
    start: &[usize],
    runs: &AtomicUsize,
) -> Found {
    let mut found = Found::default();
    let mut choices = start.to_vec();
    let mut widths = Vec::new();
    loop {
        match run_along(scenario, template, &mut choices, &mut widths) {
            Some(run) => found.add(run),
            None => found.same_as_another += 1,
        }
        if !next(&mut choices, &widths, start.len()) {
            return found;
        }
        if runs.fetch_add(1, Ordering::SeqCst) >= scenario.most_runs {
            found.stopped = true;
            return found;
        }
    }
}

/// The starts of two choices each, to share the runs out among the threads
fn starts(scenario: &Scenario, template: &Template) -> Vec<Vec<usize>> {
    let mut starts = Vec::new();
    let mut widths = Vec::new();
    run_along(scenario, template, &mut Vec::new(), &mut widths);
    let Some(first) = widths.first().copied() else {
        return vec![Vec::new()];
    };
    for a in 0..first {
        run_along(scenario, template, &mut vec![a], &mut widths);
        match widths.get(1).copied() {
            Some(second) if second > 0 => starts.extend((0..second).map(|b| vec![a, b])),
            _ => starts.push(vec![a]),
        }
    }
    starts
}

/// The time of the system now, to say how long the runs took. No run reads it: the devices
/// have clocks of their own, and what a run does is the same whenever it is run
#[allow(
    clippy::disallowed_methods,
    reason = "how long the runs took is a time of the system, and no run reads it"
)]
fn stopwatch() -> Instant {
    Instant::now()
}

/// Every order of the scenario, on all the cores
pub fn explore(scenario: &Scenario) -> Found {
    let began = stopwatch();
    let template = Template::new(&scenario.setup);
    let todo = Mutex::new(starts(scenario, &template));
    let all = Mutex::new(Found::default());
    let runs = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| loop {
                let Some(start) = todo.lock().unwrap().pop() else {
                    return;
                };
                let found = explore_under(scenario, &template, &start, &runs);
                all.lock().unwrap().join(found);
            });
        }
    });
    let mut all = all.into_inner().unwrap();
    all.seconds = began.elapsed().as_secs_f64();
    all
}

/// One order of the scenario, drawn from the seed: at each step one of the events there
/// are to choose from, each as likely as the others
fn run_drawn(scenario: &Scenario, template: &Template, seed: u64) -> Run {
    let mut rng = Rng::new(seed);
    let mut world = template.world();
    let mut done = vec![0; scenario.scripts.len()];
    let mut came_to_rest = true;
    for step in 0.. {
        let mut options = Vec::new();
        for (d, script) in scenario.scripts.iter().enumerate() {
            if let Some(act) = script.get(done[d]) {
                options.push((on(d, act.clone()), true));
            }
        }
        options.extend(world.to_do(false, true).into_iter().map(|e| (e, false)));
        if options.is_empty() {
            break;
        }
        if step >= scenario.bound {
            came_to_rest = false;
            break;
        }
        let (event, scripted) = rng.pick(&options);
        world.apply(&event);
        if scripted {
            done[event.device] += 1;
        }
    }
    end(world, came_to_rest)
}

/// Orders of the scenario drawn from the seeds, for a scenario with too many orders to
/// run them all
pub fn sample(scenario: &Scenario, seeds: std::ops::Range<u64>) -> Found {
    let template = Template::new(&scenario.setup);
    on_all_cores(seeds, |seed| run_drawn(scenario, &template, seed))
}

/// The run of each seed, on all the cores. What a run broke says its seed.
fn on_all_cores(seeds: std::ops::Range<u64>, run: impl Fn(u64) -> Run + Sync) -> Found {
    let began = stopwatch();
    let todo = Mutex::new(seeds.rev().collect::<Vec<u64>>());
    let all = Mutex::new(Found::default());
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| loop {
                let Some(seed) = todo.lock().unwrap().pop() else {
                    return;
                };
                let mut run = run(seed);
                if std::env::var("SIM_LIST").is_ok() {
                    // One line a seed, to hold two versions of the code against each other
                    let kinds: Vec<&str> = run.broken.iter().map(|b| b.kind.as_str()).collect();
                    println!("S\t{seed}\t{}", kinds.join(","));
                }
                for b in &mut run.broken {
                    b.detail = format!("seed {seed}: {}", b.detail);
                }
                all.lock().unwrap().add(run);
            });
        }
    });
    let mut all = all.into_inner().unwrap();
    all.seconds = began.elapsed().as_secs_f64();
    all
}

/// The events given, each in its turn, and then the rest. An event that has nothing to do
/// when its turn comes is left out.
pub fn replay(template: &Template, events: &[Event]) -> Run {
    end(play(template, events), true)
}

/// For each change of the events, in their order, the earlier changes it had seen
pub fn seen(template: &Template, events: &[Event]) -> Vec<Vec<usize>> {
    let world = play(template, events);
    let made = &world.made;
    made.iter()
        .map(|m| m.saw.iter().copied().collect())
        .collect()
}

fn play(template: &Template, events: &[Event]) -> World {
    let mut world = template.world();
    for event in events {
        world.apply(event);
    }
    world
}

/// All that the events leave, to hold two runs of them against each other
pub fn replay_print(template: &Template, events: &[Event]) -> String {
    let mut world = play(template, events);
    world.settle();
    world.print()
}

/// The events given and those of the rounds that bring the devices to rest after them
pub fn replay_to_rest(template: &Template, events: &[Event]) -> Vec<Event> {
    let mut world = play(template, events);
    world.settle();
    world.trace.clone()
}

/// Numbers from a seed: the same seed gives the same numbers (splitmix64)
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed)
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn pick<T: Clone>(&mut self, from: &[T]) -> T {
        from[self.below(from.len())].clone()
    }
}

/// What a walk draws from
#[derive(Clone, Debug)]
pub struct Walk {
    pub setup: Setup,
    /// How many events a walk takes before it is brought to rest
    pub steps: usize,
    /// Of a hundred steps, how many are changes of a user
    pub changes: usize,
    /// Devices are started again and their clocks jump, each once in fifty steps
    pub restarts_and_jumps: bool,
    /// The users rename, move, delete and make pages too
    pub pages_change: bool,
}

fn any_change(rng: &mut Rng, pages_change: bool) -> Change {
    use Change::*;
    let item = |rng: &mut Rng| rng.pick(&[Item::X, Item::Y, Item::Z, Item::W, Item::New(1)]);
    let page = |rng: &mut Rng| rng.pick(&[Pg::A, Pg::B, Pg::New(1)]);
    let sorts = if pages_change { 22 } else { 18 };
    match rng.below(sorts) {
        0..=4 => Body(item(rng)),
        5 | 6 => Add(page(rng), rng.below(2) as u8 + 1),
        7 | 8 => Delete(item(rng)),
        9 => MoveFirst(item(rng)),
        10 => MoveLast(item(rng)),
        11 | 12 => MoveTo(item(rng), page(rng)),
        13 | 14 => Tag(page(rng)),
        15 => Property(page(rng), rng.pick(&["note", "memo"])),
        16 => Define("level_n", rng.below(2) == 0),
        17 => Undefine(rng.pick(&["level_n", "score_n", "rank_n"])),
        18 => Rename(page(rng)),
        19 => MovePage(page(rng)),
        20 => DeletePage(page(rng)),
        _ => NewPage(1),
    }
}

/// One walk from the seed
pub fn walk(walk: &Walk, template: &Template, seed: u64) -> Run {
    let mut rng = Rng::new(seed);
    let mut world = template.world();
    let devices = walk.setup.skews.len();
    for _ in 0..walk.steps {
        let to_do = world.to_do(true, false);
        let roll = rng.below(100);
        let event = if walk.restarts_and_jumps && roll >= 96 {
            let jumps = [-300_000, -2 * TICK, 2 * TICK, 300_000];
            let act = if roll >= 98 {
                Act::Restart
            } else {
                Act::Clock(rng.pick(&jumps))
            };
            on(rng.below(devices), act)
        } else if to_do.is_empty() || roll < walk.changes {
            user(rng.below(devices), any_change(&mut rng, walk.pages_change))
        } else {
            rng.pick(&to_do)
        };
        world.apply(&event);
    }
    end(world, true)
}

/// The walks of the seeds, on all the cores
pub fn walks(walk_of: &Walk, seeds: std::ops::Range<u64>) -> Found {
    let template = Template::new(&walk_of.setup);
    on_all_cores(seeds, |seed| walk(walk_of, &template, seed))
}

/// The shortest list of the events that still breaks the rule: events are taken out one
/// by one for as long as the rule stays broken
pub fn shrink(template: &Template, events: &[Event], kind: &str) -> Vec<Event> {
    let breaks = |events: &[Event]| {
        let broken = replay(template, events).broken;
        broken.iter().any(|b| b.kind == kind)
    };
    let mut events = events.to_vec();
    loop {
        let before = events.len();
        let mut at = events.len();
        while at > 0 {
            at -= 1;
            let mut fewer = events.clone();
            fewer.remove(at);
            if breaks(&fewer) {
                events = fewer;
            }
        }
        if events.len() == before {
            return events;
        }
    }
}
