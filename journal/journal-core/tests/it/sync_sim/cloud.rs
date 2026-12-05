//! The shared folder as a model of Dropbox: one line of versions for each path on the
//! server, and for each device what its client last made alike with the server.
//!
//! - `up`: the client of a device sends what changed in its folder. A file the server holds
//!   in a newer version than the device last got stays as the server has it: the content of
//!   the device goes beside it as a conflicted copy. So the device that sends first wins.
//! - `down`: the client of a device puts the latest version of one file into its folder.
//!   Versions between are skipped, and an older version never comes after a newer one.
//!
//! What it leaves out: files half written, a deleted file that the service brings back, and
//! the backups of conflicts (`.conflict`), which no device takes in.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, UNIX_EPOCH};

/// A file as a device wrote it
#[derive(Clone, Debug, PartialEq)]
pub struct Version {
    pub content: Vec<u8>,
    /// The time of the file on the device that wrote it, in milliseconds
    pub mtime: i64,
}

/// One path on the server or as a client last got it: the number of its version, and the
/// file unless it is deleted
#[derive(Clone, Debug, Default, PartialEq)]
struct Entry {
    rev: u64,
    file: Option<Version>,
}

#[derive(Clone, Debug, Default)]
pub struct Cloud {
    server: BTreeMap<String, Entry>,
    got: Vec<BTreeMap<String, Entry>>,
    /// The conflicted copies made so far
    pub copies: usize,
}

/// The files of a folder the cloud carries, by their paths
pub fn files_of(root: &Path) -> BTreeMap<String, Version> {
    fn walk(dir: &Path, root: &Path, out: &mut BTreeMap<String, Version>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, root, out);
                continue;
            }
            let rel = path.strip_prefix(root).unwrap().to_string_lossy();
            let rel = rel.replace('\\', "/");
            out.insert(
                rel,
                Version {
                    content: std::fs::read(&path).unwrap_or_default(),
                    mtime: mtime_of(&path),
                },
            );
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

pub fn mtime_of(path: &Path) -> i64 {
    let modified = std::fs::metadata(path).and_then(|m| m.modified());
    let since = modified
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok());
    since.map_or(0, |d| d.as_millis() as i64)
}

pub fn set_mtime(path: &Path, millis: i64) {
    let file = std::fs::File::options().write(true).open(path).unwrap();
    file.set_modified(UNIX_EPOCH + Duration::from_millis(millis as u64))
        .unwrap();
}

pub fn write(root: &Path, rel: &str, version: &Version) {
    let target = root.join(rel);
    std::fs::create_dir_all(target.parent().unwrap()).unwrap();
    std::fs::write(&target, &version.content).unwrap();
    set_mtime(&target, version.mtime);
}

fn carried(rel: &str) -> bool {
    !rel.contains(".conflict")
}

/// The name of the n-th conflicted copy of a file. Each has a day of its own in its name:
/// what name Dropbox gives a second copy of one day is not known here, and with ` (1)`
/// after the date or after the brackets a device does not take the file for a copy, takes
/// in nothing of it and leaves it (`path_mapper::conflicted_copy_of`).
fn copy_name(rel: &str, device: usize, n: usize) -> String {
    let (stem, ext) = rel.rsplit_once('.').unwrap_or((rel, ""));
    format!(
        "{stem} (d{device}'s conflicted copy 2026-11-{:02}).{ext}",
        5 + n
    )
}

impl Cloud {
    pub fn new(devices: usize) -> Cloud {
        Cloud {
            got: vec![BTreeMap::new(); devices],
            ..Cloud::default()
        }
    }

