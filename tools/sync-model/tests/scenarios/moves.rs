//! The sequences of the cross-page move (issue #1797): counterexample 1 of ADR 116, its variant,
//! and the move sequences of the five reviews of 2026-12-07. Each runs under any rule set, source of
//! dates and rule of moves (`MoveRule`), so that a test can compare the rules as written with the
//! candidates.
//!
//! The export counter is one per device, but the vector is one per page: a moved item carries dots
//! numbered for the page it left into the page it enters.

use super::*;
use sync_model::world::World;

pub const R: PageId = PageId('R');

/// The rules a world follows: case 3, the dates of true conflicts, the cross-page move, and the
/// import of more than one paired sync-info file.
#[derive(Clone, Copy, Debug)]
pub struct Setup {
    pub rules: RuleSet,
    pub dates: DateSource,
    pub moves: MoveRule,
    pub pairs: PairRule,
}

impl Setup {
    pub fn world(self, devices: &[DeviceName]) -> World {
        World::with_rules(devices, self.rules)
            .with_dates(self.dates)
            .with_moves(self.moves)
            .with_pairs(self.pairs)
    }
}

/// The rules of moves, as written first and then the candidates M1 to M4.
pub const MOVE_RULES: [MoveRule; 5] = [
    MoveRule::AsWritten,
    MoveRule::NewDots,
    MoveRule::NewDotsOnEntry,
    MoveRule::SourceVector,
    MoveRule::VectorHoldsDots,
];

/// Counterexample 1 of ADR 116: A changes X on P and exports P, then changes Y on Q and exports Q.
/// Only Q reaches B. B moves X, with its old body, from P to Q and exports Q; A imports it.
pub fn counterexample_1(setup: Setup) -> Run {
    let mut world = setup.world(&[A, B]);
    let old = world.create_item(A, P, X);
    world.create_item(A, Q, Y);
    world.settle(SETTLE).unwrap();
    let edited = world.edit(A, X);
    export_and_upload(&mut world, A, P);
    world.edit(A, Y);
    export_and_upload(&mut world, A, Q);
    download_page(&mut world, B, Q);
    world.import(B, Q);
    world.move_item(B, X, Q);
    export_and_upload(&mut world, B, Q);
    export_and_upload(&mut world, B, P);
    download_page(&mut world, A, Q);
    world.import(A, Q);
    finish(world, &[("old", old), ("edited", edited)])
}

/// The variant of counterexample 1: A does not export P after its edit of X, and B changes the body
/// of X too before it moves X to Q.
pub fn counterexample_1_with_a_concurrent_edit(setup: Setup) -> Run {
    let mut world = setup.world(&[A, B]);
    world.create_item(A, P, X);
    world.create_item(A, Q, Y);
    world.settle(SETTLE).unwrap();
    let edited = world.edit(A, X);
    world.edit(A, Y);
    export_and_upload(&mut world, A, Q);
    download_page(&mut world, B, Q);
    world.import(B, Q);
    let concurrent = world.edit(B, X);
    world.move_item(B, X, Q);
    export_and_upload(&mut world, B, Q);
    download_page(&mut world, A, Q);
    world.import(A, Q);
    finish(world, &[("edited", edited), ("concurrent", concurrent)])
}

/// Review 2, item 2: B made X on Q. A changes X on Q and exports Q, then changes Z on P and exports
/// P. Only P reaches B. B moves X, with its old body, from Q to P and exports; A imports P. The
/// old body's dot is B's, which A's vector of P has never held.
pub fn move_over_an_edit_with_a_dot_of_another_device(setup: Setup) -> Run {
    let mut world = setup.world(&[A, B]);
    world.create_item(B, Q, X);
    world.create_item(A, P, Z);
    world.settle(SETTLE).unwrap();
    let by_a = world.edit(A, X);
    export_and_upload(&mut world, A, Q);
    world.edit(A, Z);
    export_and_upload(&mut world, A, P);
    download_page(&mut world, B, P);
    world.import(B, P);
    world.move_item(B, X, P);
    export_and_upload(&mut world, B, P);
    export_and_upload(&mut world, B, Q);
    download_page(&mut world, A, P);
    world.import(A, P);
    finish(world, &[("by_a", by_a)])
}

