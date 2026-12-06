//! The three counterexamples of the Context of ADR 116, each driven as the exact sequence of the
//! ADR, and one more that the model found while driving the first.
//!
//! The dot numbers are smaller than in the ADR (`a-3` for `a-15`), in the same relation.

use sync_model::files::{File, page_file_name, sync_file_name};
use sync_model::ids::{DeviceName, Dot, EventId, ItemId, PageId};
use sync_model::properties::{Violation, check};
use sync_model::rules::Case;
use sync_model::world::World;

const A: DeviceName = DeviceName('a');
const B: DeviceName = DeviceName('b');
const P: PageId = PageId('P');
const Q: PageId = PageId('Q');
const X: ItemId = ItemId('X');
const Y: ItemId = ItemId('Y');

/// Enough steps for two devices and two pages to settle.
const SETTLE: usize = 200;

/// Device `from` uploads both files of the page.
fn upload_page(world: &mut World, from: DeviceName, page: PageId) {
    world.upload(from, &page_file_name(page));
    world.upload(from, &sync_file_name(page));
}

/// Device `to` downloads both files of the page.
fn download_page(world: &mut World, to: DeviceName, page: PageId) {
    world.download(to, &page_file_name(page));
    world.download(to, &sync_file_name(page));
}

fn body(world: &World, device: DeviceName, item: ItemId) -> EventId {
    world.device(device).items[&item].body
}

fn sync_dot(world: &World, device: DeviceName, page: PageId) -> Dot {
    match &world
        .device(device)
        .folder
        .get(&sync_file_name(page))
        .unwrap()
        .content
    {
        File::Sync(sync) => sync.dot,
        File::Page(_) => panic!("not a sync-info file"),
    }
}

fn lost(world: &World) -> Vec<EventId> {
    let lost = check(world)
        .into_iter()
        .filter_map(|violation| match violation {
            Violation::ValueLost { value, .. } => Some(value),
            _ => None,
        });
    lost.collect()
}

// 反例1（ページをまたぐ移動）は、ADR 115の表の順では再現せず、端末Aは自分の本文を残し、どの性質も破れない。
// 手順5では、Bの古い本文のドットがAのQのベクトルに含まれるので、「Dを残す」行が「Fを採る」行より先に効く。
#[test]
fn counterexample_1_the_cross_page_move_keeps_the_edit_by_the_order_of_the_table() {
    let mut world = World::new(&[A, B]);
    let old = world.create_item(A, P, X);
    world.create_item(A, Q, Y);
    world.settle(SETTLE).unwrap();

    // 1. A changes the body of X on P, and exports P
    let edited = world.edit(A, X);
    world.export(A, P);
    upload_page(&mut world, A, P);
    // 2. A changes another item on Q, and exports Q
    world.edit(A, Y);
    world.export(A, Q);
    upload_page(&mut world, A, Q);
    let q_dot = sync_dot(&world, A, Q);
    // 3. Only the two files of Q reach B, and B imports them
    download_page(&mut world, B, Q);
    assert_eq!(world.import(B, Q), vec![Case::Matched]);
    assert_eq!(world.device(B).page_vectors[&Q].get(A), q_dot.counter);
    // 4. B moves X from P to Q, with its old body, and exports Q
    world.move_item(B, X, Q);
    assert_eq!(body(&world, B, X), old);
    world.export(B, Q);
    upload_page(&mut world, B, Q);
    // 5. A imports the Q of B
    download_page(&mut world, A, Q);
    assert_eq!(world.import(A, Q), vec![Case::Matched]);

    assert_eq!(body(&world, A, X), edited);
    assert_eq!(world.device(A).items[&X].page, Q);
    assert_eq!(lost(&world), vec![]);
    world.settle(SETTLE).unwrap();
    assert_eq!(check(&world), vec![]);
}

