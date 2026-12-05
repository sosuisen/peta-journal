//! The folder sync as a simulation (ADR 106, issue #1657): real cores on folders of their
//! own, a model of the shared folder, and a driver that decides the order of all that
//! happens and the time of every clock and file.
//!
//! - `events`: what can happen. A user changes something on a device; a device writes its
//!   pages, scans its folder or takes in one file, is started again, or has its clock jump;
//!   a file gets a new time and keeps its content (`touch`, only where a scenario names it);
//!   the cloud takes what a device wrote (`up`) or brings one file to a device (`down`).
//! - `cloud`: the model of Dropbox. The device that sends first wins, and the other gets a
//!   conflicted copy. Files come one by one in any order; an older version never comes
//!   after a newer one.
//! - `world`: the devices of one run, and the time. Nothing reads the clock of the system
//!   for a date, and the driver gives the files their times.
//! - `check`: the rules at rest. All devices hold the same (`alike`); a change that had
//!   seen all it meets stays, so an ordered later change is not lost and a deleted item
//!   does not come back (`kept`); what lost to a change made without seeing it is in a
//!   backup or a copy (`aside`); the devices come to rest (`rest`); a path has one id, no
//!   page and no item with a text is one that no user made (`pages`, `items`); and no
//!   device asks about the file of a page that no user deleted (`asked`).
//! - `drive`: every order of a small scenario (`explore`), orders of a larger one drawn
//!   from seeds (`sample`), long walks of changes drawn from a seed (`walks`), the same
//!   events again (`replay`), and the shortest events that still break a rule (`shrink`).
//!
//! "Ordered" is what the device showed: a change has seen an earlier one when its device
//! showed the result of the earlier one as the user made the change, or had made it itself.
//!
//! What is known to break is written with each scenario, with its issue. A scenario fails
//! when it breaks another rule, and also when it no longer breaks a listed one.
//!
//! `cargo test` runs one scenario in every order, eight short walks, three lists of events
//! that state a known or an accepted loss, and the checks of the tool itself: about three
//! seconds. The rest is run by hand:
//!
//! ```text
//! # every order of the scenarios of two changes, and drawn orders of those of three (minutes)
//! cargo test -p journal-core --test it sync_sim -- --ignored every_order drawn_orders
//! # walks: SIM_SEEDS=0..500 SIM_STEPS=40 SIM_SKEWS=0,-300000,0 (three devices) SIM_PAGES=1
//! # (pages are renamed, moved, deleted) SIM_JUMPS=1 (restarts and clock jumps) SIM_NO_WAITS=1
//! # SIM_LIST=1 (a line `S` for each seed with what it broke, to compare two versions)
//! SIM_SEEDS=0..500 cargo test -p journal-core --test it sync_sim::walks_of_seeds -- --ignored --nocapture
//! # the shortest events of a seed that break a rule, with the same variables as its walk
//! SIM_SEED=3 SIM_KIND=rest cargo test -p journal-core --test it sync_sim::the_shortest_events_of_a_seed -- --ignored --nocapture
//! # events by hand, as a failing run prints them; SIM_PRINT=1 prints all the devices hold
//! SIM_EVENTS="d1 moveto w a; d1 write; d0 down docs/d/a.md; d0 down docs/d/b.md; d0 scan" \
//!   cargo test -p journal-core --test it sync_sim::the_events_given -- --ignored --nocapture
//! ```
//!
//! Bounds. Every order: two devices, one change each, export and `up` as one step
//! (`write`), a run of at most 60 events; 25 to 470 runs a scenario, 1 to 30 seconds on four
//! cores. Orders that only swap two events that cannot touch each other are run once
//! (`World::apart`). With three changes there are thousands of orders, so 400 of them are
//! drawn. The waits of the devices are measured by the clock of the system
//! (`Instant::now`), so a run has devices that do not wait at all (the scenarios: the
//! hardest timing), or that never stop waiting (the walks; a device that does not wait
//! writes over a file it has not taken in, and what the file added is then only in the
//! backup). An export is one step: a scan cannot come between its parts
//! until the steps of PR #1686 are there.

