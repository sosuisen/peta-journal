//! The decisions 4 and 5 of ADR 115, written as one pure function, as decision 8 asks. It reads
//! no DB, no file and no clock, and never the ghost record.

use std::collections::BTreeMap;

use crate::files::{PageContent, SyncFile};
use crate::ids::{DeviceName, Dot, EventId, ItemId, PageId, VersionVector};

/// What a device's DB holds for one item: the value, the dot and the date of each axis, and the
/// date of the item (its `modified`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DbItem {
    /// The value of the position axis: the page the item is on.
    pub page: PageId,
    pub body: EventId,
    pub body_dot: Dot,
    pub position_dot: Dot,
    pub date: u32,
    /// The date of the edit that made the body's dot. Only [`DateSource::DotDate`] reads it.
    pub body_date: u32,
    /// The date of the edit that made the position's dot. Only [`DateSource::DotDate`] reads it.
    pub position_date: u32,
}

/// Where the date of a true conflict comes from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DateSource {
    /// One date per item, rewritten by an edit of any axis, a move included (the model before,
    /// and journal-core today). The later date wins; equal dates keep D.
    #[default]
    ItemDate,
    /// Each dot carries the date of the edit that made it, in the DB and the sync-info file. A
    /// true conflict on an axis compares the dates of that axis's two dots; equal dates are
    /// decided by the device name of the dots, then by their counter.
    DotDate,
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

/// How a cross-page move gives dots, and how an import compares an item that the DB holds on
/// another page (issue #1797). The counter is one per device, but the vector is one per page: a dot
/// is numbered for the page it was made on, and says nothing when compared with the vector of
/// another page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MoveRule {
    /// ADR 115 as written: a move gives the position a dot of the target page; the other axes keep
    /// their dots, numbered for the page the item left.
    #[default]
    AsWritten,
    /// M1: a move gives every axis the dot of the target page. Each axis keeps its date (the date
    /// of the edit that made its value); the position takes the date of the move.
    NewDots,
    /// M2: M1, and an import compares an item that the DB holds on another page apart from the
    /// table: the DB's dots are numbered for that page, so the file's vector says nothing of them.
    /// The position goes first: unless the DB knows the file's position dot, the dates decide. If
    /// the DB's position wins, the item stays as it is; the export of its page carries it. If the
    /// file's position wins, each other axis whose value differs is a true conflict, and an axis
    /// the DB keeps gets a new dot of the importing device on this page, so that the page's next
    /// export carries it.
    NewDotsOnEntry,
    /// M3: M2, and the mover writes, per moved item, the page the item left and the mover's vector
    /// of that page into the target page's sync-info file. An import of an item the DB still holds
    /// on that page compares the DB's dots with that vector before the dates.
    SourceVector,
    /// M4: as written, and every export raises the page's vector by every dot listed on the page
    /// ("the vector holds every dot of the page").
    VectorHoldsDots,
}

impl MoveRule {
    /// A move gives every axis a new dot of the target page.
    pub fn new_dots(self) -> bool {
        matches!(
            self,
            MoveRule::NewDots | MoveRule::NewDotsOnEntry | MoveRule::SourceVector
        )
    }

    /// An import compares an item on another page in the DB apart from the table.
    pub fn compares_entries(self) -> bool {
        matches!(self, MoveRule::NewDotsOnEntry | MoveRule::SourceVector)
    }
}

/// What an import does when more than one sync-info file of the page (the original and its
/// conflicted copies) pairs with the page file: two devices exported the same page text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PairRule {
    /// P0: reads only the first paired file, in the order of the file names.
    #[default]
    FirstOnly,
    /// P1: takes the dots of the items from the first paired file, and joins the vectors of all
    /// the paired files.
    JoinVectors,
    /// P2: takes each paired file as one version and merges it by the table of decision 4, one
    /// after another, in the order of their export dots. Concurrent dots of an axis are decided as
    /// any true conflict is.
    EachAsVersion,
}

/// An axis of an item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    Body,
    Position,
}

/// The page a moved item left, and the mover's vector of that page (`MoveRule::SourceVector`).
pub type MovedFrom = (PageId, VersionVector);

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
    pub moves: MoveRule,
    pub pairs: PairRule,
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
    /// `MoveRule::SourceVector`: the items whose position the device takes from the file, with the
    /// file's record of the page they left (`None` when it has none).
    pub moved_from: BTreeMap<ItemId, Option<MovedFrom>>,
    /// M2 and M3: the axes of items that stay on another page than the file's and take a new dot
    /// of the device on that page (reserved by the device, not by this import), so that the next
    /// export of that page carries them: a position kept against the file's by the dates, and a
    /// body taken from the file.
    pub own_page_dots: Vec<(ItemId, Axis)>,
}

