//! The devices and the shared folder of one run, and what an event does to them.
//!
//! Time is the driver's: every event moves the time of the world on by one tick, and the
//! clock of the device of the event is set to that time plus the skew of the device. No
//! event reads the clock of the system for a date. The times of the files are given by the
//! driver too (`stamp`), as the file system would give them from the clock of the system.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use hmtid::Hmtid;
use journal_core::assembly::JournalCore;
use journal_core::clock::{Clock, SteppedClock};
use journal_core::domain::model::ItemPosition;
use journal_core::error::AppError;
use journal_core::infrastructure::export::path_mapper;
use journal_core::journal::{AddPropertyDefinitionInput, ChangedBy};

use super::cloud::{self, Cloud};
use super::events::{on, Act, Change, Event, Item, Pg};
use crate::common::pages::by_the_client;
use crate::common::{start, Recorded, WAIT};

/// Where the time of every run starts: 2100-01-01T00:00:00Z. It is after any time the
/// clock of the system gives, so the time a file gets from the file system, before the
/// driver stamps it, is never after a date of the run.
pub const EPOCH: i64 = 4_102_444_800_000;

/// How far every event moves the time on, in milliseconds. The clock of device n is n
/// seconds ahead of its skew, so with skews that are whole ticks no two devices make an id
/// in the same second: the order of two such ids would come from their random parts.
pub const TICK: i64 = 4_000;

/// How one run is set up
#[derive(Clone, Debug)]
pub struct Setup {
    /// The skew of the clock of each device, in milliseconds. Its length is the number of
    /// devices
    pub skews: Vec<i64>,
    /// The devices wait five minutes before they take a file with the id of a page still
    /// elsewhere as a copy, and before they write over a file not taken in. The time of
    /// these waits is the time of the system, so in a run they never end. Without it the
    /// devices do not wait at all.
    pub waits: bool,
    /// A file that comes gets the time of the device that takes it, not of its writer
    pub time_of_the_receiver: bool,
}

impl Setup {
    pub fn of(skews: &[i64]) -> Setup {
        assert!(skews.iter().all(|s| s % TICK == 0), "skews in whole ticks");
        Setup {
            skews: skews.to_vec(),
            waits: false,
            time_of_the_receiver: false,
        }
    }
}

pub struct Dev {
    core: Option<JournalCore>,
    pub root: PathBuf,
    dir: PathBuf,
    clock: Arc<SteppedClock>,
    skew: i64,
    /// The time the driver gave each file of the folder
    stamped: BTreeMap<String, i64>,
    /// The paths the cloud changed in the folder since the device last looked
    pub arrived: BTreeSet<String>,
    /// The last export wrote nothing and left its queue as it was
    export_stuck: bool,
    /// How many events the device had: each moves its clock on by a millisecond
    events: i64,
}

impl Dev {
    pub fn core(&self) -> &JournalCore {
        self.core.as_ref().unwrap()
    }

    fn queued(&self) -> i64 {
        let conn = self.core().db.conn().unwrap();
        conn.query_row("SELECT COUNT(*) FROM export_queue", [], |r| r.get(0))
            .unwrap()
    }
}

/// A change a user made, and what the user had seen then
#[derive(Clone, Debug)]
pub struct Made {
    pub n: usize,
    pub device: usize,
    pub change: Change,
    /// The device refused the change: the item was gone, say
    pub refused: Option<String>,
    /// The earlier changes whose result the device showed when this one was made, and the
    /// changes those had seen
    pub saw: BTreeSet<usize>,
}

pub struct World {
    pub setup: Setup,
    pub devs: Vec<Dev>,
    pub cloud: Cloud,
    now: i64,
    pages: BTreeMap<Pg, Hmtid>,
    items: BTreeMap<Item, Hmtid>,
    pub made: Vec<Made>,
    /// The ids of the pages users made, with the path each was made at
    pub pages_made: BTreeMap<String, String>,
    /// The ids of the pages users deleted
    pub pages_deleted: BTreeSet<String>,
    /// The ids of the pages the devices held at the start and of those users made since
    pub pages_known: BTreeSet<String>,
    /// The ids of the items the devices held at the start and of those users added since
    pub items_known: BTreeSet<String>,
    /// The devices whose user answered "delete", with the number of changes made by then
    pub answered: Vec<(usize, usize)>,
    /// Every skew a device had in the run
    skews: BTreeSet<i64>,
    pub trace: Vec<Event>,
    dir: tempfile::TempDir,
}

