//! What the conductor and the agents send each other over HTTP and JSON (ADR 114, decision 4),
//! and the lines of the records (decision 7).
//!
//! Every request is a `POST /` whose body is one [`Request`], so that it can be tried with
//! `curl -d '{"op":"clock"}' http://<agent>:47114/`.

use serde::{Deserialize, Serialize};

/// The port that an agent listens on, unless `--port` changes it.
pub const DEFAULT_PORT: u16 = 47114;

/// How a `write` writes a file (decision 4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// Opens the file and writes it.
    Direct,
    /// Writes `.<name>.tmp` and renames it to the name, as `write_atomic` of PetaJournal does.
    Atomic,
}

/// The content of a `write`: the agent frames `size` bytes from `label` (`framing::framed`).
/// The conductor sends the label instead of the bytes, and knows their hash all the same.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Content {
    pub label: String,
    pub size: usize,
}

/// A request of the conductor to an agent. The times `at` are on the clock of the agent, in
/// milliseconds since the Unix epoch; a mtime is in nanoseconds since the epoch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Request {
    /// Starts a run: the paths of the commands must be in `run`, and the records carry these
    /// values. `offset_ms` is the clock of the agent minus the clock of the conductor.
    Begin {
        run: String,
        scene: String,
        device: String,
        mode: Mode,
        lan_sync: bool,
        offset_ms: i64,
        clock_error_ms: i64,
    },
    Write {
        path: String,
        content: Content,
        at: i64,
        mode: Mode,
        mtime: Option<i64>,
    },
    SetMtime {
        path: String,
        mtime: i64,
        at: i64,
    },
    /// Only an agent on Windows takes it.
    SetHidden {
        path: String,
        at: i64,
    },
    Delete {
        path: String,
        at: i64,
    },
    Rename {
        from: String,
        to: String,
        at: i64,
    },
    /// The entries of the current run, and the names of the run folders in `peta-sync-probe/`.
    Snapshot,
    /// The records of the current run from the sequence number `since` on.
    Events {
        since: u64,
    },
    Clock,
    /// Removes the folder of a run. Only the agent of spica is asked (decision 3).
    RemoveRun {
        run: String,
    },
}

/// What a file system entry is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntryKind {
    File,
    Dir,
    /// A symbolic link or a junction: only its name is recorded, and it is never followed.
    Link,
}

/// One entry of a snapshot. `path` is relative to the folder of the run, with `/`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub path: String,
    pub kind: EntryKind,
    pub size: Option<u64>,
    pub hash: Option<String>,
    pub mtime: Option<i64>,
    pub hidden: bool,
    /// Why the file could not be read, such as a sharing violation.
    pub error: Option<String>,
}

/// The answer to `snapshot`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Snapshot {
    pub entries: Vec<Entry>,
    pub runs: Vec<String>,
}

/// The answer to `clock`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClockReading {
    pub t_local: i64,
    /// `linux`, `windows` or `macos`.
    pub os: String,
}

/// What an event of the records is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// A command that the agent carried out (`detail` names it).
    Command,
    /// A notification of the OS (`detail` holds its raw kind).
    Notify,
    /// A change that the scan every second saw (`detail`: appeared, changed, gone).
    Scan,
    /// A read right after a notification.
    Read,
    /// A command or a read that failed.
    Error,
    /// The OS dropped notifications, or asked for a rescan.
    Overflow,
}

/// One line of the records of an agent (decision 7).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
    pub seq: u64,
    pub run: String,
    pub scene: String,
    pub device: String,
    pub mode: Mode,
    pub lan_sync: bool,
    pub t_local: i64,
    pub t_conductor: i64,
    pub clock_error: i64,
    pub kind: Kind,
    pub detail: String,
    /// Relative to the folder of the run.
    pub path: Option<String>,
    /// The new name of a rename.
    pub to: Option<String>,
    pub size: Option<u64>,
    pub hash: Option<String>,
    pub mtime: Option<i64>,
    pub hidden: Option<bool>,
    /// The hash of the file right before a command; `absent` when there was none.
    pub before_hash: Option<String>,
    /// Whether the head and the tail of a read agree with its body (premise 1).
    pub intact: Option<bool>,
    pub error: Option<String>,
}

/// `before_hash` of a command on a file that did not exist.
pub const ABSENT: &str = "absent";
