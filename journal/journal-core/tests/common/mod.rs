//! The journal core on a folder of its own, as an app builds it (ADR 058). Each test makes
//! its own core, so no test sees the pages of another and no setting needs a lock.

pub mod devices;
#[cfg(feature = "extensions")]
pub mod extensions;
pub mod items;
pub mod pages;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use journal_core::assembly::{CoreHost, CoreSettings, JournalCore};
use journal_core::clock::SteppedClock;
use journal_core::events::EventSink;
use journal_core::infrastructure::export::reconcile_service::MissingFilesPrompt;
use journal_core::journal::FolderWatch;

/// How long a core waits, as the server does, before it takes a file with the id of a page
/// still elsewhere as a copy, and before it writes a page over a file not taken in yet
pub const WAIT: Duration = Duration::from_secs(300);

/// A journal core with its data and its markdown folder in a temporary folder, which goes
/// with it.
pub struct Core {
    pub core: JournalCore,
    /// The markdown folder
    pub root: PathBuf,
    /// What the core told its clients
    pub told: Arc<Recorded>,
    /// The clock of the core. A test moves it on between two changes that must not have
    /// the same date
    pub clock: Arc<SteppedClock>,
    _dir: Folder,
}

/// The temporary folder of a core, removed when it is dropped.
///
/// Why not the `TempDir` alone: a core that is dropped may still write for a moment. The
/// folders that stayed had new, empty files of the search index, so a thread of the index is
/// the likely writer. This was not looked into further. `TempDir` tries once and says nothing
/// when a file comes in under the removal, and the folder stayed then: about one run of the
/// tests in four left one (#1407). The removal is tried again for up to two seconds.
///
/// A folder that stays fails the test: a line on the screen was not seen, and two folders
/// stayed after each run on Windows (#1446).
pub struct Folder(tempfile::TempDir);

impl Folder {
    fn new() -> Folder {
        let dir = tempfile::Builder::new()
            .prefix("peta-journal-core-")
            .tempdir()
            .unwrap();
        Folder(dir)
    }

    pub fn path(&self) -> &Path {
        self.0.path()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        for _ in 0..100 {
            match std::fs::remove_dir_all(self.0.path()) {
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                    std::thread::sleep(Duration::from_millis(20));
                }
                _ => return,
            }
        }
        // No panic while a failed test unwinds: it would abort the process
        if !std::thread::panicking() {
            panic!("the temporary folder {} stays", self.0.path().display());
        }
    }
}

impl Core {
    /// A core with a markdown folder, started up as an app starts it.
    pub fn new() -> Core {
        Core::made(Recorded::default(), |_| {})
    }

    /// A core with a markdown folder and the extension functions that `install` puts into
    /// its config folder, which the core reads only when it is built. A client listens: it
    /// gets the questions of the extensions, and the test answers them.
    #[cfg(feature = "extensions")]
    pub fn with_extensions(install: impl FnOnce(&Path)) -> Core {
        Core::made(Recorded::listening(), install)
    }

    /// A core whose clock stands still until the test moves it on: what it changes comes
    /// within one millisecond.
    pub fn with_stopped_clock() -> Core {
        Core::with_clock(SteppedClock::stopped())
    }

    /// A core whose dates come from the clock given.
    pub fn with_clock(clock: SteppedClock) -> Core {
        Core::made_with(Recorded::default(), clock, |_| {})
    }

    fn made(told: Recorded, install: impl FnOnce(&Path)) -> Core {
        Core::made_with(told, SteppedClock::default(), install)
    }

    fn made_with(told: Recorded, clock: SteppedClock, install: impl FnOnce(&Path)) -> Core {
        let dir = Folder::new();
        let told = Arc::new(told);
        let clock = Arc::new(clock);
        let core = build(dir.path(), WAIT, told.clone(), clock.clone(), install);
        let root = start_up_with_markdown_folder(&core, dir.path());
        Core {
            core,
            root,
            told,
            clock,
            _dir: dir,
        }
    }

    /// A core whose user has not chosen a markdown folder yet, started up as an app starts
    /// it, with the temporary folder that holds its data.
    pub fn without_markdown_folder() -> Bare {
        let dir = Folder::new();
        let clock = Arc::new(SteppedClock::default());
        let core = build(dir.path(), WAIT, Arc::new(Quiet), clock, |_| {});
        core.start_up();
        Bare { core, _dir: dir }
    }
}