/// Removes the folders of the run once the cores are gone. A core that is dropped may
/// still write for a moment (see `common::Folder`), so the removal is tried again.
impl Drop for World {
    fn drop(&mut self) {
        self.devs.clear();
        for _ in 0..100 {
            match std::fs::remove_dir_all(self.dir.path()) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                    std::thread::sleep(Duration::from_millis(10));
                }
                _ => return,
            }
        }
    }
}

/// The devices at the start of a run, kept as folders: a run starts on a copy of them,
/// which is faster than to make the pages again
pub struct Template {
    world: World,
}

fn copy_folder(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let path = entry.path();
        let target = to.join(entry.file_name());
        if path.is_dir() {
            copy_folder(&path, &target);
        } else {
            std::fs::copy(&path, &target).unwrap();
        }
    }
}

impl Template {
    pub fn new(setup: &Setup) -> Template {
        let mut world = World::new(setup);
        for dev in &mut world.devs {
            dev.core = None;
        }
        Template { world }
    }

    /// The devices at the start, on folders of their own
    pub fn world(&self) -> World {
        let from = &self.world;
        let dir = tempfile::Builder::new()
            .prefix("peta-journal-sim-")
            .tempdir()
            .unwrap();
        let mut devs = Vec::new();
        for (n, old) in from.devs.iter().enumerate() {
            let dev_dir = dir.path().join(format!("d{n}"));
            copy_folder(&old.dir, &dev_dir);
            let root = dev_dir.join("markdown");
            for (rel, time) in &old.stamped {
                cloud::set_mtime(&root.join(rel), *time);
            }
            let clock = Arc::new(SteppedClock::stopped_at(old.clock.now_millis()));
            let (core, root) = World::start(&dev_dir, &from.setup, &clock);
            devs.push(Dev {
                core: Some(core),
                root,
                dir: dev_dir,
                clock,
                skew: old.skew,
                stamped: old.stamped.clone(),
                arrived: BTreeSet::new(),
                export_stuck: false,
                events: old.events,
            });
        }
        World {
            setup: from.setup.clone(),
            devs,
            cloud: from.cloud.clone(),
            now: from.now,
            pages: from.pages.clone(),
            items: from.items.clone(),
            made: Vec::new(),
            pages_made: from.pages_made.clone(),
            pages_deleted: BTreeSet::new(),
            pages_known: from.pages_known.clone(),
            items_known: from.items_known.clone(),
            answered: Vec::new(),
            skews: from.skews.clone(),
            trace: Vec::new(),
            dir,
        }
    }
}

/// What a device holds, as the changes can touch it
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageState {
    pub path: String,
    pub id: String,
    pub name: String,
    pub dir: String,
    pub tags: Vec<String>,
    pub props: Vec<(String, String)>,
    /// Id, level and body of each item, in their order
    pub items: Vec<(String, i32, String)>,
    /// The dates of the page and of its items. Not part of what must be alike
    pub dates: Vec<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
    pub pages: Vec<PageState>,
    pub definitions: Vec<String>,
}

impl State {
    /// All of it but the dates, as text: two devices that hold the same give the same
    pub fn text(&self) -> String {
        let mut out = String::new();
        for p in &self.pages {
            out += &format!("{} {} tags{:?} props{:?}\n", p.path, p.id, p.tags, p.props);
            for (id, level, body) in &p.items {
                out += &format!("  {id} {level} {body:?}\n");
            }
        }
        out + &self.definitions.join(" ")
    }

    pub fn item(&self, id: &str) -> Option<(&PageState, &str)> {
        self.pages.iter().find_map(|p| {
            let found = p.items.iter().find(|(i, _, _)| i == id);
            found.map(|(_, _, body)| (p, body.as_str()))
        })
    }

    pub fn page(&self, id: &str) -> Option<&PageState> {
        self.pages.iter().find(|p| p.id == id)
    }
}

/// The mark the change number n leaves in what it writes
pub fn mark(n: usize) -> String {
    format!("m{n}m")
}

