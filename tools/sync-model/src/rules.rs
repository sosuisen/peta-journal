//! The decisions 4 and 5 of ADR 115, written as one pure function, as decision 8 asks. It reads
//! no DB, no file and no clock, and never the ghost record.

use std::collections::BTreeMap;

use crate::files::{PageContent, SyncFile};
use crate::ids::{DeviceName, Dot, EventId, ItemId, PageId, VersionVector};

/// What a device's DB holds for one item: the value and the dot of each axis, and the date of
/// the item (its `modified`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DbItem {
    /// The value of the position axis: the page the item is on.
    pub page: PageId,
    pub body: EventId,
    pub body_dot: Dot,
    pub position_dot: Dot,
    pub date: u32,
}

/// The cases of decision 5.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Case {
    /// 1: a sync-info file describes this page file.
    Matched,
    /// 2: the page file is the one before a sync-info file's.
    Stale,
    /// 3: no sync-info file describes the page file, nor the one before.
    Unpaired,
    /// The page has no sync-info file yet. The model has no device without them (decision 7),
    /// so the sync-info file is on its way: the device waits.
    NoSyncFile,
}

/// The input of one import of one page file.
#[derive(Clone, Copy, Debug)]
pub struct ImportInput<'a> {
    pub device: DeviceName,
    pub page_file: &'a PageContent,
    /// Every sync-info file of the page: the one of the original name and its conflicted copies.
    pub sync_files: &'a [SyncFile],
    /// The page has a conflicted copy of its page file or of its sync-info file.
    pub has_copies: bool,
    /// The items of the device.
    pub items: &'a BTreeMap<ItemId, DbItem>,
    /// The device's version vector of this page.
    pub page_vector: &'a VersionVector,
    /// The export counter the device reserved for this page (decision 3), if any.
    pub reserved: Option<u64>,
    /// The device's export counter.
    pub counter: u64,
}

/// What the device does after the import.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportOutcome {
    pub case: Case,
    /// The items that change: `Some` sets the item, `None` removes it.
    pub changes: BTreeMap<ItemId, Option<DbItem>>,
    /// The body values to keep in a `.conflict` file.
    pub conflicts: Vec<(ItemId, EventId)>,
    pub page_vector: VersionVector,
    pub reserved: Option<u64>,
    pub counter: u64,
}

