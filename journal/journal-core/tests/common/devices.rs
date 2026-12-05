//! Two devices that share their pages through their markdown folders, as a cloud folder
//! keeps them alike (ADR 058). Each device has a core and a markdown folder of its own. A
//! file reaches the other device when the test copies it, so the test decides the order the
//! files arrive in.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use hmtid::Hmtid;
use journal_core::assembly::JournalCore;
use journal_core::clock::{Clock, SteppedClock};
use journal_core::infrastructure::export::import_service::Outcome;
use journal_core::journal::AddPropertyDefinitionInput;

use super::{start, Recorded, WAIT};

pub struct Device {
    pub core: JournalCore,
    /// The markdown folder of the device
    pub root: PathBuf,
    /// What the device told its clients
    pub told: Arc<Recorded>,
    /// The clock of the device. The devices of a test each have their own
    pub clock: Arc<SteppedClock>,
}

/// A moment passes on the devices: what each changes next is dated later than what it
/// changed before. It moves every clock by the same time, so it does not tell which of two
/// devices acts later; `acts_after` does.
pub fn time_passes(devices: &[&Device]) {
    for device in devices {
        device.clock.advance(5);
    }
}

impl Device {
    /// The device acts after the other: what it changes next is dated later than all that
    /// the other device dated so far, however far apart the clocks of the two are. Two
    /// devices take the newer of two dates, so a test that tells which device changed later
    /// says so with this.
    pub fn acts_after(&self, other: &Device) {
        // The clock under the dates moves, not the dates alone: the dates of a device that
        // took in a later date are ahead of its clock (ADR 105), and stay where they are
        // until its clock passes them.
        let theirs = other.core.db.now_millis();
        let mine = self.clock.now_millis();
        if mine <= theirs {
            self.clock.advance(theirs - mine + 1);
        }
    }

    /// Sets the clock of the device back by the milliseconds given, as when the system
    /// corrects a clock that ran ahead, or the user sets it back. The dates the device gave
    /// so far stay, so they are later than its clock until the clock passes them (#1662).
    pub fn set_clock_back(&self, millis: i64) {
        self.clock.advance(-millis);
    }

    pub fn new(dir: &Path) -> Device {
        Device::with(dir, WAIT)
    }

    /// A device that does not wait: it takes a file with the id of a page still elsewhere as
    /// a copy at once, and writes a page over a file not taken in yet at once
    pub fn not_waiting(dir: &Path) -> Device {
        Device::with(dir, Duration::ZERO)
    }

    /// A device whose clock stands still until the test moves it on: what it changes comes
    /// within one millisecond
    pub fn with_stopped_clock(dir: &Path) -> Device {
        Device::with_clock(dir, WAIT, SteppedClock::stopped())
    }

    /// A device with an empty database, started on a copy of the folder of another device, as
    /// a new install on a folder that the cloud already filled. A minute after the other
    /// device: the dates it gives differ from those the other device wrote, even to the second
    pub fn new_on_the_folder_of(dir: &Path, from: &Device) -> Device {
        from.export();
        copy_folder(&from.root, &dir.join("markdown"));
        let clock = SteppedClock::default();
        clock.advance(60_000);
        Device::with_clock(dir, WAIT, clock)
    }

    /// A device whose clock is ahead of the clock of the system by the milliseconds given,
    /// or behind it when the number is negative, from its first date on. Two devices made
    /// with different numbers have clocks that far apart (ADR 105)
    pub fn with_clock_ahead_by(dir: &Path, millis: i64) -> Device {
        let clock = SteppedClock::default();
        clock.advance(millis);
        Device::with_clock(dir, WAIT, clock)
    }

    fn with(dir: &Path, wait: Duration) -> Device {
        Device::with_clock(dir, wait, SteppedClock::default())
    }

    fn with_clock(dir: &Path, wait: Duration, clock: SteppedClock) -> Device {
        let told = Arc::new(Recorded::default());
        let clock = Arc::new(clock);
        let (core, root) = start(dir, wait, told.clone(), clock.clone());
        Device {
            core,
            root,
            told,
            clock,
        }
    }

