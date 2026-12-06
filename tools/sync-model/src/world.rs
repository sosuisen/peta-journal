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
use crate::rules::{self, Case, DbItem, ImportInput};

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
    /// an export hands the device's to the page file.
    pub histories: BTreeMap<DeviceName, BTreeSet<EventId>>,
    /// Body values that were only in a DB when it was lost, and in no page file: nothing could
    /// keep them, so they do not count as lost by the rules.
    pub lost_with_db: BTreeSet<EventId>,
    pub dot_uses: BTreeMap<Dot, Vec<DotUse>>,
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
    events: u32,
}

impl World {
    pub fn new(devices: &[DeviceName]) -> Self {
        Self {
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
                date: id.0,
            },
        );
        self.record(id, device, item, Kind::Create, page, dot)
    }

    /// The device writes the event's id into the item's body.
    pub fn edit(&mut self, device: DeviceName, item: ItemId) -> EventId {
        let id = self.next_event();
        let state = self.device_mut(device);
        let mut value = state.item(item);
        let dot = state.reserve(value.page);
        (value.body, value.body_dot, value.date) = (id, dot, id.0);
        state.items.insert(item, value);
        self.record(id, device, item, Kind::Edit, value.page, dot)
    }

    /// The device moves the item to another page. Both pages change, so both get a number; the
    /// position takes the dot of the target page, whose sync-info file lists the item.
    pub fn move_item(&mut self, device: DeviceName, item: ItemId, to: PageId) -> EventId {
        let id = self.next_event();
        let state = self.device_mut(device);
        let mut value = state.item(item);
        state.reserve(value.page);
        let dot = state.reserve(to);
        (value.page, value.position_dot, value.date) = (to, dot, id.0);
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
        self.record(id, device, item, Kind::Delete, page, dot)
    }

    /// The device exports the page: the page file, then the sync-info file.
    pub fn export(&mut self, device: DeviceName, page: PageId) {
        self.begin_export(device, page, Order::PageFirst);
        self.finish_export(device);
    }

    /// The device exports the page, but writes only the first of the two files. Other events may
    /// happen before [`World::finish_export`] writes the second.
    pub fn begin_export(&mut self, device: DeviceName, page: PageId, order: Order) {
        let history = self
            .ghost
            .histories
            .get(&device)
            .cloned()
            .unwrap_or_default();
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
        let vector = state.page_vectors.entry(page).or_default();
        vector.raise(device, counter);
        let version_vector = vector.clone();
        let on_page: Vec<(ItemId, DbItem)> = state
            .items
            .iter()
            .filter(|(_, item)| item.page == page)
            .map(|(&id, &item)| (id, item))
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
                },
            )
        });
        let md_hash = content.hash();
        let sync = SyncFile {
            page,
            md_hash,
            prev_md_hash: state.last_export_hash.insert(page, md_hash),
            dot,
            version_vector,
            items: dots.collect(),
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
        let state = self
            .devices
            .get_mut(&device)
            .unwrap_or_else(|| panic!("no device {device:?}"));
        let page_files = state.page_files(page);
        let sync_files = state.sync_files(page);
        let has_copies = page_files.len() > 1 || sync_files.len() > 1;
        let mut cases = Vec::new();
        for page_file in page_files {
            let page_vector = state.page_vectors.get(&page).cloned().unwrap_or_default();
            let outcome = rules::import(&ImportInput {
                device,
                page_file: &page_file.content,
                sync_files: &sync_files,
                has_copies,
                items: &state.items,
                page_vector: &page_vector,
                reserved: state.reserved.get(&page).copied(),
                counter: state.counter,
            });
            for (id, change) in outcome.changes {
                match change {
                    Some(item) => state.items.insert(id, item),
                    None => state.items.remove(&id),
                };
            }
            self.conflict_files.extend(outcome.conflicts);
            state.page_vectors.insert(page, outcome.page_vector);
            match outcome.reserved {
                Some(counter) => state.reserved.insert(page, counter),
                None => state.reserved.remove(&page),
            };
            state.counter = outcome.counter;
            if matches!(outcome.case, Case::Matched | Case::Unpaired) {
                self.ghost
                    .histories
                    .entry(device)
                    .or_default()
                    .extend(page_file.history);
            }
            cases.push(outcome.case);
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
    /// server; then each imports the pages whose files changed. Returns the number of steps, or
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
                    self.export(name, page);
                    steps += 1;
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
            if steps == before {
                return Ok(steps);
            }
            if steps > limit {
                return Err(steps);
            }
        }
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