impl World {
    /// The devices with the same pages, items and definitions, twenty minutes after they
    /// were made on the first device and went round
    pub fn new(setup: &Setup) -> World {
        let dir = tempfile::Builder::new()
            .prefix("peta-journal-sim-")
            .tempdir()
            .unwrap();
        let mut devs = Vec::new();
        for (n, skew) in setup.skews.iter().enumerate() {
            let dir = dir.path().join(format!("d{n}"));
            let clock = Arc::new(SteppedClock::stopped_at(EPOCH + skew + n as i64 * 1_000));
            let (core, root) = Self::start(&dir, setup, &clock);
            devs.push(Dev {
                core: Some(core),
                root,
                dir,
                clock,
                skew: *skew,
                stamped: BTreeMap::new(),
                arrived: BTreeSet::new(),
                export_stuck: false,
                events: 0,
            });
        }
        let mut world = World {
            setup: setup.clone(),
            cloud: Cloud::new(devs.len()),
            devs,
            now: EPOCH,
            pages: BTreeMap::new(),
            items: BTreeMap::new(),
            made: Vec::new(),
            pages_made: BTreeMap::new(),
            pages_deleted: BTreeSet::new(),
            pages_known: BTreeSet::new(),
            items_known: BTreeSet::new(),
            answered: Vec::new(),
            skews: setup.skews.iter().copied().collect(),
            trace: Vec::new(),
            dir,
        };
        for d in 0..world.devs.len() {
            world.stamp(d);
        }
        world.fill();
        world
    }

    fn start(dir: &Path, setup: &Setup, clock: &Arc<SteppedClock>) -> (JournalCore, PathBuf) {
        let wait = if setup.waits { WAIT } else { Duration::ZERO };
        start(dir, wait, Arc::new(Recorded::default()), clock.clone())
    }

    fn fill(&mut self) {
        self.tick(0, true);
        let core = self.devs[0].core();
        let docs = &core.page_service;
        for (pg, name) in [(Pg::A, "a"), (Pg::B, "b")] {
            let page = docs.get_or_create_doc(Some(name), Some("d/")).unwrap().page;
            self.pages_made
                .insert(page.id.to_string(), path_mapper::to_rel_path_of(&page));
            self.pages.insert(pg, page.id);
        }
        for (item, pg) in [
            (Item::X, Pg::A),
            (Item::Y, Pg::A),
            (Item::Z, Pg::A),
            (Item::W, Pg::B),
        ] {
            let body = format!("{item:?}").to_lowercase();
            let made = core
                .item_service
                .create_item(&self.pages[&pg], &ItemPosition::Last, 1, &body)
                .unwrap();
            self.items.insert(item, made.id);
        }
        for (key, value_type, page) in [
            ("note", "text", true),
            ("memo", "text", true),
            ("score_n", "number", false),
            ("rank_n", "number", false),
        ] {
            core.journal
                .add_property_definition(AddPropertyDefinitionInput {
                    key: Some(key.to_string()),
                    value_type: Some(value_type.to_string()),
                    page: Some(page),
                })
                .unwrap();
        }
        self.stamp(0);
        assert!(
            self.settle(),
            "the devices do not come to rest at the start"
        );
        for d in 0..self.devs.len() {
            for page in self.state(d).pages {
                self.items_known
                    .extend(page.items.into_iter().map(|(id, _, _)| id));
                self.pages_known.insert(page.id);
            }
        }
        self.now += 20 * 60_000;
        self.trace.clear();
        self.made.clear();
    }

    /// Sets the clock of the device for its next event. What a user does moves the time
    /// of the world on by a tick. Every event moves the clock of its device on by one
    /// millisecond, and no other clock: so two events of two devices that no user made
    /// leave the same behind in either order (`apart`).
    fn tick(&mut self, device: usize, of_a_user: bool) {
        if of_a_user {
            self.now += TICK;
        }
        let dev = &mut self.devs[device];
        dev.events += 1;
        assert!(
            dev.events < 1_000,
            "a run of under a thousand events a device"
        );
        let wanted = self.now + dev.skew + device as i64 * 1_000 + dev.events;
        dev.clock.advance(wanted - dev.clock.now_millis());
    }