/// Review 3, item 2: B changes Y on Q without exporting Q, then changes Z on P and exports P. A
/// imports P, moves Y from Q to P with its old body, and exports; B imports P.
pub fn move_over_an_unexported_edit_of_the_left_page(setup: Setup) -> Run {
    let mut world = setup.world(&[A, B]);
    world.create_item(A, Q, Y);
    world.create_item(A, P, Z);
    world.settle(SETTLE).unwrap();
    let by_b = world.edit(B, Y);
    world.edit(B, Z);
    export_and_upload(&mut world, B, P);
    download_page(&mut world, A, P);
    world.import(A, P);
    world.move_item(A, Y, P);
    export_and_upload(&mut world, A, P);
    export_and_upload(&mut world, A, Q);
    download_page(&mut world, B, P);
    world.import(B, P);
    finish(world, &[("by_b", by_b)])
}

/// Review 3, item 2, the other way: B changes X on P and exports P; A imports it, changes X, and
/// moves X to Q. B imports Q first. With `behind`, A's clock is ten behind, so A's edit, made
/// after seeing B's, has the earlier date.
pub fn move_after_seeing_an_edit(setup: Setup, behind: bool) -> Run {
    let mut world = setup.world(&[A, B]);
    world.create_item(A, P, X);
    world.create_item(A, Q, Y);
    world.settle(SETTLE).unwrap();
    let by_b = world.edit(B, X);
    export_and_upload(&mut world, B, P);
    download_page(&mut world, A, P);
    world.import(A, P);
    if behind {
        world.set_clock(A, -10);
    }
    let by_a = world.edit(A, X);
    world.move_item(A, X, Q);
    export_and_upload(&mut world, A, P);
    export_and_upload(&mut world, A, Q);
    download_page(&mut world, B, Q);
    world.import(B, Q);
    download_page(&mut world, B, P);
    world.import(B, P);
    finish(world, &[("by_b", by_b), ("by_a", by_a)])
}

/// Review 2, item 3, review 3, item 3 and review 4, F8: B changes the body of X on P without
/// exporting. A moves X from P to Q and exports both pages. B gets the left page P first (or, with
/// `target_first`, the target page Q first) and imports each page as it arrives.
pub fn move_against_an_unexported_edit(setup: Setup, target_first: bool) -> Run {
    let mut world = setup.world(&[A, B]);
    world.create_item(A, P, X);
    world.create_item(A, Q, Y);
    world.settle(SETTLE).unwrap();
    let by_b = world.edit(B, X);
    world.move_item(A, X, Q);
    export_and_upload(&mut world, A, P);
    export_and_upload(&mut world, A, Q);
    let order = if target_first { [Q, P] } else { [P, Q] };
    for page in order {
        download_page(&mut world, B, page);
        world.import(B, page);
    }
    finish(world, &[("by_b", by_b)])
}

/// Review 4, F2: B makes X on P. A moves X to Q, and both devices settle. Then A deletes X on Q.
pub fn move_then_delete(setup: Setup) -> Run {
    let mut world = setup.world(&[A, B]);
    let created = world.create_item(B, P, X);
    world.create_item(A, Q, Y);
    world.settle(SETTLE).unwrap();
    world.move_item(A, X, Q);
    world.settle(SETTLE).unwrap();
    let deleted = world.delete_item(A, X);
    finish(world, &[("created", created), ("deleted", deleted)])
}

