//! The sequences where more than one sync-info file pairs with the page file (issue #1797): two
//! devices export the same page text, so the original sync-info file and its conflicted copy both
//! name the hash of the page file. Each runs under any `PairRule`.
//!
//! The model has no axis whose value is missing from the page text: the body, the page and the
//! date of the item line are all written there. Two page files with the same text therefore have
//! the same values, and their sync-info files differ only in dots and vectors. The item id is in
//! the page text too, so two items with the same body never give the same page text.

use super::moves::Setup;
use super::*;

/// A and B delete Z on P without seeing each other. Their page files of P have the same text; B's
/// files become conflicted copies.
pub fn concurrent_deletes(setup: Setup) -> Run {
    let mut world = setup.world(&[A, B]);
    world.create_item(A, P, X);
    world.create_item(A, P, Z);
    world.settle(SETTLE).unwrap();
    world.delete_item(A, Z);
    world.delete_item(B, Z);
    export_and_upload(&mut world, A, P);
    export_and_upload(&mut world, B, P);
    finish(world, &[])
}

/// A and B each add an item to P at the same time: X by A and Y by B. Their ids differ, so the
/// page texts differ and no two sync-info files pair with one page file.
pub fn concurrent_adds(setup: Setup) -> Run {
    let mut world = setup.world(&[A, B]);
    world.create_item(A, P, Z);
    world.settle(SETTLE).unwrap();
    let by_a = world.create_item(A, P, X);
    let by_b = world.create_item(B, P, Y);
    export_and_upload(&mut world, A, P);
    export_and_upload(&mut world, B, P);
    finish(world, &[("by_a", by_a), ("by_b", by_b)])
}

/// As in `concurrent_deletes`, but B downloads A's files without importing them, so B has not seen
/// A's delete of Z. B then changes X and exports P over A's files.
pub fn later_edit_after_an_unseen_dot(setup: Setup) -> Run {
    let mut world = setup.world(&[A, B]);
    world.create_item(A, P, X);
    world.create_item(A, P, Z);
    world.settle(SETTLE).unwrap();
    world.delete_item(A, Z);
    world.delete_item(B, Z);
    export_and_upload(&mut world, A, P);
    export_and_upload(&mut world, B, P);
    download_page(&mut world, B, P);
    let later = world.edit(B, X);
    export_and_upload(&mut world, B, P);
    finish(world, &[("later", later)])
}

/// As in `concurrent_deletes`, with a third device C. C downloads and imports A's files of P
/// before B's conflicted copies reach it, changes X and exports P.
pub fn third_device_sees_one_paired_file_first(setup: Setup) -> Run {
    let mut world = setup.world(&[A, B, C]);
    world.create_item(A, P, X);
    world.create_item(A, P, Z);
    world.settle(SETTLE).unwrap();
    world.delete_item(A, Z);
    world.delete_item(B, Z);
    export_and_upload(&mut world, A, P);
    export_and_upload(&mut world, B, P);
    download_page(&mut world, C, P);
    world.import(C, P);
    let by_c = world.edit(C, X);
    export_and_upload(&mut world, C, P);
    finish(world, &[("by_c", by_c)])
}

/// The scenarios of this module under the setup, by name.
pub fn every_pair_scenario(setup: Setup) -> Vec<(&'static str, Run)> {
    vec![
        ("concurrent deletes", concurrent_deletes(setup)),
        ("concurrent adds", concurrent_adds(setup)),
        (
            "later edit after an unseen dot",
            later_edit_after_an_unseen_dot(setup),
        ),
        (
            "third device sees one paired file first",
            third_device_sees_one_paired_file_first(setup),
        ),
    ]
}