    /// Whether the two events leave the same behind in either order, and neither takes
    /// from the other what it has to do. It says no too often rather than too seldom.
    pub fn apart(&self, a: &Event, b: &Event) -> bool {
        let of_a_user = |e: &Event| {
            matches!(
                e.act,
                Act::User(_) | Act::Answer | Act::Restart | Act::Clock(_) | Act::Touch(_)
            )
        };
        if of_a_user(a) || of_a_user(b) {
            return false;
        }
        if a.device == b.device {
            // Two files that come to one device, unless they get the time of its clock
            return match (&a.act, &b.act) {
                (Act::Down(p), Act::Down(q)) => p != q && !self.setup.time_of_the_receiver,
                _ => false,
            };
        }
        let of_the_cloud = |e: &Event| matches!(e.act, Act::Up | Act::Write | Act::Down(_));
        let sends = |e: &Event| matches!(e.act, Act::Up | Act::Write);
        !(sends(a) && of_the_cloud(b) || sends(b) && of_the_cloud(a))
    }

    /// Gives the files that the device wrote the time of its clock, as the file system
    /// would, and puts that time where the device wrote down the time of the file system
    fn stamp(&mut self, device: usize) {
        let dev = &mut self.devs[device];
        let now = dev.clock.now_millis();
        let files = cloud::files_of(&dev.root);
        dev.stamped.retain(|rel, _| files.contains_key(rel));
        for (rel, version) in files {
            if dev.stamped.get(&rel) == Some(&version.mtime) {
                continue;
            }
            cloud::set_mtime(&dev.root.join(&rel), now);
            let conn = dev.core.as_ref().unwrap().db.conn().unwrap();
            conn.execute(
                "UPDATE file_sync_state SET file_mtime = ?1, last_synced = MAX(last_synced, ?1) \
                 WHERE rel_path = ?2 AND file_mtime = ?3",
                (now, &rel, version.mtime),
            )
            .unwrap();
            dev.stamped.insert(rel, now);
        }
    }

    /// The files the cloud wrote keep the time the cloud gave them
    fn keep_times(&mut self, device: usize, paths: &[String]) {
        let dev = &mut self.devs[device];
        for rel in paths {
            let file = dev.root.join(rel);
            if file.exists() {
                dev.stamped.insert(rel.clone(), cloud::mtime_of(&file));
            } else {
                dev.stamped.remove(rel);
            }
            dev.arrived.insert(rel.clone());
        }
    }

    /// Whether the event has anything to do now. A change of a user always has: the device
    /// may refuse it
    pub fn can(&self, event: &Event) -> bool {
        let Some(dev) = self.devs.get(event.device) else {
            return false;
        };
        match &event.act {
            Act::User(_) | Act::Restart | Act::Clock(_) | Act::Scan => true,
            Act::Answer => !self.to_answer(event.device).is_empty(),
            Act::Export | Act::Write => dev.queued() > 0,
            Act::Take(path) => dev.arrived.contains(path),
            Act::Touch(path) => dev.root.join(path).is_file(),
            Act::Up => !self.cloud.changed(event.device, &dev.root).is_empty(),
            Act::Down(path) => {
                let waiting = self.cloud.waiting_for(event.device, &dev.root);
                waiting.contains(path)
            }
        }
    }

    /// What the devices and the cloud have to do now, in a fixed order. `take` is offered
    /// in place of `scan` when `by_file` is set.
    pub fn to_do(&self, by_file: bool, written_at_once: bool) -> Vec<Event> {
        let mut events = Vec::new();
        for (d, dev) in self.devs.iter().enumerate() {
            let to_write = dev.queued() > 0 && !dev.export_stuck;
            if to_write {
                let act = if written_at_once {
                    Act::Write
                } else {
                    Act::Export
                };
                events.push(on(d, act));
            }
            let sent_with_the_write = written_at_once && to_write;
            if !sent_with_the_write && !self.cloud.changed(d, &dev.root).is_empty() {
                events.push(on(d, Act::Up));
            }
            for path in self.cloud.waiting_for(d, &dev.root) {
                events.push(on(d, Act::Down(path)));
            }
            if by_file {
                for path in &dev.arrived {
                    events.push(on(d, Act::Take(path.clone())));
                }
            }
            if !dev.arrived.is_empty() {
                events.push(on(d, Act::Scan));
            }
            if !self.to_answer(d).is_empty() {
                events.push(on(d, Act::Answer));
            }
        }
        events
    }

