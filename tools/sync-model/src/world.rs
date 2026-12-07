//! The devices, their events, the cloud storage between them, and the ghost record.
//!
//! The user events are: create an item, edit its body, move it to another page, delete it. The
//! sync events are: export a page (the page file and the sync-info file, in either order), move one
//! file to or from the server, import a page, lose the DB.

use std::collections::{BTreeMap, BTreeSet};

use crate::dropbox::{Folder, Server, Upload};
use crate::files::{
    File, ItemDots, ItemLine, PageContent, PageFile, SyncFile, page_file_name, sync_file_name,
};
use crate::ids::{DeviceName, Dot, EventId, ItemId, PageId, VersionVector};
use crate::rules::{
    self, Axis, Case, DateSource, DbItem, ImportInput, MoveRule, MovedFrom, PairRule, RuleSet,
};

/// The device name of the dots of the ghost record for the events of another editor: they have
/// no dot, and this name is no device of the world.
pub const OTHER_EDITOR: DeviceName = DeviceName('~');

/// The order an export writes its two files in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    PageFirst,
    SyncFirst,
}

/// One device: its DB (decision 3 of ADR 115) and its folder.
#[derive(Clone, Debug)]
pub struct Device {
    pub name: DeviceName,
    pub items: BTreeMap<ItemId, DbItem>,
    pub page_vectors: BTreeMap<PageId, VersionVector>,
    /// The export counter, one per device.
    pub counter: u64,
    /// Per page, the number reserved at the first change after its last export (decision 3).
    pub reserved: BTreeMap<PageId, u64>,
    /// Per page, the hash of the page file of the device's last export (`prev_md_hash`).
    pub last_export_hash: BTreeMap<PageId, u64>,
    pub folder: Folder<File>,
    /// The fixed rules: per page, the hashes of the page-file versions the device wrote or
    /// imported, the oldest first.
    pub known_hashes: BTreeMap<PageId, Vec<u64>>,
    /// The fixed rules: the pages whose last import left a page file waiting for its pair. `true`
    /// when one of them matches no known version, so that a pair timeout ends the wait.
    pub waiting: BTreeMap<PageId, bool>,
    /// `MoveRule::SourceVector`: per moved item, the page it left and the mover's vector of it, as
    /// the device moved it or took it from a sync-info file.
    pub moved_from: BTreeMap<ItemId, MovedFrom>,
    /// Per page, the revisions of the page's files when the device last imported or exported it.
    seen: BTreeMap<PageId, BTreeMap<String, u64>>,
    /// The second file of an export that wrote only its first.
    pending: Option<(String, File)>,
}

impl Device {
    fn new(name: DeviceName) -> Self {
        Self {
            name,
            items: BTreeMap::new(),
            page_vectors: BTreeMap::new(),
            counter: 0,
            reserved: BTreeMap::new(),
            last_export_hash: BTreeMap::new(),
            known_hashes: BTreeMap::new(),
            waiting: BTreeMap::new(),
            moved_from: BTreeMap::new(),
            folder: Folder::new(),
            seen: BTreeMap::new(),
            pending: None,
        }
    }

    /// The dot of the number reserved for the page, reserving one when there is none.
    fn reserve(&mut self, page: PageId) -> Dot {
        let counter = match self.reserved.get(&page) {
            Some(&counter) => counter,
            None => {
                self.counter += 1;
                self.reserved.insert(page, self.counter);
                self.counter
            }
        };
        Dot::new(self.name, counter)
    }

    /// Remembers the hash of a page-file version, keeping the newest `bound` of them.
    fn remember(&mut self, page: PageId, hash: u64, bound: Option<usize>) {
        let hashes = self.known_hashes.entry(page).or_default();
        hashes.retain(|&known| known != hash);
        hashes.push(hash);
        // One hash comes in at a time, so at most one goes out
        if bound.is_some_and(|bound| hashes.len() > bound) {
            hashes.remove(0);
        }
    }

    fn item(&self, item: ItemId) -> DbItem {
        *self
            .items
            .get(&item)
            .unwrap_or_else(|| panic!("device {:?} has no item {:?}", self.name, item))
    }

    fn page_files(&self, page: PageId) -> Vec<PageFile> {
        let files = self
            .folder
            .files()
            .filter_map(|(_, file)| match &file.content {
                File::Page(page_file) if page_file.content.page == page => Some(page_file.clone()),
                _ => None,
            });
        files.collect()
    }

    fn sync_files(&self, page: PageId) -> Vec<SyncFile> {
        let files = self
            .folder
            .files()
            .filter_map(|(_, file)| match &file.content {
                File::Sync(sync) if sync.page == page => Some(sync.clone()),
                _ => None,
            });
        files.collect()
    }

    fn revisions(&self, page: PageId) -> BTreeMap<String, u64> {
        let files = self
            .folder
            .files()
            .filter(|(_, file)| file.content.page() == page);
        files
            .map(|(name, file)| (name.clone(), file.revision))
            .collect()
    }

    fn pages_in_folder(&self) -> BTreeSet<PageId> {
        self.folder
            .files()
            .map(|(_, file)| file.content.page())
            .collect()
    }
}

/// What a user event did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Create,
    Edit,
    Move,
    Delete,
}

/// One user event in the ghost record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GhostEvent {
    pub device: DeviceName,
    pub item: ItemId,
    pub kind: Kind,
    /// The page the event's dot belongs to: the item's page, or the target page of a move.
    pub page: PageId,
    pub dot: Dot,
    /// The user events the device's DB held before this event.
    pub seen_before: BTreeSet<EventId>,
}

/// One use of a dot, for the property that one dot names one event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DotUse {
    Event(PageId),
    Export(PageId),
}

/// The ghost record (ADR 116), kept apart from the rules: they never read it.
#[derive(Clone, Debug, Default)]
pub struct Ghost {
    pub events: BTreeMap<EventId, GhostEvent>,
    /// Per device, the user events its DB holds. An import adds those of the page file it read;
    /// an export hands the page file those of its own items.
    pub histories: BTreeMap<DeviceName, BTreeSet<EventId>>,
    /// Body values that were only in a DB when it was lost, and in no page file: nothing could
    /// keep them, so they do not count as lost by the rules.
    pub lost_with_db: BTreeSet<EventId>,
    pub dot_uses: BTreeMap<Dot, Vec<DotUse>>,
    /// Every change of a body a device's DB holds, in order: `None` when the item left the DB.
    /// Only the observation of oscillations reads it.
    pub trace: Vec<(DeviceName, ItemId, Option<EventId>)>,
}