/// A core without a markdown folder, and its temporary folder.
///
/// Why one value, not a pair: a test that took the pair as `let (core, _dir)` dropped the
/// folder first, as Rust drops the later names first. The folder was removed while the core
/// still held its database and its index, and Windows kept it (#1446). The fields drop in
/// their order: the core first.
pub struct Bare {
    pub core: JournalCore,
    _dir: Folder,
}

/// A core with its data and its markdown folder under the folder, started up as an app
/// starts it, and its markdown folder. The core waits for the time given before it takes a
/// copied file as a page of its own and before it writes over a file not taken in yet. Its
/// messages to the clients go to the sink, and its dates come from the clock.
pub fn start(
    dir: &Path,
    wait: Duration,
    events: Arc<dyn EventSink>,
    clock: Arc<SteppedClock>,
) -> (JournalCore, PathBuf) {
    let core = build(dir, wait, events, clock, |_| {});
    let root = start_up_with_markdown_folder(&core, dir);
    (core, root)
}

/// Gives the core the markdown folder under the folder and starts it up as an app starts
/// it. Returns the markdown folder.
fn start_up_with_markdown_folder(core: &JournalCore, dir: &Path) -> PathBuf {
    let root = dir.join("markdown");
    std::fs::create_dir_all(&root).unwrap();
    core.config.set_markdown_dir(&path_text(&root));
    core.start_up();
    root
}

/// A core with its data under the folder, without a markdown folder and not started up.
/// `install` gets the config folder before the core is built.
fn build(
    dir: &Path,
    wait: Duration,
    events: Arc<dyn EventSink>,
    clock: Arc<SteppedClock>,
    install: impl FnOnce(&Path),
) -> JournalCore {
    let config_dir = dir.join("config");
    std::fs::create_dir_all(&config_dir).unwrap();
    install(&config_dir);
    let core = JournalCore::build(
        &CoreSettings {
            db_path: dir.join("data").join("journal.db"),
            index_dir: dir.join("index"),
            config_dir,
            // Some tests need a journal whose user has chosen no markdown folder yet, which
            // a throw-away journal never is. The config folder is under `dir` in any case
            confined_to: None,
            import_enabled: true,
            import_copy_wait: wait,
            export_overwrite_wait: wait,
        },
        CoreHost {
            events,
            missing_files: Arc::new(Quiet),
            folder_watch: Arc::new(Quiet),
            clock,
        },
    )
    .unwrap();
    // Each core of a test is named by an id of its own, as a shell of a phone gives one
    // before the start: the id the OS gives this computer would name every device alike
    core.give_device_id(&dir.to_string_lossy());
    core
}

/// The messages a core gives its clients, kept as they were sent. Unless a client listens,
/// no one is there to answer a question of an extension.
#[derive(Default)]
pub struct Recorded {
    messages: Mutex<Vec<String>>,
    listening: bool,
}

impl Recorded {
    /// The messages of a core that a client listens to, so it asks its questions
    #[cfg(feature = "extensions")]
    pub fn listening() -> Recorded {
        Recorded {
            listening: true,
            ..Recorded::default()
        }
    }

    /// The first message the test looks for, waiting for it up to five seconds, as a
    /// thread of the core may send it a little later
    #[cfg(feature = "extensions")]
    #[allow(
        clippy::disallowed_methods,
        reason = "the limit of a test that waits for another thread, in real time"
    )]
    pub fn wait_for(&self, wanted: impl Fn(&serde_json::Value) -> bool) -> serde_json::Value {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(found) = self.messages().into_iter().find(&wanted) {
                return found;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "no such message in {:?}",
                self.messages()
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// The messages sent so far, each read as JSON, the first first
    pub fn messages(&self) -> Vec<serde_json::Value> {
        self.messages
            .lock()
            .unwrap()
            .iter()
            .map(|m| serde_json::from_str(m).unwrap())
            .collect()
    }
}

impl EventSink for Recorded {
    fn send(&self, message: String) -> bool {
        self.messages.lock().unwrap().push(message);
        self.listening
    }
}

fn path_text(path: &std::path::Path) -> String {
    path.to_string_lossy().into_owned()
}

/// The parts of the app around the core that the tests do not look at. A scan that finds
/// missing files asks no one.
struct Quiet;

impl EventSink for Quiet {
    fn send(&self, _message: String) -> bool {
        false
    }
}

impl MissingFilesPrompt for Quiet {
    fn notify_new_missing(&self) {}
}

impl FolderWatch for Quiet {
    fn restart(&self) {}
}