    /// The pages a user deleted that the device asks about, as their file went
    fn to_answer(&self, device: usize) -> Vec<Hmtid> {
        let core = self.devs[device].core();
        let missing = core.file_sync_state.find_missing().unwrap_or_default();
        let asked = missing.into_iter().map(|m| m.page_id);
        asked
            .filter(|id| self.pages_deleted.contains(id.as_str()))
            .filter(|id| matches!(core.page_service.get_page(id), Ok(Some(_))))
            .collect()
    }

    /// Gives the event to the device or the cloud. False when it had nothing to do, and
    /// then nothing happened and no time passed.
    pub fn apply(&mut self, event: &Event) -> bool {
        if !self.can(event) {
            return false;
        }
        let d = event.device;
        let of_a_user = matches!(
            event.act,
            Act::User(_) | Act::Answer | Act::Restart | Act::Clock(_) | Act::Touch(_)
        );
        self.tick(d, of_a_user);
        let files_before = cloud::files_of(&self.devs[d].root);
        let queued_before = self.devs[d].queued();
        match &event.act {
            Act::User(change) => self.change(d, *change),
            Act::Answer => {
                for id in self.to_answer(d) {
                    let _ = self.devs[d].core().page_service.delete_page(&id);
                }
                self.answered.push((d, self.made.len()));
            }
            Act::Export => self.devs[d].core().export.process_export_queue(),
            Act::Write => {
                self.devs[d].core().export.process_export_queue();
                self.stamp(d);
                let root = self.devs[d].root.clone();
                let written = self.cloud.up(d, &root);
                self.keep_times(d, &written);
            }
            Act::Scan => {
                self.devs[d].core().reconcile.scan();
                self.devs[d].arrived.clear();
            }
            Act::Take(path) => {
                let dev = &mut self.devs[d];
                dev.core().import.sync_file(&dev.root, path);
                dev.arrived.remove(path);
            }
            Act::Restart => {
                let dev = &mut self.devs[d];
                dev.core = None;
                let (core, _) = Self::start(&dev.dir, &self.setup, &dev.clock);
                dev.core = Some(core);
            }
            Act::Clock(millis) => {
                assert!(millis % TICK == 0, "a jump in whole ticks");
                self.devs[d].skew += millis;
                let skew = self.devs[d].skew;
                self.skews.insert(skew);
                self.devs[d].events -= 1;
                self.tick(d, false);
            }
            Act::Touch(path) => {
                let dev = &mut self.devs[d];
                let now = dev.clock.now_millis();
                cloud::set_mtime(&dev.root.join(path), now);
                dev.stamped.insert(path.clone(), now);
                dev.arrived.insert(path.clone());
            }
            Act::Up => {
                let root = self.devs[d].root.clone();
                let written = self.cloud.up(d, &root);
                self.keep_times(d, &written);
            }
            Act::Down(path) => {
                let dev = &self.devs[d];
                let time = self
                    .setup
                    .time_of_the_receiver
                    .then(|| dev.clock.now_millis());
                self.cloud.down(d, &dev.root, path, time);
                self.keep_times(d, std::slice::from_ref(path));
            }
        }
        self.stamp(d);
        let dev = &mut self.devs[d];
        let wrote = cloud::files_of(&dev.root) != files_before;
        let export = matches!(event.act, Act::Export | Act::Write);
        dev.export_stuck = export && !wrote && dev.queued() == queued_before;
        self.trace.push(event.clone());
        true
    }