/// Imports one page file (decisions 4 and 5 of ADR 115).
pub fn import(input: &ImportInput) -> ImportOutcome {
    let _ = input;
    todo!()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::ItemLine;

    const A: DeviceName = DeviceName('a');
    const B: DeviceName = DeviceName('b');
    const P: PageId = PageId('P');
    const Q: PageId = PageId('Q');
    const X: ItemId = ItemId('X');
    const Y: ItemId = ItemId('Y');

    fn dot(device: DeviceName, counter: u64) -> Dot {
        Dot::new(device, counter)
    }

    fn vector(pairs: &[(DeviceName, u64)]) -> VersionVector {
        VersionVector::of(pairs)
    }

    /// An item of the DB whose date is its body value.
    fn db(page: PageId, body: u32, body_dot: Dot, position_dot: Dot) -> DbItem {
        DbItem {
            page,
            body: EventId(body),
            body_dot,
            position_dot,
            date: body,
        }
    }

    /// A page file of page P, each item with the date of its body value.
    fn page_file(items: &[(ItemId, u32)]) -> PageContent {
        let items = items.iter().map(|&(id, body)| {
            (
                id,
                ItemLine {
                    body: EventId(body),
                    date: body,
                },
            )
        });
        PageContent {
            page: P,
            items: items.collect(),
        }
    }

    /// The sync-info file that describes `content`, with the given dots per item.
    fn sync(
        content: &PageContent,
        version_vector: VersionVector,
        dots: &[(ItemId, Dot, Dot)],
    ) -> SyncFile {
        let items = dots.iter().map(|&(id, body, position)| {
            let hash = content.items.get(&id).map_or(0, ItemLine::hash);
            (
                id,
                crate::files::ItemDots {
                    hash,
                    body,
                    position,
                },
            )
        });
        SyncFile {
            page: content.page,
            md_hash: content.hash(),
            prev_md_hash: None,
            dot: dot(A, version_vector.get(A)),
            version_vector,
            items: items.collect(),
        }
    }

    struct Db {
        items: BTreeMap<ItemId, DbItem>,
        vector: VersionVector,
        reserved: Option<u64>,
    }

    fn db_of(items: &[(ItemId, DbItem)], vector: VersionVector) -> Db {
        Db {
            items: items.iter().copied().collect(),
            vector,
            reserved: None,
        }
    }

    /// Device B imports the page file, with an export counter of 5.
    fn run(content: &PageContent, syncs: &[SyncFile], has_copies: bool, db: &Db) -> ImportOutcome {
        import(&ImportInput {
            device: B,
            page_file: content,
            sync_files: syncs,
            has_copies,
            items: &db.items,
            page_vector: &db.vector,
            reserved: db.reserved,
            counter: 5,
        })
    }

    // 組が合い、ドットが同じなら、何も変わらない。
    #[test]
    fn a_matched_axis_with_the_same_dot_stays() {
        let content = page_file(&[(X, 1)]);
        let syncs = [sync(
            &content,
            vector(&[(A, 1)]),
            &[(X, dot(A, 1), dot(A, 1))],
        )];
        let state = db_of(&[(X, db(P, 1, dot(A, 1), dot(A, 1)))], vector(&[(A, 1)]));
        let outcome = run(&content, &syncs, false, &state);
        assert_eq!(outcome.case, Case::Matched);
        assert!(outcome.changes.is_empty());
        assert!(outcome.conflicts.is_empty());
    }

    // Fのドットが、Dのベクトルに含まれるなら、Dを残す。
    #[test]
    fn a_file_dot_the_device_knows_keeps_the_db() {
        let content = page_file(&[(X, 1)]);
        let syncs = [sync(
            &content,
            vector(&[(A, 1)]),
            &[(X, dot(A, 1), dot(A, 1))],
        )];
        let state = db_of(
            &[(X, db(P, 7, dot(B, 2), dot(A, 1)))],
            vector(&[(A, 1), (B, 2)]),
        );
        let outcome = run(&content, &syncs, false, &state);
        assert!(outcome.changes.is_empty());
    }

    // Dのドットが、Fのベクトルに含まれるなら、Fの値とドットを採る。
    #[test]
    fn a_db_dot_the_file_has_seen_takes_the_file() {
        let content = page_file(&[(X, 9)]);
        let syncs = [sync(
            &content,
            vector(&[(A, 3), (B, 2)]),
            &[(X, dot(A, 3), dot(A, 1))],
        )];
        let state = db_of(
            &[(X, db(P, 7, dot(B, 2), dot(A, 1)))],
            vector(&[(A, 1), (B, 2)]),
        );
        let outcome = run(&content, &syncs, false, &state);
        let taken = outcome.changes[&X].unwrap();
        assert_eq!(
            (taken.body, taken.body_dot, taken.date),
            (EventId(9), dot(A, 3), 9)
        );
        assert!(outcome.conflicts.is_empty());
    }

    // 両方の行が成り立つときは、表の順で、Dを残す行が先に効く。
    #[test]
    fn the_keep_row_comes_before_the_take_row() {
        let content = page_file(&[(X, 1)]);
        let syncs = [sync(
            &content,
            vector(&[(A, 4)]),
            &[(X, dot(A, 1), dot(A, 1))],
        )];
        let state = db_of(&[(X, db(P, 3, dot(A, 3), dot(A, 1)))], vector(&[(A, 4)]));
        let outcome = run(&content, &syncs, false, &state);
        assert!(outcome.changes.is_empty());
    }

    // 本当の競合では、後の日付が勝ち、負けた本文は.conflictのファイルに残る。
    #[test]
    fn a_true_conflict_keeps_the_later_date_and_the_loser_in_a_conflict_file() {
        let content = page_file(&[(X, 9)]);
        let syncs = [sync(
            &content,
            vector(&[(A, 3)]),
            &[(X, dot(A, 3), dot(A, 1))],
        )];
        let state = db_of(
            &[(X, db(P, 7, dot(B, 2), dot(A, 1)))],
            vector(&[(A, 1), (B, 2)]),
        );
        let outcome = run(&content, &syncs, false, &state);
        assert_eq!(outcome.changes[&X].unwrap().body, EventId(9));
        assert_eq!(outcome.conflicts, vec![(X, EventId(7))]);

        let later_db = db_of(
            &[(X, db(P, 11, dot(B, 2), dot(A, 1)))],
            vector(&[(A, 1), (B, 2)]),
        );
        let outcome = run(&content, &syncs, false, &later_db);
        assert!(outcome.changes.is_empty());
        assert_eq!(outcome.conflicts, vec![(X, EventId(9))]);
    }

    // 本当の競合で値が同じなら、.conflictのファイルは残らず、勝った側のドットになる。
    #[test]
    fn a_true_conflict_of_equal_values_leaves_no_conflict_file() {
        let content = page_file(&[(X, 7)]);
        let mut syncs = [sync(
            &content,
            vector(&[(A, 3)]),
            &[(X, dot(A, 3), dot(A, 1))],
        )];
        let state = db_of(
            &[(X, db(P, 7, dot(B, 2), dot(A, 1)))],
            vector(&[(A, 1), (B, 2)]),
        );
        // The file side has the later date for the same value
        let mut later = content.clone();
        later.items.get_mut(&X).unwrap().date = 8;
        syncs[0].md_hash = later.hash();
        let outcome = run(&later, &syncs, false, &state);
        assert_eq!(outcome.changes[&X].unwrap().body_dot, dot(A, 3));
        assert!(outcome.conflicts.is_empty());
    }

    // 位置の軸の本当の競合では、.conflictのファイルは残らない。
    #[test]
    fn a_true_conflict_of_the_position_leaves_no_conflict_file() {
        let content = page_file(&[(X, 9)]);
        let syncs = [sync(
            &content,
            vector(&[(A, 3)]),
            &[(X, dot(A, 1), dot(A, 3))],
        )];
        let state = db_of(
            &[(X, db(Q, 1, dot(A, 1), dot(B, 2)))],
            vector(&[(A, 1), (B, 2)]),
        );
        let outcome = run(&content, &syncs, false, &state);
        let taken = outcome.changes[&X].unwrap();
        assert_eq!((taken.page, taken.position_dot), (P, dot(A, 3)));
        assert!(outcome.conflicts.is_empty());
    }

    // DBにだけあり、ドットがすべてFのベクトルに含まれる項目は、消える。
    #[test]
    fn a_db_only_item_the_file_has_seen_is_removed() {
        let content = page_file(&[]);
        let syncs = [sync(&content, vector(&[(A, 3), (B, 2)]), &[])];
        let state = db_of(
            &[
                (X, db(P, 1, dot(B, 2), dot(A, 1))),
                (Y, db(Q, 1, dot(B, 2), dot(A, 1))),
            ],
            vector(&[]),
        );
        let outcome = run(&content, &syncs, false, &state);
        assert_eq!(outcome.changes, BTreeMap::from([(X, None)]));
    }

    // DBにだけあり、Fのベクトルに含まれないドットを持つ項目は、残る。
    #[test]
    fn a_db_only_item_with_an_unseen_dot_stays() {
        let content = page_file(&[]);
        let syncs = [sync(&content, vector(&[(A, 3)]), &[])];
        let state = db_of(&[(X, db(P, 1, dot(B, 2), dot(A, 1)))], vector(&[]));
        let outcome = run(&content, &syncs, false, &state);
        assert!(outcome.changes.is_empty());
    }

    // ページのファイルにだけあり、ドットがすべてDのベクトルに含まれる項目は、足さない。
    #[test]
    fn a_file_only_item_the_device_has_seen_is_not_added() {
        let content = page_file(&[(X, 1)]);
        let syncs = [sync(
            &content,
            vector(&[(A, 1)]),
            &[(X, dot(A, 1), dot(A, 1))],
        )];
        let state = db_of(&[], vector(&[(A, 1)]));
        let outcome = run(&content, &syncs, false, &state);
        assert!(outcome.changes.is_empty());
    }

    // ページのファイルにだけあり、Dのベクトルに含まれないドットを持つ項目は、足す。
    #[test]
    fn a_file_only_item_with_an_unseen_dot_is_added() {
        let content = page_file(&[(X, 1)]);
        let syncs = [sync(
            &content,
            vector(&[(A, 2)]),
            &[(X, dot(A, 1), dot(A, 2))],
        )];
        let state = db_of(&[], vector(&[(A, 1)]));
        let outcome = run(&content, &syncs, false, &state);
        assert_eq!(outcome.changes[&X], Some(db(P, 1, dot(A, 1), dot(A, 2))));
    }

    // 組が合えば、Dのベクトルは、Fのベクトルと合わせたものになる。
    #[test]
    fn a_matched_import_merges_the_vectors() {
        let content = page_file(&[]);
        let syncs = [sync(&content, vector(&[(A, 3)]), &[])];
        let state = db_of(&[], vector(&[(A, 1), (B, 2)]));
        let outcome = run(&content, &syncs, false, &state);
        assert_eq!(outcome.page_vector, vector(&[(A, 3), (B, 2)]));
        assert_eq!((outcome.reserved, outcome.counter), (None, 5));
    }

    // 組の相手は、競合コピーを含むすべての同期情報のファイルから、md_hashで探す。
    #[test]
    fn the_pair_is_found_among_the_conflicted_copies() {
        let content = page_file(&[(X, 9)]);
        let other = page_file(&[(X, 8)]);
        let syncs = [
            sync(&other, vector(&[(A, 2)]), &[(X, dot(A, 2), dot(A, 1))]),
            sync(&content, vector(&[(A, 3)]), &[(X, dot(A, 3), dot(A, 1))]),
        ];
        let state = db_of(&[(X, db(P, 1, dot(A, 1), dot(A, 1)))], vector(&[(A, 1)]));
        let outcome = run(&content, &syncs, true, &state);
        assert_eq!(outcome.case, Case::Matched);
        assert_eq!(outcome.changes[&X].unwrap().body, EventId(9));
    }

    // ページのファイルのハッシュがprev_md_hashと等しければ、古いページのファイルなので何もしない。
    #[test]
    fn a_page_file_before_the_sync_file_changes_nothing() {
        let old = page_file(&[(X, 1)]);
        let new = page_file(&[(X, 9)]);
        let mut newer = sync(&new, vector(&[(A, 3)]), &[(X, dot(A, 3), dot(A, 1))]);
        newer.prev_md_hash = Some(old.hash());
        let state = db_of(&[], vector(&[]));
        let outcome = run(&old, &[newer], false, &state);
        assert_eq!(outcome.case, Case::Stale);
        assert!(outcome.changes.is_empty());
        assert_eq!(outcome.page_vector, vector(&[]));
    }

    // 同期情報のファイルがまだ無いページのファイルは、取り込まずに待つ。
    #[test]
    fn a_page_file_without_a_sync_file_waits() {
        let content = page_file(&[(X, 1)]);
        let state = db_of(&[], vector(&[]));
        let outcome = run(&content, &[], false, &state);
        assert_eq!(outcome.case, Case::NoSyncFile);
        assert!(outcome.changes.is_empty());
    }

    // 組が無く、項目のハッシュが同期情報のファイルと同じなら、その項目は表で決める。
    #[test]
    fn an_unpaired_item_with_the_same_hash_follows_the_table() {
        let described = page_file(&[(X, 9), (Y, 4)]);
        let syncs = [sync(
            &described,
            vector(&[(A, 3), (B, 2)]),
            &[(X, dot(A, 3), dot(A, 1)), (Y, dot(A, 2), dot(A, 1))],
        )];
        // Another editor changed Y only
        let edited = page_file(&[(X, 9), (Y, 5)]);
        let state = db_of(
            &[(X, db(P, 7, dot(B, 2), dot(A, 1)))],
            vector(&[(A, 1), (B, 2)]),
        );
        let outcome = run(&edited, &syncs, false, &state);
        assert_eq!(outcome.case, Case::Unpaired);
        let taken = outcome.changes[&X].unwrap();
        assert_eq!((taken.body, taken.body_dot), (EventId(9), dot(A, 3)));
    }

    // 組が無く、項目のハッシュが違い、Dのドットがベクトルに含まれれば、ページのファイルの値を自分の新しいドットで採る。
    #[test]
    fn an_unpaired_changed_item_takes_the_page_value_with_a_new_dot() {
        let described = page_file(&[(X, 9)]);
        let syncs = [sync(
            &described,
            vector(&[(A, 3)]),
            &[(X, dot(A, 3), dot(A, 1))],
        )];
        let edited = page_file(&[(X, 1)]);
        let state = db_of(&[(X, db(P, 1, dot(A, 1), dot(A, 1)))], vector(&[(A, 1)]));
        let outcome = run(&edited, &syncs, false, &state);
        let taken = outcome.changes[&X].unwrap();
        assert_eq!(
            (taken.body, taken.body_dot, taken.position_dot),
            (EventId(1), dot(B, 6), dot(B, 6))
        );
        assert_eq!((outcome.reserved, outcome.counter), (Some(6), 6));
        assert_eq!(outcome.page_vector, vector(&[(A, 3)]));
    }

    // 取っておいた番号があれば、新しいドットはその番号になる。
    #[test]
    fn a_new_dot_uses_the_reserved_number() {
        let described = page_file(&[(X, 9)]);
        let syncs = [sync(
            &described,
            vector(&[(A, 3)]),
            &[(X, dot(A, 3), dot(A, 1))],
        )];
        let edited = page_file(&[(X, 1)]);
        let mut state = db_of(&[(X, db(P, 1, dot(A, 1), dot(A, 1)))], vector(&[(A, 1)]));
        state.reserved = Some(4);
        let outcome = run(&edited, &syncs, false, &state);
        assert_eq!(outcome.changes[&X].unwrap().body_dot, dot(B, 4));
        assert_eq!((outcome.reserved, outcome.counter), (Some(4), 5));
    }

    // 組が無く、項目のハッシュが違い、Dのドットがベクトルに含まれなければ、本当の競合になる。
    #[test]
    fn an_unpaired_changed_item_with_an_unseen_dot_is_a_true_conflict() {
        let described = page_file(&[(X, 9)]);
        let syncs = [sync(
            &described,
            vector(&[(A, 3)]),
            &[(X, dot(A, 3), dot(A, 1))],
        )];
        let edited = page_file(&[(X, 12)]);
        let state = db_of(
            &[(X, db(P, 10, dot(B, 2), dot(A, 1)))],
            vector(&[(A, 3), (B, 2)]),
        );
        let outcome = run(&edited, &syncs, false, &state);
        let taken = outcome.changes[&X].unwrap();
        assert_eq!((taken.body, taken.body_dot), (EventId(12), dot(B, 6)));
        assert_eq!(outcome.conflicts, vec![(X, EventId(10))]);

        let later_db = db_of(
            &[(X, db(P, 14, dot(B, 2), dot(A, 1)))],
            vector(&[(A, 3), (B, 2)]),
        );
        let outcome = run(&edited, &syncs, false, &later_db);
        assert_eq!(outcome.changes[&X].unwrap().body, EventId(14));
        assert_eq!(outcome.conflicts, vec![(X, EventId(12))]);
    }

    // 競合コピーがあれば、組の無いページのファイルは、空のベクトルとみなして取り込む。
    #[test]
    fn an_unpaired_page_with_copies_reads_an_empty_vector() {
        let described = page_file(&[(X, 9)]);
        let syncs = [sync(
            &described,
            vector(&[(A, 3)]),
            &[(X, dot(A, 3), dot(A, 1))],
        )];
        let edited = page_file(&[(X, 12)]);
        let state = db_of(&[(X, db(P, 1, dot(A, 1), dot(A, 1)))], vector(&[(A, 1)]));
        let outcome = run(&edited, &syncs, true, &state);
        assert_eq!(outcome.conflicts, vec![(X, EventId(1))]);
        assert_eq!(outcome.page_vector, vector(&[(A, 1)]));
    }

    // 組が無いページのファイルにだけある項目は、自分の新しいドットで足す。
    #[test]
    fn an_unpaired_new_item_is_added_with_a_new_dot() {
        let described = page_file(&[]);
        let syncs = [sync(&described, vector(&[(A, 3)]), &[])];
        let edited = page_file(&[(X, 12)]);
        let state = db_of(&[], vector(&[]));
        let outcome = run(&edited, &syncs, false, &state);
        assert_eq!(outcome.changes[&X], Some(db(P, 12, dot(B, 6), dot(B, 6))));
    }

    // 組が無いページのファイルから消えた項目は、Dのドットがベクトルに含まれるときだけ消える。
    #[test]
    fn an_unpaired_missing_item_is_removed_only_when_seen() {
        let described = page_file(&[(X, 1), (Y, 2)]);
        let syncs = [sync(
            &described,
            vector(&[(A, 3)]),
            &[(X, dot(A, 1), dot(A, 1)), (Y, dot(A, 2), dot(A, 1))],
        )];
        let edited = page_file(&[]);
        let state = db_of(
            &[
                (X, db(P, 1, dot(A, 1), dot(A, 1))),
                (Y, db(P, 8, dot(B, 1), dot(A, 1))),
            ],
            vector(&[(A, 3)]),
        );
        let outcome = run(&edited, &syncs, false, &state);
        assert_eq!(outcome.changes, BTreeMap::from([(X, None)]));
    }
}