/// The devices and the cloud storage between them.
#[derive(Clone, Debug)]
pub struct World {
    pub server: Server<File>,
    pub devices: BTreeMap<DeviceName, Device>,
    /// The body values kept in `.conflict` files. They are taken as reaching every device at once
    /// and are never removed.
    pub conflict_files: Vec<(ItemId, EventId)>,
    pub ghost: Ghost,
    pub rules: RuleSet,
    /// Where the date of a true conflict comes from. Independent of `rules`.
    pub dates: DateSource,
    /// How a cross-page move gives dots (issue #1797). Independent of `rules` and `dates`.
    pub moves: MoveRule,
    /// What an import does with more than one paired sync-info file (issue #1797).
    pub pairs: PairRule,
    /// Per device, how far its clock is ahead (or behind, when negative) of the true time, the
    /// event id. A device not listed has the true time.
    pub clocks: BTreeMap<DeviceName, i64>,
    events: u32,
}

impl World {
    /// A world whose devices follow the rules of ADR 115 as written.
    pub fn new(devices: &[DeviceName]) -> Self {
        Self::with_rules(devices, RuleSet::AsWritten)
    }

    /// A world whose devices follow the given rules.
    pub fn with_rules(devices: &[DeviceName], rules: RuleSet) -> Self {
        Self {
            rules,
            dates: DateSource::ItemDate,
            moves: MoveRule::AsWritten,
            pairs: PairRule::FirstOnly,
            clocks: BTreeMap::new(),
            server: Server::new(),
            devices: devices
                .iter()
                .map(|&name| (name, Device::new(name)))
                .collect(),
            conflict_files: Vec::new(),
            ghost: Ghost::default(),
            events: 0,
        }
    }

    /// The world with the given source of the dates of true conflicts.
    pub fn with_dates(mut self, dates: DateSource) -> Self {
        self.dates = dates;
        self
    }

    /// The world with the given rule of cross-page moves.
    pub fn with_moves(mut self, moves: MoveRule) -> Self {
        self.moves = moves;
        self
    }

    /// The world with the given rule of paired sync-info files.
    pub fn with_pairs(mut self, pairs: PairRule) -> Self {
        self.pairs = pairs;
        self
    }

    /// Sets the device's clock `offset` ahead of the true time (behind, when negative).
    pub fn set_clock(&mut self, device: DeviceName, offset: i64) {
        self.clocks.insert(device, offset);
    }

    /// The date the device's clock gives to the event. Never below 0.
    fn date_on(&self, device: DeviceName, id: EventId) -> u32 {
        let offset = self.clocks.get(&device).copied().unwrap_or(0);
        let date = (i64::from(id.0) + offset).max(0);
        u32::try_from(date).expect("the dates of the model are small")
    }

    pub fn device(&self, name: DeviceName) -> &Device {
        &self.devices[&name]
    }

    fn device_mut(&mut self, name: DeviceName) -> &mut Device {
        self.devices
            .get_mut(&name)
            .unwrap_or_else(|| panic!("no device {name:?}"))
    }

    /// The device creates the item on the page. Its body is the event's id.
    pub fn create_item(&mut self, device: DeviceName, page: PageId, item: ItemId) -> EventId {
        let id = self.next_event();
        let date = self.date_on(device, id);
        let state = self.device_mut(device);
        assert!(
            !state.items.contains_key(&item),
            "device {device:?} has the item {item:?} already"
        );
        let dot = state.reserve(page);
        state.items.insert(
            item,
            DbItem {
                page,
                body: id,
                body_dot: dot,
                position_dot: dot,
                date,
                body_date: date,
                position_date: date,
            },
        );
        self.record(id, device, item, Kind::Create, page, dot)
    }

    /// The device writes the event's id into the item's body.
    pub fn edit(&mut self, device: DeviceName, item: ItemId) -> EventId {
        let id = self.next_event();
        let date = self.date_on(device, id);
        let state = self.device_mut(device);
        let mut value = state.item(item);
        let dot = state.reserve(value.page);
        (value.body, value.body_dot, value.date) = (id, dot, date);
        value.body_date = date;
        state.items.insert(item, value);
        self.record(id, device, item, Kind::Edit, value.page, dot)
    }

    /// The device moves the item to another page. Both pages change, so both get a number; the
    /// position takes the dot of the target page, whose sync-info file lists the item. Under
    /// `MoveRule::NewDots` and the rules on top of it, every axis takes that dot.
    pub fn move_item(&mut self, device: DeviceName, item: ItemId, to: PageId) -> EventId {
        let id = self.next_event();
        let date = self.date_on(device, id);
        let moves = self.moves;
        let state = self.device_mut(device);
        let mut value = state.item(item);
        let from = value.page;
        state.reserve(from);
        let dot = state.reserve(to);
        (value.page, value.position_dot, value.date) = (to, dot, date);
        value.position_date = date;
        if moves.new_dots() {
            value.body_dot = dot;
        }
        if moves == MoveRule::SourceVector {
            let vector = state.page_vectors.get(&from).cloned().unwrap_or_default();
            state.moved_from.insert(item, (from, vector));
        }
        state.items.insert(item, value);
        self.record(id, device, item, Kind::Move, to, dot)
    }

    /// The device deletes the item.
    pub fn delete_item(&mut self, device: DeviceName, item: ItemId) -> EventId {
        let id = self.next_event();
        let state = self.device_mut(device);
        let page = state.item(item).page;
        let dot = state.reserve(page);
        state.items.remove(&item);
        state.moved_from.remove(&item);
        self.record(id, device, item, Kind::Delete, page, dot)
    }

    /// Another editor (or an old version of PetaJournal) writes the event's id into the item's
    /// body in the device's page file of the page. No DB and no sync-info file changes.
    pub fn edit_in_page_file(&mut self, device: DeviceName, page: PageId, item: ItemId) -> EventId {
        self.other_editor_event(device, page, item, Kind::Edit)
    }

    /// Another editor adds the item to the device's page file of the page, with the event's id as
    /// its body.
    pub fn add_in_page_file(&mut self, device: DeviceName, page: PageId, item: ItemId) -> EventId {
        self.other_editor_event(device, page, item, Kind::Create)
    }