mod check;
mod cloud;
mod drive;
mod events;
mod world;

use drive::{explore, replay, replay_print, Found, Scenario, Walk};
use events::parse;
use world::{Setup, Template};

/// A scenario from its events as text: what each device does, in its order
fn scenario(skews: &[i64], script: &str) -> Scenario {
    let mut scripts = vec![Vec::new(); skews.len()];
    for event in parse(script) {
        scripts[event.device].push(event.act);
    }
    Scenario {
        setup: Setup::of(skews),
        scripts,
        bound: 60,
        every_order: false,
        most_runs: 20_000,
    }
}

/// Fails unless the runs broke the rules listed, and no other. Each listed rule has the
/// issue that knows of it.
fn breaks_only(found: &Found, name: &str, known: &[(&str, &str)]) {
    println!("{}", found.report(name));
    assert!(!found.stopped, "{name}: orders are left");
    let listed: Vec<&str> = known.iter().map(|(kind, _)| *kind).collect();
    assert_eq!(found.kinds(), listed, "{name}");
}

fn every_order(skews: &[i64], script: &str, known: &[(&str, &str)]) {
    let found = explore(&scenario(skews, script));
    breaks_only(
        &found,
        &format!("every order of {script} with the skews {skews:?}"),
        known,
    );
}

fn drawn_orders(script: &str, known: &[(&str, &str)]) {
    let found = drive::sample(&scenario(&[0, 0], script), 0..400);
    breaks_only(&found, &format!("400 orders of {script}"), known);
}

/// An edit that loses after it was written to the file of its page is in no backup. A copy
/// is kept only of what no file holds: an item changed after the last sync (decision 4 of
/// ADR 105, #1642). The file that held the edit is written again with what won.
const NO_BACKUP: &str = "#1661: an edit that a file held loses with no copy";

// 書いた出来事は、読み戻すと同じ出来事になる。
#[test]
fn the_events_of_a_run_read_back_as_they_were_written() {
    let text = "d0 body y\nd1 add a 1\nd1 delete new1\nd0 first x\nd0 last z\nd1 moveto w a\n\
                d0 rename a\nd0 movepage b\nd1 deletepage new1\nd1 newpage 1\nd0 tag a\n\
                d0 prop b memo\nd1 define level_n page\nd1 undefine score_n\nd0 answer\n\
                d0 export\nd1 scan\nd1 take docs/d/a (d0's conflicted copy 2026-11-05).md\n\
                d0 restart\nd1 clock -300000\nd0 up\nd0 write\nd1 down docs/d/a.md";
    assert_eq!(events::print(&parse(text)), text);
    assert_eq!(parse("d0 up; d1 scan"), parse("d0 up\nd1 scan"));
}

// 同じ出来事は、2回回しても、日付とファイルまで同じ結果になる。
#[test]
fn the_same_events_give_the_same_twice() {
    let template = Template::new(&Setup::of(&[0, -300_000]));
    let events = parse(
        "d0 body y; d1 body y; d1 tag a; d0 add a 1; d0 write; d1 write; d1 scan; \
         d0 down docs/d/a (d1's conflicted copy 2026-11-05).md; d0 scan; d1 restart; \
         d0 moveto x b; d0 clock -8000; d0 body z; d0 export; d0 up",
    );
    let first = replay_print(&template, &events);
    assert_eq!(first, replay_print(&template, &events));
    // Another template makes the pages again, with other random parts in their ids
    let other = Template::new(&Setup::of(&[0, -300_000]));
    assert_eq!(first, replay_print(&other, &events));
}

