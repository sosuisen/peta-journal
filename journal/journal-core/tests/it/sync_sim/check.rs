//! The rules a run is held against once the devices have come to rest.

use std::collections::BTreeSet;

use super::events::{Change, Item, Pg};
use super::world::{mark, Made, State, World};

/// The skew from which ADR 105 no longer keeps an ordered change: the limit of the rising
/// clock (`RISE_LIMIT_MILLIS`)
pub const LIMIT: i64 = 10 * 60_000;

/// A rule a run broke
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Broken {
    /// The rule and the sort of change it broke on, as `kept:tag`. The lists of the known
    /// failures name these.
    pub kind: String,
    pub detail: String,
}

fn broken(kind: impl Into<String>, detail: impl Into<String>) -> Broken {
    Broken {
        kind: kind.into(),
        detail: detail.into(),
    }
}

/// The first word of the change, as its text gives it
fn word(change: Change) -> String {
    let text = change.to_string();
    text.split(' ').next().unwrap().to_string()
}

/// What a change is about
#[derive(PartialEq)]
enum About {
    Item(Item),
    Place(Pg),
    Tags(Pg),
    Property(Pg, &'static str),
    Definition(&'static str),
    Page(Pg),
}

fn about(change: Change) -> About {
    use Change::*;
    match change {
        Body(i) | Delete(i) | MoveFirst(i) | MoveLast(i) | MoveTo(i, _) => About::Item(i),
        Add(_, k) => About::Item(Item::New(k)),
        Rename(p) | MovePage(p) => About::Place(p),
        DeletePage(p) => About::Page(p),
        NewPage(k) => About::Page(Pg::New(k)),
        Tag(p) => About::Tags(p),
        Property(p, key) => About::Property(p, key),
        Define(key, _) | Undefine(key) => About::Definition(key),
    }
}

/// Whether one of the two changes can undo the other. It says yes too often rather than
/// too seldom: a deleted page takes every item, tag and name with it, whichever page they
/// were on.
fn meet(a: Change, b: Change) -> bool {
    let whole_page = |c: Change| matches!(c, Change::DeletePage(_) | Change::NewPage(_));
    let of_a_definition = |c: Change| matches!(about(c), About::Definition(_));
    if whole_page(a) || whole_page(b) {
        return !of_a_definition(a) && !of_a_definition(b);
    }
    about(a) == about(b)
}

/// The changes that had seen every other change they meet: nothing made without knowing
/// of them can take their place, so their result is to stay
fn last_words(world: &World) -> Vec<&Made> {
    let made: Vec<&Made> = world.made.iter().filter(|m| m.refused.is_none()).collect();
    let last = made.iter().filter(|m| {
        let others = made
            .iter()
            .filter(|o| o.n != m.n && meet(o.change, m.change));
        others.into_iter().all(|o| m.saw.contains(&o.n))
    });
    last.copied().collect()
}

/// Whether the clocks of the run were ever the limit or more apart
fn past_the_limit(world: &World) -> bool {
    let skews = world.skews_seen();
    skews.iter().max().unwrap() - skews.iter().min().unwrap() >= LIMIT
}

/// Holds the world at rest against the rules. `settled` is whether it came to rest.
pub fn check(world: &World, settled: bool) -> Vec<Broken> {
    let mut found = Vec::new();
    if !settled {
        found.push(broken("rest", "the devices do not come to rest"));
    }
    let states: Vec<State> = (0..world.devs.len()).map(|d| world.state(d)).collect();
    alike(&states, &mut found);
    kept(world, &states, &mut found);
    aside(world, &states, &mut found);
    pages(world, &states, &mut found);
    found.sort();
    found.dedup_by(|a, b| a.kind == b.kind);
    found
}

/// (a) All devices hold the same
fn alike(states: &[State], found: &mut Vec<Broken>) {
    for (d, state) in states.iter().enumerate().skip(1) {
        let first = &states[0];
        if state == first {
            continue;
        }
        let paths = |s: &State| s.pages.iter().map(|p| p.path.clone()).collect::<Vec<_>>();
        let part = if paths(state) != paths(first) {
            "pages"
        } else if state.definitions != first.definitions {
            "definitions"
        } else if state.text() == first.text() {
            // Only the dates differ
            continue;
        } else {
            let differs = |f: fn(&super::world::PageState) -> String| {
                state.pages.iter().map(f).ne(first.pages.iter().map(f))
            };
            if differs(|p| format!("{:?}", p.items)) {
                "items"
            } else if differs(|p| format!("{:?}", p.tags)) {
                "tags"
            } else if differs(|p| format!("{:?}", p.props)) {
                "properties"
            } else {
                "ids"
            }
        };
        found.push(broken(
            format!("alike:{part}"),
            format!(
                "d0 and d{d} end apart\nd0:\n{}\nd{d}:\n{}",
                first.text(),
                state.text()
            ),
        ));
    }
}

/// (b) and (d) A change that had seen all it meets stays on every device: an ordered later
/// change is not lost, and a deleted item does not come back
fn kept(world: &World, states: &[State], found: &mut Vec<Broken>) {
    let rule = if past_the_limit(world) {
        "kept-past-the-limit"
    } else {
        "kept"
    };
    for made in last_words(world) {
        for (d, state) in states.iter().enumerate() {
            if !world.holds(made, state) {
                found.push(broken(
                    format!("{rule}:{}", word(made.change)),
                    format!(
                        "change {} (d{} {}) had seen all it meets and is lost on d{d}:\n{}",
                        made.n,
                        made.device,
                        made.change,
                        state.text()
                    ),
                ));
            }
        }
    }
}

/// (c) What a change wrote and no device holds any more is in a backup or a copy, unless a
/// change that had seen it took its place
fn aside(world: &World, states: &[State], found: &mut Vec<Broken>) {
    let texts: Vec<String> = states.iter().map(State::text).collect();
    let kept_aside = world.kept_aside();
    let made = world.made.iter().filter(|m| m.refused.is_none());
    for made in made {
        use Change::*;
        if !matches!(made.change, Body(_) | Add(..) | Tag(_) | Property(..)) {
            continue;
        }
        let mark = mark(made.n);
        let replaced = world
            .made
            .iter()
            .any(|o| o.refused.is_none() && meet(o.change, made.change) && o.saw.contains(&made.n));
        // The user who answers "delete" gives up what the device held of the page
        let given_up = world
            .answered
            .iter()
            .any(|(device, made_by_then)| *device == made.device && made.n <= *made_by_then);
        if replaced
            || given_up
            || texts.iter().any(|t| t.contains(&mark))
            || kept_aside.contains(&mark)
        {
            continue;
        }
        found.push(broken(
            format!("aside:{}", word(made.change)),
            format!(
                "what change {} (d{} {}) wrote is on no device and in no backup",
                made.n, made.device, made.change
            ),
        ));
    }
}

/// (f) and (g) The rules of the pages: one id for a path, no page that no user made, and no
/// question about a file whose page no user deleted
fn pages(world: &World, states: &[State], found: &mut Vec<Broken>) {
    let moves_that_saw_all = last_words(world)
        .iter()
        .any(|m| matches!(m.change, Change::MoveTo(..)));
    for (d, state) in states.iter().enumerate() {
        for page in &state.pages {
            let other = states[0].pages.iter().find(|p| p.path == page.path);
            if other.is_some_and(|p| p.id != page.id) {
                found.push(broken(
                    "pages:two-ids",
                    format!(
                        "{} is {} on d0 and {} on d{d}",
                        page.path,
                        other.unwrap().id,
                        page.id
                    ),
                ));
            }
            // The devices make the pages of the tags, as the tags come and go, and the
            // index of a directory with its first page
            let made_by_a_device = page.path.starts_with("docs/tags/") || page.name == "index";
            if !made_by_a_device && !world.pages_known.contains(&page.id) {
                found.push(broken(
                    "pages:nobody-made",
                    format!("no user made the page {} {} of d{d}", page.path, page.id),
                ));
            }
            // An item with a text is one a user added: a text under a new id is a second
            // copy of an item
            for (id, _, body) in &page.items {
                if !body.is_empty() && !world.items_known.contains(id) {
                    found.push(broken(
                        if moves_that_saw_all {
                            "items:nobody-made-after-an-ordered-move"
                        } else {
                            "items:nobody-made"
                        },
                        format!(
                            "no user added the item {id} {body:?} of {} on d{d}",
                            page.path
                        ),
                    ));
                }
            }
            // Two devices made a page at one path: the older id stays
            let made_here: BTreeSet<&String> = world
                .pages_made
                .iter()
                .filter(|(_, path)| **path == page.path)
                .map(|(id, _)| id)
                .collect();
            if made_here.contains(&page.id) && made_here.first() != Some(&&page.id) {
                found.push(broken(
                    "pages:younger-id",
                    format!(
                        "{} of d{d} has {}, not the oldest of {made_here:?}",
                        page.path, page.id
                    ),
                ));
            }
        }
    }
    for (d, path, id) in world.asked() {
        if world.pages_deleted.contains(&id) {
            continue;
        }
        let kind = match states[d].page(&id) {
            Some(page) if page.path != path => "asked:moved-page",
            Some(_) => "asked:page-still-here",
            None => "asked:page-gone",
        };
        let sort = if path.starts_with("docs/tags/") {
            "tag"
        } else {
            "doc"
        };
        found.push(broken(
            format!("{kind}:{sort}"),
            format!("d{d} asks about {path}, the file of the page {id} that no user deleted"),
        ));
    }
}