impl ImportOutcome {
    fn new(case: Case, input: &ImportInput) -> Self {
        Self {
            case,
            changes: BTreeMap::new(),
            conflicts: Vec::new(),
            page_vector: input.page_vector.clone(),
            reserved: input.reserved,
            counter: input.counter,
            moved_from: BTreeMap::new(),
            own_page_dots: Vec::new(),
        }
    }
}

/// Imports one page file (decisions 4 and 5 of ADR 115), with the date of the item.
pub fn import(input: &ImportInput) -> ImportOutcome {
    import_dated(input, DateSource::ItemDate)
}

/// Imports one page file (decisions 4 and 5 of ADR 115), with the dates from `dates`.
pub fn import_dated(input: &ImportInput, dates: DateSource) -> ImportOutcome {
    let mut merge = Merge {
        input,
        dates,
        out: ImportOutcome::new(Case::Matched, input),
    };
    let hash = input.page_file.hash();
    let paired: Vec<&SyncFile> = input
        .sync_files
        .iter()
        .filter(|sync| sync.md_hash == hash)
        .collect();
    if input.sync_files.is_empty() {
        merge.out.case = Case::NoSyncFile;
    } else if let [first, others @ ..] = paired.as_slice() {
        match input.pairs {
            PairRule::FirstOnly => merge.matched(first),
            PairRule::JoinVectors => {
                let mut joined = (*first).clone();
                for other in others {
                    joined.version_vector.merge(&other.version_vector);
                }
                merge.matched(&joined);
            }
            PairRule::EachAsVersion => return each_as_version(input, paired, dates),
        }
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

/// `PairRule::EachAsVersion`: merges the paired sync-info files one after another, each against
/// the DB as the ones before left it.
fn each_as_version(
    input: &ImportInput,
    mut paired: Vec<&SyncFile>,
    dates: DateSource,
) -> ImportOutcome {
    paired.sort_by_key(|sync| sync.dot);
    let mut items = input.items.clone();
    let mut out = ImportOutcome::new(Case::Matched, input);
    for sync in paired {
        let step = ImportInput {
            sync_files: std::slice::from_ref(sync),
            items: &items,
            page_vector: &out.page_vector,
            reserved: out.reserved,
            counter: out.counter,
            pairs: PairRule::FirstOnly,
            ..*input
        };
        let done = import_dated(&step, dates);
        for (&id, change) in &done.changes {
            match change {
                Some(item) => items.insert(id, *item),
                None => items.remove(&id),
            };
        }
        out.changes.extend(done.changes);
        out.conflicts.extend(done.conflicts);
        out.moved_from.extend(done.moved_from);
        out.own_page_dots.extend(done.own_page_dots);
        (out.page_vector, out.reserved, out.counter) =
            (done.page_vector, done.reserved, done.counter);
    }
    out
}

/// Imports one page file by the fixed rules (issue #1795). Cases 1 and 2 are as written; case 3
/// becomes:
/// 1. A page file whose hash is in `known` (the versions the device wrote or imported) is old:
///    nothing changes, and the device waits for the pair.
/// 2. The vector is merged in case 1 only.
/// 3. Another page file waits; once `timed_out`, it is an edit by another editor: per axis whose
///    value differs from the DB, the later date wins, the losing body goes to a `.conflict` file,
///    and only the axes the file side wins get a new dot.
pub fn import_fixed(
    input: &ImportInput,
    known: &[u64],
    timed_out: bool,
    dates: DateSource,
) -> ImportOutcome {
    let hash = input.page_file.hash();
    let unpaired = !input.sync_files.is_empty()
        && input.sync_files.iter().all(|sync| sync.md_hash != hash)
        && input
            .sync_files
            .iter()
            .all(|sync| sync.prev_md_hash != Some(hash));
    if !unpaired {
        return import_dated(input, dates);
    }
    let mut merge = Merge {
        input,
        dates,
        out: ImportOutcome::new(Case::Known, input),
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
struct FileItem<'a> {
    body: EventId,
    body_dot: Dot,
    position_dot: Dot,
    date: u32,
    body_date: u32,
    position_date: u32,
    /// The page the item left and the mover's vector of it (`MoveRule::SourceVector`).
    from: Option<&'a MovedFrom>,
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
    dates: DateSource,
    out: ImportOutcome,
}

/// One axis of an item as a true conflict compares it.
#[derive(Clone, Copy)]
struct Side {
    dot: Dot,
    /// The date of the dot.
    dot_date: u32,
    /// The date of the item.
    item_date: u32,
}

fn side(dot: Dot, dot_date: u32, item_date: u32) -> Side {
    Side {
        dot,
        dot_date,
        item_date,
    }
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
                body_date: dots.body_date,
                position_date: dots.position_date,
                from: sync.moved_from.get(&id),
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
                        body_date: dots.body_date,
                        position_date: dots.position_date,
                        from: lone.and_then(|sync| sync.moved_from.get(&id)),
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
                self.add_unknown(id, line.body, line.date);
                continue;
            };
            let mut item = db;
            if line.body != db.body {
                let file_wins = self.unknown_wins(line.date, db.body_date, db.date);
                self.keep_loser(id, line.body, db.body, file_wins);
                if file_wins {
                    (item.body, item.body_dot) = (line.body, self.own_dot());
                    item.body_date = line.date;
                }
            }
            // A position conflict leaves no `.conflict` file (ADR 107 (d))
            if db.page != self.page() && self.unknown_wins(line.date, db.position_date, db.date) {
                (item.page, item.position_dot) = (self.page(), self.own_dot());
                item.position_date = line.date;
            }
            self.set(id, db, item, line.date);
        }
    }

    /// Adds an item of the page file that has no dots, with a new dot of the importing device;
    /// the dates of its axes are the date of its line.
    fn add_unknown(&mut self, id: ItemId, body: EventId, date: u32) {
        let dot = self.own_dot();
        let item = DbItem {
            page: self.page(),
            body,
            body_dot: dot,
            position_dot: dot,
            date,
            body_date: date,
            position_date: date,
        };
        self.out.changes.insert(id, Some(item));
    }

    /// Whether the file side, whose axis has no dot and only the date of its line, wins a true
    /// conflict against D. Equal dates keep D under either date source: the file side has no
    /// device name to compare.
    fn unknown_wins(&self, line_date: u32, db_axis_date: u32, db_item_date: u32) -> bool {
        match self.dates {
            DateSource::ItemDate => line_date > db_item_date,
            DateSource::DotDate => line_date > db_axis_date,
        }
    }

    /// Whether the file side wins a true conflict on an axis.
    fn file_wins(&self, file: Side, db: Side) -> bool {
        match self.dates {
            DateSource::ItemDate => file.item_date > db.item_date,
            DateSource::DotDate => {
                let order = |side: Side| (side.dot_date, side.dot.device, side.dot.counter);
                order(file) > order(db)
            }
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
                    body_date: file.body_date,
                    position_date: file.position_date,
                };
                self.out.changes.insert(id, Some(item));
                if self.input.moves == MoveRule::SourceVector {
                    self.out.moved_from.insert(id, file.from.cloned());
                }
            }
            return;
        };
        if self.input.moves.compares_entries() && db.page != self.page() {
            self.entry(id, db, file);
            return;
        }
        let mut item = db;
        let take_body = match verdict(file.body_dot, db.body_dot, file_vector, db_vector) {
            Verdict::KeepDb => false,
            Verdict::TakeFile => true,
            Verdict::TrueConflict => {
                let file_wins = self.body_wins(file, db);
                self.keep_loser(id, file.body, db.body, file_wins);
                file_wins
            }
        };
        if take_body {
            (item.body, item.body_dot) = (file.body, file.body_dot);
            item.body_date = file.body_date;
        }
        // A true conflict of the position leaves no `.conflict` file (ADR 107 (d))
        let take_position =
            match verdict(file.position_dot, db.position_dot, file_vector, db_vector) {
                Verdict::KeepDb => false,
                Verdict::TakeFile => true,
                Verdict::TrueConflict => self.position_wins(file, db),
            };
        if take_position {
            self.take_position(id, &mut item, file);
        }
        self.set(id, db, item, file.date);
    }

    /// `MoveRule::NewDotsOnEntry` and `SourceVector`: the DB holds the item on another page, so its
    /// dots were numbered for that page. The file's dots were numbered for this page (M1), so the
    /// DB's vector of this page still tells whether the device knows them.
    fn entry(&mut self, id: ItemId, db: DbItem, file: FileItem) {
        let db_vector = self.input.page_vector;
        let known = |file_dot: Dot, db_dot: Dot| file_dot == db_dot || file_dot.is_in(db_vector);
        // M3: the mover saw the DB's dot if its vector of the DB's page includes it
        let source = file.from.filter(|(page, _)| *page == db.page);
        let seen = |db_dot: Dot| source.is_some_and(|(_, vector)| db_dot.is_in(vector));
        // When the device saw the file's position, it moved the item after it
        let enters = !known(file.position_dot, db.position_dot)
            && (seen(db.position_dot) || self.position_wins(file, db));
        if !enters && !known(file.position_dot, db.position_dot) {
            // The merged vector says that the device saw the file's position: without a new dot,
            // the next import of the DB's page would take the item as moved away
            self.out.own_page_dots.push((id, Axis::Position));
        }
        let mut item = db;
        if enters {
            self.take_position(id, &mut item, file);
        }
        let take_body = if known(file.body_dot, db.body_dot) || (!enters && file.body == db.body) {
            false
        } else if seen(db.body_dot) || file.body == db.body {
            true
        } else {
            let file_wins = self.body_wins(file, db);
            self.keep_loser(id, file.body, db.body, file_wins);
            file_wins
        };
        if take_body {
            (item.body, item.body_dot) = (file.body, file.body_dot);
            item.body_date = file.body_date;
            if !enters {
                // The file's dot was numbered for the file's page, not the item's
                self.out.own_page_dots.push((id, Axis::Body));
            }
        } else if enters && file.body_dot != db.body_dot {
            // The kept value's dot was numbered for the page the item left
            item.body_dot = self.own_dot();
        }
        self.set(id, db, item, file.date);
    }

    /// Whether the file side wins a true conflict of the body.
    fn body_wins(&self, file: FileItem, db: DbItem) -> bool {
        self.file_wins(
            side(file.body_dot, file.body_date, file.date),
            side(db.body_dot, db.body_date, db.date),
        )
    }

    /// Whether the file side wins a true conflict of the position.
    fn position_wins(&self, file: FileItem, db: DbItem) -> bool {
        self.file_wins(
            side(file.position_dot, file.position_date, file.date),
            side(db.position_dot, db.position_date, db.date),
        )
    }

    /// Takes the file's position, and under `MoveRule::SourceVector` its record of the page the
    /// item left.
    fn take_position(&mut self, id: ItemId, item: &mut DbItem, file: FileItem) {
        (item.page, item.position_dot) = (self.page(), file.position_dot);
        item.position_date = file.position_date;
        if self.input.moves == MoveRule::SourceVector {
            self.out.moved_from.insert(id, file.from.cloned());
        }
    }

    /// Case 3, an item whose hash differs from the sync-info file: per axis, a D dot in the vector
    /// means the change is on the file side; otherwise it is a true conflict. The axes the file
    /// side wins get a new dot of the importing device.
    fn edited(&mut self, id: ItemId, body: EventId, date: u32, file_vector: &VersionVector) {
        let Some(&db) = self.input.items.get(&id) else {
            self.add_unknown(id, body, date);
            return;
        };
        let mut item = db;
        let body_wins = self.unknown_wins(date, db.body_date, db.date);
        let body_seen = db.body_dot.is_in(file_vector);
        if !body_seen {
            self.keep_loser(id, body, db.body, body_wins);
        }
        if body_seen || body_wins {
            (item.body, item.body_dot) = (body, self.own_dot());
            item.body_date = date;
        }
        let position_wins = self.unknown_wins(date, db.position_date, db.date);
        if db.position_dot.is_in(file_vector) || position_wins {
            (item.page, item.position_dot) = (self.page(), self.own_dot());
            item.position_date = date;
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
            body_date: body,
            position_date: body,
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
            let line = content.items.get(&id);
            let hash = line.map_or(0, ItemLine::hash);
            let date = line.map_or(0, |line| line.date);
            (
                id,
                crate::files::ItemDots {
                    hash,
                    body,
                    position,
                    body_date: date,
                    position_date: date,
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
            moved_from: BTreeMap::new(),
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
            moves: MoveRule::AsWritten,
            pairs: PairRule::FirstOnly,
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
            moves: MoveRule::AsWritten,
            pairs: PairRule::FirstOnly,
        };
        import_fixed(&input, known, timed_out, DateSource::ItemDate)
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

    /// Device B imports the page file by the rules as written, with the dates of the dots.
    fn run_dot_dates(content: &PageContent, syncs: &[SyncFile], db: &Db) -> ImportOutcome {
        let input = ImportInput {
            device: B,
            page_file: content,
            sync_files: syncs,
            has_page_copies: false,
            items: &db.items,
            page_vector: &db.vector,
            reserved: db.reserved,
            counter: 5,
            moves: MoveRule::AsWritten,
            pairs: PairRule::FirstOnly,
        };
        import_dated(&input, DateSource::DotDate)
    }

    /// A page file of X with body 9 and the item date 20, and its sync-info file whose body dot
    /// a-3 has the date `body_date` and whose position dot a-3 has the date `position_date`.
    fn dated_file(body_date: u32, position_date: u32) -> (PageContent, SyncFile) {
        let mut content = page_file(&[(X, 9)]);
        content.items.get_mut(&X).unwrap().date = 20;
        let mut file = sync(&content, vector(&[(A, 3)]), &[(X, dot(A, 3), dot(A, 3))]);
        let dots = file.items.get_mut(&X).unwrap();
        (dots.body_date, dots.position_date) = (body_date, position_date);
        (content, file)
    }

    // ドットの日付では、本当の競合は、項目の日付ではなく、その軸の2つのドットの日付で決まる。
    #[test]
    fn a_dot_date_conflict_compares_the_dates_of_the_axis() {
        let (content, file) = dated_file(5, 5);
        // D has the earlier item date, but the later body date
        let mut item = db(P, 7, dot(B, 2), dot(A, 3));
        item.date = 10;
        let state = db_of(&[(X, item)], vector(&[(A, 1), (B, 2)]));
        let outcome = run_dot_dates(&content, &[file], &state);
        assert!(outcome.changes.is_empty());
        assert_eq!(outcome.conflicts, vec![(X, EventId(9))]);
        // By the item date, the file side (20) wins
        let outcome = run(&content, &[dated_file(5, 5).1], false, &state);
        assert_eq!(outcome.changes[&X].unwrap().body, EventId(9));
    }

    // ドットの日付では、勝った軸の値は、ドットとその日付と一緒に採られる。
    #[test]
    fn a_dot_date_winner_brings_its_date() {
        let (content, file) = dated_file(8, 8);
        let state = db_of(
            &[(X, db(Q, 7, dot(B, 2), dot(B, 2)))],
            vector(&[(A, 1), (B, 2)]),
        );
        let outcome = run_dot_dates(&content, &[file], &state);
        let taken = outcome.changes[&X].unwrap();
        assert_eq!(
            (taken.body, taken.body_date, taken.page, taken.position_date),
            (EventId(9), 8, P, 8)
        );
        assert_eq!(outcome.conflicts, vec![(X, EventId(7))]);
    }

    // ドットの日付が等しければ、端末名の後のドットが勝ち、端末名も同じなら番号の大きいほうが勝つ。
    #[test]
    fn equal_dot_dates_are_decided_by_the_device_then_the_counter() {
        // a-3 against b-2, both dated 7: b is the later name
        let (content, file) = dated_file(7, 1);
        let state = db_of(
            &[(X, db(P, 7, dot(B, 2), dot(A, 3)))],
            vector(&[(A, 1), (B, 2)]),
        );
        let outcome = run_dot_dates(&content, std::slice::from_ref(&file), &state);
        assert!(outcome.changes.is_empty());
        assert_eq!(outcome.conflicts, vec![(X, EventId(9))]);
        // a-3 against a-2 of a lost DB, both dated 7, neither in the other vector: 3 is larger
        let mut file = file;
        file.version_vector = vector(&[(A, 1)]);
        let state = db_of(&[(X, db(P, 7, dot(A, 2), dot(A, 1)))], vector(&[(A, 1)]));
        let outcome = run_dot_dates(&content, &[file], &state);
        assert_eq!(outcome.changes[&X].unwrap().body, EventId(9));
        assert_eq!(outcome.conflicts, vec![(X, EventId(7))]);
    }

    // ドットの日付で、位置の軸の本当の競合も、その軸のドットの日付で決まる。
    #[test]
    fn a_dot_date_position_conflict_compares_the_position_dates() {
        let (content, file) = dated_file(1, 30);
        let mut item = db(Q, 1, dot(A, 1), dot(B, 2));
        (item.date, item.position_date) = (40, 25);
        let state = db_of(&[(X, item)], vector(&[(A, 1), (B, 2)]));
        let outcome = run_dot_dates(&content, &[file], &state);
        let taken = outcome.changes[&X].unwrap();
        assert_eq!((taken.page, taken.position_dot), (P, dot(A, 3)));
    }

    // ドットの日付で、組の無いページのファイルの値は、行の日付を、DBのその軸の日付と比べる。
    #[test]
    fn an_unknown_value_compares_its_line_date_with_the_axis_date() {
        let other = page_file(&[(X, 12)]);
        let mut item = db(P, 1, dot(A, 1), dot(A, 1));
        item.date = 30;
        let state = db_of(&[(X, item)], vector(&[(A, 1)]));
        let input = ImportInput {
            device: B,
            page_file: &other,
            sync_files: &[newer_sync()],
            has_page_copies: false,
            items: &state.items,
            page_vector: &state.vector,
            reserved: None,
            counter: 5,
            moves: MoveRule::AsWritten,
            pairs: PairRule::FirstOnly,
        };
        let outcome = import_fixed(&input, &[], true, DateSource::DotDate);
        let taken = outcome.changes[&X].unwrap();
        assert_eq!((taken.body, taken.body_date), (EventId(12), 12));
        let outcome = import_fixed(&input, &[], true, DateSource::ItemDate);
        assert!(outcome.changes.is_empty());
        let outcome = import_dated(&input, DateSource::DotDate);
        assert_eq!(outcome.changes[&X].unwrap().body_date, 12);
    }

    // ドットの日付で、組の無いページのファイルの行の日付がDBの軸の日付と等しければ、Dを残す。
    #[test]
    fn an_unknown_value_with_an_equal_date_keeps_the_db() {
        let other = page_file(&[(X, 12)]);
        let mut item = db(P, 1, dot(A, 1), dot(A, 1));
        item.body_date = 12;
        let state = db_of(&[(X, item)], vector(&[(A, 1)]));
        let input = ImportInput {
            device: B,
            page_file: &other,
            sync_files: &[newer_sync()],
            has_page_copies: false,
            items: &state.items,
            page_vector: &state.vector,
            reserved: None,
            counter: 5,
            moves: MoveRule::AsWritten,
            pairs: PairRule::FirstOnly,
        };
        let outcome = import_fixed(&input, &[], true, DateSource::DotDate);
        assert!(outcome.changes.is_empty());
        assert_eq!(outcome.conflicts, vec![(X, EventId(12))]);
    }

    /// Device B imports page P, whose X was moved there by A at date 20 with the dot a-4 on the
    /// position, and has the given body and its dot, under the given move rule and the dates of
    /// the dots. B's DB holds X on page Q.
    fn run_entry(
        moves: MoveRule,
        body: (u32, Dot),
        from: Option<MovedFrom>,
        db_item: DbItem,
        db_vector: VersionVector,
    ) -> ImportOutcome {
        let content = page_file(&[(X, body.0)]);
        let file_vector = vector(&[(A, body.1.counter.max(4))]);
        let mut sync = sync(&content, file_vector, &[(X, body.1, dot(A, 4))]);
        sync.items.get_mut(&X).unwrap().position_date = 20;
        sync.moved_from.extend(from.map(|from| (X, from)));
        let state = db_of(&[(X, db_item)], db_vector);
        let input = ImportInput {
            device: B,
            page_file: &content,
            sync_files: &[sync],
            has_page_copies: false,
            items: &state.items,
            page_vector: &state.vector,
            reserved: None,
            counter: 5,
            moves,
            pairs: PairRule::FirstOnly,
        };
        import_dated(&input, DateSource::DotDate)
    }

    // M2では、DBが別のページに持つ項目の位置は、日付の後のほうが勝ち、値の同じ本文はFのドットを採る。
    #[test]
    fn an_entering_item_takes_the_later_position_and_the_dot_of_an_equal_body() {
        let held = db(Q, 3, dot(A, 1), dot(A, 1));
        let outcome = run_entry(
            MoveRule::NewDotsOnEntry,
            (3, dot(A, 4)),
            None,
            held,
            vector(&[]),
        );
        let taken = outcome.changes[&X].unwrap();
        assert_eq!(
            (taken.page, taken.position_dot, taken.body_dot),
            (P, dot(A, 4), dot(A, 4))
        );
        assert!(outcome.conflicts.is_empty());
        assert_eq!(outcome.reserved, None);
    }

    // M2では、DBが別のページに持つ項目の本文が違えば本当の競合で、DBが勝つと、Bの新しいドットが付く。
    // DBのドットはQの番号なので、Fのベクトルa:4に含まれても、見たことにはならない。
    #[test]
    fn an_entering_item_keeps_a_later_body_with_a_new_dot() {
        let held = db(Q, 15, dot(A, 2), dot(A, 1));
        let outcome = run_entry(
            MoveRule::NewDotsOnEntry,
            (3, dot(A, 4)),
            None,
            held,
            vector(&[]),
        );
        let taken = outcome.changes[&X].unwrap();
        assert_eq!(
            (taken.page, taken.body, taken.body_dot),
            (P, EventId(15), dot(B, 6))
        );
        assert_eq!(outcome.conflicts, vec![(X, EventId(3))]);
        assert_eq!((outcome.reserved, outcome.counter), (Some(6), 6));
    }

    // 書かれたままの決まりでは、同じ取り込みで、Qの番号のDBのドットがFのベクトルに含まれ、Fの古い本文を採る。
    #[test]
    fn as_written_an_entering_item_takes_the_old_body_by_a_number_of_another_page() {
        let held = db(Q, 15, dot(A, 2), dot(A, 1));
        let outcome = run_entry(MoveRule::AsWritten, (3, dot(A, 4)), None, held, vector(&[]));
        let taken = outcome.changes[&X].unwrap();
        assert_eq!((taken.page, taken.body), (P, EventId(3)));
        assert!(outcome.conflicts.is_empty());
    }

    // M2では、DBがFの位置のドットを知っていれば、DBの別のページの位置が新しいので、項目は変わらない。
    #[test]
    fn an_entering_item_whose_position_dot_the_db_knows_stays() {
        let held = db(Q, 15, dot(B, 2), dot(B, 2));
        let outcome = run_entry(
            MoveRule::NewDotsOnEntry,
            (3, dot(A, 4)),
            None,
            held,
            vector(&[(A, 4)]),
        );
        assert!(outcome.changes.is_empty());
        assert!(outcome.conflicts.is_empty());
        assert!(outcome.own_page_dots.is_empty());
    }

    // M2では、DBの位置の日付が後なら、項目はDBのページに残り、位置に新しいドットを付け直す。違う本文は本当の競合で、負けたFの本文は.conflictのファイルに残る。
    // 付け直さないと、取り込みで合わせたベクトルがFの位置を見たことにし、DBのページの次の取り込みで項目が消える。
    #[test]
    fn an_entering_item_with_an_earlier_position_stays_on_the_db_page() {
        let held = db(Q, 25, dot(B, 2), dot(B, 2));
        let outcome = run_entry(
            MoveRule::NewDotsOnEntry,
            (3, dot(A, 4)),
            None,
            held,
            vector(&[]),
        );
        assert!(outcome.changes.is_empty());
        assert_eq!(outcome.conflicts, vec![(X, EventId(3))]);
        assert_eq!(outcome.own_page_dots, vec![(X, Axis::Position)]);
    }

    // M2で、DBが移動を見たうえで別のページへ移していても、Fの本文の知らない変更は、日付で勝てば採り、DBのページで付け直す。
    #[test]
    fn a_stayed_item_takes_an_unknown_later_body_with_a_dot_of_its_page() {
        let held = db(Q, 2, dot(B, 2), dot(B, 2));
        let body = (7, dot(A, 5));
        let outcome = run_entry(
            MoveRule::NewDotsOnEntry,
            body,
            None,
            held,
            vector(&[(A, 4)]),
        );
        let taken = outcome.changes[&X].unwrap();
        assert_eq!(
            (taken.page, taken.body, taken.body_date),
            (Q, EventId(7), 7)
        );
        assert_eq!(outcome.own_page_dots, vec![(X, Axis::Body)]);
        assert_eq!(outcome.conflicts, vec![(X, EventId(2))]);
        let same = run_entry(
            MoveRule::NewDotsOnEntry,
            (2, dot(A, 5)),
            None,
            held,
            vector(&[(A, 4)]),
        );
        assert!(same.changes.is_empty());
    }

    // M3では、移した端末が移動元のページで見ていたDBのドットは、日付によらずFを採り、移動元の記録も採る。
    #[test]
    fn a_source_vector_takes_the_file_over_a_seen_later_dot() {
        let held = db(Q, 25, dot(B, 2), dot(B, 2));
        let from = (Q, vector(&[(B, 2)]));
        let outcome = run_entry(
            MoveRule::SourceVector,
            (3, dot(A, 4)),
            Some(from.clone()),
            held,
            vector(&[]),
        );
        let taken = outcome.changes[&X].unwrap();
        assert_eq!((taken.page, taken.body), (P, EventId(3)));
        assert!(outcome.conflicts.is_empty());
        assert_eq!(outcome.moved_from, BTreeMap::from([(X, Some(from))]));
    }

    // M3でも、移動元の記録が別のページのものなら、日付で決まる。
    #[test]
    fn a_source_vector_of_another_page_leaves_the_dates_to_decide() {
        let held = db(Q, 25, dot(B, 2), dot(B, 2));
        let from = (PageId('R'), vector(&[(B, 2)]));
        let outcome = run_entry(
            MoveRule::SourceVector,
            (3, dot(A, 4)),
            Some(from),
            held,
            vector(&[]),
        );
        assert!(outcome.changes.is_empty());
        assert_eq!(outcome.own_page_dots, vec![(X, Axis::Position)]);
    }

    // 移動の決まりの名前は、どの決まりが移動で全軸にドットを付け、どれが入ってくる項目を表の外で比べるかを答える。
    #[test]
    fn the_move_rules_tell_what_they_change() {
        let rules = [
            MoveRule::AsWritten,
            MoveRule::NewDots,
            MoveRule::NewDotsOnEntry,
            MoveRule::SourceVector,
            MoveRule::VectorHoldsDots,
        ];
        let new_dots = rules.map(MoveRule::new_dots);
        assert_eq!(new_dots, [false, true, true, true, false]);
        let entries = rules.map(MoveRule::compares_entries);
        assert_eq!(entries, [false, false, true, true, false]);
    }

    /// Two sync-info files that both pair with the page file of page P where X is 7: A's (dots
    /// a-3, vector a:3) and B's (dots b-4, vector b:4).
    fn two_paired_syncs() -> (PageContent, SyncFile, SyncFile) {
        let content = page_file(&[(X, 7)]);
        let by_a = sync(&content, vector(&[(A, 3)]), &[(X, dot(A, 3), dot(A, 1))]);
        let mut by_b = sync(&content, vector(&[(B, 4)]), &[(X, dot(B, 4), dot(A, 1))]);
        by_b.dot = dot(B, 4);
        (content, by_a, by_b)
    }

    /// Device B imports the page file with the given sync-info files under the pair rule and the
    /// dates of the dots. B's X is 1, with the dot a-1, and its vector is a:1.
    fn run_pairs(pairs: PairRule, content: &PageContent, syncs: &[SyncFile]) -> ImportOutcome {
        let state = db_of(&[(X, db(P, 1, dot(A, 1), dot(A, 1)))], vector(&[(A, 1)]));
        let input = ImportInput {
            device: B,
            page_file: content,
            sync_files: syncs,
            has_page_copies: false,
            items: &state.items,
            page_vector: &state.vector,
            reserved: None,
            counter: 5,
            moves: MoveRule::AsWritten,
            pairs,
        };
        import_dated(&input, DateSource::DotDate)
    }

    // P0では、組になる同期情報のファイルが2つあっても、最初の1つのドットとベクトルだけを読む。
    #[test]
    fn the_first_paired_file_alone_gives_the_dots_and_the_vector() {
        let (content, by_a, by_b) = two_paired_syncs();
        let outcome = run_pairs(PairRule::FirstOnly, &content, &[by_a, by_b]);
        assert_eq!(outcome.changes[&X].unwrap().body_dot, dot(A, 3));
        assert_eq!(outcome.page_vector, vector(&[(A, 3)]));
    }

    // P1では、項目のドットは最初の1つから採り、ベクトルは組になるすべてのファイルのものを合わせる。
    #[test]
    fn joined_vectors_take_the_dots_of_the_first_file() {
        let (content, by_a, by_b) = two_paired_syncs();
        let outcome = run_pairs(PairRule::JoinVectors, &content, &[by_a, by_b]);
        assert_eq!(outcome.changes[&X].unwrap().body_dot, dot(A, 3));
        assert_eq!(outcome.page_vector, vector(&[(A, 3), (B, 4)]));
    }

    // P2では、組になるファイルを1つずつ版として取り込み、同じ値の並行なドットは、ファイルの並びによらず、日付、端末名、番号の順で決まる。
    #[test]
    fn each_paired_file_merges_as_a_version_in_a_fixed_order() {
        let (content, by_a, by_b) = two_paired_syncs();
        for syncs in [[by_a.clone(), by_b.clone()], [by_b, by_a]] {
            let outcome = run_pairs(PairRule::EachAsVersion, &content, &syncs);
            let taken = outcome.changes[&X].unwrap();
            assert_eq!((taken.body, taken.body_dot), (EventId(7), dot(B, 4)));
            assert_eq!(outcome.page_vector, vector(&[(A, 3), (B, 4)]));
            assert!(outcome.conflicts.is_empty());
        }
    }

    // P2で、2つのファイルの取り込みがどちらも新しいドットを付けるとき、取り込み全体で取る番号は1つである。
    #[test]
    fn each_paired_file_shares_the_number_of_the_import() {
        const C: DeviceName = DeviceName('c');
        let content = page_file(&[(X, 3), (Y, 4)]);
        let mut by_a = sync(
            &content,
            vector(&[(A, 4)]),
            &[(X, dot(A, 4), dot(A, 4)), (Y, dot(A, 4), dot(A, 4))],
        );
        by_a.items.get_mut(&X).unwrap().position_date = 20;
        let mut by_c = sync(
            &content,
            vector(&[(C, 7)]),
            &[(X, dot(C, 7), dot(C, 7)), (Y, dot(C, 7), dot(C, 7))],
        );
        by_c.dot = dot(C, 7);
        by_c.items.get_mut(&Y).unwrap().position_date = 30;
        let held = [
            (X, db(Q, 15, dot(A, 2), dot(A, 1))),
            (Y, db(Q, 16, dot(A, 2), dot(A, 1))),
        ];
        let state = db_of(&held, vector(&[]));
        let input = ImportInput {
            device: B,
            page_file: &content,
            sync_files: &[by_c, by_a],
            has_page_copies: false,
            items: &state.items,
            page_vector: &state.vector,
            reserved: None,
            counter: 5,
            moves: MoveRule::NewDotsOnEntry,
            pairs: PairRule::EachAsVersion,
        };
        let outcome = import_dated(&input, DateSource::DotDate);
        let dots = [X, Y].map(|id| outcome.changes[&id].unwrap().body_dot);
        assert_eq!(dots, [dot(B, 6), dot(B, 6)]);
        assert_eq!((outcome.reserved, outcome.counter), (Some(6), 6));
    }

    // P2でも、組になるファイルが1つなら、P0と同じである。
    #[test]
    fn one_paired_file_merges_the_same_under_each_rule() {
        let (content, by_a, _) = two_paired_syncs();
        let first = run_pairs(PairRule::FirstOnly, &content, std::slice::from_ref(&by_a));
        let each = run_pairs(PairRule::EachAsVersion, &content, &[by_a]);
        assert_eq!(first, each);
    }
}