// 片方が項目を編集し、もう片方がそのページを消す。どの順でも、決まりは破れない。
#[test]
fn every_order_of_an_edit_and_a_deletion_of_its_page() {
    every_order(&[0, 0], "d0 body y; d1 deletepage a", &[]);
}

/// The rules the walks of changes of items, tags and properties are known to break
const KNOWN_TO_WALKS: [(&str, &str); 10] = [
    ("aside:body", NO_BACKUP),
    ("aside:prop", "#1682"),
    ("aside:tag", "#1682"),
    (
        "items:nobody-made",
        "#1683, and a move that comes with its new page first",
    ),
    ("items:nobody-made-after-an-ordered-move", "as above"),
    ("kept:moveto", "as above"),
    ("kept:prop", "#1682"),
    ("kept:tag", "#1682"),
    // The page of a tag that was lost stays on one device, which asks about its file
    ("alike:pages", "#1682"),
    ("asked:page-still-here:tag", "#1682"),
];

/// Fails when a walk broke a rule that is not known
fn breaks_nothing_new(found: &Found, name: &str) {
    println!("{}", found.report(name));
    let known: Vec<&str> = KNOWN_TO_WALKS.iter().map(|(kind, _)| *kind).collect();
    let kinds = found.kinds();
    let new: Vec<&&str> = kinds.iter().filter(|k| !known.contains(k)).collect();
    assert!(new.is_empty(), "{name}: {new:?}");
}

// 種から選んだ短い乱歩8本は、知られていない決まりを破らない。
#[test]
fn eight_short_walks_break_no_rule_that_is_not_known() {
    let walk = Walk {
        setup: Setup {
            waits: true,
            ..Setup::of(&[0, 0])
        },
        steps: 30,
        changes: 25,
        restarts_and_jumps: false,
        pages_change: false,
    };
    breaks_nothing_new(&drive::walks(&walk, 0..8), "eight walks of 30 events");
}

// 省いた順（触れ合わない2つの出来事を入れ替えただけの順）は、ほかの結果を出さない。
#[test]
#[ignore = "by hand: about a minute"]
fn the_orders_left_out_give_no_other_end() {
    for script in [
        "d0 prop a note; d1 prop a note",
        "d0 body y; d1 deletepage a",
    ] {
        let mut scenario = scenario(&[0, 0], script);
        let some = explore(&scenario);
        scenario.every_order = true;
        let all = explore(&scenario);
        println!(
            "{script}: {} runs with all orders, {} without",
            all.runs, some.runs
        );
        assert!(all.runs > some.runs);
        assert_eq!(all.ends, some.ends);
        assert_eq!(all.kinds(), some.kinds());
    }
}

// 2台が同じ項目を同時に、または順に編集する。時計が合っていれば、ファイルに書き出したあとで負けた本文が控えにないことだけが破れる。
#[test]
#[ignore = "by hand: half a minute"]
fn every_order_of_two_edits_of_one_item() {
    every_order(
        &[0, 0],
        "d0 body y; d1 body y",
        &[("aside:body", NO_BACKUP)],
    );
}

// 同じ。あとの端末の時計が5分遅れていても、順番のある編集は消えない（ADR 105）。
#[test]
#[ignore = "by hand: a quarter of a minute"]
fn every_order_of_two_edits_of_one_item_with_a_device_behind() {
    every_order(
        &[0, -300_000],
        "d0 body y; d1 body y",
        &[("aside:body", NO_BACKUP)],
    );
}

// 同じ。時計が5分進んでいても。
#[test]
#[ignore = "by hand: a quarter of a minute"]
fn every_order_of_two_edits_of_one_item_with_a_device_ahead() {
    every_order(
        &[0, 300_000],
        "d0 body y; d1 body y",
        &[("aside:body", NO_BACKUP)],
    );
}

