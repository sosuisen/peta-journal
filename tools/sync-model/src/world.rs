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
    /// an export hands the page file those of its own items.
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
        let history = self.page_history(device, page);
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
}
