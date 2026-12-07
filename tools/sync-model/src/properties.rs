//! The properties of ADR 116, checked against the ghost record, never against the rules' dots.
//!
//! The model checks them where a test calls [`check`]: at the end of a sequence, after
//! [`crate::world::World::settle`], and at the steps a counterexample names. Checking them in every
//! state of every order is step 2 of ADR 116.

use std::collections::{BTreeMap, BTreeSet};

use crate::ids::{DeviceName, Dot, EventId, ItemId, PageId, VersionVector};
use crate::world::{DotUse, Kind, World};

/// A broken property.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Violation {
    /// Property 1: a body value is in no DB and no `.conflict` file, though no user event that
    /// saw it replaced it.
    ValueLost { item: ItemId, value: EventId },
    /// Property 2: the device holds a value older than a change it has seen, made after seeing that value.
    RolledBack {
        device: DeviceName,
        item: ItemId,
        value: EventId,
        newer: EventId,
    },
    /// Property 3: the devices hold different items, dots or vectors.
    NotConverged,
    /// Property 4: one dot names two exports, or changes of two pages.
    DotReused { dot: Dot },
    /// Property 5: the device holds an item that a deletion it has seen removed after seeing that value.
    CameBack {
        device: DeviceName,
        item: ItemId,
        deleted_by: EventId,
    },
}

/// Every broken property, in order. `NotConverged` means something only once the world settled.
pub fn check(world: &World) -> Vec<Violation> {
    let mut violations = lost_values(world);
    violations.extend(held_against_seen_events(world));
    if !converged(world) {
        violations.push(Violation::NotConverged);
    }
    violations.extend(reused_dots(world));
    violations.sort();
    violations.dedup();
    violations
}

/// Property 1.
fn lost_values(world: &World) -> Vec<Violation> {
    let events = &world.ghost.events;
    let replaced = |id: EventId, item: ItemId| {
        let replacing = |kind: Kind| matches!(kind, Kind::Edit | Kind::Delete);
        events.values().any(|later| {
            later.item == item && replacing(later.kind) && later.seen_before.contains(&id)
        })
    };
    let held = |id: EventId, item: ItemId| {
        let in_db = world
            .devices
            .values()
            .any(|device| device.items.get(&item).is_some_and(|held| held.body == id));
        in_db || world.conflict_files.contains(&(item, id))
    };
    let lost = events.iter().filter(|&(&id, event)| {
        matches!(event.kind, Kind::Create | Kind::Edit)
            && !world.ghost.lost_with_db.contains(&id)
            && !replaced(id, event.item)
            && !held(id, event.item)
    });
    lost.map(|(&value, event)| Violation::ValueLost {
        item: event.item,
        value,
    })
    .collect()
}

/// Properties 2 and 5: a device holds a body value that a user event it has seen replaced or
/// deleted after seeing that value. A move writes no body, and the position is left out (ADR 115,
/// decision 8).
fn held_against_seen_events(world: &World) -> Vec<Violation> {
    let mut violations = Vec::new();
    for device in world.devices.values() {
        let Some(history) = world.ghost.histories.get(&device.name) else {
            continue;
        };
        for (&item, held) in &device.items {
            for &id in history {
                let event = &world.ghost.events[&id];
                if event.item != item || id == held.body || !event.seen_before.contains(&held.body)
                {
                    continue;
                }
                let (device, value) = (device.name, held.body);
                match event.kind {
                    Kind::Create | Kind::Edit => violations.push(Violation::RolledBack {
                        device,
                        item,
                        value,
                        newer: id,
                    }),
                    Kind::Delete => violations.push(Violation::CameBack {
                        device,
                        item,
                        deleted_by: id,
                    }),
                    Kind::Move => {}
                }
            }
        }
    }
    violations
}

/// Property 3: every device holds the same items, dots and vectors.
fn converged(world: &World) -> bool {
    let empty = VersionVector::new();
    let mut states = world.devices.values().map(|device| {
        let vectors: Vec<_> = device
            .page_vectors
            .iter()
            .filter(|(_, vector)| **vector != empty)
            .collect();
        (&device.items, vectors)
    });
    let Some(first) = states.next() else {
        return true;
    };
    states.all(|state| state == first)
}

/// Property 4.
fn reused_dots(world: &World) -> Vec<Violation> {
    let reused = world.ghost.dot_uses.iter().filter(|(_, uses)| {
        let exports = uses
            .iter()
            .filter(|used| matches!(used, DotUse::Export(_)))
            .count();
        let pages: BTreeSet<PageId> = uses
            .iter()
            .map(|&(DotUse::Event(page) | DotUse::Export(page))| page)
            .collect();
        exports > 1 || pages.len() > 1
    });
    reused
        .map(|(&dot, _)| Violation::DotReused { dot })
        .collect()
}

/// An observation, not a property: a device's DB held a body of an item, then another, then the
/// first again. `values` is what it held in order (`None` when the item left the DB).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Oscillation {
    pub device: DeviceName,
    pub item: ItemId,
    pub values: Vec<Option<EventId>>,
}

/// Every device and item whose held body came back to an earlier one, from the ghost trace.
pub fn oscillations(world: &World) -> Vec<Oscillation> {
    let mut held: BTreeMap<(DeviceName, ItemId), Vec<Option<EventId>>> = BTreeMap::new();
    for &(device, item, value) in &world.ghost.trace {
        let values = held.entry((device, item)).or_default();
        if values.last() != Some(&value) {
            values.push(value);
        }
    }
    let back = |values: &Vec<Option<EventId>>| {
        let distinct: BTreeSet<&Option<EventId>> = values.iter().collect();
        distinct.len() < values.len()
    };
    let found = held.into_iter().filter(|(_, values)| back(values));
    found
        .map(|((device, item), values)| Oscillation {
            device,
            item,
            values,
        })
        .collect()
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

    // 端末の持つ本文が、前に持っていた値へ戻れば、行き来として観測される。
    #[test]
    fn a_body_that_comes_back_is_an_oscillation() {
        let (mut world, created) = synced();
        let edited = world.edit(A, X);
        world.ghost.trace.push((A, X, Some(created)));
        world.ghost.trace.push((A, X, Some(created)));
        assert_eq!(
            oscillations(&world),
            vec![Oscillation {
                device: A,
                item: X,
                values: vec![Some(created), Some(edited), Some(created)]
            }]
        );
    }

    // 新しい値へ進むだけの本文は、行き来として観測されない。
    #[test]
    fn a_body_that_only_moves_on_does_not_oscillate() {
        let (mut world, _) = synced();
        world.edit(A, X);
        world.settle(100).unwrap();
        world.delete_item(B, X);
        assert_eq!(oscillations(&world), vec![]);
    }
}
