//! The properties of ADR 116, checked against the ghost record, never against the rules' dots.
//!
//! The model checks them where a test calls [`check`]: at the end of a sequence, after
//! [`crate::world::World::settle`], and at the steps a counterexample names. Checking them in every
//! state of every order is step 2 of ADR 116.

use std::collections::BTreeSet;

use crate::ids::{DeviceName, Dot, EventId, ItemId, PageId};
use crate::world::{DotUse, Kind, World};

/// A broken property.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Violation {
    /// 1. A body value is in no DB and no `.conflict` file, though no user event that saw it
    /// replaced it.
    ValueLost { item: ItemId, value: EventId },
    /// 2. The device holds a value older than a change it has seen, made after seeing that value.
    RolledBack {
        device: DeviceName,
        item: ItemId,
        value: EventId,
        newer: EventId,
    },
    /// 3. The devices hold different items, dots or vectors.
    NotConverged,
    /// 4. One dot names two exports, or changes of two pages.
    DotReused { dot: Dot },
    /// 5. The device holds an item that a deletion it has seen removed after seeing that value.
    CameBack {
        device: DeviceName,
        item: ItemId,
        deleted_by: EventId,
    },
}

/// Every broken property, in order. `NotConverged` means something only once the world settled.
pub fn check(world: &World) -> Vec<Violation> {
    let _ = world;
    todo!()
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: DeviceName = DeviceName('a');
    const B: DeviceName = DeviceName('b');
    const P: PageId = PageId('P');
    const Q: PageId = PageId('Q');
    const X: ItemId = ItemId('X');

    /// Two devices that both hold item X on page P.
    fn synced() -> (World, EventId) {
        let mut world = World::new(&[A, B]);
        let created = world.create_item(A, P, X);
        world.settle(100).unwrap();
        (world, created)
    }

    fn set_body(world: &mut World, device: DeviceName, value: EventId) {
        world
            .devices
            .get_mut(&device)
            .unwrap()
            .items
            .get_mut(&X)
            .unwrap()
            .body = value;
    }

    // 同期を終えた2台は、どの性質も破らない。
    #[test]
    fn a_settled_world_breaks_nothing() {
        let (mut world, _) = synced();
        world.edit(B, X);
        world.settle(100).unwrap();
        assert_eq!(check(&world), vec![]);
    }

    // どのDBにも.conflictのファイルにも無い本文の値は、失われたとされる。
    #[test]
    fn a_value_in_no_db_and_no_conflict_file_is_lost() {
        let (mut world, created) = synced();
        let edited = world.edit(A, X);
        set_body(&mut world, A, created);
        assert!(check(&world).contains(&Violation::ValueLost {
            item: X,
            value: edited
        }));
        world.conflict_files.push((X, edited));
        assert!(!check(&world).contains(&Violation::ValueLost {
            item: X,
            value: edited
        }));
    }

    // その値を見たうえでの編集が置き換えた値は、失われたとされない。
    #[test]
    fn a_value_replaced_after_being_seen_is_not_lost() {
        let (mut world, created) = synced();
        world.edit(A, X);
        world.edit(B, X);
        let lost = |violation: &Violation| matches!(violation, Violation::ValueLost { value, .. } if *value == created);
        assert!(!check(&world).iter().any(lost));
    }

    // DBを失って、どのファイルにも無かった値は、失われたとされない。
    #[test]
    fn a_value_only_in_a_lost_db_is_not_counted() {
        let (mut world, _) = synced();
        let edited = world.edit(A, X);
        world.lose_db(A);
        assert!(!check(&world).contains(&Violation::ValueLost {
            item: X,
            value: edited
        }));
    }

    // 見たうえでの変更より古い値を持つ端末は、巻き戻ったとされる。
    #[test]
    fn an_older_value_after_a_seen_change_is_a_rollback() {
        let (mut world, created) = synced();
        let edited = world.edit(A, X);
        set_body(&mut world, A, created);
        assert!(check(&world).contains(&Violation::RolledBack {
            device: A,
            item: X,
            value: created,
            newer: edited
        }));
        assert!(
            !check(&world)
                .iter()
                .any(|v| matches!(v, Violation::RolledBack { device: B, .. }))
        );
    }

    // 並行な変更が勝った値は、巻き戻ったとされない。
    #[test]
    fn a_concurrent_winner_is_not_a_rollback() {
        let (mut world, _) = synced();
        world.edit(A, X);
        world.edit(B, X);
        world.settle(100).unwrap();
        assert!(
            !check(&world)
                .iter()
                .any(|v| matches!(v, Violation::RolledBack { .. }))
        );
    }

    // 2台の項目が違えば、そろっていないとされる。
    #[test]
    fn different_items_are_not_converged() {
        let (mut world, _) = synced();
        world.edit(A, X);
        assert!(check(&world).contains(&Violation::NotConverged));
    }

    // 2台のベクトルだけが違っても、そろっていないとされる。
    #[test]
    fn different_vectors_are_not_converged() {
        let (mut world, _) = synced();
        let vectors = &mut world.devices.get_mut(&B).unwrap().page_vectors;
        vectors.get_mut(&P).unwrap().raise(B, 9);
        assert!(check(&world).contains(&Violation::NotConverged));
    }

    // 空のベクトルは、ベクトルが無いのと同じとみなす。
    #[test]
    fn an_empty_vector_counts_as_none() {
        let (mut world, _) = synced();
        world
            .devices
            .get_mut(&B)
            .unwrap()
            .page_vectors
            .insert(Q, Default::default());
        assert_eq!(check(&world), vec![]);
    }

    // 1つのドットが2つの書き出しに付けば、ドットが使い回されたとされる。
    #[test]
    fn one_dot_on_two_exports_is_reused() {
        let (mut world, _) = synced();
        let dot = Dot::new(A, 1);
        world
            .ghost
            .dot_uses
            .get_mut(&dot)
            .unwrap()
            .push(DotUse::Export(P));
        assert!(check(&world).contains(&Violation::DotReused { dot }));
    }

    // 1つのドットが2つのページの変更に付けば、ドットが使い回されたとされる。
    #[test]
    fn one_dot_on_two_pages_is_reused() {
        let (mut world, _) = synced();
        let dot = Dot::new(A, 1);
        world
            .ghost
            .dot_uses
            .get_mut(&dot)
            .unwrap()
            .push(DotUse::Event(Q));
        assert!(check(&world).contains(&Violation::DotReused { dot }));
    }

    // 見たうえで消した項目を、その消去を見た端末が持てば、戻ってきたとされる。
    #[test]
    fn an_item_deleted_after_being_seen_comes_back() {
        let (mut world, _) = synced();
        let item = world.device(A).items[&X];
        let deleted = world.delete_item(A, X);
        world.devices.get_mut(&A).unwrap().items.insert(X, item);
        assert!(check(&world).contains(&Violation::CameBack {
            device: A,
            item: X,
            deleted_by: deleted
        }));
        assert!(
            !check(&world)
                .iter()
                .any(|v| matches!(v, Violation::CameBack { device: B, .. }))
        );
    }

    // 消去が見ていない編集で残った項目は、戻ってきたとされない。
    #[test]
    fn an_item_kept_by_an_unseen_edit_did_not_come_back() {
        let (mut world, _) = synced();
        world.delete_item(A, X);
        world.edit(B, X);
        world.settle(100).unwrap();
        assert!(
            !check(&world)
                .iter()
                .any(|v| matches!(v, Violation::CameBack { .. }))
        );
    }
}