// 反例1の変形として、端末BもXの本文を変えてから移し、端末AがPを書き出していないと、端末Aの編集はどこにも残らない。
// Aの編集のドットは、Bが見ていないのに、BのQのベクトルに含まれる（書き出しの番号は端末に1つ、ベクトルはページごと）。
#[test]
fn a_cross_page_move_after_a_concurrent_edit_loses_the_unexported_edit() {
    let mut world = World::new(&[A, B]);
    world.create_item(A, P, X);
    world.create_item(A, Q, Y);
    world.settle(SETTLE).unwrap();

    // A changes X on P without exporting P, then changes Y on Q and exports Q
    let edited = world.edit(A, X);
    world.edit(A, Y);
    world.export(A, Q);
    upload_page(&mut world, A, Q);
    download_page(&mut world, B, Q);
    world.import(B, Q);
    // B changes the body of X, which it has not seen A change, and moves X to Q
    let concurrent = world.edit(B, X);
    world.move_item(B, X, Q);
    world.export(B, Q);
    upload_page(&mut world, B, Q);
    download_page(&mut world, A, Q);
    world.import(A, Q);

    assert_eq!(body(&world, A, X), concurrent);
    assert_eq!(lost(&world), vec![edited]);
    world.settle(SETTLE).unwrap();
    assert_eq!(lost(&world), vec![edited]);
    assert!(!world.conflict_files.contains(&(X, edited)));
}

// 反例2（DBを失う）は再現し、端末Aの新しい編集は端末Bに入らず、2台はそろわず、1つのドットが2つの書き出しを指す。
#[test]
fn counterexample_2_losing_the_db_reuses_a_dot_and_never_converges() {
    let mut world = World::new(&[A, B]);
    world.create_item(A, P, X);
    world.settle(SETTLE).unwrap();
    // 1. A has exported up to a-3, and the vector of B holds a:3
    world.edit(A, X);
    world.settle(SETTLE).unwrap();
    let before = world.edit(A, X);
    world.settle(SETTLE).unwrap();
    assert_eq!(world.device(B).page_vectors[&P].get(A), 3);
    assert_eq!(body(&world, B, X), before);

    // 2. A loses its DB, and imports its folder again
    world.lose_db(A);
    assert_eq!(world.import(A, P), vec![Case::Matched]);
    assert_eq!(body(&world, A, X), before);
    // 3. A changes X and exports it with the dot a-1
    let after = world.edit(A, X);
    world.export(A, P);
    assert_eq!(sync_dot(&world, A, P), Dot::new(A, 1));
    upload_page(&mut world, A, P);
    // 4. B imports it. a-1 is in the a:3 of B, so B keeps its value
    download_page(&mut world, B, P);
    assert_eq!(world.import(B, P), vec![Case::Matched]);
    assert_eq!(body(&world, B, X), before);

    world.settle(SETTLE).unwrap();
    assert_eq!(body(&world, A, X), after);
    assert_eq!(body(&world, B, X), before);
    let violations = check(&world);
    assert!(violations.contains(&Violation::NotConverged));
    assert!(violations.contains(&Violation::DotReused {
        dot: Dot::new(A, 1)
    }));
    assert!(violations.contains(&Violation::RolledBack {
        device: B,
        item: X,
        value: before,
        newer: after
    }));
    assert_eq!(lost(&world), vec![]);
}

// 反例3（ページのファイルが2版遅れて届く）は再現し、"bar"は、どの端末のDBにも.conflictのファイルにも残らない。
#[test]
fn counterexample_3_a_page_file_two_versions_late_loses_the_edit() {
    let mut world = World::new(&[A, B]);
    // 1. A and B hold v1: X is "foo"
    let foo = world.create_item(A, P, X);
    world.create_item(A, P, Y);
    world.settle(SETTLE).unwrap();

    // 2. A makes X "bar" and exports v2, then changes another item and exports v3
    let bar = world.edit(A, X);
    world.export(A, P);
    upload_page(&mut world, A, P);
    let other = world.edit(A, Y);
    world.export(A, P);
    upload_page(&mut world, A, P);
    // 3. Only the sync-info file of v3 reaches B
    world.download(B, &sync_file_name(P));
    // 4. B imports: case 3. B takes "foo" from the page file, and the vector a:3
    assert_eq!(world.import(B, P), vec![Case::Unpaired]);
    assert_eq!(body(&world, B, X), foo);
    assert_eq!(world.device(B).page_vectors[&P].get(A), 3);
    // 5. The page file of v3 arrives: case 1. a-2 is in a:3, so B keeps "foo"
    world.download(B, &page_file_name(P));
    assert_eq!(world.import(B, P), vec![Case::Matched]);
    assert_eq!(body(&world, B, X), foo);
    // 6. B exports, and A takes "foo" too
    world.export(B, P);
    upload_page(&mut world, B, P);
    download_page(&mut world, A, P);
    world.import(A, P);
    assert_eq!(body(&world, A, X), foo);

    assert_eq!(lost(&world), vec![bar, other]);
    world.settle(SETTLE).unwrap();
    assert_eq!(lost(&world), vec![bar, other]);
}