// 片方が項目を編集し、もう片方が消す。どの順でも、何も破れない。負けた編集は控えに残る（ADR 105の決定4）。
#[test]
#[ignore = "by hand: half a minute"]
fn every_order_of_an_edit_and_a_deletion_of_one_item() {
    every_order(&[0, 0], "d0 body y; d1 delete y", &[]);
}

// 2台が同じページのプロパティ（タグを含む）を変える。負けた値は、控えにない（受け入れた動き、ADR 108、#1682）。
#[test]
#[ignore = "by hand: a few seconds"]
fn every_order_of_two_changes_of_one_property() {
    every_order(
        &[0, 0],
        "d0 prop a note; d1 prop a note",
        &[("aside:prop", "#1682")],
    );
}

// 2台が同じパスにページを作る。古いidが残る。
#[test]
#[ignore = "by hand: ten seconds"]
fn every_order_of_two_pages_made_at_one_path() {
    every_order(&[0, 0], "d0 newpage 1; d1 newpage 1", &[]);
}

// あとから変えたページのプロパティ（タグを含む）が、同じページの項目を編集したファイルで消える（受け入れた動き、ADR 108、#1682）。
#[test]
#[ignore = "by hand: half a minute"]
fn drawn_orders_of_a_property_changed_twice_and_an_edit() {
    drawn_orders(
        "d0 prop a note; d0 body z; d1 prop a note",
        &[("aside:prop", "#1682"), ("kept:prop", "#1682")],
    );
}

// 別のページへ移した項目が、新しいidになる、または2つになる（#1683）。
#[test]
#[ignore = "by hand: half a minute"]
fn drawn_orders_of_a_move_to_another_page_and_edits() {
    let new_id = "#1683, and a move that comes with its new page first";
    drawn_orders(
        "d0 body y; d0 body z; d1 moveto y b",
        &[
            (
                "aside:body",
                "#1731: an edit that loses to a move at the same time",
            ),
            ("items:nobody-made", new_id),
            ("items:nobody-made-after-an-ordered-move", new_id),
            ("kept:moveto", new_id),
        ],
    );
}

/// What breaks when one device renames or moves a page and the other edits it: the page
/// ends as two pages with two ids, its items a second time under new ids, and with devices
/// that do not wait the two files are written to and fro without end (#1684)
fn two_pages(kept: &'static str) -> [(&'static str, &'static str); 9] {
    [
        ("alike:ids", "#1684"),
        ("alike:pages", "#1684"),
        ("asked:page-still-here:doc", "#1684"),
        ("items:nobody-made", "#1684"),
        ("kept:body", "#1684"),
        (kept, "#1684"),
        ("pages:nobody-made", "#1684"),
        ("pages:two-ids", "#1684"),
        (
            "rest",
            "#1684: only with devices that do not wait, which the product does not do",
        ),
    ]
}

// 改名したページを、もう1台が編集する。ページが2つになり、書き戻しが止まらない（#1684）。
#[test]
#[ignore = "by hand: a minute"]
fn drawn_orders_of_a_rename_and_an_edit() {
    drawn_orders("d0 body y; d1 rename a", &two_pages("kept:rename"));
}

// 別のディレクトリへ移したページを、もう1台が編集する（#1684と同じ形）。
#[test]
#[ignore = "by hand: a minute"]
fn drawn_orders_of_a_page_moved_and_an_edit() {
    drawn_orders("d0 movepage a; d1 body y", &two_pages("kept:movepage"));
}

// 時計を5分戻した端末の編集（#1662）。順番のある編集は消えない。
#[test]
#[ignore = "by hand: half a minute"]
fn drawn_orders_of_edits_around_a_clock_set_back() {
    drawn_orders(
        "d0 body y; d0 clock -300000; d0 body y; d1 body y",
        &[("aside:body", NO_BACKUP)],
    );
}

/// The rules that the events break, with devices that wait and clocks in step
fn broken_by(events: &str) -> Vec<String> {
    let setup = Setup {
        waits: true,
        ..Setup::of(&[0, 0])
    };
    let run = replay(&Template::new(&setup), &parse(events));
    run.broken.iter().map(|b| b.kind.clone()).collect()
}

