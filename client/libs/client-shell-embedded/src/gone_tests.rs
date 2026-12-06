//! What the phone does with a page whose file another device deleted in Dropbox, when the
//! phone changed the page before (#1740, ADR 030, ADR 031). The whole round runs: the
//! download, the core that takes in and writes, the upload. Dropbox is a Dropbox of the test
//! that keeps its files.
//!
//! Dropbox tells a deletion as a path and nothing more. The phone cannot tell a device that
//! deleted the page after it took the change of the phone in from a device that never saw
//! the change: the tests of the two are one test here.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use journal_core::domain::model::ItemPosition;
use tempfile::TempDir;

use super::*;

const NOTES: &str = "/PetaJournal/docs/notes.md";

/// A Dropbox of the test that keeps its files, refuses an upload over another version, and
/// tells the files that went since the last list.
#[derive(Default)]
struct Dropbox {
    /// The version and the content of each file, by its path.
    files: Mutex<BTreeMap<String, (String, String)>>,
    versions: Mutex<u32>,
    /// The paths deleted that the phone was not told yet.
    gone: Mutex<Vec<String>>,
    /// Uploads fail as with no connection while this is true.
    offline: Mutex<bool>,
}

impl Dropbox {
    /// Puts a file, as another device does through its Dropbox app.
    fn put(&self, path: &str, content: &str) -> String {
        let mut versions = self.versions.lock().unwrap();
        *versions += 1;
        let version = format!("r{versions}");
        let file = (version.clone(), content.to_string());
        self.files.lock().unwrap().insert(path.to_string(), file);
        version
    }

    /// Deletes a file, as another device does through its Dropbox app.
    fn delete(&self, path: &str) {
        self.files.lock().unwrap().remove(path).unwrap();
        self.gone.lock().unwrap().push(path.to_string());
    }

    fn content(&self, path: &str) -> Option<String> {
        let files = self.files.lock().unwrap();
        files.get(path).map(|(_, content)| content.clone())
    }

    fn entries(&self) -> Vec<PetaDropboxEntry> {
        let files = self.files.lock().unwrap();
        let entry = |(path, (version, content)): (&String, &(String, String))| {
            let temp = tempfile::NamedTempFile::new().unwrap();
            fs::write(temp.path(), content).unwrap();
            PetaDropboxEntry::File {
                file: PetaDropboxFile {
                    path: Some(path.clone()),
                    content_hash: Some(client_cloud_sync::content_hash(temp.path()).unwrap()),
                    rev: version.clone(),
                },
            }
        };
        files.iter().map(entry).collect()
    }
}

impl PetaDropboxSdk for Dropbox {
    fn list(&self, _folder: String) -> Result<PetaListing, PetaDropboxError> {
        self.gone.lock().unwrap().clear();
        Ok(PetaListing {
            entries: self.entries(),
            cursor: "c".into(),
            has_more: false,
        })
    }

    // Every file, changed or not: one whose hash is the same on the phone is not downloaded
    fn list_after(&self, _cursor: String) -> Result<PetaListing, PetaDropboxError> {
        let gone = std::mem::take(&mut *self.gone.lock().unwrap());
        let mut entries: Vec<PetaDropboxEntry> = gone
            .into_iter()
            .map(|path| PetaDropboxEntry::Deleted { path: Some(path) })
            .collect();
        entries.extend(self.entries());
        Ok(PetaListing {
            entries,
            cursor: "c".into(),
            has_more: false,
        })
    }

    fn download(&self, rev: String, to: String) -> Result<(), PetaDropboxError> {
        let files = self.files.lock().unwrap();
        let (_, content) = files.values().find(|(version, _)| *version == rev).unwrap();
        fs::write(to, content).unwrap();
        Ok(())
    }

    fn upload(
        &self,
        path: String,
        from: String,
        over: Option<String>,
        _modified_ms: i64,
    ) -> Result<PetaDropboxFile, PetaDropboxError> {
        if *self.offline.lock().unwrap() {
            return Err(PetaDropboxError::Offline { why: "test".into() });
        }
        let there = self.files.lock().unwrap().get(&path).map(|f| f.0.clone());
        if there != over {
            return Err(PetaDropboxError::UploadConflict);
        }
        let rev = self.put(&path, &fs::read_to_string(&from).unwrap());
        Ok(PetaDropboxFile {
            path: Some(path),
            content_hash: Some(client_cloud_sync::content_hash(Path::new(&from)).unwrap()),
            rev,
        })
    }
}

