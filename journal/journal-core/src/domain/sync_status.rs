//! How a markdown file of the export directory stands against its page.

/// The state of a file that the folder -> DB sync keeps a record of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncStatus {
    /// The file is there, and was last read or written by us.
    Synced,
    /// The file was found gone; its page waits for the user to keep or delete it.
    Missing,
}

impl SyncStatus {
    pub const ALL: [SyncStatus; 2] = [SyncStatus::Synced, SyncStatus::Missing];

    /// The name of the state, as the database stores it.
    pub fn as_str(self) -> &'static str {
        match self {
            SyncStatus::Synced => "synced",
            SyncStatus::Missing => "missing",
        }
    }
}