// 足して書き出した項目は、もう1台の同時の編集が2回届いても、残る（#1721の直し）。
#[test]
fn an_item_added_stays_when_two_files_of_the_other_device_follow() {
    // The file with the new item becomes a conflicted copy. The item came back from the
    // copy with the first file of the other device, and the second file took it again
    // before #1721 was fixed: the copy was gone by then
    let events = "d0 add a 2; d1 body y; d1 write; d0 write; d0 scan; \
                  d1 body x; d1 write; d0 down docs/d/a.md; d0 scan";
    assert_eq!(broken_by(events), NOTHING);
}

// ファイルの中身は同じで時刻だけが後になっても、まだ書き出していない足した項目は、もう1台の次のファイルで消えない（#1721の直し）。
#[test]
fn an_item_not_written_yet_stays_after_the_time_of_its_file_alone_rises() {
    // The time of the file becomes the last sync, which is then later than the item
    let events = "d0 add a 2; d0 touch docs/d/a.md; d0 scan; \
                  d1 body y; d1 write; d0 down docs/d/a.md; d0 scan";
    assert_eq!(broken_by(events), NOTHING);
}

/// No rule
const NOTHING: [&str; 0] = [];

/// For each change of the events, the earlier changes it had seen, with devices that wait
/// and clocks in step. The changes are numbered from 1, in the order of the events
fn seen_by(events: &str) -> Vec<Vec<usize>> {
    let setup = Setup {
        waits: true,
        ..Setup::of(&[0, 0])
    };
    drive::seen(&Template::new(&setup), &parse(events))
}

// 道具が断った変更（もうある項目をもう一度足す）は、変更に数えない。あとの編集は、取り込んだ項目を見たことになり、何も破れない（#1755の誤報）。
#[test]
fn a_change_the_tool_refused_does_not_hide_what_a_later_change_saw() {
    // `d1 add a 1` is refused: the name new1 is taken. The edit of d1 comes after d1 took
    // in the file with the item, so it wrote over a text it had seen
    let events = "d0 add a 1; d0 export; d0 up; d1 down docs/d/a.md; d1 add a 1; d1 scan; \
                  d1 body new1";
    assert_eq!(seen_by(events), [vec![], vec![], vec![1]]);
    assert_eq!(broken_by(events), NOTHING);
}

// 同じ項目を前にほかの編集が変えていても、届いた編集を見てからした編集は、それを見たことになり、何も破れない。
#[test]
fn an_edit_has_seen_the_edit_it_wrote_over_whoever_edited_the_item_before() {
    // The first edit of d1 loses to the edit of d0 and goes to a `.conflict` file. The
    // second edit of d1 is made on the text of d0: each edit writes a text of its own
    let events = "d1 body w; d0 body w; d0 export; d0 up; d1 down docs/d/b.md; d1 scan; \
                  d1 body w";
    assert_eq!(seen_by(events), [vec![], vec![], vec![1, 2]]);
    assert_eq!(broken_by(events), NOTHING);
}

// 2台が、互いを見ずに同じ項目を消したときは、どちらの削除も、もう片方が見たことにならない。届いた削除は、見たことになる。
#[test]
fn a_deletion_two_devices_made_apart_is_seen_by_neither() {
    // A deleted item shows no mark of who deleted it: d1 holds no item y after its own
    // deletion, whether or not that of d0 came
    let apart = "d0 delete y; d1 delete y; d1 body x";
    assert_eq!(seen_by(apart), [vec![], vec![], vec![2]]);
    // With one deletion, the device that took it in has seen it
    let arrived = "d0 delete y; d0 write; d1 down docs/d/a.md; d1 scan; d1 body x";
    assert_eq!(seen_by(arrived), [vec![], vec![1]]);
}

