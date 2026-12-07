//! The sequences of case 3 of decision 5 of ADR 115: counterexample 3 of ADR 116, its variant,
//! and the case-3 sequences of the five reviews of 2026-12-07. Each runs under any rule set, so
//! that a test can compare the rules as written with the fixed rules (issue #1795).
//!
//! The last scenarios compare where the date of a true conflict comes from (`DateSource`).
//!
//! Every scenario ends with `settle`: the events stop, and the waits of the fixed rules time out.
//!
//! The scenarios of the cross-page move (issue #1797) are in [`moves`].

// Each test file uses a part of the scenarios
#![allow(dead_code)]

pub mod moves;
pub mod pairs;

use std::collections::BTreeMap;

use sync_model::dropbox::Upload;
use sync_model::files::{page_file_name, sync_file_name};
use sync_model::ids::{DeviceName, Dot, EventId, ItemId, PageId};
use sync_model::properties::{Violation, check, oscillations};
use sync_model::rules::{DateSource, Fixed, MoveRule, PairRule, RuleSet};
use sync_model::world::World;

pub const A: DeviceName = DeviceName('a');
pub const B: DeviceName = DeviceName('b');
pub const C: DeviceName = DeviceName('c');
pub const P: PageId = PageId('P');
pub const Q: PageId = PageId('Q');
pub const X: ItemId = ItemId('X');
pub const Y: ItemId = ItemId('Y');
pub const Z: ItemId = ItemId('Z');

/// Enough steps for three devices and two pages to settle.
pub const SETTLE: usize = 400;

pub const AS_WRITTEN: RuleSet = RuleSet::AsWritten;

/// The fixed rules; the device may export a page while it waits (open choice (a), yes).
pub const FIXED: RuleSet = RuleSet::Fixed(Fixed {
    export_while_waiting: true,
    hash_memory: None,
});

/// The fixed rules; the device does not export a page while it waits (open choice (a), no).
pub const FIXED_NO_EXPORT: RuleSet = RuleSet::Fixed(Fixed {
    export_while_waiting: false,
    hash_memory: None,
});

/// The fixed rules, each device remembering only the newest hash per page (open choice (b)).
pub const FIXED_ONE_HASH: RuleSet = RuleSet::Fixed(Fixed {
    export_while_waiting: true,
    hash_memory: Some(1),
});

/// The world at the end of a scenario, and the values its events wrote, by name.
pub struct Run {
    pub world: World,
    pub values: BTreeMap<&'static str, EventId>,
    /// `settle` ended within its limit: the sync events stopped by themselves.
    pub quiet: bool,
}

impl Run {
    pub fn value(&self, name: &str) -> EventId {
        self.values[name]
    }
}

/// What a scenario broke, read from the properties and the observation of oscillations.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Broken {
    /// Property 1: the body values lost.
    pub lost: Vec<EventId>,
    /// Property 2: the devices and items that hold a value older than a change they have seen.
    pub rolled_back: Vec<(DeviceName, ItemId)>,
    /// Property 3: the devices did not converge after the events stopped.
    pub not_converged: bool,
    /// The devices differ in the values (bodies and pages) they hold, not only in dots or
    /// vectors.
    pub values_differ: bool,
    /// Property 5: the devices that hold an item deleted after they saw it.
    pub came_back: Vec<(DeviceName, ItemId)>,
    /// The devices and items whose held body came back to an earlier one while the events ran.
    pub oscillating: Vec<(DeviceName, ItemId)>,
    /// Property 4: the dots that name two exports, or changes of two pages.
    pub dots_reused: Vec<Dot>,
    /// The sync events never stopped: `settle` passed its limit.
    pub endless: bool,
}

pub fn broken(run: &Run) -> Broken {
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
            Violation::DotReused { dot } => broken.dots_reused.push(dot),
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
    broken.endless = !run.quiet;
    broken
}

pub fn not_converged() -> Broken {
    Broken {
        not_converged: true,
        ..Broken::default()
    }
}

/// Device `from` uploads both files of the page.
pub fn upload_page(world: &mut World, from: DeviceName, page: PageId) {
    world.upload(from, &page_file_name(page));
    world.upload(from, &sync_file_name(page));
}

/// Device `to` downloads both files of the page.
pub fn download_page(world: &mut World, to: DeviceName, page: PageId) {
    world.download(to, &page_file_name(page));
    world.download(to, &sync_file_name(page));
}

/// Exports the page and uploads both files, when the rules let the device export.
fn export_and_upload(world: &mut World, device: DeviceName, page: PageId) {
    if world.export(device, page) {
        upload_page(world, device, page);
    }
}