    fn change(&mut self, device: usize, change: Change) {
        let n = self.made.len() + 1;
        let before = self.state(device);
        let mut saw = BTreeSet::new();
        for earlier in &self.made {
            // Two users may make the same change, each without seeing the other: such a
            // change shows nothing about who made it. A change a device refused was not made.
            // What a change with a mark wrote is its own, so it shows who made it
            let marked = matches!(
                earlier.change,
                Change::Body(_)
                    | Change::Add(..)
                    | Change::Rename(_)
                    | Change::Tag(_)
                    | Change::Property(..)
            );
            let made_twice = !marked
                && self
                    .made
                    .iter()
                    .any(|m| m.n != earlier.n && m.refused.is_none() && m.change == earlier.change);
            // Where an item is in its page shows nothing either: the items added since
            // move it too
            let place = matches!(earlier.change, Change::MoveFirst(_) | Change::MoveLast(_));
            let shown =
                earlier.device == device || (!made_twice && !place && self.holds(earlier, &before));
            if earlier.refused.is_none() && shown {
                saw.insert(earlier.n);
                saw.extend(earlier.saw.iter().copied());
            }
        }
        let result = self.make(device, change, n);
        let refused = result
            .err()
            .map(|e| format!("{e:?}").chars().take(80).collect());
        self.made.push(Made {
            n,
            device,
            change,
            refused,
            saw,
        });
    }

    fn item_id(&self, item: Item) -> Result<Hmtid, AppError> {
        let found = self.items.get(&item).cloned();
        found.ok_or_else(|| AppError::NotFound(format!("{item:?} was never added")))
    }

    /// The id of the page on the device. A page made by `newpage` may have another id on
    /// each device, so it is looked up by its name.
    fn page_id(&self, device: usize, page: Pg) -> Result<Hmtid, AppError> {
        if let Some(id) = self.pages.get(&page) {
            return Ok(id.clone());
        }
        let Pg::New(n) = page else { unreachable!() };
        let name = format!("p{n}");
        let found = self.devs[device]
            .core()
            .page_service
            .find_doc(&name, "d/")?;
        found
            .map(|p| p.id)
            .ok_or_else(|| AppError::NotFound(format!("{name} is not here")))
    }

    fn make(&mut self, device: usize, change: Change, n: usize) -> Result<(), AppError> {
        let core = self.devs[device].core();
        let items = &core.item_service;
        let pages = &core.page_service;
        let journal = &core.journal;
        let mark = mark(n);
        let by: ChangedBy = by_the_client();
        match change {
            Change::Body(item) => {
                let body = format!("{}-{mark}", format!("{item:?}").to_lowercase());
                items.update_item(&self.item_id(item)?, Some(&body), None, None)?;
            }
            Change::Add(page, k) => {
                // One number names one item in the events of a run
                if self.items.contains_key(&Item::New(k)) {
                    return Err(AppError::NotFound(format!("new{k} was added already")));
                }
                let page = self.page_id(device, page)?;
                let made =
                    items.create_item(&page, &ItemPosition::Last, 1, &format!("n-{mark}"))?;
                self.items_known.insert(made.id.to_string());
                self.items.entry(Item::New(k)).or_insert(made.id);
            }
            Change::Delete(item) => items.delete_item(&self.item_id(item)?)?,
            Change::MoveFirst(item) | Change::MoveLast(item) => {
                let id = self.item_id(item)?;
                let page = items.get_item_by_id(&id)?.page_id;
                let position = match change {
                    Change::MoveFirst(_) => ItemPosition::First,
                    _ => ItemPosition::Last,
                };
                items.move_items(&[id], &page, &position, None)?;
            }
            Change::MoveTo(item, page) => {
                let page = self.page_id(device, page)?;
                let id = self.item_id(item)?;
                // A move to the page the item is on would look seen by every device
                if items.get_item_by_id(&id)?.page_id == page {
                    return Err(AppError::NotFound("the item is on this page".to_string()));
                }
                items.move_items(&[id], &page, &ItemPosition::Last, None)?;
            }
            Change::Rename(page) => {
                let id = self.page_id(device, page)?;
                let dir = pages.require_page(&id)?.dir_path;
                let name = format!("r-{mark}");
                journal.update_page(id.as_str(), Some(&name), Some(&dir), false, &by)?;
            }
            Change::MovePage(page) => {
                let id = self.page_id(device, page)?;
                let name = pages.require_page(&id)?.name;
                journal.update_page(id.as_str(), Some(&name), Some("e/"), false, &by)?;
            }
            Change::DeletePage(page) => {
                let id = self.page_id(device, page)?;
                journal.delete_page(id.as_str(), &by)?;
                self.pages_deleted.insert(id.to_string());
            }
            Change::NewPage(k) => {
                let name = format!("p{k}");
                if pages.find_doc(&name, "d/")?.is_some() {
                    return Err(AppError::NotFound(format!("{name} is here already")));
                }
                let page = pages.get_or_create_doc(Some(&name), Some("d/"))?.page;
                self.pages_known.insert(page.id.to_string());
                self.pages_made
                    .insert(page.id.to_string(), path_mapper::to_rel_path_of(&page));
            }
            Change::Tag(page) => {
                let id = self.page_id(device, page)?;
                pages.set_property(&id, "tags", "tags", &format!("t{mark}"))?;
            }
            Change::Property(page, key) => {
                let id = self.page_id(device, page)?;
                pages.set_property(&id, key, "text", &format!("v{mark}"))?;
            }
            Change::Define(key, page) => {
                journal.add_property_definition(AddPropertyDefinitionInput {
                    key: Some(key.to_string()),
                    value_type: Some("number".to_string()),
                    page: Some(page),
                })?;
            }
            Change::Undefine(key) => {
                journal.delete_property_definition(key, &ChangedBy::Mcp)?;
            }
        }
        Ok(())
    }