/// Events that a walk found and that were made short, with the rules they break on main as
/// it is. An example that breaks a rule names what allows it; one that names nothing breaks
/// nothing. The rules are compared whole: an example fails when it breaks one more rule,
/// one less, or none, so an entry cannot stay after what it tells of has gone.
struct Example {
    name: &'static str,
    events: &'static str,
    breaks: &'static [&'static str],
    /// The decision or the issue that knows of the rules broken
    allowed_by: Option<&'static str>,
}

/// An item that two changes at the same time left twice, one of them under a new id, while
/// no text is lost: the cost that ADR 110 takes (its decisions 1 and 2), of the same kind
/// as #1683
const TWICE: Option<&str> =
    Some("ADR 110 decisions 1 and 2, #1683: the item is there twice, no text is lost");

/// The devices wait and their clocks are in step, but for the `clock` events of an example
const EXAMPLES: [Example; 12] = [
    // The three lists a first try at #1721 broke and its fix does not
    Example {
        name: "A: an item added, the other device edits twice",
        events: "d1 first x; d1 export; d0 add a 2; d1 up; d1 body x; d1 export; d0 export; \
                 d0 up; d0 take docs/d/a.md; d1 up; d0 down docs/d/a.md; d0 scan",
        breaks: &[],
        allowed_by: None,
    },
    Example {
        name: "B: an item added, the other device deletes an item and sets a tag",
        events: "d1 delete y; d1 export; d1 up; d0 add a 2; d0 export; d1 tag a; d0 up; \
                 d1 export; d0 take docs/d/a.md; d1 up; d0 down docs/d/a.md; d0 scan",
        breaks: &[],
        allowed_by: None,
    },
    Example {
        name: "C: an edit of an item the other device deleted",
        events: "d0 delete y; d0 export; d0 up; d1 body y; d1 export; d1 up; d0 body x; \
                 d1 scan; d0 export; d0 up; d1 down docs/d/a.md; d1 scan",
        breaks: &[],
        allowed_by: None,
    },
    Example {
        name: "D: a move to another page, undone by the copy of the other device",
        events: "d0 moveto x b; d0 export; d1 body z; d1 export; d0 up; d1 up; \
                 d0 down docs/d/a (d1's conflicted copy 2026-11-05).md; d1 take docs/d/a.md; \
                 d1 export; d0 take docs/d/a (d1's conflicted copy 2026-11-05).md; d0 export; \
                 d1 take docs/d/a (d1's conflicted copy 2026-11-05).md; d0 up; d1 up",
        breaks: &["items:nobody-made-after-an-ordered-move", "kept:moveto"],
        allowed_by: TWICE,
    },
    Example {
        name: "E: an edit of an item the other device moved to another page",
        events: "d0 body w; d1 moveto w a; d1 export; d0 export; d1 up; d0 up; d0 scan",
        breaks: &["items:nobody-made"],
        allowed_by: TWICE,
    },
    Example {
        name: "F: a move of an item the other device edited",
        events: "d0 add b 1; d0 export; d1 body w; d0 up; d1 export; d1 up; \
                 d1 take docs/d/b.md; d0 moveto w a",
        breaks: &["items:nobody-made"],
        allowed_by: TWICE,
    },
    Example {
        name: "G: two edits of an item that was moved",
        events: "d1 moveto y b; d0 body x; d1 export; d0 export; d1 up; d0 up; \
                 d0 take docs/d/a.md; d0 down docs/d/b.md; d0 scan; d0 first y; d0 export; \
                 d1 body y; d0 up; d0 body y; d1 down docs/d/b.md",
        breaks: &["items:nobody-made"],
        allowed_by: TWICE,
    },
    Example {
        name: "H: an edit of an item moved, with the clock of the mover ahead",
        events: "d0 body z; d0 export; d1 body y; d1 export; d0 up; d1 up; d0 moveto x b; \
                 d1 body x; d1 take docs/d/a.md; d0 export; d0 up; d0 clock 300000; \
                 d0 last y; d1 export; d0 last x; d1 up; d1 take docs/d/a.md",
        breaks: &["items:nobody-made"],
        allowed_by: TWICE,
    },
    Example {
        name: "I: a move to another page, undone by a file of the other device",
        events: "d1 add a 1; d1 export; d0 body x; d1 first new1; d0 export; d0 moveto x b; \
                 d1 up; d0 up; d0 take docs/d/a.md",
        breaks: &["items:nobody-made-after-an-ordered-move", "kept:moveto"],
        allowed_by: TWICE,
    },
    // A loss that is left: the item is added after the clock of its device was set back by
    // 8 seconds or more, and after the device took in a conflicted copy
    Example {
        name: "J: an item added after the clock was set back",
        events: "d0 body y; d0 export; d1 first x; d1 export; d1 up; d0 up; \
                 d0 take docs/d/a.md; d0 take docs/d/a (d0's conflicted copy 2026-11-05).md; \
                 d1 down docs/d/a (d0's conflicted copy 2026-11-05).md; d1 scan; \
                 d0 clock -300000; d1 export; d0 add a 2; d1 up; d1 body x; d1 export; \
                 d0 export; d0 up; d0 take docs/d/a.md; d1 up; d0 down docs/d/a.md; d0 scan",
        breaks: &["aside:add", "kept:add"],
        allowed_by: Some("#1662: a known loss that is left"),
    },
    Example {
        name: "the 13 events of seed 343: an item added with the clock set back before",
        events: "d0 clock -300000; d1 first x; d1 export; d0 add a 2; d1 up; d1 body x; \
                 d1 export; d0 export; d0 up; d0 take docs/d/a.md; d1 up; \
                 d0 down docs/d/a.md; d0 scan",
        breaks: &[],
        allowed_by: None,
    },
    Example {
        name: "an edit written to its file that loses to a copy",
        events: "d0 body y; d0 write; d1 body y; d1 write; \
                 d0 down docs/d/a (d1's conflicted copy 2026-11-05).md; d0 scan",
        breaks: &["aside:body"],
        allowed_by: Some("#1661: an edit that a file held loses with no copy"),
    },
];