struct NoScreen;

impl crate::PetaShell for NoScreen {
    fn process_effects(&self, _bytes: Vec<u8>) {}
}

/// The host of the sync, as the shells are: the core takes in, then writes the pages that
/// changed.
struct Host {
    core: Arc<PetaCore>,
    told: Sender<PetaSyncState>,
}

impl PetaSyncHost for Host {
    fn take_in(&self) {
        self.core.sync();
    }

    fn told(&self, state: PetaSyncState, _in_front: bool) {
        let _ = self.told.send(state);
    }

    fn log(&self, _failure: String) {}
}

struct Phone {
    core: Arc<PetaCore>,
    sync: PetaCloudSync,
    told: Receiver<PetaSyncState>,
    dir: TempDir,
}

impl Phone {
    fn new() -> Phone {
        let dir = TempDir::new().unwrap();
        let path = |name: &str| dir.path().join(name).to_string_lossy().into_owned();
        let core = PetaCore::new(path("data"), path("markdown"), Arc::new(NoScreen)).unwrap();
        let core = Arc::new(core);
        let (told_to, told) = channel();
        let host = Host {
            core: Arc::clone(&core),
            told: told_to,
        };
        // The sync that a change of a page starts waits ten minutes: the test starts each one
        let sync = PetaCloudSync::new(
            &core,
            600_000,
            path("downloads"),
            path("dropbox-cursor"),
            path("dropbox-record"),
            true,
            Arc::new(host),
        );
        Phone {
            core,
            sync,
            told,
            dir,
        }
    }

    /// One sync, until it rests. Gives how it rested.
    fn round(&self, dropbox: &Arc<Dropbox>) -> PetaSyncState {
        self.sync
            .start(dropbox.clone(), "/PetaJournal".into(), true);
        loop {
            let state = self.told.recv_timeout(Duration::from_secs(20)).unwrap();
            if matches!(state, PetaSyncState::Idle | PetaSyncState::Failed { .. }) {
                return state;
            }
        }
    }

    /// What the items of the notes say, or `None` when the phone has no such page.
    fn notes(&self) -> Option<Vec<String>> {
        let core = &self.core.core;
        let page = core.page_service.find_doc("notes", "").unwrap()?;
        let items = core.items.find_by_page_id(&page.id).unwrap();
        Some(items.into_iter().map(|item| item.body).collect())
    }

    /// The user adds an item to the notes.
    fn add(&self, body: &str) {
        let core = &self.core.core;
        let page = core.page_service.find_doc("notes", "").unwrap().unwrap();
        let items = &core.item_service;
        items
            .create_item(&page.id, &ItemPosition::Last, 1, body)
            .unwrap();
    }

    /// The files of the app that hold the text, but the database.
    fn files_with(&self, text: &str) -> Vec<PathBuf> {
        fn walk(dir: &Path, found: &mut Vec<PathBuf>) {
            for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    walk(&path, found);
                } else {
                    found.push(path);
                }
            }
        }
        let mut files = Vec::new();
        walk(&self.dir.path().join("markdown"), &mut files);
        walk(&self.dir.path().join("downloads"), &mut files);
        let holds = |file: &PathBuf| {
            let content = fs::read(file).unwrap_or_default();
            String::from_utf8_lossy(&content).contains(text)
        };
        files.into_iter().filter(holds).collect()
    }
}

/// The phone and Dropbox hold the notes with one item, as another device has them too.
fn start() -> (Phone, Arc<Dropbox>) {
    let phone = Phone::new();
    let dropbox = Arc::new(Dropbox::default());
    dropbox.put(NOTES, "one\n");
    assert_eq!(phone.round(&dropbox), PetaSyncState::Idle);
    // The phone gave the item its id and its date, and uploaded the file with them
    assert_eq!(phone.round(&dropbox), PetaSyncState::Idle);
    assert_eq!(phone.notes(), Some(vec!["one".to_string()]));
    (phone, dropbox)
}

// スマホで変えていないページのファイルがDropboxで消えると、ページは尋ねられずに消える（ADR 030）。
#[test]
fn a_page_the_phone_did_not_change_goes_without_a_question_when_its_file_went() {
    let (phone, dropbox) = start();
    dropbox.delete(NOTES);

    assert_eq!(phone.round(&dropbox), PetaSyncState::Idle);

    assert_eq!(phone.notes(), None);
    assert_eq!(dropbox.content(NOTES), None);
}

