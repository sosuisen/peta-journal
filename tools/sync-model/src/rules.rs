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
    /// The fixed rules, rule 1: the page file is a version the device wrote or imported before.
    /// It is old: the device does nothing and waits for the pair.
    Known,
    /// The fixed rules, rule 3: the page file matches no version the device knows. The device
    /// waits for the pair until a pair timeout.
    Waiting,
    /// The fixed rules, rule 3 after a pair timeout: the page file is taken as an edit by another
    /// editor.
    OtherEditor,
}

/// The rules the devices follow.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RuleSet {
    /// Decisions 4 and 5 of ADR 115, as written.
    #[default]
    AsWritten,
    /// Case 3 of decision 5 fixed (issue #1795).
    Fixed(Fixed),
}

/// The open choices of the fixed rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fixed {
    /// The device may export a page while it waits for the pair of a page file of it.
    pub export_while_waiting: bool,
    /// How many hashes of page-file versions a device remembers per page, the newest kept;
    /// `None` keeps them all.
    pub hash_memory: Option<usize>,
}

impl Fixed {
    /// The fixed rules with every hash remembered.
    pub fn new(export_while_waiting: bool) -> Self {
        Self {
            export_while_waiting,
            hash_memory: None,
        }
    }
}

/// The input of one import of one page file.
#[derive(Clone, Copy, Debug)]
pub struct ImportInput<'a> {
    pub device: DeviceName,
    pub page_file: &'a PageContent,
    /// Every sync-info file of the page: the one of the original name and its conflicted copies.
    pub sync_files: &'a [SyncFile],
    /// The page has a conflicted copy of its page file. A conflicted copy of the sync-info file
    /// shows in `sync_files`.
    pub has_page_copies: bool,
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
    let mut merge = Merge {
        input,
        out: ImportOutcome {
            case: Case::Matched,
            changes: BTreeMap::new(),
            conflicts: Vec::new(),
            page_vector: input.page_vector.clone(),
            reserved: input.reserved,
            counter: input.counter,
        },
    };
    let hash = input.page_file.hash();
    if input.sync_files.is_empty() {
        merge.out.case = Case::NoSyncFile;
    } else if let Some(sync) = input.sync_files.iter().find(|sync| sync.md_hash == hash) {
        merge.matched(sync);
    } else if input
        .sync_files
        .iter()
        .any(|sync| sync.prev_md_hash == Some(hash))
    {
        merge.out.case = Case::Stale;
    } else {
        merge.out.case = Case::Unpaired;
        merge.unpaired();
    }
    merge.out
}

/// Imports one page file by the fixed rules (issue #1795). Cases 1 and 2 are as written; case 3
/// becomes:
/// 1. A page file whose hash is in `known` (the versions the device wrote or imported) is old:
///    nothing changes, and the device waits for the pair.
/// 2. The vector is merged in case 1 only.
/// 3. Another page file waits; once `timed_out`, it is an edit by another editor: per axis whose
///    value differs from the DB, the later date wins, the losing body goes to a `.conflict` file,
///    and only the axes the file side wins get a new dot.
pub fn import_fixed(input: &ImportInput, known: &[u64], timed_out: bool) -> ImportOutcome {
    let hash = input.page_file.hash();
    let unpaired = !input.sync_files.is_empty()
        && input.sync_files.iter().all(|sync| sync.md_hash != hash)
        && input
            .sync_files
            .iter()
            .all(|sync| sync.prev_md_hash != Some(hash));
    if !unpaired {
        return import(input);
    }
    let mut merge = Merge {
        input,
        out: ImportOutcome {
            case: Case::Known,
            changes: BTreeMap::new(),
            conflicts: Vec::new(),
            page_vector: input.page_vector.clone(),
            reserved: input.reserved,
            counter: input.counter,
        },
    };
    if known.contains(&hash) {
        return merge.out;
    }
    if !timed_out {
        merge.out.case = Case::Waiting;
        return merge.out;
    }
    merge.out.case = Case::OtherEditor;
    merge.other_editor();
    merge.out
}