// 見つけた出来事の列は、書いてある決まりだけを破る。破る列には、それを許す決定かissueの名前がある。
#[test]
fn each_example_breaks_the_rules_written_of_it_and_no_other() {
    for example in &EXAMPLES {
        assert_eq!(
            broken_by(example.events),
            example.breaks,
            "{}",
            example.name
        );
        assert_eq!(
            example.allowed_by.is_some(),
            !example.breaks.is_empty(),
            "{}: an example names what allows it when it breaks a rule, and only then",
            example.name
        );
    }
}

// ページのプロパティ（タグを含む）をあとから変えても、同じページの項目を編集したもう1台のファイルで元に戻る。受け入れた動き（ADR 108、#1682）。
#[test]
fn a_later_change_of_a_page_property_is_undone_by_a_file_of_the_other_device() {
    let of_a_property = "d0 prop a note; d0 write; d1 down docs/d/a.md; d1 scan; \
                         d1 prop a note; d0 body z; d0 write; d1 down docs/d/a.md; d1 scan";
    assert_eq!(broken_by(of_a_property), ["aside:prop", "kept:prop"]);
    let of_a_tag = "d1 tag a; d0 body z; d0 write; d1 down docs/d/a.md; d1 scan";
    assert_eq!(broken_by(of_a_tag), ["aside:tag", "kept:tag"]);
}