/// Review 1, item 4 (and review 4, F2, when Q comes first): B makes X on P, A moves X to Q and
/// exports both pages, and B gets Q before P. With `ahead`, B's clock is a hundred ahead, so B's
/// position, which A saw before moving X, has the later date.
pub fn move_seen_by_the_target_first(setup: Setup, ahead: bool) -> Run {
    let mut world = setup.world(&[A, B]);
    if ahead {
        world.set_clock(B, 100);
    }
    let created = world.create_item(B, P, X);
    world.create_item(A, Q, Y);
    world.settle(SETTLE).unwrap();
    world.move_item(A, X, Q);
    export_and_upload(&mut world, A, P);
    export_and_upload(&mut world, A, Q);
    download_page(&mut world, B, Q);
    world.import(B, Q);
    download_page(&mut world, B, P);
    world.import(B, P);
    finish(world, &[("created", created)])
}

/// Review 5, item 5: B changes X on P (number k), then Y on Q (k + 1), and exports only Q. A
/// imports Q, moves X from P to Q with its old body, and exports. B imports A's Q before anyone
/// has seen B's P.
pub fn move_hides_an_edit_numbered_below_the_target_vector(setup: Setup) -> Run {
    let mut world = setup.world(&[A, B]);
    world.create_item(A, P, X);
    world.create_item(A, Q, Y);
    world.settle(SETTLE).unwrap();
    let by_b = world.edit(B, X);
    let other = world.edit(B, Y);
    export_and_upload(&mut world, B, Q);
    download_page(&mut world, A, Q);
    world.import(A, Q);
    world.move_item(A, X, Q);
    export_and_upload(&mut world, A, Q);
    export_and_upload(&mut world, A, P);
    download_page(&mut world, B, Q);
    world.import(B, Q);
    finish(world, &[("by_b", by_b), ("other", other)])
}

/// Move there and back: A moves X from P to Q, both devices settle, and B moves X back to P. With
/// `edit`, A changes the body of X on Q before it sees B's move.
pub fn move_there_and_back(setup: Setup, edit: bool) -> Run {
    let mut world = setup.world(&[A, B]);
    world.create_item(A, P, X);
    world.create_item(A, Q, Y);
    world.settle(SETTLE).unwrap();
    world.move_item(A, X, Q);
    world.settle(SETTLE).unwrap();
    world.move_item(B, X, P);
    let mut values = Vec::new();
    if edit {
        values.push(("by_a", world.edit(A, X)));
    }
    finish(world, &values)
}

/// Two devices move X at once: A to Q, then B to R.
pub fn concurrent_moves_to_two_pages(setup: Setup) -> Run {
    let mut world = setup.world(&[A, B]);
    world.create_item(A, P, X);
    world.create_item(A, Q, Y);
    world.create_item(A, R, Z);
    world.settle(SETTLE).unwrap();
    world.move_item(A, X, Q);
    world.move_item(B, X, R);
    finish(world, &[])
}

/// A moves X from P to Q while B deletes X on P.
pub fn concurrent_move_and_delete(setup: Setup) -> Run {
    let mut world = setup.world(&[A, B]);
    world.create_item(A, P, X);
    world.create_item(A, Q, Y);
    world.settle(SETTLE).unwrap();
    world.move_item(A, X, Q);
    let deleted = world.delete_item(B, X);
    finish(world, &[("deleted", deleted)])
}

/// A plain move: A moves X from P to Q and exports both pages. B gets the left page first (or,
/// with `target_first`, the target page first: the left page's files arrive late).
pub fn plain_move(setup: Setup, target_first: bool) -> Run {
    let mut world = setup.world(&[A, B]);
    world.create_item(A, P, X);
    world.create_item(A, Q, Y);
    world.settle(SETTLE).unwrap();
    world.move_item(A, X, Q);
    export_and_upload(&mut world, A, P);
    export_and_upload(&mut world, A, Q);
    let order = if target_first { [Q, P] } else { [P, Q] };
    for page in order {
        download_page(&mut world, B, page);
        world.import(B, page);
    }
    finish(world, &[])
}