    /// The device started again on its folder, with its database put back to the schema
    /// version given: a device that ran an older server until now. The tables stay as they
    /// are, so the version is one whose migration changes no table.
    pub fn started_again_from_version(self, version: i64) -> Device {
        let conn = self.core.db.conn().unwrap();
        conn.pragma_update(None, "user_version", version).unwrap();
        drop(conn);
        self.started_again()
    }

    /// The device started again on its folder and its database, as after it was off for a
    /// while. What came into the folder meanwhile waits for the scan (`scan`)
    pub fn started_again(self) -> Device {
        let Device {
            core,
            root,
            told,
            clock,
        } = self;
        drop(core);
        let (core, root) = start(root.parent().unwrap(), WAIT, told.clone(), clock.clone());
        Device {
            core,
            root,
            told,
            clock,
        }
    }

    pub fn export(&self) {
        self.core.export.process_export_queue();
    }

    /// Takes the file as the other device wrote it, as the cloud folder brings it.
    pub fn receive(&self, from: &Device, rel_path: &str) -> Outcome {
        self.deliver(from, rel_path);
        self.sync(rel_path)
    }

    /// Takes the file as the other device wrote it and dated it, as a cloud folder that keeps
    /// the times of files brings it.
    pub fn receive_with_its_time(&self, from: &Device, rel_path: &str) -> Outcome {
        self.put(from, rel_path, true);
        self.sync(rel_path)
    }

    /// Puts the file the other device wrote into the folder, before the device takes it in.
    /// The file is dated when it arrives. With `JOURNAL_TEST_KEEP_FILE_TIMES` set, a run by
    /// hand, it keeps the time the writing device gave it, as a cloud folder that keeps the
    /// times of files does (#1662: which of the two a real cloud folder does is not known).
    pub fn deliver(&self, from: &Device, rel_path: &str) {
        let keeps_time = std::env::var_os("JOURNAL_TEST_KEEP_FILE_TIMES").is_some();
        self.put(from, rel_path, keeps_time);
    }

    fn put(&self, from: &Device, rel_path: &str, keeps_time: bool) {
        from.export();
        let source = from.root.join(rel_path);
        let content = std::fs::read(&source)
            .unwrap_or_else(|e| panic!("{rel_path}: {e} in {:?}", walk(&from.root)));
        let target = self.root.join(rel_path);
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        std::fs::write(&target, content).unwrap();
        if keeps_time {
            let time = std::fs::metadata(&source).unwrap().modified().unwrap();
            let file = std::fs::File::options().write(true).open(&target).unwrap();
            file.set_modified(time).unwrap();
        }
    }

    /// The file as it is on disk now, without writing the queued pages first
    pub fn on_disk(&self, rel_path: &str) -> String {
        std::fs::read_to_string(self.root.join(rel_path)).unwrap()
    }

    /// Defines a key, as the user does in Settings
    pub fn define(&self, key: &str, value_type: &str, page: bool) {
        self.core
            .journal
            .add_property_definition(AddPropertyDefinitionInput {
                key: Some(key.to_string()),
                value_type: Some(value_type.to_string()),
                page: Some(page),
            })
            .unwrap();
    }

    /// Defines a key with the type its name gives, unless it is defined already
    pub fn ensure_defined(&self, key: &str) {
        if self.core.properties.find_definition(key).unwrap().is_none() {
            self.define(key, property_names::type_of(key).as_str(), true);
        }
    }

    /// Gives the first item of the page a property, as an edit in the app
    pub fn edit(&self, page_id: &Hmtid, value: &str) {
        self.ensure_defined("note");
        let items = self.core.page_service.get_page_items(page_id).unwrap();
        self.core
            .item_service
            .set_property(&items[0].id, "note", "text", value)
            .unwrap();
    }

    pub fn file(&self, rel_path: &str) -> String {
        self.export();
        std::fs::read_to_string(self.root.join(rel_path)).unwrap()
    }

    /// The scan of the folder, which the server runs a moment after it starts, and then at
    /// times
    pub fn scan(&self) {
        self.core.reconcile.scan();
    }

    /// The paths the scan holds as deleted files, to ask the user about
    pub fn missing(&self) -> Vec<String> {
        self.scan();
        self.core
            .file_sync_state
            .find_missing()
            .unwrap()
            .into_iter()
            .map(|s| s.rel_path)
            .collect()
    }