/// The setup the environment gives: `SIM_SKEWS=0,-300000` for the skews and so the number
/// of the devices, `SIM_NO_WAITS=1` for devices that do not wait, `SIM_RECEIVER_TIME=1` for
/// files that get the time of the device they come to
fn setup_given() -> Setup {
    let given = std::env::var("SIM_SKEWS").unwrap_or("0,0".to_string());
    let skews: Vec<i64> = given
        .split(',')
        .map(|s| s.trim().parse().unwrap())
        .collect();
    Setup {
        waits: std::env::var("SIM_NO_WAITS").is_err(),
        time_of_the_receiver: std::env::var("SIM_RECEIVER_TIME").is_ok(),
        ..Setup::of(&skews)
    }
}

fn walk_given() -> Walk {
    Walk {
        setup: setup_given(),
        steps: std::env::var("SIM_STEPS").map_or(40, |n| n.parse().unwrap()),
        changes: 25,
        restarts_and_jumps: std::env::var("SIM_JUMPS").is_ok(),
        pages_change: std::env::var("SIM_PAGES").is_ok(),
    }
}

// 種から選んだ乱歩。SIM_SEEDS、SIM_STEPS、SIM_SKEWS、SIM_PAGES、SIM_JUMPS、SIM_WAITSで決める。
#[test]
#[ignore = "by hand: SIM_SEEDS=0..500, five walks a second"]
fn walks_of_seeds() {
    let seeds = std::env::var("SIM_SEEDS").unwrap_or("0..200".to_string());
    let (from, to) = seeds.split_once("..").unwrap();
    let walk = walk_given();
    let found = drive::walks(&walk, from.parse().unwrap()..to.parse().unwrap());
    let name = format!("{walk:?} seeds {seeds}");
    if walk.pages_change || walk.restarts_and_jumps || !walk.setup.waits {
        // What these walks break is not listed: #1684, #1662, and a device that does not
        // wait writes over a file it has not taken in, which loses what the file added
        println!("{}", found.report(&name));
    } else {
        breaks_nothing_new(&found, &name);
    }
}

// 種SIM_SEEDの乱歩が決まりSIM_KINDを破る、最も短い出来事の列。
#[test]
#[ignore = "by hand: SIM_SEED=3 SIM_KIND=rest"]
fn the_shortest_events_of_a_seed() {
    let (Ok(seed), Ok(kind)) = (std::env::var("SIM_SEED"), std::env::var("SIM_KIND")) else {
        return println!("SIM_SEED and SIM_KIND are not given");
    };
    let walk = walk_given();
    let seed: u64 = seed.parse().unwrap();
    let template = Template::new(&walk.setup);
    let run = drive::walk(&walk, &template, seed);
    let short = drive::shrink(&template, &run.events, &kind);
    let again = replay(&template, &short);
    let kinds: Vec<&String> = again.broken.iter().map(|b| &b.kind).collect();
    println!(
        "{} events of the seed, {} left:\n{}\n{kinds:?}",
        run.events.len(),
        short.len(),
        events::print(&short)
    );
    assert!(again.broken.iter().any(|b| b.kind == kind));
}

// SIM_EVENTSの出来事を回し、破れた決まりと、落ち着くまでの出来事を出す。
#[test]
#[ignore = "by hand: SIM_EVENTS=\"d0 body y; d0 write\""]
fn the_events_given() {
    let Ok(events) = std::env::var("SIM_EVENTS") else {
        return println!("SIM_EVENTS is not given");
    };
    let template = Template::new(&setup_given());
    let events = parse(&events);
    let run = replay(&template, &events);
    let kinds: Vec<&String> = run.broken.iter().map(|b| &b.kind).collect();
    println!("{}\n{kinds:?}", events::print(&run.events));
    for broken in &run.broken {
        println!("{}: {}", broken.kind, broken.detail);
    }
    if std::env::var("SIM_PRINT").is_ok() {
        println!("{}", replay_print(&template, &events));
    }
    let all = drive::replay_to_rest(&template, &events);
    println!("to rest:\n{}", events::print(&all[run.events.len()..]));
}