    /// Another editor changes an axis of the item that the model leaves out, such as the fold: in
    /// the device's page file, only the date of the item's line changes.
    pub fn touch_in_page_file(&mut self, device: DeviceName, page: PageId, item: ItemId) {
        let id = self.next_event();
        let date = self.date_on(device, id);
        let mut file = self.page_file_of(device, page);
        let line = file.content.items.get_mut(&item);
        line.unwrap_or_else(|| panic!("the page file has no item {item:?}"))
            .date = date;
        let folder = &mut self.device_mut(device).folder;
        folder.write(&page_file_name(page), File::Page(file));
    }

    fn other_editor_event(
        &mut self,
        device: DeviceName,
        page: PageId,
        item: ItemId,
        kind: Kind,
    ) -> EventId {
        let id = self.next_event();
        let mut file = self.page_file_of(device, page);
        let seen_before = file.history.clone();
        let line = ItemLine {
            body: id,
            date: self.date_on(device, id),
        };
        let had = file.content.items.insert(item, line).is_some();
        assert_eq!(
            had,
            kind == Kind::Edit,
            "the page file and the event disagree"
        );
        file.history.insert(id);
        let folder = &mut self.device_mut(device).folder;
        folder.write(&page_file_name(page), File::Page(file));
        let event = GhostEvent {
            device,
            item,
            kind,
            page,
            dot: Dot::new(OTHER_EDITOR, u64::from(id.0)),
            seen_before,
        };
        self.ghost.events.insert(id, event);
        id
    }

    fn page_file_of(&self, device: DeviceName, page: PageId) -> PageFile {
        let file = self.device(device).folder.get(&page_file_name(page));
        match file.map(|file| &file.content) {
            Some(File::Page(page_file)) => page_file.clone(),
            _ => panic!("device {device:?} has no page file of {page:?}"),
        }
    }

    /// The device exports the page: the page file, then the sync-info file. Returns `false`, doing
    /// nothing, when the fixed rules keep a waiting page from being exported.
    pub fn export(&mut self, device: DeviceName, page: PageId) -> bool {
        let started = self.begin_export(device, page, Order::PageFirst);
        self.finish_export(device);
        started
    }

    /// The device exports the page, but writes only the first of the two files. Other events may
    /// happen before [`World::finish_export`] writes the second.
    /// Returns `false`, doing nothing, when the fixed rules keep a waiting page from being exported.
    pub fn begin_export(&mut self, device: DeviceName, page: PageId, order: Order) -> bool {
        let bound = match self.rules {
            RuleSet::Fixed(fixed) => {
                let waiting = self.device(device).waiting.contains_key(&page);
                if waiting && !fixed.export_while_waiting {
                    return false;
                }
                fixed.hash_memory
            }
            RuleSet::AsWritten => None,
        };
        let history = self.page_history(device, page);
        let moves = self.moves;
        let state = self.device_mut(device);
        assert!(
            state.pending.is_none(),
            "device {device:?} is in the middle of an export"
        );
        let counter = match state.reserved.remove(&page) {
            Some(counter) => counter,
            None => {
                state.counter += 1;
                state.counter
            }
        };
        let dot = Dot::new(device, counter);
        let on_page: Vec<(ItemId, DbItem)> = state
            .items
            .iter()
            .filter(|(_, item)| item.page == page)
            .map(|(&id, &item)| (id, item))
            .collect();
        let vector = state.page_vectors.entry(page).or_default();
        vector.raise(device, counter);
        if moves == MoveRule::VectorHoldsDots {
            for (_, item) in &on_page {
                for listed in [item.body_dot, item.position_dot] {
                    vector.raise(listed.device, listed.counter);
                }
            }
        }
        let version_vector = vector.clone();
        let moved_from = on_page
            .iter()
            .filter_map(|(id, _)| state.moved_from.get(id).map(|from| (*id, from.clone())))
            .collect();
        let lines = on_page.iter().map(|&(id, item)| {
            (
                id,
                ItemLine {
                    body: item.body,
                    date: item.date,
                },
            )
        });
        let content = PageContent {
            page,
            items: lines.collect(),
        };
        let dots = on_page.iter().map(|&(id, item)| {
            let hash = content.items[&id].hash();
            (
                id,
                ItemDots {
                    hash,
                    body: item.body_dot,
                    position: item.position_dot,
                    body_date: item.body_date,
                    position_date: item.position_date,
                },
            )
        });
        let md_hash = content.hash();
        state.remember(page, md_hash, bound);
        let sync = SyncFile {
            page,
            md_hash,
            prev_md_hash: state.last_export_hash.insert(page, md_hash),
            dot,
            version_vector,
            items: dots.collect(),
            moved_from,
        };
        let page_file = (
            page_file_name(page),
            File::Page(PageFile { content, history }),
        );
        let sync_file = (sync_file_name(page), File::Sync(sync));
        let (first, second) = match order {
            Order::PageFirst => (page_file, sync_file),
            Order::SyncFirst => (sync_file, page_file),
        };
        state.folder.write(&first.0, first.1);
        state.pending = Some(second);
        self.ghost
            .dot_uses
            .entry(dot)
            .or_default()
            .push(DotUse::Export(page));
        true
    }

    /// Writes the second file of the device's export. Returns whether there was one.
    pub fn finish_export(&mut self, device: DeviceName) -> bool {
        let state = self.device_mut(device);
        let Some((name, file)) = state.pending.take() else {
            return false;
        };
        let page = file.page();
        state.folder.write(&name, file);
        let revisions = state.revisions(page);
        state.seen.insert(page, revisions);
        true
    }

    /// The device uploads its file of this name.
    pub fn upload(&mut self, device: DeviceName, name: &str) -> Upload {
        let state = self
            .devices
            .get_mut(&device)
            .unwrap_or_else(|| panic!("no device {device:?}"));
        self.server.upload(&mut state.folder, name)
    }

    /// The device downloads the server's file of this name. Returns whether its folder changed.
    pub fn download(&mut self, device: DeviceName, name: &str) -> bool {
        let state = self
            .devices
            .get_mut(&device)
            .unwrap_or_else(|| panic!("no device {device:?}"));
        self.server.download(&mut state.folder, name)
    }

    /// The device imports every page file of the page in its folder, the original and the
    /// conflicted copies, in name order. Returns the case of each.
    pub fn import(&mut self, device: DeviceName, page: PageId) -> Vec<Case> {
        self.import_page(device, page, false)
    }

    /// A pair timeout of the fixed rules: the device imports the page again, and takes each page
    /// file that matches no known version as an edit by another editor. Under the rules as
    /// written, it is an import.
    pub fn pair_timeout(&mut self, device: DeviceName, page: PageId) -> Vec<Case> {
        self.import_page(device, page, true)
    }