    pub fn sync(&self, rel_path: &str) -> Outcome {
        self.core.import.sync_file(&self.root, rel_path)
    }

    /// The id of the page in the directory, if there is one
    pub fn page_in(&self, dir_path: &str, name: &str) -> Option<Hmtid> {
        self.core
            .pages
            .find_by_type_dir_path_file_name("doc", dir_path, name)
            .unwrap()
            .map(|p| p.id)
    }

    pub fn doc(&self, name: &str) -> Hmtid {
        self.core
            .page_service
            .get_or_create_doc(Some(name), Some("d/"))
            .unwrap()
            .page
            .id
    }

    /// The backups of files that lost to the database
    pub fn conflicts(&self) -> Vec<String> {
        walk(&self.root)
            .into_iter()
            .filter(|p| p.contains("conflict"))
            .collect()
    }
}

fn walk(dir: &Path) -> Vec<String> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            found.extend(walk(&path));
        } else {
            found.push(path.to_string_lossy().into_owned());
        }
    }
    found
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

pub const INDEX: &str = "docs/d/index.md";
pub const ATLAS: &str = "docs/d/index_atlas.md";

/// Two devices that share the directory `d/` with the page a and its atlas, made on A
pub fn two_devices(dir: &Path) -> (Device, Device) {
    two_devices_with(dir, Device::new)
}

/// Two devices as `two_devices` makes them, with B made by the function given
pub fn two_devices_with(dir: &Path, make_b: fn(&Path) -> Device) -> (Device, Device) {
    two_devices_made(dir, Device::new, make_b)
}

/// Two devices as `two_devices` makes them, each made by the function given
pub fn two_devices_made(
    dir: &Path,
    make_a: fn(&Path) -> Device,
    make_b: fn(&Path) -> Device,
) -> (Device, Device) {
    let a = make_a(&dir.join("a"));
    let b = make_b(&dir.join("b"));
    a.doc("a");
    a.doc("index_atlas");
    for rel_path in ["docs/index.md", INDEX, "docs/d/a.md", ATLAS] {
        b.receive(&a, rel_path);
    }
    // The clock that is ahead moves on. A clock put back would leave the dates of its
    // device standing, as they never go back.
    let ahead = a_ahead_millis();
    a.clock.advance(ahead.max(0));
    b.clock.advance((-ahead).max(0));
    a.set_clock_back(a_back_millis());
    (a, b)
}

/// The variable of the environment that sets the clock of A back by the milliseconds given,
/// after A wrote its first pages and B took them in: a clock that the system corrected, or
/// that the user set back. It is not a clock that was always behind: the dates A gave so far
/// are later than its clock now. It is for a run by hand that looks at what goes wrong then
/// (#1662):
///
/// ```text
/// JOURNAL_TEST_A_BACK_MILLIS=3000 cargo test -p journal-core --test it
/// ```
pub const A_BACK_MILLIS: &str = "JOURNAL_TEST_A_BACK_MILLIS";

/// How far `two_devices_made` sets the clock of A back after the first exchange: 0 unless
/// `A_BACK_MILLIS` says otherwise
pub fn a_back_millis() -> i64 {
    let Ok(millis) = std::env::var(A_BACK_MILLIS) else {
        return 0;
    };
    millis
        .parse()
        .unwrap_or_else(|e| panic!("{A_BACK_MILLIS}={millis}: {e}"))
}

/// The variable of the environment that puts the clocks of the two devices of every test
/// apart, in milliseconds: the clock of A ahead of the clock of B, or behind it when the
/// number is negative. It is for a run by hand that checks that no test needs the two clocks
/// to agree (ADR 105):
///
/// ```text
/// JOURNAL_TEST_A_AHEAD_MILLIS=3000 cargo test -p journal-core --test it
/// ```
pub const A_AHEAD_MILLIS: &str = "JOURNAL_TEST_A_AHEAD_MILLIS";

/// How far `two_devices_made` puts the clock of A ahead of the clock of B: 0 unless
/// `A_AHEAD_MILLIS` says otherwise
pub fn a_ahead_millis() -> i64 {
    let Ok(millis) = std::env::var(A_AHEAD_MILLIS) else {
        return 0;
    };
    millis
        .parse()
        .unwrap_or_else(|e| panic!("{A_AHEAD_MILLIS}={millis}: {e}"))
}