/// A carried dot covers an unseen edit: B changes Y on Q without exporting (number k), then X on P
/// (k + 1) and exports P. A imports P, changes Y too, moves X to Q, and exports Q; B imports Q.
/// Under `MoveRule::VectorHoldsDots`, A's vector of Q takes b:k+1 from X's body dot.
pub fn carried_dot_covers_an_unseen_edit(setup: Setup) -> Run {
    let mut world = setup.world(&[A, B]);
    world.create_item(A, P, X);
    world.create_item(A, Q, Y);
    world.settle(SETTLE).unwrap();
    let by_b = world.edit(B, Y);
    world.edit(B, X);
    export_and_upload(&mut world, B, P);
    download_page(&mut world, A, P);
    world.import(A, P);
    let by_a = world.edit(A, Y);
    world.move_item(A, X, Q);
    export_and_upload(&mut world, A, Q);
    download_page(&mut world, B, Q);
    world.import(B, Q);
    finish(world, &[("by_b", by_b), ("by_a", by_a)])
}

/// Every move scenario under the setup, by name.
pub fn every_move_scenario(setup: Setup) -> Vec<(&'static str, Run)> {
    vec![
        ("counterexample 1", counterexample_1(setup)),
        (
            "counterexample 1, concurrent edit",
            counterexample_1_with_a_concurrent_edit(setup),
        ),
        (
            "review 5-1 (#1796)",
            late_sync_file_after_a_move_with(setup, false),
        ),
        (
            "review 5-1 (#1796), timeout",
            late_sync_file_after_a_move_with(setup, true),
        ),
        (
            "review 2-2",
            move_over_an_edit_with_a_dot_of_another_device(setup),
        ),
        (
            "review 3-2",
            move_over_an_unexported_edit_of_the_left_page(setup),
        ),
        (
            "review 3-2 reverse",
            move_after_seeing_an_edit(setup, false),
        ),
        (
            "review 3-2 reverse, clock behind",
            move_after_seeing_an_edit(setup, true),
        ),
        (
            "review 2-3, left page first",
            move_against_an_unexported_edit(setup, false),
        ),
        (
            "review 4-F8, target page first",
            move_against_an_unexported_edit(setup, true),
        ),
        ("review 4-F2, move then delete", move_then_delete(setup)),
        (
            "review 1-4, target first",
            move_seen_by_the_target_first(setup, false),
        ),
        (
            "review 1-4, target first, clock ahead",
            move_seen_by_the_target_first(setup, true),
        ),
        (
            "review 5-5",
            move_hides_an_edit_numbered_below_the_target_vector(setup),
        ),
        ("there and back", move_there_and_back(setup, false)),
        ("there and back, edit", move_there_and_back(setup, true)),
        ("two moves", concurrent_moves_to_two_pages(setup)),
        ("move and delete", concurrent_move_and_delete(setup)),
        ("plain move, left first", plain_move(setup, false)),
        ("plain move, target first", plain_move(setup, true)),
        ("carried dot", carried_dot_covers_an_unseen_edit(setup)),
    ]
}

/// A short code of what a run broke: L lost, R rolled back, C came back, V values differ, T the
/// values are equal but the dots or dates of an item differ, S only the vectors differ, O
/// oscillation, D dot reused, E endless; `-` when nothing broke.
pub fn code(run: &Run) -> String {
    let broken = broken(run);
    let sync_only = broken.not_converged && !broken.values_differ;
    let mut items = run.world.devices.values().map(|device| &device.items);
    let first = items.next();
    let items_equal = items.all(|items| Some(items) == first);
    let marks = [
        (!broken.lost.is_empty(), 'L'),
        (!broken.rolled_back.is_empty(), 'R'),
        (!broken.came_back.is_empty(), 'C'),
        (broken.not_converged && broken.values_differ, 'V'),
        (sync_only && !items_equal, 'T'),
        (sync_only && items_equal, 'S'),
        (!broken.oscillating.is_empty(), 'O'),
        (!broken.dots_reused.is_empty(), 'D'),
        (broken.endless, 'E'),
    ];
    let code: String = marks
        .iter()
        .filter(|(on, _)| *on)
        .map(|(_, mark)| *mark)
        .collect();
    if code.is_empty() {
        "-".to_string()
    } else {
        code
    }
}