    fn import_page(&mut self, device: DeviceName, page: PageId, timed_out: bool) -> Vec<Case> {
        let (rule_set, dates, moves, pairs) = (self.rules, self.dates, self.moves, self.pairs);
        let state = self
            .devices
            .get_mut(&device)
            .unwrap_or_else(|| panic!("no device {device:?}"));
        let page_files = state.page_files(page);
        let sync_files = state.sync_files(page);
        let has_page_copies = page_files.len() > 1;
        let mut cases = Vec::new();
        for page_file in page_files {
            let page_vector = state.page_vectors.get(&page).cloned().unwrap_or_default();
            let input = ImportInput {
                device,
                page_file: &page_file.content,
                sync_files: &sync_files,
                has_page_copies,
                items: &state.items,
                page_vector: &page_vector,
                reserved: state.reserved.get(&page).copied(),
                counter: state.counter,
                moves,
                pairs,
            };
            let outcome = match rule_set {
                RuleSet::AsWritten => rules::import_dated(&input, dates),
                RuleSet::Fixed(fixed) => {
                    let known = state.known_hashes.get(&page).cloned().unwrap_or_default();
                    let outcome = rules::import_fixed(&input, &known, timed_out, dates);
                    if matches!(outcome.case, Case::Matched | Case::OtherEditor) {
                        state.remember(page, page_file.content.hash(), fixed.hash_memory);
                    }
                    outcome
                }
            };
            for (id, change) in outcome.changes {
                self.ghost
                    .trace
                    .push((device, id, change.map(|item| item.body)));
                match change {
                    Some(item) => state.items.insert(id, item),
                    None => state.items.remove(&id),
                };
            }
            for (id, from) in outcome.moved_from {
                match from {
                    Some(from) => state.moved_from.insert(id, from),
                    None => state.moved_from.remove(&id),
                };
            }
            self.conflict_files.extend(outcome.conflicts);
            state.page_vectors.insert(page, outcome.page_vector);
            match outcome.reserved {
                Some(counter) => state.reserved.insert(page, counter),
                None => state.reserved.remove(&page),
            };
            state.counter = outcome.counter;
            // After the counter of the outcome: these numbers are reserved for other pages
            for (id, axis) in outcome.own_page_dots {
                let mut item = state.item(id);
                let dot = state.reserve(item.page);
                match axis {
                    Axis::Body => item.body_dot = dot,
                    Axis::Position => item.position_dot = dot,
                }
                state.items.insert(id, item);
            }
            if matches!(
                outcome.case,
                Case::Matched | Case::Unpaired | Case::OtherEditor
            ) {
                self.ghost
                    .histories
                    .entry(device)
                    .or_default()
                    .extend(page_file.history);
            }
            cases.push(outcome.case);
        }
        let waits = |case: &Case| {
            matches!(
                case,
                Case::Stale | Case::NoSyncFile | Case::Known | Case::Waiting
            )
        };
        if matches!(rule_set, RuleSet::Fixed(_)) && cases.iter().any(waits) {
            state.waiting.insert(page, cases.contains(&Case::Waiting));
        } else {
            state.waiting.remove(&page);
        }
        let revisions = state.revisions(page);
        state.seen.insert(page, revisions);
        cases
    }

    /// The device loses its DB: the items, the vectors, the export counter, and what it knew of
    /// its exports. Its name and its folder stay (ADR 113).
    pub fn lose_db(&mut self, device: DeviceName) {
        let held: Vec<EventId> = self
            .device(device)
            .items
            .values()
            .map(|item| item.body)
            .collect();
        for value in held {
            if !self.in_some_page_file(value) {
                self.ghost.lost_with_db.insert(value);
            }
        }
        self.ghost.histories.remove(&device);
        let state = self.device_mut(device);
        let folder = std::mem::take(&mut state.folder);
        *state = Device {
            folder,
            ..Device::new(device)
        };
    }

    /// Runs the sync events until nothing changes: each device finishes its export, exports the
    /// pages it changed, uploads its changed files; then each downloads what changed on the
    /// server; then each imports the pages whose files changed. When nothing changed, the waits of
    /// the fixed rules for a page file of no known version time out. Returns the number of steps, or
    /// `Err` with it when it passes `limit` before the world is quiet.
    pub fn settle(&mut self, limit: usize) -> Result<usize, usize> {
        let names: Vec<DeviceName> = self.devices.keys().copied().collect();
        let mut steps = 0;
        loop {
            let before = steps;
            for &name in &names {
                steps += usize::from(self.finish_export(name));
                let reserved: Vec<PageId> = self.device(name).reserved.keys().copied().collect();
                for page in reserved {
                    steps += usize::from(self.export(name, page));
                }
                for file in self.device(name).folder.unuploaded() {
                    self.upload(name, &file);
                    steps += 1;
                }
            }
            for &name in &names {
                for file in self.server.names() {
                    steps += usize::from(self.download(name, &file));
                }
            }
            for &name in &names {
                for page in self.device(name).pages_in_folder() {
                    let state = self.device(name);
                    if state.seen.get(&page) != Some(&state.revisions(page)) {
                        self.import(name, page);
                        steps += 1;
                    }
                }
            }
            // Nothing else moves for a long time: the waits of the fixed rules time out
            if steps == before {
                for &name in &names {
                    let timing_out = self.device(name).waiting.iter();
                    let timing_out = timing_out.filter(|&(_, &unknown)| unknown);
                    let pages: Vec<PageId> = timing_out.map(|(&page, _)| page).collect();
                    for page in pages {
                        self.pair_timeout(name, page);
                        steps += 1;
                    }
                }
            }
            if steps == before {
                return Ok(steps);
            }
            if steps > limit {
                return Err(steps);
            }
        }
    }

    /// The history a page file takes from the device: the events of the items on the page, and of
    /// the items deleted on the page. A page file holds the values of its own items only, so a device that
    /// imports it has not seen the events of the other pages.
    fn page_history(&self, device: DeviceName, page: PageId) -> BTreeSet<EventId> {
        let Some(history) = self.ghost.histories.get(&device) else {
            return BTreeSet::new();
        };
        let events = &self.ghost.events;
        let on_page = self
            .device(device)
            .items
            .iter()
            .filter(|(_, item)| item.page == page)
            .map(|(&id, _)| id);
        let deleted_here = history.iter().map(|id| &events[id]);
        let deleted_here =
            deleted_here.filter(|event| event.kind == Kind::Delete && event.page == page);
        let items: BTreeSet<ItemId> = on_page
            .chain(deleted_here.map(|event| event.item))
            .collect();
        history
            .iter()
            .filter(|id| items.contains(&events[*id].item))
            .copied()
            .collect()
    }