    /// Whether the state shows the result of the change
    pub fn holds(&self, made: &Made, state: &State) -> bool {
        let mark = mark(made.n);
        let item = |item: Item| self.items.get(&item).and_then(|id| state.item(id.as_str()));
        let page = |page: Pg| match page {
            Pg::New(k) => state
                .pages
                .iter()
                .find(|p| p.path == format!("docs/d/p{k}.md")),
            _ => state.page(self.pages[&page].as_str()),
        };
        match made.change {
            // The text counts, under whichever id: that an item keeps its id is another
            // rule (`items:nobody-made`)
            Change::Body(_) => state.text().contains(&mark),
            Change::Add(_, k) => item(Item::New(k)).is_some() || state.text().contains(&mark),
            Change::Delete(i) => item(i).is_none(),
            // Where an item is first or last depends on the items added since
            Change::MoveFirst(_) | Change::MoveLast(_) => true,
            Change::MoveTo(i, to) => {
                let to = page(to).map(|p| p.id.clone());
                item(i).is_some_and(|(p, _)| Some(&p.id) == to.as_ref())
            }
            Change::Rename(p) => page(p).is_some_and(|p| p.name.contains(&mark)),
            Change::MovePage(p) => page(p).is_some_and(|p| p.dir == "e/"),
            Change::DeletePage(p) => page(p).is_none(),
            Change::NewPage(k) => page(Pg::New(k)).is_some(),
            Change::Tag(p) => page(p).is_some_and(|p| p.tags.contains(&format!("t{mark}"))),
            Change::Property(p, key) => page(p).is_some_and(|p| {
                let value = format!("v{mark}");
                p.props.contains(&(key.to_string(), value))
            }),
            Change::Define(key, on_page) => {
                let kind = if on_page { "page" } else { "item" };
                state.definitions.contains(&format!("{key}:{kind}"))
            }
            Change::Undefine(key) => !state
                .definitions
                .iter()
                .any(|d| d.starts_with(&format!("{key}:"))),
        }
    }

    pub fn state(&self, device: usize) -> State {
        let core = self.devs[device].core();
        let mut pages = Vec::new();
        for page in core.pages.find_all().unwrap() {
            let items = core.page_service.get_page_items(&page.id).unwrap();
            let (scalars, _) = core.page_service.page_properties(&page.id).unwrap();
            let mut dates = vec![page.modified_date];
            dates.extend(items.iter().map(|i| i.modified_date));
            pages.push(PageState {
                path: path_mapper::to_rel_path_of(&page),
                id: page.id.to_string(),
                name: page.name.clone(),
                dir: page.dir_path.clone(),
                tags: core.page_service.page_tags(&page.id).unwrap(),
                props: scalars.into_values().flatten().collect(),
                items: items
                    .into_iter()
                    .map(|i| (i.id.to_string(), i.level, i.body))
                    .collect(),
                dates,
            });
        }
        pages.sort_by(|a, b| (&a.path, &a.id).cmp(&(&b.path, &b.id)));
        let definitions = core.properties.find_definitions().unwrap();
        let mut definitions: Vec<String> = definitions
            .into_iter()
            .map(|d| format!("{}:{}", d.key, if d.page { "page" } else { "item" }))
            .collect();
        definitions.sort();
        State { pages, definitions }
    }