    /// The paths in the folder of the device that differ from what its client last got
    pub fn changed(&self, device: usize, root: &Path) -> Vec<String> {
        let now = files_of(root);
        let got = &self.got[device];
        let mut paths: Vec<String> = Vec::new();
        for (rel, version) in &now {
            let same = got
                .get(rel)
                .and_then(|e| e.file.as_ref())
                .is_some_and(|f| f.content == version.content);
            if carried(rel) && !same {
                paths.push(rel.clone());
            }
        }
        for (rel, entry) in got {
            if entry.file.is_some() && !now.contains_key(rel) {
                paths.push(rel.clone());
            }
        }
        paths.sort();
        paths
    }

    /// The client of the device sends what changed in its folder. Gives the paths it wrote
    /// into the folder of the device: the files of the server that won, and the copies.
    pub fn up(&mut self, device: usize, root: &Path) -> Vec<String> {
        let mut written = Vec::new();
        for rel in self.changed(device, root) {
            let local = files_of(root).remove(&rel);
            let base = self.got[device].get(&rel).map_or(0, |e| e.rev);
            let server = self.server.get(&rel).cloned().unwrap_or_default();
            if base == server.rev {
                let entry = Entry {
                    rev: server.rev + 1,
                    file: local,
                };
                self.server.insert(rel.clone(), entry.clone());
                self.got[device].insert(rel, entry);
                continue;
            }
            match (local, &server.file) {
                // An edit wins over a deletion, whichever came first
                (Some(mine), None) => {
                    let entry = Entry {
                        rev: server.rev + 1,
                        file: Some(mine),
                    };
                    self.server.insert(rel.clone(), entry.clone());
                    self.got[device].insert(rel, entry);
                }
                (None, Some(theirs)) => {
                    write(root, &rel, theirs);
                    written.push(rel.clone());
                    self.got[device].insert(rel, server);
                }
                (None, None) => {
                    self.got[device].insert(rel, server);
                }
                (Some(mine), Some(theirs)) => {
                    if mine.content != theirs.content {
                        let mut n = 0;
                        while self.server.contains_key(&copy_name(&rel, device, n)) {
                            n += 1;
                        }
                        let copy = copy_name(&rel, device, n);
                        write(root, &copy, &mine);
                        let entry = Entry {
                            rev: 1,
                            file: Some(mine),
                        };
                        self.server.insert(copy.clone(), entry.clone());
                        self.got[device].insert(copy.clone(), entry);
                        written.push(copy);
                        self.copies += 1;
                        write(root, &rel, theirs);
                        written.push(rel.clone());
                    }
                    self.got[device].insert(rel, server);
                }
            }
        }
        written
    }

    /// The paths of which the server holds a newer version than the device got, and that
    /// the device did not change meanwhile
    pub fn waiting_for(&self, device: usize, root: &Path) -> Vec<String> {
        let changed = self.changed(device, root);
        let got = &self.got[device];
        let newer = self.server.iter().filter(|(rel, entry)| {
            entry.rev > got.get(*rel).map_or(0, |e| e.rev) && !changed.contains(rel)
        });
        newer.map(|(rel, _)| rel.clone()).collect()
    }

    /// The client of the device puts the latest version of the file into its folder, with
    /// the time the writer gave it, or with the time given. False when nothing waits.
    pub fn down(&mut self, device: usize, root: &Path, rel: &str, time: Option<i64>) -> bool {
        if !self.waiting_for(device, root).iter().any(|p| p == rel) {
            return false;
        }
        let entry = self.server[rel].clone();
        match &entry.file {
            Some(version) => {
                let mut version = version.clone();
                version.mtime = time.unwrap_or(version.mtime);
                write(root, rel, &version);
            }
            None => {
                let _ = std::fs::remove_file(root.join(rel));
            }
        }
        self.got[device].insert(rel.to_string(), entry);
        true
    }

    /// The versions of the server, for the test that a run gives the same twice
    pub fn print(&self) -> String {
        let lines = self.server.iter().map(|(rel, e)| {
            let size = e.file.as_ref().map_or(-1, |f| f.content.len() as i64);
            format!("{rel}@{} {size}", e.rev)
        });
        lines.collect::<Vec<_>>().join("\n")
    }
}