// スマホで項目を足し、まだファイルに書いていないうちに、Dropboxでファイルが消える。ページは残り、ファイルは新しいファイルとして上がる（ADR 031）。
#[test]
fn a_change_not_written_yet_stays_and_is_uploaded_when_the_file_went() {
    let (phone, dropbox) = start();
    phone.add("from the phone");
    dropbox.delete(NOTES);

    assert_eq!(phone.round(&dropbox), PetaSyncState::Idle);

    let notes = phone.notes().unwrap();
    assert_eq!(notes, ["one", "from the phone"]);
    assert!(dropbox.content(NOTES).unwrap().contains("from the phone"));
}

// スマホで項目を足し、ファイルには書いたが、アップロードが失敗した。そのあとDropboxでファイルが消える。ページは残り、ファイルは新しいファイルとして上がる（ADR 031）。
#[test]
fn a_change_written_and_not_uploaded_stays_and_is_uploaded_when_the_file_went() {
    let (phone, dropbox) = start();
    phone.add("from the phone");
    *dropbox.offline.lock().unwrap() = true;
    assert!(matches!(
        phone.round(&dropbox),
        PetaSyncState::Failed { .. }
    ));
    assert_eq!(phone.files_with("from the phone").len(), 1);
    *dropbox.offline.lock().unwrap() = false;
    dropbox.delete(NOTES);

    assert_eq!(phone.round(&dropbox), PetaSyncState::Idle);

    let notes = phone.notes().unwrap();
    assert_eq!(notes, ["one", "from the phone"]);
    assert!(dropbox.content(NOTES).unwrap().contains("from the phone"));
}

// 今の動き：スマホで項目を足し、ファイルに書いて、アップロードも済んだ。そのあとDropboxでファイルが消えると、ページは尋ねられずに消える。足した文は、スマホのどのファイルにも、Dropboxにも残らない。
// 消した端末がスマホの変更を取り込んでから消したのか、見ないまま消したのかは、スマホには分からない。Dropboxが伝えるのはパスだけである。
#[test]
fn today_a_change_written_and_uploaded_goes_with_the_page_and_leaves_no_copy() {
    let (phone, dropbox) = start();
    phone.add("from the phone");
    assert_eq!(phone.round(&dropbox), PetaSyncState::Idle);
    assert!(dropbox.content(NOTES).unwrap().contains("from the phone"));
    dropbox.delete(NOTES);

    assert_eq!(phone.round(&dropbox), PetaSyncState::Idle);

    assert_eq!(phone.notes(), None);
    assert_eq!(phone.files_with("from the phone"), [] as [PathBuf; 0]);
    assert_eq!(dropbox.content(NOTES), None);
}

// 望む終わり：Dropboxが最後に持っていた版が、スマホの上げた版だったとき、消した端末はそれを見ていないかもしれない。足した文は、ページか、スマホのファイルのどれかに残る（ADR 107）。
#[test]
#[ignore = "#1740: the phone deletes a page whose last version in Dropbox was its own, with no question and no copy"]
fn a_change_the_phone_uploaded_last_is_still_on_the_phone_after_the_file_went() {
    let (phone, dropbox) = start();
    phone.add("from the phone");
    assert_eq!(phone.round(&dropbox), PetaSyncState::Idle);
    dropbox.delete(NOTES);

    assert_eq!(phone.round(&dropbox), PetaSyncState::Idle);

    let in_the_page = phone
        .notes()
        .is_some_and(|notes| notes.contains(&"from the phone".to_string()));
    let in_a_file = !phone.files_with("from the phone").is_empty();
    assert!(in_the_page || in_a_file);
}

// スマホが上げた版を、ほかの端末が書き直したあとで消えたときは、消した端末はスマホの変更を見ている。ページは尋ねられずに消えてよい（ADR 030、ADR 111）。
#[test]
fn a_page_another_device_wrote_after_the_change_of_the_phone_goes_when_its_file_went() {
    let (phone, dropbox) = start();
    phone.add("from the phone");
    assert_eq!(phone.round(&dropbox), PetaSyncState::Idle);
    let seen = dropbox.content(NOTES).unwrap();
    dropbox.put(NOTES, &format!("{seen}\nfrom the other device\n"));
    assert_eq!(phone.round(&dropbox), PetaSyncState::Idle);
    assert_eq!(phone.notes().unwrap().len(), 3);
    dropbox.delete(NOTES);

    assert_eq!(phone.round(&dropbox), PetaSyncState::Idle);

    assert_eq!(phone.notes(), None);
}