    fn next_event(&mut self) -> EventId {
        self.events += 1;
        EventId(self.events)
    }

    fn record(
        &mut self,
        id: EventId,
        device: DeviceName,
        item: ItemId,
        kind: Kind,
        page: PageId,
        dot: Dot,
    ) -> EventId {
        match kind {
            Kind::Create | Kind::Edit => self.ghost.trace.push((device, item, Some(id))),
            Kind::Delete => self.ghost.trace.push((device, item, None)),
            Kind::Move => {}
        }
        let history = self.ghost.histories.entry(device).or_default();
        let seen_before = history.clone();
        history.insert(id);
        self.ghost.events.insert(
            id,
            GhostEvent {
                device,
                item,
                kind,
                page,
                dot,
                seen_before,
            },
        );
        self.ghost
            .dot_uses
            .entry(dot)
            .or_default()
            .push(DotUse::Event(page));
        id
    }

    fn in_some_page_file(&self, value: EventId) -> bool {
        let holds = |file: &File| match file {
            File::Page(page_file) => page_file
                .content
                .items
                .values()
                .any(|line| line.body == value),
            File::Sync(_) => false,
        };
        let on_server = self
            .server
            .names()
            .iter()
            .any(|name| self.server.content(name).is_some_and(holds));
        on_server
            || self
                .devices
                .values()
                .any(|device| device.folder.files().any(|(_, file)| holds(&file.content)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: DeviceName = DeviceName('a');
    const B: DeviceName = DeviceName('b');
    const P: PageId = PageId('P');
    const Q: PageId = PageId('Q');
    const X: ItemId = ItemId('X');
    const Y: ItemId = ItemId('Y');

    fn sync_file(world: &World, device: DeviceName, page: PageId) -> SyncFile {
        match &world
            .device(device)
            .folder
            .get(&sync_file_name(page))
            .unwrap()
            .content
        {
            File::Sync(sync) => sync.clone(),
            File::Page(_) => panic!("not a sync-info file"),
        }
    }

    fn page_file(world: &World, device: DeviceName, page: PageId) -> PageFile {
        match &world
            .device(device)
            .folder
            .get(&page_file_name(page))
            .unwrap()
            .content
        {
            File::Page(page_file) => page_file.clone(),
            File::Sync(_) => panic!("not a page file"),
        }
    }

    // 書き出しの前の同じページの編集は、取っておいた1つの番号のドットを共有する。
    #[test]
    fn edits_before_an_export_share_the_reserved_dot() {
        let mut world = World::new(&[A]);
        world.create_item(A, P, X);
        world.edit(A, X);
        world.create_item(A, Q, Y);
        let device = world.device(A);
        assert_eq!(device.items[&X].body_dot, Dot::new(A, 1));
        assert_eq!(device.items[&Y].body_dot, Dot::new(A, 2));
        world.export(A, P);
        world.edit(A, X);
        assert_eq!(world.device(A).items[&X].body_dot, Dot::new(A, 3));
    }

    // 書き出しは、取っておいた番号をドットにし、ベクトルに入れ、1つ前の書き出しのハッシュをprev_md_hashにする。
    #[test]
    fn an_export_uses_the_reserved_number_and_links_the_previous_one() {
        let mut world = World::new(&[A]);
        world.create_item(A, P, X);
        world.export(A, P);
        let first = sync_file(&world, A, P);
        assert_eq!((first.dot, first.prev_md_hash), (Dot::new(A, 1), None));
        world.edit(A, X);
        world.export(A, P);
        let second = sync_file(&world, A, P);
        assert_eq!(second.dot, Dot::new(A, 2));
        assert_eq!(second.prev_md_hash, Some(first.md_hash));
        assert_eq!(second.version_vector, VersionVector::of(&[(A, 2)]));
        assert_eq!(second.md_hash, page_file(&world, A, P).content.hash());
        assert!(world.device(A).reserved.is_empty());
    }

    // 変更の無い書き出しは、新しい番号を進めてドットにする。
    #[test]
    fn an_export_without_a_change_takes_a_new_number() {
        let mut world = World::new(&[A]);
        world.create_item(A, P, X);
        world.export(A, P);
        world.export(A, P);
        assert_eq!(sync_file(&world, A, P).dot, Dot::new(A, 2));
        assert_eq!(world.device(A).counter, 2);
    }

    // 同期情報のファイルを先に書く書き出しは、2つめのファイルを、終えるまで書かない。
    #[test]
    fn an_export_can_write_the_sync_file_first() {
        let mut world = World::new(&[A]);
        world.create_item(A, P, X);
        world.begin_export(A, P, Order::SyncFirst);
        let folder = &world.device(A).folder;
        assert!(folder.get(&sync_file_name(P)).is_some());
        assert!(folder.get(&page_file_name(P)).is_none());
        assert!(world.finish_export(A));
        assert!(world.device(A).folder.get(&page_file_name(P)).is_some());
        assert!(!world.finish_export(A));
    }

    // ページをまたぐ移動は、2つのページに番号を取り、位置のドットは移した先のページの番号になる。
    #[test]
    fn a_move_reserves_both_pages_and_takes_the_dot_of_the_target() {
        let mut world = World::new(&[A]);
        world.create_item(A, P, X);
        world.export(A, P);
        let moved = world.move_item(A, X, Q);
        let device = world.device(A);
        assert_eq!(device.reserved, BTreeMap::from([(P, 2), (Q, 3)]));
        assert_eq!(
            (device.items[&X].page, device.items[&X].position_dot),
            (Q, Dot::new(A, 3))
        );
        assert_eq!(world.ghost.events[&moved].page, Q);
    }

    // 削除は、項目をDBから除き、そのページに番号を取る。
    #[test]
    fn a_delete_removes_the_item_and_reserves_its_page() {
        let mut world = World::new(&[A]);
        world.create_item(A, P, X);
        world.export(A, P);
        let deleted = world.delete_item(A, X);
        assert!(world.device(A).items.is_empty());
        assert_eq!(world.device(A).reserved, BTreeMap::from([(P, 2)]));
        assert_eq!(world.ghost.events[&deleted].kind, Kind::Delete);
    }

    // DBに無い項目への利用者の出来事は、契約違反で止まる。
    #[test]
    #[should_panic]
    fn an_event_on_a_missing_item_stops() {
        World::new(&[A]).edit(A, X);
    }

    // 利用者の出来事は、その前に端末が見ていた出来事を、ghostに記録する。
    #[test]
    fn a_user_event_records_what_the_device_had_seen() {
        let mut world = World::new(&[A]);
        let created = world.create_item(A, P, X);
        let edited = world.edit(A, X);
        assert_eq!(
            world.ghost.events[&edited].seen_before,
            BTreeSet::from([created])
        );
        assert_eq!(world.ghost.histories[&A], BTreeSet::from([created, edited]));
    }

    // ページのファイルの履歴は、そのページの項目の出来事だけを持つ。
    #[test]
    fn a_page_file_carries_the_history_of_its_own_items() {
        let mut world = World::new(&[A]);
        let on_p = world.create_item(A, P, X);
        let on_q = world.create_item(A, Q, Y);
        let gone = world.create_item(A, P, ItemId('Z'));
        let deleted = world.delete_item(A, ItemId('Z'));
        let left = world.create_item(A, P, ItemId('W'));
        let moved = world.move_item(A, ItemId('W'), Q);
        world.export(A, P);
        world.export(A, Q);
        assert_eq!(
            page_file(&world, A, P).history,
            BTreeSet::from([on_p, gone, deleted])
        );
        assert_eq!(
            page_file(&world, A, Q).history,
            BTreeSet::from([on_q, left, moved])
        );
    }

    /// Device B holds v1 of page P and Q, and the sync-info file of v3 of P, which device A
    /// exported twice more after changing X.
    fn sync_file_ahead_of_the_page_file() -> World {
        let mut world = World::new(&[A, B]);
        world.create_item(A, P, X);
        world.create_item(A, Q, Y);
        world.settle(100).unwrap();
        for _ in 0..2 {
            world.edit(A, X);
            world.export(A, P);
        }
        world.upload(A, &sync_file_name(P));
        world.download(B, &sync_file_name(P));
        world
    }

    fn copy_into(world: &mut World, device: DeviceName, from: &str, to: &str) {
        let folder = &mut world.devices.get_mut(&device).unwrap().folder;
        let content = folder.get(from).unwrap().content.clone();
        folder.write(to, content);
    }

    // 組の無い取り込みは、ほかのページのファイルがあっても、そのページの1つの同期情報のファイルのベクトルを使う。
    #[test]
    fn an_unpaired_import_reads_the_vector_of_its_own_sync_file() {
        let mut world = sync_file_ahead_of_the_page_file();
        assert_eq!(world.import(B, P), vec![Case::Unpaired]);
        let exported = world.device(A).counter;
        assert_eq!(world.device(B).page_vectors[&P].get(A), exported);
    }

    // 同期情報のファイルの競合コピーがあれば、組の無い取り込みは、ベクトルを使わない。
    #[test]
    fn an_unpaired_import_with_a_sync_copy_reads_no_vector() {
        let mut world = sync_file_ahead_of_the_page_file();
        copy_into(
            &mut world,
            B,
            &sync_file_name(P),
            ".peta/sync/P (conflicted copy 1).json",
        );
        assert_eq!(world.import(B, P), vec![Case::Unpaired]);
        assert_eq!(world.device(B).page_vectors[&P].get(A), 1);
    }

    // ページのファイルの競合コピーがあれば、組の無い取り込みは、ベクトルを使わない。
    #[test]
    fn an_unpaired_import_with_a_page_copy_reads_no_vector() {
        let mut world = sync_file_ahead_of_the_page_file();
        copy_into(
            &mut world,
            B,
            &page_file_name(P),
            "P (conflicted copy 1).md",
        );
        assert_eq!(world.import(B, P), vec![Case::Unpaired, Case::Unpaired]);
        assert_eq!(world.device(B).page_vectors[&P].get(A), 1);
    }

    // 落ち着くまで回すことは、何かを変えた手だけを数え、上限ちょうどの手数なら成功する。
    #[test]
    fn settling_counts_the_steps_that_changed_something() {
        let mut world = World::new(&[A, B]);
        world.create_item(A, P, X);
        // An export, two uploads, two downloads, one import
        assert_eq!(world.settle(6), Ok(6));
        world.edit(A, X);
        world.begin_export(A, P, Order::PageFirst);
        // The second file of the export, then the same five steps
        assert_eq!(world.settle(6), Ok(6));
    }

    // 取り込みは、採った項目と、ページのファイルの履歴を、端末に入れる。
    #[test]
    fn an_import_brings_the_items_and_the_history() {
        let mut world = World::new(&[A, B]);
        let created = world.create_item(A, P, X);
        world.export(A, P);
        world.upload(A, &page_file_name(P));
        world.upload(A, &sync_file_name(P));
        world.download(B, &page_file_name(P));
        assert_eq!(world.import(B, P), vec![Case::NoSyncFile]);
        assert!(world.device(B).items.is_empty());
        world.download(B, &sync_file_name(P));
        assert_eq!(world.import(B, P), vec![Case::Matched]);
        assert_eq!(world.device(B).items[&X].body, created);
        assert_eq!(world.ghost.histories[&B], BTreeSet::from([created]));
    }

    // DBを失うと、名前とフォルダーのほかは初めに戻り、どのファイルにも無かった値だけが記録される。
    #[test]
    fn losing_the_db_keeps_the_name_and_the_folder() {
        let mut world = World::new(&[A]);
        let exported = world.create_item(A, P, X);
        world.export(A, P);
        let unexported = world.create_item(A, Q, Y);
        world.lose_db(A);
        let device = world.device(A);
        assert!(
            device.items.is_empty() && device.page_vectors.is_empty() && device.reserved.is_empty()
        );
        assert_eq!((device.name, device.counter), (A, 0));
        assert!(device.folder.get(&page_file_name(P)).is_some());
        assert_eq!(world.ghost.lost_with_db, BTreeSet::from([unexported]));
        assert!(!world.ghost.histories.contains_key(&A));
        assert!(!world.ghost.lost_with_db.contains(&exported));
    }

    // 2台がほぼ同時に同じページを書き出すと競合コピーができ、落ち着くと2台はそろい、負けた値は.conflictのファイルに残る。
    #[test]
    fn concurrent_exports_settle_through_conflicted_copies() {
        let mut world = World::new(&[A, B]);
        world.create_item(A, P, X);
        world.settle(100).unwrap();
        let first = world.edit(A, X);
        let second = world.edit(B, X);
        world.settle(100).unwrap();
        assert_eq!(world.device(A).items, world.device(B).items);
        assert_eq!(world.device(A).items[&X].body, second);
        assert!(world.conflict_files.contains(&(X, first)));
        assert!(
            world
                .server
                .names()
                .iter()
                .any(|name| name.contains("conflicted copy"))
        );
    }

    // 上限の手数で落ち着かなければ、落ち着くまで回すことは失敗を返す。
    #[test]
    fn settling_past_the_limit_fails() {
        let mut world = World::new(&[A, B]);
        world.create_item(A, P, X);
        assert!(world.settle(1).is_err());
        assert!(world.settle(100).is_ok());
    }

    fn fixed(export_while_waiting: bool, hash_memory: Option<usize>) -> RuleSet {
        RuleSet::Fixed(rules::Fixed {
            export_while_waiting,
            hash_memory,
        })
    }

    /// Device B, under the given rules, holds v1 of page P and the sync-info file of v3.
    fn fixed_sync_file_ahead(rules: RuleSet) -> World {
        let mut world = World::with_rules(&[A, B], rules);
        world.create_item(A, P, X);
        world.settle(100).unwrap();
        for _ in 0..2 {
            world.edit(A, X);
            world.export(A, P);
        }
        world.upload(A, &sync_file_name(P));
        world.download(B, &sync_file_name(P));
        world
    }

    // 直した決まりでは、覚えている版のページのファイルを待つ間、そのページは待ちになり、時間切れの対象ではない。
    #[test]
    fn a_known_page_file_waits_without_a_timeout() {
        let mut world = fixed_sync_file_ahead(fixed(true, None));
        assert_eq!(world.import(B, P), vec![Case::Known]);
        assert_eq!(world.device(B).waiting, BTreeMap::from([(P, false)]));
        assert_eq!(world.pair_timeout(B, P), vec![Case::Known]);
    }

    // 直した決まりで待ちを許さないなら、待っているページは書き出さず、許すなら書き出す。
    #[test]
    fn exporting_a_waiting_page_follows_the_choice() {
        let mut world = fixed_sync_file_ahead(fixed(false, None));
        world.import(B, P);
        world.edit(B, X);
        assert!(!world.export(B, P));
        assert!(!world.begin_export(B, P, Order::SyncFirst));
        assert!(world.device(B).reserved.contains_key(&P));
        let mut world = fixed_sync_file_ahead(fixed(true, None));
        world.import(B, P);
        assert!(world.export(B, P));
    }

    // 組の時間切れは、知らない版のページのファイルを、ほかのエディターの編集として取り込み、待ちを解く。
    #[test]
    fn a_pair_timeout_ends_the_wait_for_an_unknown_page_file() {
        let mut world = fixed_sync_file_ahead(fixed(true, None));
        world.devices.get_mut(&B).unwrap().known_hashes.clear();
        assert_eq!(world.import(B, P), vec![Case::Waiting]);
        assert_eq!(world.device(B).waiting, BTreeMap::from([(P, true)]));
        assert_eq!(world.pair_timeout(B, P), vec![Case::OtherEditor]);
        assert!(world.device(B).waiting.is_empty());
        let hash = page_file(&world, B, P).content.hash();
        assert_eq!(world.device(B).known_hashes[&P], vec![hash]);
    }

    // 落ち着くまで回すことは、ほかに何も動かなくなったとき、知らない版の待ちを時間切れにする。
    #[test]
    fn settling_times_out_the_waits_for_unknown_versions() {
        let mut world = World::with_rules(&[A, B], fixed(true, None));
        world.create_item(A, P, X);
        world.settle(100).unwrap();
        let by_editor = world.edit_in_page_file(B, P, X);
        assert_eq!(world.import(B, P), vec![Case::Waiting]);
        // The two timeouts count as steps, and the exports after them run
        assert_eq!(world.settle(100), Ok(17));
        assert!(world.device(B).waiting.is_empty());
        assert!(world.device(A).reserved.is_empty() && world.device(B).reserved.is_empty());
        assert_eq!(world.device(A).items[&X].body, by_editor);
    }

    // 覚えるハッシュに上限があれば、新しいものから上限の数だけ残り、同じハッシュは1つにまとまる。
    #[test]
    fn the_remembered_hashes_keep_the_newest_up_to_the_bound() {
        let mut device = Device::new(A);
        for hash in [1, 2, 1, 3] {
            device.remember(P, hash, Some(2));
        }
        assert_eq!(device.known_hashes[&P], vec![1, 3]);
        device.remember(Q, 5, Some(1));
        assert_eq!(device.known_hashes[&Q], vec![5]);
        device.remember(Q, 6, Some(1));
        assert_eq!(device.known_hashes[&Q], vec![6]);
        device.remember(P, 4, None);
        assert_eq!(device.known_hashes[&P], vec![1, 3, 4]);
    }

    // ほかのエディターの編集と追加は、端末のページのファイルだけを変え、ページのファイルの履歴を見た出来事として記録される。
    #[test]
    fn another_editor_changes_only_the_page_file() {
        let mut world = World::new(&[A]);
        let created = world.create_item(A, P, X);
        world.export(A, P);
        let edited = world.edit_in_page_file(A, P, X);
        let added = world.add_in_page_file(A, P, Y);
        let file = page_file(&world, A, P);
        assert_eq!(file.content.items[&X].body, edited);
        assert_eq!(file.content.items[&Y].body, added);
        assert_eq!(file.history, BTreeSet::from([created, edited, added]));
        assert_eq!(world.device(A).items[&X].body, created);
        let event = &world.ghost.events[&edited];
        assert_eq!(event.seen_before, BTreeSet::from([created]));
        assert_eq!(event.dot.device, OTHER_EDITOR);
        assert!(
            world
                .device(A)
                .folder
                .get(&page_file_name(P))
                .unwrap()
                .unuploaded
        );
    }

    // ほかのエディターが畳みを変えると、ページのファイルでは、項目の行の日付だけが変わる。
    #[test]
    fn touching_an_item_changes_only_its_date() {
        let mut world = World::new(&[A]);
        let created = world.create_item(A, P, X);
        world.export(A, P);
        world.touch_in_page_file(A, P, X);
        let line = page_file(&world, A, P).content.items[&X];
        assert_eq!((line.body, line.date), (created, 2));
        assert_eq!(world.ghost.events.len(), 1);
    }

    // ほかのエディターの出来事と、ページのファイルの項目が食い違えば、契約違反で止まる。
    #[test]
    #[should_panic]
    fn another_editor_editing_a_missing_item_stops() {
        let mut world = World::new(&[A]);
        world.create_item(A, P, X);
        world.export(A, P);
        world.edit_in_page_file(A, P, Y);
    }

    // ページのファイルが無い端末で、ほかのエディターが書けば、契約違反で止まる。
    #[test]
    #[should_panic]
    fn another_editor_without_a_page_file_stops() {
        World::new(&[A]).add_in_page_file(A, P, X);
    }

    // DBの本文が変わるたびに、ghostのtraceに、端末と項目と値が順に残る。
    #[test]
    fn the_trace_follows_the_bodies_of_the_dbs() {
        let mut world = World::new(&[A, B]);
        let created = world.create_item(A, P, X);
        world.move_item(A, X, Q);
        world.settle(100).unwrap();
        world.delete_item(B, X);
        assert_eq!(
            world.ghost.trace,
            vec![(A, X, Some(created)), (B, X, Some(created)), (B, X, None)]
        );
    }

    // 端末の時計のずれは、その端末の出来事の日付に足され、日付は0より下にならない。
    #[test]
    fn a_clock_offset_moves_the_dates_of_the_device() {
        let mut world = World::new(&[A, B]);
        world.set_clock(A, 5);
        world.set_clock(B, -10);
        world.create_item(A, P, X);
        world.create_item(B, P, Y);
        assert_eq!(world.device(A).items[&X].date, 6);
        assert_eq!(world.device(B).items[&Y].date, 0);
    }

    // 本文の編集は本文の軸の日付を、移動は位置の軸の日付を変え、書き出しは軸の日付を同期情報のファイルに書く。
    #[test]
    fn each_axis_keeps_the_date_of_its_last_edit() {
        let mut world = World::new(&[A]).with_dates(DateSource::DotDate);
        assert_eq!(world.dates, DateSource::DotDate);
        world.create_item(A, P, X);
        world.edit(A, X);
        world.move_item(A, X, Q);
        let item = world.device(A).items[&X];
        assert_eq!((item.body_date, item.position_date, item.date), (2, 3, 3));
        world.export(A, Q);
        let dots = sync_file(&world, A, Q).items[&X];
        assert_eq!((dots.body_date, dots.position_date), (2, 3));
    }

    // ほかのエディターの出来事も、その端末の時計で日付が付く。
    #[test]
    fn another_editor_uses_the_clock_of_the_device() {
        let mut world = World::new(&[A]);
        world.create_item(A, P, X);
        world.export(A, P);
        world.set_clock(A, 10);
        world.edit_in_page_file(A, P, X);
        world.touch_in_page_file(A, P, X);
        assert_eq!(page_file(&world, A, P).content.items[&X].date, 13);
    }

    // M1では、ページをまたぐ移動は、移した先のページの番号のドットを全軸に付け、本文の日付は変えない。
    #[test]
    fn a_move_with_new_dots_gives_every_axis_the_dot_of_the_target() {
        let mut world = World::new(&[A]).with_moves(MoveRule::NewDots);
        world.create_item(A, P, X);
        world.export(A, P);
        world.move_item(A, X, Q);
        let item = world.device(A).items[&X];
        assert_eq!(
            (item.page, item.body_dot, item.position_dot),
            (Q, Dot::new(A, 3), Dot::new(A, 3))
        );
        assert_eq!((item.body_date, item.position_date, item.date), (1, 2, 2));
        assert!(world.device(A).moved_from.is_empty());
    }

    // M3では、移した端末は移動元のページのベクトルを覚え、移した先の同期情報のファイルに書く。
    #[test]
    fn a_move_with_a_source_vector_writes_the_vector_of_the_page_it_left() {
        let mut world = World::new(&[A]).with_moves(MoveRule::SourceVector);
        world.create_item(A, P, X);
        world.export(A, P);
        world.move_item(A, X, Q);
        world.export(A, Q);
        let from = (P, VersionVector::of(&[(A, 1)]));
        assert_eq!(world.device(A).moved_from[&X], from);
        assert_eq!(sync_file(&world, A, Q).moved_from[&X], from);
        assert!(sync_file(&world, A, P).moved_from.is_empty());
    }

    // M3では、取り込んで位置を採った端末も、移動元の記録を引き継ぎ、記録の無い位置を採れば記録を消す。
    #[test]
    fn an_import_under_a_source_vector_takes_the_record_of_the_move() {
        let mut world = World::new(&[A, B]).with_moves(MoveRule::SourceVector);
        world.create_item(A, P, X);
        world.settle(100).unwrap();
        world.move_item(A, X, Q);
        world.settle(100).unwrap();
        let from = (P, VersionVector::of(&[(A, 1)]));
        assert_eq!(world.device(B).moved_from[&X], from);
        world.move_item(B, X, P);
        world.settle(100).unwrap();
        assert_eq!(world.device(A).moved_from[&X].0, Q);
        world.delete_item(A, X);
        assert!(world.device(A).moved_from.is_empty());
    }

    // M2で、DBの位置が日付で勝つと、項目はDBのページに残り、位置にそのページに取っておいた番号のドットが付く。
    #[test]
    fn a_position_kept_against_a_move_takes_a_new_dot_of_its_page() {
        let mut world = World::new(&[A, B])
            .with_dates(DateSource::DotDate)
            .with_moves(MoveRule::NewDotsOnEntry);
        world.set_clock(B, 100);
        world.create_item(B, P, X);
        world.settle(100).unwrap();
        world.move_item(A, X, Q);
        world.export(A, Q);
        for name in [page_file_name(Q), sync_file_name(Q)] {
            world.upload(A, &name);
            world.download(B, &name);
        }
        world.import(B, Q);
        let item = world.device(B).items[&X];
        assert_eq!((item.page, item.position_dot), (P, Dot::new(B, 2)));
        assert_eq!(world.device(B).reserved, BTreeMap::from([(P, 2)]));
    }

    // M4では、書き出しは、ページに載るすべてのドットでページのベクトルを上げる。
    #[test]
    fn an_export_under_vector_holds_dots_raises_the_vector_by_every_dot() {
        let mut world = World::new(&[A, B]).with_moves(MoveRule::VectorHoldsDots);
        world.create_item(B, P, X);
        world.create_item(B, P, Y);
        world.settle(100).unwrap();
        world.move_item(A, X, Q);
        world.export(A, Q);
        let vector = VersionVector::of(&[(A, 2), (B, 1)]);
        assert_eq!(sync_file(&world, A, Q).version_vector, vector);
        assert_eq!(world.device(A).page_vectors[&Q], vector);
    }
}