    /// The backups of conflicts and the conflicted copies left in the folders, as text
    pub fn kept_aside(&self) -> String {
        let mut out = String::new();
        for dev in &self.devs {
            for (rel, version) in cloud::files_of(&dev.root) {
                if rel.contains(".conflict") || rel.contains("conflicted copy") {
                    out += &String::from_utf8_lossy(&version.content);
                }
            }
        }
        out
    }

    pub fn skews_seen(&self) -> &BTreeSet<i64> {
        &self.skews
    }

    /// The files the devices hold as deleted, to ask the user about: the device, the path
    /// and the id of the page
    pub fn asked(&self) -> Vec<(usize, String, String)> {
        let mut asked = Vec::new();
        for (d, dev) in self.devs.iter().enumerate() {
            for m in dev
                .core()
                .file_sync_state
                .find_missing()
                .unwrap_or_default()
            {
                asked.push((d, m.rel_path, m.page_id.to_string()));
            }
        }
        asked
    }

    /// What the devices hold at the end, without the random parts of the ids
    pub fn end(&self) -> String {
        let states = (0..self.devs.len()).map(|d| self.state(d).text());
        number_ids(&states.collect::<Vec<_>>().join("\n==\n"))
    }

    /// All that a run leaves, with the dates and the files, for the test that the same
    /// events give the same twice. The random parts of the ids are numbered in the order
    /// they come.
    pub fn print(&self) -> String {
        let mut out = String::new();
        for (d, dev) in self.devs.iter().enumerate() {
            let state = self.state(d);
            out += &format!("== d{d}\n{}\n", state.text());
            for page in &state.pages {
                out += &format!("{:?}\n", page.dates);
            }
            for (rel, version) in cloud::files_of(&dev.root) {
                let rel = if rel.contains(".conflict") {
                    "(backup)"
                } else {
                    rel.as_str()
                };
                let content = String::from_utf8_lossy(&version.content);
                out += &format!("-- {rel} {}\n{content}\n", version.mtime);
            }
        }
        out += &self.cloud.print();
        number_ids(&out)
    }

    /// Lets the devices and the cloud do all they have to do, round after round, until a
    /// round changes nothing. False when they do not come to rest within the bound.
    pub fn settle(&mut self) -> bool {
        for _ in 0..SETTLE_ROUNDS {
            let before = self.print();
            for d in 0..self.devs.len() {
                self.apply(&on(d, Act::Export));
                self.apply(&on(d, Act::Up));
            }
            for d in 0..self.devs.len() {
                for path in self.cloud.waiting_for(d, &self.devs[d].root) {
                    self.apply(&on(d, Act::Down(path)));
                }
                self.apply(&on(d, Act::Scan));
                self.apply(&on(d, Act::Answer));
            }
            if self.print() == before {
                return true;
            }
        }
        false
    }
}

/// The rounds `settle` gives the devices to come to rest
pub const SETTLE_ROUNDS: usize = 12;

/// Puts a number in place of the random part of every id, in the order the ids come
fn number_ids(text: &str) -> String {
    let bytes = text.as_bytes();
    let is_id_at = |at: usize| {
        let Some(part) = bytes.get(at..at + 27) else {
            return false;
        };
        part.iter().enumerate().all(|(n, b)| match n {
            4 | 7 | 10 | 13 | 16 | 19 => *b == b'-',
            0..=18 => b.is_ascii_digit(),
            _ => b.is_ascii_uppercase() || b.is_ascii_digit(),
        })
    };
    let mut numbers: BTreeMap<String, usize> = BTreeMap::new();
    let mut out = String::new();
    let mut at = 0;
    while at < text.len() {
        if text.is_char_boundary(at) && is_id_at(at) {
            let id = &text[at..at + 27];
            let next = numbers.len();
            let number = *numbers.entry(id.to_string()).or_insert(next);
            out += &format!("{}#{number}", &id[..19]);
            at += 27;
        } else {
            let end = (at + 1..=text.len())
                .find(|e| text.is_char_boundary(*e))
                .unwrap();
            out += &text[at..end];
            at = end;
        }
    }
    out
}