fn finish(mut world: World, values: &[(&'static str, EventId)]) -> Run {
    let quiet = world.settle(SETTLE).is_ok();
    Run {
        world,
        values: values.iter().copied().collect(),
        quiet,
    }
}

/// Counterexample 3 of ADR 116: the page file arrives two versions late.
pub fn counterexample_3(rules: RuleSet) -> Run {
    let mut world = World::with_rules(&[A, B], rules);
    // 1. A and B hold v1: X is "foo"
    let foo = world.create_item(A, P, X);
    world.create_item(A, P, Y);
    world.settle(SETTLE).unwrap();
    // 2. A makes X "bar" and exports v2, then changes Y and exports v3
    let bar = world.edit(A, X);
    export_and_upload(&mut world, A, P);
    let other = world.edit(A, Y);
    export_and_upload(&mut world, A, P);
    // 3. Only the sync-info file of v3 reaches B, and B imports
    world.download(B, &sync_file_name(P));
    world.import(B, P);
    // 5. The page file of v3 arrives
    world.download(B, &page_file_name(P));
    world.import(B, P);
    // 6. B exports, and A imports it
    export_and_upload(&mut world, B, P);
    download_page(&mut world, A, P);
    world.import(A, P);
    finish(world, &[("foo", foo), ("bar", bar), ("other", other)])
}

/// The variant of counterexample 3: while only the sync-info file of v3 has reached B, the user
/// of B changes X too ("baz"), and B exports P if the rules let it.
pub fn counterexample_3_with_a_concurrent_edit(rules: RuleSet) -> Run {
    let mut world = World::with_rules(&[A, B], rules);
    let foo = world.create_item(A, P, X);
    world.create_item(A, P, Y);
    world.settle(SETTLE).unwrap();
    let bar = world.edit(A, X);
    export_and_upload(&mut world, A, P);
    let other = world.edit(A, Y);
    export_and_upload(&mut world, A, P);
    world.download(B, &sync_file_name(P));
    world.import(B, P);
    // B changes X, not having seen "bar", and exports P while it waits
    let baz = world.edit(B, X);
    export_and_upload(&mut world, B, P);
    world.download(B, &page_file_name(P));
    world.import(B, P);
    finish(
        world,
        &[("foo", foo), ("bar", bar), ("other", other), ("baz", baz)],
    )
}

/// Review 1, item 1: B gets md1 of A, then s3 before md3. md2 added item Y. With
/// `timeout_first`, the pair timeout of B comes before md3.
pub fn page_file_of_v1_with_the_sync_file_of_v3(rules: RuleSet, timeout_first: bool) -> Run {
    let mut world = World::with_rules(&[A, B], rules);
    let first = world.create_item(A, P, X);
    export_and_upload(&mut world, A, P);
    // md1 reaches B, without its sync-info file
    world.download(B, &page_file_name(P));
    let added = world.create_item(A, P, Y);
    export_and_upload(&mut world, A, P);
    let edited = world.edit(A, X);
    export_and_upload(&mut world, A, P);
    world.download(B, &sync_file_name(P));
    world.import(B, P);
    if timeout_first {
        world.pair_timeout(B, P);
        export_and_upload(&mut world, B, P);
    }
    world.download(B, &page_file_name(P));
    world.import(B, P);
    finish(
        world,
        &[("first", first), ("added", added), ("edited", edited)],
    )
}

/// Review 4, F1 (and review 1, item 2), with B as the device C of the review: B holds v1 (X, Y,
/// Z). A changes X to "new" and deletes Z in v2, then changes Y in v3. s3 reaches B before md3.
pub fn page_file_two_versions_late_after_a_deletion(rules: RuleSet) -> Run {
    let mut world = World::with_rules(&[A, B], rules);
    let old = world.create_item(A, P, X);
    world.create_item(A, P, Y);
    world.create_item(A, P, Z);
    world.settle(SETTLE).unwrap();
    let new = world.edit(A, X);
    let deleted = world.delete_item(A, Z);
    export_and_upload(&mut world, A, P);
    let other = world.edit(A, Y);
    export_and_upload(&mut world, A, P);
    world.download(B, &sync_file_name(P));
    world.import(B, P);
    world.download(B, &page_file_name(P));
    world.import(B, P);
    export_and_upload(&mut world, B, P);
    finish(
        world,
        &[
            ("old", old),
            ("new", new),
            ("deleted", deleted),
            ("other", other),
        ],
    )
}

/// Review 3, item 1: A and B write in turns. B's page file is v2, its own export; s3 of A, whose
/// `prev_md_hash` is A's own v1, reaches B before md3.
pub fn alternating_writers_with_the_sync_file_first(rules: RuleSet) -> Run {
    let mut world = World::with_rules(&[A, B], rules);
    world.create_item(A, P, X);
    world.create_item(A, P, Y);
    world.settle(SETTLE).unwrap();
    let by_b = world.edit(B, Y);
    world.settle(SETTLE).unwrap();
    let by_a = world.edit(A, X);
    export_and_upload(&mut world, A, P);
    world.download(B, &sync_file_name(P));
    world.import(B, P);
    world.download(B, &page_file_name(P));
    world.import(B, P);
    export_and_upload(&mut world, B, P);
    finish(world, &[("by_b", by_b), ("by_a", by_a)])
}

/// Review 5, item 2 (and review 3, item 5; review 4, F1's other form): A and B export P at once.
/// The original names end as `P.md` of B and the sync-info file of A; C sees those two before the
/// conflicted copies. With `timeout_first`, the pair timeout of C comes before the copies.
pub fn concurrent_exports_with_the_copies_out_of_sight(rules: RuleSet, timeout_first: bool) -> Run {
    let mut world = World::with_rules(&[A, B, C], rules);
    world.create_item(A, P, X);
    world.settle(SETTLE).unwrap();
    // B first, so that A has the later date and wins
    let by_b = world.edit(B, X);
    let by_a = world.edit(A, X);
    world.export(A, P);
    world.export(B, P);
    world.upload(B, &page_file_name(P));
    world.upload(A, &page_file_name(P));
    world.upload(A, &sync_file_name(P));
    world.upload(B, &sync_file_name(P));
    download_page(&mut world, C, P);
    world.import(C, P);
    if timeout_first {
        world.pair_timeout(C, P);
    }
    // C exports what it took, and A imports it, before anyone sees the copies
    export_and_upload(&mut world, C, P);
    download_page(&mut world, A, P);
    world.import(A, P);
    finish(world, &[("by_b", by_b), ("by_a", by_a)])
}

/// Review 5, item 1: A changes the body of X on Q without exporting. B moves X to P and exports.
/// md of P reaches A before its sync-info file. With `timeout_first`, the pair timeout of A comes
/// before the sync-info file.
pub fn late_sync_file_after_a_move_against_an_unexported_edit(
    rules: RuleSet,
    timeout_first: bool,
) -> Run {
    late_sync_file_after_a_move_dated(rules, DateSource::ItemDate, timeout_first)
}

/// [`late_sync_file_after_a_move_against_an_unexported_edit`] with the given dates.
pub fn late_sync_file_after_a_move_dated(
    rules: RuleSet,
    dates: DateSource,
    timeout_first: bool,
) -> Run {
    let setup = moves::Setup {
        rules,
        dates,
        moves: MoveRule::AsWritten,
        pairs: PairRule::FirstOnly,
    };
    late_sync_file_after_a_move_with(setup, timeout_first)
}

/// [`late_sync_file_after_a_move_against_an_unexported_edit`] with the given rules, dates and rule
/// of moves.
pub fn late_sync_file_after_a_move_with(setup: moves::Setup, timeout_first: bool) -> Run {
    let mut world = setup.world(&[A, B]);
    world.create_item(A, P, Y);
    world.create_item(A, Q, X);
    world.settle(SETTLE).unwrap();
    let by_a = world.edit(A, X);
    world.move_item(B, X, P);
    export_and_upload(&mut world, B, P);
    export_and_upload(&mut world, B, Q);
    world.download(A, &page_file_name(P));
    world.import(A, P);
    if timeout_first {
        world.pair_timeout(A, P);
    }
    world.download(A, &sync_file_name(P));
    world.import(A, P);
    finish(world, &[("by_a", by_a)])
}

/// Review 2, item 6: another editor on B changes the fold of X (an axis the model leaves out), so
/// only the hash of X changes. B imports it (the pair never comes, so the pair timeout too). Then
/// A changes X.
pub fn another_editor_touches_an_item(rules: RuleSet) -> Run {
    let mut world = World::with_rules(&[A, B], rules);
    let created = world.create_item(A, P, X);
    world.settle(SETTLE).unwrap();
    world.touch_in_page_file(B, P, X);
    world.import(B, P);
    world.pair_timeout(B, P);
    let by_a = world.edit(A, X);
    finish(world, &[("created", created), ("by_a", by_a)])
}

/// Review 3, item 6: A moves X to Q, and then, before that reaches B, another editor on B
/// changes the body of X on P. The edit has the later date.
pub fn another_editor_edits_while_the_item_moves(rules: RuleSet) -> Run {
    let mut world = World::with_rules(&[A, B], rules);
    world.create_item(A, P, X);
    world.create_item(A, Q, Y);
    world.settle(SETTLE).unwrap();
    world.move_item(A, X, Q);
    let by_editor = world.edit_in_page_file(B, P, X);
    world.import(B, P);
    world.pair_timeout(B, P);
    finish(world, &[("by_editor", by_editor)])
}

/// Review 2, item 7 (and review 3, item 10; review 5, item 9): A deletes X and exports. An old
/// version of PetaJournal on B, which has not seen that, adds Y to its page file that still holds
/// X, and writes no sync-info file. Its upload becomes a conflicted copy.
pub fn an_old_version_adds_an_item_to_a_page_with_a_deleted_item(rules: RuleSet) -> Run {
    let mut world = World::with_rules(&[A, B], rules);
    world.create_item(A, P, X);
    world.create_item(A, P, Z);
    world.settle(SETTLE).unwrap();
    let deleted = world.delete_item(A, X);
    export_and_upload(&mut world, A, P);
    let added = world.add_in_page_file(B, P, Y);
    world.upload(B, &page_file_name(P));
    finish(world, &[("deleted", deleted), ("added", added)])
}

/// Edits keep coming: A and B change X in turns, three rounds, and each time the sync-info file
/// reaches the other device before the page file. The device exports right after its edit, if
/// the rules let it.
pub fn edits_in_turns_with_the_sync_file_first(rules: RuleSet) -> Run {
    let mut world = World::with_rules(&[A, B], rules);
    world.create_item(A, P, X);
    world.settle(SETTLE).unwrap();
    let mut values = Vec::new();
    let names = ["a1", "b1", "a2", "b2", "a3", "b3"];
    for (round, name) in names.iter().enumerate() {
        let (from, to) = if round % 2 == 0 { (A, B) } else { (B, A) };
        values.push((*name, world.edit(from, X)));
        export_and_upload(&mut world, from, P);
        world.download(to, &sync_file_name(P));
        world.import(to, P);
        world.download(to, &page_file_name(P));
        world.import(to, P);
    }
    finish(world, &values)
}

/// Review 3, item 4 (and review 1, item 3; review 2, item 8; review 4, F10; review 5, item 7): A
/// and B change the body of X at once, A first, and each exports before seeing the other. B's
/// upload becomes conflicted copies. A then changes another axis of X: it moves X from P to Q (the
/// model has no other axis). A imports B's copies, and B imports A's files. Then B changes
/// another item, Z on P, so that both devices export again. With `behind`, B's clock is ten
/// behind, so B's edit, later in true time, has the earlier date.
pub fn concurrent_edits_then_another_axis(rules: RuleSet, dates: DateSource, behind: bool) -> Run {
    let mut world = World::with_rules(&[A, B], rules).with_dates(dates);
    world.create_item(A, P, X);
    world.create_item(A, Q, Y);
    world.create_item(A, P, Z);
    world.settle(SETTLE).unwrap();
    if behind {
        world.set_clock(B, -10);
    }
    let by_a = world.edit(A, X);
    export_and_upload(&mut world, A, P);
    let by_b = world.edit(B, X);
    world.export(B, P);
    let copies = [page_file_name(P), sync_file_name(P)].map(|name| match world.upload(B, &name) {
        Upload::ConflictedCopy(copy) => copy,
        other => panic!("B's upload of {name} was {other:?}"),
    });
    world.move_item(A, X, Q);
    for copy in &copies {
        world.download(A, copy);
    }
    world.import(A, P);
    download_page(&mut world, B, P);
    world.import(B, P);
    world.edit(B, Z);
    finish(world, &[("by_a", by_a), ("by_b", by_b)])
}

/// A and B change the body of X at once, A first in true time. With `offset`, B's clock is that
/// far ahead (behind, when negative): -1 gives the two edits the same date, -10 gives B's edit the
/// earlier date.
pub fn concurrent_edits_with_a_clock(rules: RuleSet, dates: DateSource, offset: i64) -> Run {
    let mut world = World::with_rules(&[A, B], rules).with_dates(dates);
    world.create_item(A, P, X);
    world.settle(SETTLE).unwrap();
    world.set_clock(B, offset);
    let by_a = world.edit(A, X);
    let by_b = world.edit(B, X);
    finish(world, &[("by_a", by_a), ("by_b", by_b)])
}