/// The file side of one item, as the table of decision 4 reads it.
#[derive(Clone, Copy)]
struct FileItem {
    body: EventId,
    body_dot: Dot,
    position_dot: Dot,
    date: u32,
}

/// The rows of the table of decision 4 for an item on both sides.
enum Verdict {
    /// The same dot, or the device knows the file's change: keep D.
    KeepDb,
    /// The file side saw D's change: take F.
    TakeFile,
    TrueConflict,
}

// The rows are tried in the order of the table: when the file's dot is in D's vector and D's dot
// is in F's vector at once, the row that keeps D comes first
fn verdict(
    file_dot: Dot,
    db_dot: Dot,
    file_vector: &VersionVector,
    db_vector: &VersionVector,
) -> Verdict {
    if file_dot == db_dot || file_dot.is_in(db_vector) {
        Verdict::KeepDb
    } else if db_dot.is_in(file_vector) {
        Verdict::TakeFile
    } else {
        Verdict::TrueConflict
    }
}

struct Merge<'a> {
    input: &'a ImportInput<'a>,
    out: ImportOutcome,
}

impl Merge<'_> {
    fn page(&self) -> PageId {
        self.input.page_file.page
    }

    /// Case 1: decision 4 with the dots and the vector of the sync-info file.
    fn matched(&mut self, sync: &SyncFile) {
        for (&id, line) in &self.input.page_file.items {
            // A sync-info file lists the items of the page file it describes
            let Some(dots) = sync.items.get(&id) else {
                continue;
            };
            let file = FileItem {
                body: line.body,
                body_dot: dots.body,
                position_dot: dots.position,
                date: line.date,
            };
            self.table(id, file, &sync.version_vector);
        }
        self.db_only(&sync.version_vector);
        self.out.page_vector.merge(&sync.version_vector);
    }

    /// Case 3: an item with the hash of the sync-info file follows the table; another item was
    /// edited on the file side after the described version.
    fn unpaired(&mut self) {
        // With a conflicted copy of either file, the page file may be a concurrent export: the
        // vector is empty
        let lone = match self.input.sync_files {
            [sync] if !self.input.has_page_copies => Some(sync),
            _ => None,
        };
        let empty = VersionVector::new();
        let file_vector = lone.map_or(&empty, |sync| &sync.version_vector);
        for (&id, line) in &self.input.page_file.items {
            let described = lone
                .and_then(|sync| sync.items.get(&id))
                .filter(|dots| dots.hash == line.hash());
            match described {
                Some(dots) => {
                    let file = FileItem {
                        body: line.body,
                        body_dot: dots.body,
                        position_dot: dots.position,
                        date: line.date,
                    };
                    self.table(id, file, file_vector);
                }
                None => self.edited(id, line.body, line.date, file_vector),
            }
        }
        self.db_only(file_vector);
        self.out.page_vector.merge(file_vector);
    }

    /// The fixed case 3 after a pair timeout: no dot and no vector of a sync-info file is read.
    /// An item only in the page file is added. An item of D on this page that the page file does
    /// not have stays: a deletion by another editor has no date to win with.
    fn other_editor(&mut self) {
        for (&id, line) in &self.input.page_file.items {
            let Some(&db) = self.input.items.get(&id) else {
                let dot = self.own_dot();
                let item = DbItem {
                    page: self.page(),
                    body: line.body,
                    body_dot: dot,
                    position_dot: dot,
                    date: line.date,
                };
                self.out.changes.insert(id, Some(item));
                continue;
            };
            let mut item = db;
            let file_wins = line.date > db.date;
            if line.body != db.body {
                self.keep_loser(id, line.body, db.body, file_wins);
                if file_wins {
                    (item.body, item.body_dot) = (line.body, self.own_dot());
                }
            }
            // A position conflict leaves no `.conflict` file (ADR 107 (d))
            if db.page != self.page() && file_wins {
                (item.page, item.position_dot) = (self.page(), self.own_dot());
            }
            self.set(id, db, item, line.date);
        }
    }

    /// The table of decision 4 for an item of the page file.
    fn table(&mut self, id: ItemId, file: FileItem, file_vector: &VersionVector) {
        let db_vector = self.input.page_vector;
        let Some(&db) = self.input.items.get(&id) else {
            // Only in the page file: add it unless the device has seen every dot of it
            if !(file.body_dot.is_in(db_vector) && file.position_dot.is_in(db_vector)) {
                let item = DbItem {
                    page: self.page(),
                    body: file.body,
                    body_dot: file.body_dot,
                    position_dot: file.position_dot,
                    date: file.date,
                };
                self.out.changes.insert(id, Some(item));
            }
            return;
        };
        let mut item = db;
        let file_wins = file.date > db.date;
        match verdict(file.body_dot, db.body_dot, file_vector, db_vector) {
            Verdict::KeepDb => {}
            Verdict::TakeFile => (item.body, item.body_dot) = (file.body, file.body_dot),
            Verdict::TrueConflict => {
                self.keep_loser(id, file.body, db.body, file_wins);
                if file_wins {
                    (item.body, item.body_dot) = (file.body, file.body_dot);
                }
            }
        }
        // A true conflict of the position leaves no `.conflict` file (ADR 107 (d))
        let take_position =
            match verdict(file.position_dot, db.position_dot, file_vector, db_vector) {
                Verdict::KeepDb => false,
                Verdict::TakeFile => true,
                Verdict::TrueConflict => file_wins,
            };
        if take_position {
            (item.page, item.position_dot) = (self.page(), file.position_dot);
        }
        self.set(id, db, item, file.date);
    }

    /// Case 3, an item whose hash differs from the sync-info file: per axis, a D dot in the vector
    /// means the change is on the file side; otherwise it is a true conflict. The axes the file
    /// side wins get a new dot of the importing device.
    fn edited(&mut self, id: ItemId, body: EventId, date: u32, file_vector: &VersionVector) {
        let Some(&db) = self.input.items.get(&id) else {
            let dot = self.own_dot();
            let item = DbItem {
                page: self.page(),
                body,
                body_dot: dot,
                position_dot: dot,
                date,
            };
            self.out.changes.insert(id, Some(item));
            return;
        };
        let mut item = db;
        let file_wins = date > db.date;
        let body_seen = db.body_dot.is_in(file_vector);
        if !body_seen {
            self.keep_loser(id, body, db.body, file_wins);
        }
        if body_seen || file_wins {
            (item.body, item.body_dot) = (body, self.own_dot());
        }
        if db.position_dot.is_in(file_vector) || file_wins {
            (item.page, item.position_dot) = (self.page(), self.own_dot());
        }
        self.set(id, db, item, date);
    }

    /// The items of D on this page that the page file does not have: removed when the file side
    /// saw every dot of them.
    fn db_only(&mut self, file_vector: &VersionVector) {
        let page = self.page();
        let gone = self.input.items.iter().filter(|(id, item)| {
            item.page == page
                && !self.input.page_file.items.contains_key(id)
                && item.body_dot.is_in(file_vector)
                && item.position_dot.is_in(file_vector)
        });
        let gone: Vec<ItemId> = gone.map(|(&id, _)| id).collect();
        for id in gone {
            self.out.changes.insert(id, None);
        }
    }

    /// A true conflict of the body keeps the losing value in a `.conflict` file, unless the
    /// values are equal.
    fn keep_loser(&mut self, id: ItemId, file_body: EventId, db_body: EventId, file_wins: bool) {
        if file_body != db_body {
            let loser = if file_wins { db_body } else { file_body };
            self.out.conflicts.push((id, loser));
        }
    }

    fn set(&mut self, id: ItemId, db: DbItem, mut item: DbItem, file_date: u32) {
        if item != db {
            item.date = db.date.max(file_date);
            self.out.changes.insert(id, Some(item));
        }
    }

    /// The dot of the number reserved for the page, reserving one when there is none (decision 3).
    fn own_dot(&mut self) -> Dot {
        let counter = match self.out.reserved {
            Some(counter) => counter,
            None => {
                self.out.counter += 1;
                self.out.reserved = Some(self.out.counter);
                self.out.counter
            }
        };
        Dot::new(self.input.device, counter)
    }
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
    fn run(
        content: &PageContent,
        syncs: &[SyncFile],
        has_page_copies: bool,
        db: &Db,
    ) -> ImportOutcome {
        import(&ImportInput {
            device: B,
            page_file: content,
            sync_files: syncs,
            has_page_copies,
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

    /// Device B imports the page file by the fixed rules, with an export counter of 5.
    fn run_fixed(
        content: &PageContent,
        syncs: &[SyncFile],
        db: &Db,
        known: &[u64],
        timed_out: bool,
    ) -> ImportOutcome {
        let input = ImportInput {
            device: B,
            page_file: content,
            sync_files: syncs,
            has_page_copies: false,
            items: &db.items,
            page_vector: &db.vector,
            reserved: db.reserved,
            counter: 5,
        };
        import_fixed(&input, known, timed_out)
    }

    /// A sync-info file that describes another version of page P, with the vector a:3.
    fn newer_sync() -> SyncFile {
        let described = page_file(&[(X, 9)]);
        sync(&described, vector(&[(A, 3)]), &[(X, dot(A, 3), dot(A, 1))])
    }

    // 直した決まりでも、組が合えば、書かれたままの決まりと同じく、場合1でベクトルを合わせる。
    #[test]
    fn a_fixed_import_of_a_pair_is_case_1() {
        let content = page_file(&[(X, 9)]);
        let state = db_of(&[(X, db(P, 1, dot(A, 1), dot(A, 1)))], vector(&[(A, 1)]));
        let outcome = run_fixed(&content, &[newer_sync()], &state, &[], false);
        assert_eq!(outcome.case, Case::Matched);
        assert_eq!(outcome.changes[&X].unwrap().body, EventId(9));
        assert_eq!(outcome.page_vector, vector(&[(A, 3)]));
    }

    // 直した決まりでは、端末が覚えている版のページのファイルは、古い版として何も変えない。
    #[test]
    fn a_fixed_import_of_a_known_version_changes_nothing() {
        let old = page_file(&[(X, 1)]);
        let state = db_of(&[(X, db(P, 1, dot(A, 1), dot(A, 1)))], vector(&[(A, 1)]));
        let outcome = run_fixed(&old, &[newer_sync()], &state, &[7, old.hash()], true);
        assert_eq!(outcome.case, Case::Known);
        assert!(outcome.changes.is_empty() && outcome.conflicts.is_empty());
        assert_eq!(outcome.page_vector, vector(&[(A, 1)]));
    }

    // 直した決まりでは、どの版とも合わないページのファイルは、時間切れまで何も変えずに待つ。
    #[test]
    fn a_fixed_import_of_an_unknown_version_waits() {
        let other = page_file(&[(X, 12)]);
        let state = db_of(&[(X, db(P, 1, dot(A, 1), dot(A, 1)))], vector(&[(A, 1)]));
        let outcome = run_fixed(&other, &[newer_sync()], &state, &[], false);
        assert_eq!(outcome.case, Case::Waiting);
        assert!(outcome.changes.is_empty());
        assert_eq!((outcome.reserved, outcome.counter), (None, 5));
    }

    // 時間切れのあと、本文が違い、ページのファイルの日付が後なら、その値を新しいドットで採り、DBの値を.conflictに残し、ベクトルは合わせない。
    #[test]
    fn a_timed_out_later_body_wins_with_a_new_dot_and_no_merge() {
        let other = page_file(&[(X, 12)]);
        let state = db_of(&[(X, db(P, 1, dot(A, 1), dot(A, 1)))], vector(&[(A, 1)]));
        let outcome = run_fixed(&other, &[newer_sync()], &state, &[], true);
        assert_eq!(outcome.case, Case::OtherEditor);
        let taken = outcome.changes[&X].unwrap();
        assert_eq!(
            (taken.body, taken.body_dot, taken.position_dot, taken.date),
            (EventId(12), dot(B, 6), dot(A, 1), 12)
        );
        assert_eq!(outcome.conflicts, vec![(X, EventId(1))]);
        assert_eq!(outcome.page_vector, vector(&[(A, 1)]));
        assert_eq!((outcome.reserved, outcome.counter), (Some(6), 6));
    }

    // 時間切れのあと、DBの日付が後なら、DBの値を残し、ページのファイルの値を.conflictに残し、ドットを付けない。
    #[test]
    fn a_timed_out_earlier_body_loses_to_the_db() {
        let other = page_file(&[(X, 2)]);
        let state = db_of(&[(X, db(P, 8, dot(A, 1), dot(A, 1)))], vector(&[(A, 1)]));
        let outcome = run_fixed(&other, &[newer_sync()], &state, &[], true);
        assert!(outcome.changes.is_empty());
        assert_eq!(outcome.conflicts, vec![(X, EventId(2))]);
        assert_eq!(outcome.reserved, None);
    }

    // 時間切れのあと、値の同じ項目は、日付だけが違っても、何も変えず、ドットも付けない。
    #[test]
    fn a_timed_out_item_with_the_same_values_stays() {
        let mut other = page_file(&[(X, 1)]);
        other.items.get_mut(&X).unwrap().date = 30;
        let state = db_of(&[(X, db(P, 1, dot(A, 1), dot(A, 1)))], vector(&[(A, 1)]));
        let outcome = run_fixed(&other, &[newer_sync()], &state, &[], true);
        assert!(outcome.changes.is_empty() && outcome.conflicts.is_empty());
        assert_eq!(outcome.reserved, None);
    }

    // 時間切れのあと、ページのファイルにだけある項目は新しいドットで足し、DBにだけある項目は残す。
    #[test]
    fn a_timed_out_import_adds_new_items_and_keeps_missing_ones() {
        let other = page_file(&[(Y, 12)]);
        let state = db_of(&[(X, db(P, 1, dot(A, 1), dot(A, 1)))], vector(&[(A, 1)]));
        let outcome = run_fixed(&other, &[newer_sync()], &state, &[], true);
        assert_eq!(
            outcome.changes,
            BTreeMap::from([(Y, Some(db(P, 12, dot(B, 6), dot(B, 6))))])
        );
    }

    // 時間切れのあと、ほかのページにある項目は、ページのファイルの日付が後のときだけ、新しいドットでこのページへ移る。
    #[test]
    fn a_timed_out_item_on_another_page_moves_only_when_later() {
        let other = page_file(&[(X, 12)]);
        let state = db_of(&[(X, db(Q, 12, dot(A, 1), dot(A, 2)))], vector(&[(A, 2)]));
        let outcome = run_fixed(&other, &[newer_sync()], &state, &[], true);
        assert!(outcome.changes.is_empty());

        let mut later = other.clone();
        later.items.get_mut(&X).unwrap().date = 20;
        let outcome = run_fixed(&later, &[newer_sync()], &state, &[], true);
        let taken = outcome.changes[&X].unwrap();
        assert_eq!(
            (taken.page, taken.position_dot, taken.body_dot, taken.date),
            (P, dot(B, 6), dot(A, 1), 20)
        );
        assert!(outcome.conflicts.is_empty());
    }
}
