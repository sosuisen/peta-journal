//! The entrance of the sync, called here from Rust as Kotlin and Swift call it. Dropbox is a
//! Dropbox of the test, in place of the SDK of the shell.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tempfile::TempDir;

use super::*;

/// A Dropbox of the test, as the SDK of a shell answers.
#[derive(Default)]
struct FakeSdk {
    /// What `list` answers.
    whole: Vec<PetaDropboxEntry>,
    /// The content of each version.
    contents: HashMap<String, String>,
    /// What `list` and `upload` fail with, if anything.
    failure: Option<PetaDropboxError>,
    /// The paths that were uploaded, as Dropbox names them.
    uploads: Mutex<Vec<String>>,
    lists: Mutex<u32>,
    /// What `list_after` answers, if not that nothing changed.
    after: Option<Result<PetaListing, PetaDropboxError>>,
}

impl PetaDropboxSdk for FakeSdk {
    fn list(&self, folder: String) -> Result<PetaListing, PetaDropboxError> {
        assert_eq!(folder, "/PetaJournal");
        *self.lists.lock().unwrap() += 1;
        if let Some(failure) = &self.failure {
            return Err(failure.clone());
        }
        Ok(PetaListing {
            entries: self.whole.clone(),
            cursor: "c1".into(),
            has_more: false,
        })
    }

    fn list_after(&self, _cursor: String) -> Result<PetaListing, PetaDropboxError> {
        self.after.clone().unwrap_or(Ok(PetaListing {
            entries: vec![],
            cursor: "c1".into(),
            has_more: false,
        }))
    }

    fn download(&self, rev: String, to: String) -> Result<(), PetaDropboxError> {
        fs::write(to, &self.contents[&rev]).unwrap();
        Ok(())
    }

    fn upload(
        &self,
        path: String,
        _from: String,
        _over: Option<String>,
        _modified_ms: i64,
    ) -> Result<PetaDropboxFile, PetaDropboxError> {
        if let Some(failure) = &self.failure {
            return Err(failure.clone());
        }
        self.uploads.lock().unwrap().push(path.clone());
        Ok(PetaDropboxFile {
            path: Some(path),
            content_hash: Some("uploaded".into()),
            rev: "r9".into(),
        })
    }
}

fn file(path: &str, rev: &str, content: &str) -> PetaDropboxEntry {
    let temp = tempfile::NamedTempFile::new().unwrap();
    fs::write(temp.path(), content).unwrap();
    let hash = client_cloud_sync::content_hash(temp.path()).unwrap();
    PetaDropboxEntry::File {
        file: PetaDropboxFile {
            path: Some(format!("/PetaJournal/{path}")),
            content_hash: Some(hash),
            rev: rev.into(),
        },
    }
}

/// A shell that asks nothing of what the core requests.
struct NoScreen;

impl crate::PetaShell for NoScreen {
    fn process_effects(&self, _bytes: Vec<u8>) {}
}

/// The app of the test: its folders, its core, and what the sync asked of it.
struct App {
    core: PetaCore,
    dir: TempDir,
    told: Receiver<(PetaSyncState, bool)>,
    logged: Arc<Mutex<Vec<String>>>,
    taken_in: Arc<Mutex<u32>>,
    /// What the core writes when it takes the files in, as a page that changed in the app.
    writes: Arc<Mutex<Option<(String, String)>>>,
}

struct Host {
    told: Sender<(PetaSyncState, bool)>,
    logged: Arc<Mutex<Vec<String>>>,
    taken_in: Arc<Mutex<u32>>,
    markdown: PathBuf,
    writes: Arc<Mutex<Option<(String, String)>>>,
}

impl PetaSyncHost for Host {
    fn take_in(&self) {
        *self.taken_in.lock().unwrap() += 1;
        if let Some((path, text)) = self.writes.lock().unwrap().take() {
            fs::write(self.markdown.join(path), text).unwrap();
        }
    }

    fn told(&self, state: PetaSyncState, in_front: bool) {
        let _ = self.told.send((state, in_front));
    }

    fn log(&self, failure: String) {
        self.logged.lock().unwrap().push(failure);
    }
}

fn app() -> (App, PetaCloudSync) {
    app_waiting(60_000)
}

/// The app, with a sync that starts `after_change_ms` after the last change of a page.
fn app_waiting(after_change_ms: u64) -> (App, PetaCloudSync) {
    let dir = TempDir::new().unwrap();
    let markdown = dir.path().join("markdown");
    fs::create_dir_all(markdown.join("docs")).unwrap();
    let (told_tx, told) = channel();
    let logged = Arc::new(Mutex::new(Vec::new()));
    let taken_in = Arc::new(Mutex::new(0));
    let writes = Arc::new(Mutex::new(None));
    let host = Host {
        told: told_tx,
        logged: Arc::clone(&logged),
        taken_in: Arc::clone(&taken_in),
        markdown: markdown.clone(),
        writes: Arc::clone(&writes),
    };
    let path = |name: &str| dir.path().join(name).to_string_lossy().into_owned();
    let core = PetaCore::new(path("data"), path("markdown"), Arc::new(NoScreen)).unwrap();
    let sync = PetaCloudSync::new(
        &core,
        after_change_ms,
        path("downloads"),
        path("dropbox-cursor"),
        path("dropbox-record"),
        true,
        Arc::new(host),
    );
    (
        App {
            core,
            dir,
            told,
            logged,
            taken_in,
            writes,
        },
        sync,
    )
}

impl App {
    /// What the sync told until it rested.
    fn until_rest(&self) -> Vec<(PetaSyncState, bool)> {
        let mut seen = Vec::new();
        loop {
            let told = self.told.recv_timeout(Duration::from_secs(5)).unwrap();
            seen.push(told);
            if matches!(told.0, PetaSyncState::Idle | PetaSyncState::Failed { .. }) {
                return seen;
            }
        }
    }
}

// 同期は、シェルのSDKを通してDropboxのファイルを取り、コアに取り込ませ、アプリで変わったページを上げる。シェルには、その進み具合が伝わる。
#[test]
fn a_sync_downloads_through_the_sdk_of_the_shell_lets_the_core_take_in_and_uploads() {
    let (app, sync) = app();
    let sdk = FakeSdk {
        whole: vec![
            PetaDropboxEntry::Folder {
                path: Some("/PetaJournal/docs".into()),
            },
            file("docs/notes.md", "r1", "- a"),
        ],
        contents: HashMap::from([("r1".to_string(), "- a".to_string())]),
        ..FakeSdk::default()
    };
    *app.writes.lock().unwrap() = Some(("docs/new.md".into(), "- made on the phone".into()));
    let sdk = Arc::new(sdk);
    sync.start(sdk.clone(), "/PetaJournal/".into(), true);
    let seen = app.until_rest();
    assert_eq!(
        seen,
        vec![
            (PetaSyncState::Downloading { done: 0, total: 0 }, true),
            (PetaSyncState::Downloading { done: 0, total: 1 }, true),
            (PetaSyncState::Downloading { done: 1, total: 1 }, true),
            (PetaSyncState::Uploading { done: 0, total: 1 }, true),
            (PetaSyncState::Uploading { done: 1, total: 1 }, true),
            (PetaSyncState::Idle, false),
        ]
    );
    assert_eq!(
        fs::read_to_string(app.dir.path().join("markdown/docs/notes.md")).unwrap(),
        "- a"
    );
    assert_eq!(*app.taken_in.lock().unwrap(), 1);
    assert_eq!(
        *sdk.uploads.lock().unwrap(),
        vec!["/PetaJournal/docs/new.md".to_string()]
    );
    assert_eq!(sync.state(), PetaSyncState::Idle);
}

// シェルが通信の失敗を返すと、同期は通信の失敗で止まる。SDKの言葉は、画面ではなくログに渡る。
#[test]
fn an_offline_failure_of_the_shell_rests_the_sync_as_offline_and_goes_to_the_log() {
    let (app, sync) = app();
    let sdk = FakeSdk {
        failure: Some(PetaDropboxError::Offline {
            why: "urlSessionError".into(),
        }),
        ..FakeSdk::default()
    };
    sync.start(Arc::new(sdk), "/PetaJournal".into(), false);
    assert_eq!(
        app.until_rest().last(),
        Some(&(PetaSyncState::Failed { offline: true }, false))
    );
    let logged = app.logged.lock().unwrap().clone();
    assert_eq!(logged.len(), 1);
    assert!(logged[0].contains("urlSessionError"));
}

// シェルがほかの失敗を返すと、同期は通信の失敗ではない失敗で止まる。
#[test]
fn another_failure_of_the_shell_rests_the_sync_apart_from_the_network() {
    let (app, sync) = app();
    let sdk = FakeSdk {
        failure: Some(PetaDropboxError::Other {
            why: "too many requests".into(),
        }),
        ..FakeSdk::default()
    };
    sync.start(Arc::new(sdk), "/PetaJournal".into(), false);
    assert_eq!(
        app.until_rest().last(),
        Some(&(PetaSyncState::Failed { offline: false }, false))
    );
}

// シェルが宣言していない例外を投げたときは、ほかの失敗になる。
#[test]
fn an_undeclared_error_of_the_shell_is_another_failure() {
    assert_eq!(
        PetaDropboxError::from(boltffi::UnexpectedFfiCallbackError("NSError".into())),
        PetaDropboxError::Other {
            why: "NSError".into()
        }
    );
}

// シェルが版の衝突を返すと、ダウンロードからやり直す。3回続けば、通信ではない失敗で止まる。
#[test]
fn an_upload_conflict_of_the_shell_starts_the_round_again() {
    let (app, sync) = app();
    *app.writes.lock().unwrap() = Some(("docs/new.md".into(), "- new".into()));
    struct Conflicts(FakeSdk);
    impl PetaDropboxSdk for Conflicts {
        fn list(&self, folder: String) -> Result<PetaListing, PetaDropboxError> {
            self.0.list(folder)
        }
        fn list_after(&self, cursor: String) -> Result<PetaListing, PetaDropboxError> {
            self.0.list_after(cursor)
        }
        fn download(&self, rev: String, to: String) -> Result<(), PetaDropboxError> {
            self.0.download(rev, to)
        }
        fn upload(
            &self,
            _: String,
            _: String,
            _: Option<String>,
            _: i64,
        ) -> Result<PetaDropboxFile, PetaDropboxError> {
            Err(PetaDropboxError::UploadConflict)
        }
    }
    sync.start(
        Arc::new(Conflicts(FakeSdk::default())),
        "/PetaJournal".into(),
        false,
    );
    assert_eq!(
        app.until_rest().last(),
        Some(&(PetaSyncState::Failed { offline: false }, false))
    );
    assert_eq!(*app.taken_in.lock().unwrap(), 3);
}

// サインアウトすると、サインインしていない状態になり、カーソルのファイルが消える。
#[test]
fn a_sign_out_rests_signed_out_and_deletes_the_cursor() {
    let (app, sync) = app();
    sync.start(Arc::new(FakeSdk::default()), "/PetaJournal".into(), false);
    app.until_rest();
    let cursor = app.dir.path().join("dropbox-cursor");
    assert!(cursor.exists());
    sync.sign_out();
    assert_eq!(sync.state(), PetaSyncState::SignedOut);
    assert!(!cursor.exists());
    assert_eq!(
        app.told.recv_timeout(Duration::from_secs(1)).unwrap(),
        (PetaSyncState::SignedOut, false)
    );
}

// シェルは、同期の今の状態と、ユーザーが待っているかを、知らせを待たずに読める。休むと、待っている印は消える。
#[test]
fn the_shell_reads_where_the_sync_stands_now_and_whether_the_user_waits() {
    /// A Dropbox that answers the listing only when the test lets it.
    struct Held {
        go: Mutex<std::sync::mpsc::Receiver<()>>,
        inner: FakeSdk,
    }
    impl PetaDropboxSdk for Held {
        fn list(&self, folder: String) -> Result<PetaListing, PetaDropboxError> {
            self.go.lock().unwrap().recv().unwrap();
            self.inner.list(folder)
        }
        fn list_after(&self, cursor: String) -> Result<PetaListing, PetaDropboxError> {
            self.inner.list_after(cursor)
        }
        fn download(&self, rev: String, to: String) -> Result<(), PetaDropboxError> {
            self.inner.download(rev, to)
        }
        fn upload(
            &self,
            path: String,
            from: String,
            over: Option<String>,
            modified_ms: i64,
        ) -> Result<PetaDropboxFile, PetaDropboxError> {
            self.inner.upload(path, from, over, modified_ms)
        }
    }
    let (app, sync) = app();
    let (go, held) = channel();
    let sdk = Held {
        go: Mutex::new(held),
        inner: FakeSdk::default(),
    };
    assert!(!sync.in_front());
    sync.start(Arc::new(sdk), "/PetaJournal".into(), true);
    assert_eq!(
        sync.state(),
        PetaSyncState::Downloading { done: 0, total: 0 }
    );
    assert!(sync.in_front());
    go.send(()).unwrap();
    app.until_rest();
    assert_eq!(sync.state(), PetaSyncState::Idle);
    assert!(!sync.in_front());
}

/// A Dropbox of the test that holds the notes, and answers `after` for the changes since.
fn with_notes(after: Option<Result<PetaListing, PetaDropboxError>>) -> FakeSdk {
    FakeSdk {
        whole: vec![file("docs/notes.md", "r1", "- a")],
        contents: HashMap::from([("r1".to_string(), "- a".to_string())]),
        after,
        ..FakeSdk::default()
    }
}

// シェルが消えたと伝えたファイルは、アプリのフォルダーからも消える。
#[test]
fn a_file_that_the_shell_tells_has_gone_is_deleted_here() {
    let (app, sync) = app();
    sync.start(Arc::new(with_notes(None)), "/PetaJournal".into(), false);
    app.until_rest();
    let gone = Ok(PetaListing {
        entries: vec![PetaDropboxEntry::Deleted {
            path: Some("/PetaJournal/docs/notes.md".into()),
        }],
        cursor: "c2".into(),
        has_more: false,
    });
    sync.start(
        Arc::new(with_notes(Some(gone))),
        "/PetaJournal".into(),
        false,
    );
    app.until_rest();
    assert!(!app.dir.path().join("markdown/docs/notes.md").exists());
}

// シェルがカーソルを忘れたと伝えると、Dropboxの全部を尋ね直す。
#[test]
fn a_cursor_that_the_shell_tells_was_forgotten_asks_for_everything_again() {
    let (app, sync) = app();
    sync.start(Arc::new(with_notes(None)), "/PetaJournal".into(), false);
    app.until_rest();
    let sdk = Arc::new(with_notes(Some(Err(PetaDropboxError::CursorForgotten))));
    sync.start(sdk.clone(), "/PetaJournal".into(), false);
    assert_eq!(app.until_rest().last(), Some(&(PetaSyncState::Idle, false)));
    assert_eq!(*sdk.lists.lock().unwrap(), 1);
}

/// A Dropbox of the test that holds nothing.
fn empty() -> Arc<FakeSdk> {
    Arc::new(FakeSdk::default())
}

impl App {
    /// True when the sync tells nothing more for a while.
    fn stays_quiet(&self) -> bool {
        self.told.recv_timeout(Duration::from_millis(500)).is_err()
    }
}

// アプリでページが変わると、待ち時間のあとに、ユーザーが待たない同期が始まる。ページを作る操作でも同じである（ADR 055）。
#[test]
fn a_page_made_in_the_app_starts_a_quiet_sync_after_the_wait() {
    let (app, sync) = app_waiting(100);
    sync.start(empty(), "/PetaJournal".into(), true);
    app.until_rest();

    app.core.open_or_make("/pages/plan".into()).unwrap();

    assert_eq!(app.until_rest().last(), Some(&(PetaSyncState::Idle, false)));
    assert_eq!(*app.taken_in.lock().unwrap(), 2);
}

// 同期がページの変更のあとで待つ間に、シェルがまだ保存していない入力を伝えると、同期はその入力から待ち直す。
#[test]
fn typing_told_by_the_shell_moves_the_waiting_sync_later() {
    let (app, sync) = app_waiting(500);
    sync.start(empty(), "/PetaJournal".into(), true);
    app.until_rest();
    app.core.open_or_make("/pages/plan".into()).unwrap();
    std::thread::sleep(Duration::from_millis(300));

    sync.typing();
    std::thread::sleep(Duration::from_millis(300));

    assert_eq!(*app.taken_in.lock().unwrap(), 1);
    assert_eq!(app.until_rest().last(), Some(&(PetaSyncState::Idle, false)));
    assert_eq!(*app.taken_in.lock().unwrap(), 2);
}

// ページを読むだけの操作では、同期は始まらない。
#[test]
fn opening_a_page_starts_no_sync() {
    let (app, sync) = app_waiting(100);
    fs::write(app.dir.path().join("markdown/docs/notes.md"), "- a\n").unwrap();
    app.core.sync();
    sync.start(empty(), "/PetaJournal".into(), true);
    app.until_rest();

    app.core.open("/pages/notes".into()).unwrap();

    assert!(app.stays_quiet());
    assert_eq!(*app.taken_in.lock().unwrap(), 1);
}

// ダウンロードしたファイルの取り込みでは、同期は始まらない。取り込みが書き直したページは、同じ回の同期が上げる。
#[test]
fn taking_in_the_downloads_starts_no_sync() {
    let (app, sync) = app_waiting(100);
    sync.start(empty(), "/PetaJournal".into(), true);
    app.until_rest();

    fs::write(app.dir.path().join("markdown/docs/notes.md"), "- a\n").unwrap();
    app.core.sync();

    assert!(app.stays_quiet());
}

// ダウンロードの取り込みと同時に画面がページを読んでも、同期は始まらない。取り込みが書き直すページは、読み取りの変更ではない。
#[test]
fn reading_a_page_while_the_downloads_are_taken_in_starts_no_sync() {
    let (app, sync) = app_waiting(100);
    sync.start(empty(), "/PetaJournal".into(), true);
    app.until_rest();
    fs::write(app.dir.path().join("markdown/docs/notes.md"), "- a\n").unwrap();
    app.core.sync();
    for n in 0..100 {
        let file = format!("markdown/docs/sample-{n}.md");
        fs::write(app.dir.path().join(file), "- a\n").unwrap();
    }

    std::thread::scope(|threads| {
        threads.spawn(|| app.core.sync());
        threads.spawn(|| {
            for _ in 0..100 {
                app.core.open("/pages/notes".into()).unwrap();
            }
        });
    });

    assert!(app.stays_quiet());
}

// アプリを開くと、Markdownフォルダーに、ページの2つのフォルダーと、画像のフォルダーができる（ADR 030）。
#[test]
fn the_app_makes_the_folders_of_the_pages_and_the_images() {
    let (app, _sync) = app();
    for name in ["docs", "journals", "assets"] {
        assert!(
            app.dir.path().join("markdown").join(name).is_dir(),
            "{name}"
        );
    }
}

/// A suspected loss of an item written on the phone: the upload of its page is refused because
/// the PC changed the page in Dropbox meanwhile, and the next download writes the version of the
/// PC over the file of the phone that was never uploaded.
mod phone_overwrite {
    use super::*;
    use journal_core::domain::model::ItemPosition;
    use std::collections::BTreeMap;

    /// A Dropbox of the test that keeps its files, and refuses an upload over another version,
    /// as Dropbox does. `before_upload` runs once, before the first upload of the phone: the
    /// PC's file lands between the listing and the upload of the phone.
    #[derive(Default)]
    struct Dropbox {
        files: Mutex<BTreeMap<String, (String, String)>>,
        revs: Mutex<u32>,
        before_upload: Mutex<Option<Box<dyn FnOnce(&Dropbox) + Send>>>,
        /// Uploads fail as with no connection while this is true.
        offline: Mutex<bool>,
        /// How many uploads were refused.
        conflicts: Mutex<u32>,
        /// Downloads fail as with no connection while this is true.
        no_download: Mutex<bool>,
    }

    impl Dropbox {
        /// Puts a file, as the PC does through its Dropbox app.
        fn put(&self, path: &str, content: &str) -> String {
            let mut revs = self.revs.lock().unwrap();
            *revs += 1;
            let rev = format!("r{revs}");
            self.files
                .lock()
                .unwrap()
                .insert(path.to_string(), (rev.clone(), content.to_string()));
            rev
        }

        fn content(&self, path: &str) -> Option<String> {
            self.files.lock().unwrap().get(path).map(|(_, c)| c.clone())
        }

        fn listing(&self) -> PetaListing {
            let entries = self
                .files
                .lock()
                .unwrap()
                .iter()
                .map(|(path, (rev, content))| {
                    file(path.trim_start_matches("/PetaJournal/"), rev, content)
                })
                .collect();
            PetaListing {
                entries,
                cursor: "c".into(),
                has_more: false,
            }
        }
    }

    impl PetaDropboxSdk for Dropbox {
        fn list(&self, _folder: String) -> Result<PetaListing, PetaDropboxError> {
            Ok(self.listing())
        }
        // Every file, as changed or not: one whose hash is the same here is not downloaded
        fn list_after(&self, _cursor: String) -> Result<PetaListing, PetaDropboxError> {
            Ok(self.listing())
        }
        fn download(&self, rev: String, to: String) -> Result<(), PetaDropboxError> {
            if *self.no_download.lock().unwrap() {
                return Err(PetaDropboxError::Offline { why: "test".into() });
            }
            let files = self.files.lock().unwrap();
            let (_, content) = files.values().find(|(r, _)| *r == rev).unwrap();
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
            if let Some(pc) = self.before_upload.lock().unwrap().take() {
                pc(self);
            }
            if *self.offline.lock().unwrap() {
                return Err(PetaDropboxError::Offline { why: "test".into() });
            }
            let now = self
                .files
                .lock()
                .unwrap()
                .get(&path)
                .map(|(r, _)| r.clone());
            if now != over {
                *self.conflicts.lock().unwrap() += 1;
                return Err(PetaDropboxError::UploadConflict);
            }
            let content = fs::read_to_string(&from).unwrap();
            let rev = self.put(&path, &content);
            Ok(PetaDropboxFile {
                path: Some(path),
                content_hash: Some(client_cloud_sync::content_hash(Path::new(&from)).unwrap()),
                rev,
            })
        }
    }

    use std::path::Path;

    struct Phone {
        core: Arc<PetaCore>,
        sync: PetaCloudSync,
        told: Receiver<(PetaSyncState, bool)>,
        dir: TempDir,
    }

    struct PhoneHost {
        core: Mutex<Option<Arc<PetaCore>>>,
        told: Sender<(PetaSyncState, bool)>,
    }

    impl PetaSyncHost for PhoneHost {
        // As the shells do: the core takes in, then writes the pages that changed
        fn take_in(&self) {
            let core = self.core.lock().unwrap().clone().unwrap();
            core.sync();
        }
        fn told(&self, state: PetaSyncState, in_front: bool) {
            let _ = self.told.send((state, in_front));
        }
        fn log(&self, _failure: String) {}
    }

    fn phone() -> Phone {
        let dir = TempDir::new().unwrap();
        let path = |name: &str| dir.path().join(name).to_string_lossy().into_owned();
        let core =
            Arc::new(PetaCore::new(path("data"), path("markdown"), Arc::new(NoScreen)).unwrap());
        let (told_tx, told) = channel();
        let host = Arc::new(PhoneHost {
            core: Mutex::new(Some(Arc::clone(&core))),
            told: told_tx,
        });
        let sync = PetaCloudSync::new(
            &core,
            600_000,
            path("downloads"),
            path("dropbox-cursor"),
            path("dropbox-record"),
            true,
            host,
        );
        Phone {
            core,
            sync,
            told,
            dir,
        }
    }

    impl Phone {
        fn round(&self, dropbox: &Arc<Dropbox>) -> PetaSyncState {
            self.sync
                .start(dropbox.clone(), "/PetaJournal".into(), true);
            loop {
                let (state, _) = self.told.recv_timeout(Duration::from_secs(20)).unwrap();
                if matches!(state, PetaSyncState::Idle | PetaSyncState::Failed { .. }) {
                    return state;
                }
            }
        }

        fn bodies(&self) -> Vec<String> {
            let page = self
                .core
                .core
                .page_service
                .find_doc("a", "")
                .unwrap()
                .unwrap();
            self.core
                .core
                .items
                .find_by_page_id(&page.id)
                .unwrap()
                .into_iter()
                .map(|item| item.body)
                .collect()
        }

        fn add(&self, body: &str) {
            let page = self
                .core
                .core
                .page_service
                .find_doc("a", "")
                .unwrap()
                .unwrap();
            self.core
                .core
                .item_service
                .create_item(&page.id, &ItemPosition::Last, 1, body)
                .unwrap();
        }

        fn edit(&self, from: &str, to: &str) {
            let page = self
                .core
                .core
                .page_service
                .find_doc("a", "")
                .unwrap()
                .unwrap();
            let item = self
                .core
                .core
                .items
                .find_by_page_id(&page.id)
                .unwrap()
                .into_iter()
                .find(|item| item.body == from)
                .unwrap();
            self.core
                .core
                .item_service
                .update_item(&item.id, Some(to), None, None)
                .unwrap();
        }

        /// Every file under the folders of the app that holds the text, but the page itself.
        fn kept_elsewhere(&self, text: &str) -> Vec<PathBuf> {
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
            walk(self.dir.path(), &mut files);
            files
                .into_iter()
                .filter(|f| !f.ends_with("markdown/docs/a.md"))
                .filter(|f| f.extension().is_none_or(|e| e != "db" && e != "db-wal"))
                .filter(|f| {
                    fs::read(f)
                        .map(|b| String::from_utf8_lossy(&b).contains(text))
                        .unwrap_or(false)
                })
                .collect()
        }
    }

    const A: &str = "/PetaJournal/docs/a.md";

    /// The names of the conflicted copies and the conflict backups, in Dropbox and in the
    /// Markdown folder of the phone.
    fn copies_and_backups(phone: &Phone, dropbox: &Dropbox) -> Vec<String> {
        let cloud = dropbox.files.lock().unwrap();
        let here = fs::read_dir(phone.dir.path().join("markdown/docs")).unwrap();
        cloud
            .keys()
            .cloned()
            .chain(
                here.flatten()
                    .map(|entry| entry.file_name().to_string_lossy().into_owned()),
            )
            .filter(|name| name.contains("conflict"))
            .collect()
    }

    fn page_id(phone: &Phone) -> Option<String> {
        let page = phone.core.core.page_service.find_doc("a", "").unwrap();
        page.map(|page| page.id.to_string())
    }

    /// The phone has page `a` with the items "one" and "two", and Dropbox has the file that the
    /// phone uploaded, as the PC has it too.
    fn start() -> (Phone, Arc<Dropbox>) {
        let phone = phone();
        let dropbox = Arc::new(Dropbox::default());
        dropbox.put(A, "one\n\ntwo\n");
        assert_eq!(phone.round(&dropbox), PetaSyncState::Idle);
        // The phone gave the items their ids and dates, and uploaded them
        assert!(
            dropbox.content(A).unwrap().contains("<!-- @"),
            "{:?}",
            dropbox.content(A)
        );
        assert_eq!(phone.bodies(), ["one", "two"]);
        thread::sleep(Duration::from_millis(1100));
        (phone, dropbox)
    }

    fn now() -> String {
        chrono::Utc::now()
            .format("%Y-%m-%dT%H:%M:%S%.3fZ")
            .to_string()
    }

    /// How the PC changes the file: through PetaJournal, which dates the page and the item it
    /// changed with the time of the change, or by hand in a text editor, which dates nothing.
    #[derive(Clone, Copy, Debug)]
    enum Pc {
        App,
        Hand,
    }

    /// The PC changes the item `from` to `to` in the file it has: the last upload of the phone.
    fn pc_edits(dropbox: &Dropbox, pc: Pc, from: &str, to: &str) {
        let content = dropbox.content(A).unwrap();
        let mut lines: Vec<String> = content.lines().map(str::to_string).collect();
        let at = lines.iter().position(|l| l == from).expect(&content);
        lines[at] = to.to_string();
        if let Pc::App = pc {
            let stamp = now();
            let comment = &mut lines[at - 1];
            let start = comment.find("modified=\"").unwrap() + "modified=\"".len();
            let end = start + comment[start..].find('"').unwrap();
            comment.replace_range(start..end, &stamp);
            stamp_page(&mut lines, &stamp);
        }
        dropbox.put(A, &(lines.join("\n") + "\n"));
    }

    /// The PC adds an item at the end, with no id: the phone gives it one when it takes it in.
    fn pc_adds(dropbox: &Dropbox, pc: Pc, body: &str) {
        let content = dropbox.content(A).unwrap();
        let mut lines: Vec<String> = content.lines().map(str::to_string).collect();
        if let Pc::App = pc {
            stamp_page(&mut lines, &now());
        }
        lines.push(String::new());
        lines.push(body.to_string());
        dropbox.put(A, &(lines.join("\n") + "\n"));
    }

    fn stamp_page(lines: &mut [String], stamp: &str) {
        let line = lines
            .iter_mut()
            .find(|l| l.starts_with("modified: "))
            .unwrap();
        *line = format!("modified: {stamp}");
    }

    fn report(phone: &Phone, dropbox: &Dropbox, text: &str) -> String {
        format!(
            "\nrefused uploads: {}\nphone DB: {:?}\ncloud a.md:\n{}\nphone a.md:\n{}\nkept elsewhere: {:?}",
            dropbox.conflicts.lock().unwrap(),
            phone.bodies(),
            dropbox.content(A).unwrap_or_default(),
            fs::read_to_string(phone.dir.path().join("markdown/docs/a.md")).unwrap_or_default(),
            phone.kept_elsewhere(text),
        )
    }

    use std::thread;

    /// The phone adds X; the PC adds another item to the same page, and its file reaches
    /// Dropbox between the listing and the upload of the phone.
    fn added_on_the_phone_while_the_pc_added(pc: Pc) {
        let (phone, dropbox) = start();
        phone.add("X from the phone");
        thread::sleep(Duration::from_millis(50));
        *dropbox.before_upload.lock().unwrap() =
            Some(Box::new(move |d: &Dropbox| pc_adds(d, pc, "from the pc")));

        let state = phone.round(&dropbox);

        let seen = report(&phone, &dropbox, "X from the phone");
        eprintln!("{pc:?}{seen}");
        assert_eq!(*dropbox.conflicts.lock().unwrap(), 1, "{seen}");
        assert_eq!(state, PetaSyncState::Idle, "{seen}");
        assert!(
            phone.bodies().iter().any(|b| b == "X from the phone"),
            "{seen}"
        );
        assert!(
            dropbox.content(A).unwrap().contains("X from the phone"),
            "{seen}"
        );
        assert!(
            dropbox.content(A).unwrap().contains("from the pc"),
            "{seen}"
        );
        // The copy was taken in and went: it is not here, and never reached Dropbox
        assert_eq!(
            copies_and_backups(&phone, &dropbox),
            Vec::<String>::new(),
            "{seen}"
        );
    }

    // (a) スマホで足した項目は、PCのPetaJournalが同じページに別の項目を足して、アップロードが断られても、消えない。
    #[test]
    fn an_item_added_on_the_phone_survives_a_refused_upload_when_the_pc_app_added_another() {
        added_on_the_phone_while_the_pc_added(Pc::App);
    }

    // (a') PCがテキストエディターで足したときも、同じく消えない。
    #[test]
    fn an_item_added_on_the_phone_survives_a_refused_upload_when_the_pc_added_another_by_hand() {
        added_on_the_phone_while_the_pc_added(Pc::Hand);
    }

    // (b) スマホで変えた項目を、PCも変えたとき、スマホの変更は少なくともどこかに残る。
    #[test]
    fn an_item_edited_on_both_keeps_the_phones_text_somewhere() {
        let (phone, dropbox) = start();
        phone.edit("one", "one edited on the phone");
        thread::sleep(Duration::from_millis(50));
        *dropbox.before_upload.lock().unwrap() = Some(Box::new(|d: &Dropbox| {
            pc_edits(d, Pc::App, "one", "one edited on the pc")
        }));

        let state = phone.round(&dropbox);

        let seen = report(&phone, &dropbox, "one edited on the phone");
        eprintln!("{seen}");
        assert_eq!(*dropbox.conflicts.lock().unwrap(), 1, "{seen}");
        assert_eq!(state, PetaSyncState::Idle, "{seen}");
        let in_db = phone
            .bodies()
            .iter()
            .any(|b| b == "one edited on the phone");
        let in_cloud = dropbox
            .content(A)
            .unwrap()
            .contains("one edited on the phone");
        let device = phone.core.core.device_name().unwrap();
        let backup = phone
            .kept_elsewhere("one edited on the phone")
            .into_iter()
            .any(|file| {
                let name = file.file_name().unwrap().to_string_lossy().into_owned();
                file.parent().unwrap().ends_with("markdown/docs")
                    && name.starts_with(&format!("a.conflict-{device}-remote-"))
            });
        assert!(in_db || in_cloud || backup, "{seen}");
    }

    // (c) 書き出したあと、アップロードの前にアプリが止まり（通信なしで表す）、その間にPCが同じページに項目を足しても、スマホで足した項目は消えない。
    #[test]
    fn an_item_added_on_the_phone_survives_an_upload_that_never_happened() {
        let (phone, dropbox) = start();
        phone.add("X from the phone");
        thread::sleep(Duration::from_millis(50));
        *dropbox.offline.lock().unwrap() = true;
        assert_eq!(
            phone.round(&dropbox),
            PetaSyncState::Failed { offline: true }
        );
        assert!(
            fs::read_to_string(phone.dir.path().join("markdown/docs/a.md"))
                .unwrap()
                .contains("X from the phone")
        );
        thread::sleep(Duration::from_millis(1100));
        pc_adds(&dropbox, Pc::App, "from the pc");
        *dropbox.offline.lock().unwrap() = false;

        let state = phone.round(&dropbox);

        let seen = report(&phone, &dropbox, "X from the phone");
        eprintln!("{seen}");
        assert_eq!(state, PetaSyncState::Idle, "{seen}");
        assert!(
            phone.bodies().iter().any(|b| b == "X from the phone"),
            "{seen}"
        );
        assert!(
            dropbox.content(A).unwrap().contains("X from the phone"),
            "{seen}"
        );
    }

    // (d) スマホで既存の項目を変え、PCが同じページの別の項目を変えて、アップロードが断られても、スマホの変更は残る。
    #[test]
    fn an_item_edited_on_the_phone_survives_a_refused_upload_when_the_pc_edited_another() {
        let (phone, dropbox) = start();
        phone.edit("one", "one edited on the phone");
        thread::sleep(Duration::from_millis(50));
        *dropbox.before_upload.lock().unwrap() = Some(Box::new(|d: &Dropbox| {
            pc_edits(d, Pc::App, "two", "two edited on the pc")
        }));

        let state = phone.round(&dropbox);

        let seen = report(&phone, &dropbox, "one edited on the phone");
        eprintln!("{seen}");
        assert_eq!(*dropbox.conflicts.lock().unwrap(), 1, "{seen}");
        assert_eq!(state, PetaSyncState::Idle, "{seen}");
        assert!(
            phone
                .bodies()
                .iter()
                .any(|b| b == "one edited on the phone"),
            "{seen}"
        );
        assert!(
            dropbox
                .content(A)
                .unwrap()
                .contains("one edited on the phone"),
            "{seen}"
        );
        assert!(
            dropbox.content(A).unwrap().contains("two edited on the pc"),
            "{seen}"
        );
    }

    // ダウンロードが途中で失敗し、そのあとアプリを開き直しても、ページは消えず、ページと項目のIDは変わらない。つながると、スマホで足した項目も、PCで足した項目も残る。
    #[test]
    fn a_page_keeps_its_ids_when_the_download_over_an_unsent_version_fails() {
        let (phone, dropbox) = start();
        let page = page_id(&phone);
        phone.add("X from the phone");
        thread::sleep(Duration::from_millis(50));
        *dropbox.offline.lock().unwrap() = true;
        assert_eq!(
            phone.round(&dropbox),
            PetaSyncState::Failed { offline: true }
        );
        thread::sleep(Duration::from_millis(1100));
        pc_adds(&dropbox, Pc::App, "from the pc");
        *dropbox.no_download.lock().unwrap() = true;
        assert_eq!(
            phone.round(&dropbox),
            PetaSyncState::Failed { offline: true }
        );
        // As the app does when it starts
        phone.core.sync();
        assert_eq!(page_id(&phone), page);
        *dropbox.no_download.lock().unwrap() = false;
        *dropbox.offline.lock().unwrap() = false;

        let state = phone.round(&dropbox);

        let seen = report(&phone, &dropbox, "X from the phone");
        assert_eq!(state, PetaSyncState::Idle, "{seen}");
        assert_eq!(page_id(&phone), page, "{seen}");
        assert!(
            phone.bodies().iter().any(|b| b == "X from the phone"),
            "{seen}"
        );
        let cloud = dropbox.content(A).unwrap();
        assert!(cloud.contains("X from the phone"), "{seen}");
        assert!(cloud.contains("from the pc"), "{seen}");
    }

    // 今の形：PCが項目を消し、スマホが同じページに別の項目を足してまだ上げていないと、消した項目は戻る。コピーは自分の項目をすべて持ち込む（MergeMode::Copy）。足した項目を失うよりはよい、として受け入れた（#1740）。
    #[test]
    fn today_an_item_deleted_on_the_pc_comes_back_when_the_phone_added_another() {
        let (phone, dropbox) = start();
        phone.add("X from the phone");
        thread::sleep(Duration::from_millis(50));
        *dropbox.before_upload.lock().unwrap() = Some(Box::new(|d: &Dropbox| {
            let content = d.content(A).unwrap();
            let mut lines: Vec<String> = content.lines().map(str::to_string).collect();
            let at = lines.iter().position(|l| l == "two").unwrap();
            // The item and the comment with its id above it
            lines.drain(at - 1..=at);
            stamp_page(&mut lines, &now());
            d.put(A, &(lines.join("\n") + "\n"));
        }));

        let state = phone.round(&dropbox);

        let seen = report(&phone, &dropbox, "X from the phone");
        assert_eq!(state, PetaSyncState::Idle, "{seen}");
        assert_eq!(phone.bodies(), ["one", "two", "X from the phone"], "{seen}");
        assert!(dropbox.content(A).unwrap().contains("\ntwo\n"), "{seen}");
    }

    // ダウンロードは済んだが、コピーを作ってから新しい版を置くまでの間にアプリが止められても、開き直したときにページは消えず、IDは変わらない。次の同期で、スマホで足した項目もPCで足した項目も残り、コピーは残らない。
    #[test]
    fn a_page_keeps_its_ids_when_the_app_stops_between_the_copy_and_the_new_version() {
        let (phone, dropbox) = start();
        let page = page_id(&phone);
        phone.add("X from the phone");
        thread::sleep(Duration::from_millis(50));
        *dropbox.offline.lock().unwrap() = true;
        assert_eq!(
            phone.round(&dropbox),
            PetaSyncState::Failed { offline: true }
        );
        thread::sleep(Duration::from_millis(1100));
        pc_adds(&dropbox, Pc::App, "from the pc");
        *dropbox.offline.lock().unwrap() = false;
        // The first half of the download over the page, and then the app stops
        let folder = client_cloud_sync::MarkdownFolder::new(
            phone.dir.path().join("markdown"),
            phone.dir.path().join("downloads"),
        );
        folder.keep_copy("docs/a.md").unwrap();
        // As the app does when it starts
        phone.core.sync();
        assert_eq!(page_id(&phone), page);
        assert!(phone.bodies().iter().any(|b| b == "X from the phone"));

        let state = phone.round(&dropbox);

        let seen = report(&phone, &dropbox, "X from the phone");
        assert_eq!(state, PetaSyncState::Idle, "{seen}");
        assert_eq!(page_id(&phone), page, "{seen}");
        assert_eq!(
            phone.bodies(),
            ["one", "two", "X from the phone", "from the pc"],
            "{seen}"
        );
        let cloud = dropbox.content(A).unwrap();
        assert!(cloud.contains("X from the phone"), "{seen}");
        assert!(cloud.contains("from the pc"), "{seen}");
        assert_eq!(
            copies_and_backups(&phone, &dropbox),
            Vec::<String>::new(),
            "{seen}"
        );
    }

    // コピーを作ったところでアプリが止まり、その間にPCがページを消すと、コピーはページと同じ内容のまま、取り込まれずに手元で待つ。待っているコピーは、Dropboxに上がらない。上がると、PCでも取り込まれずに待ち続ける。
    #[test]
    fn a_copy_that_waits_is_not_uploaded_when_the_pc_deleted_the_page() {
        let (phone, dropbox) = start();
        phone.add("X from the phone");
        thread::sleep(Duration::from_millis(50));
        *dropbox.offline.lock().unwrap() = true;
        assert_eq!(
            phone.round(&dropbox),
            PetaSyncState::Failed { offline: true }
        );
        thread::sleep(Duration::from_millis(1100));
        pc_adds(&dropbox, Pc::App, "from the pc");
        // The first half of the download over the page, and then the app stops
        let folder = client_cloud_sync::MarkdownFolder::new(
            phone.dir.path().join("markdown"),
            phone.dir.path().join("downloads"),
        );
        folder.keep_copy("docs/a.md").unwrap();
        // As the app does when it starts
        phone.core.sync();
        dropbox.files.lock().unwrap().remove(A);
        *dropbox.offline.lock().unwrap() = false;

        phone.round(&dropbox);
        phone.round(&dropbox);

        let seen = report(&phone, &dropbox, "X from the phone");
        let cloud: Vec<String> = dropbox.files.lock().unwrap().keys().cloned().collect();
        assert!(
            !cloud.iter().any(|name| name.contains("conflicted copy")),
            "{cloud:?} {seen}"
        );
        assert_eq!(
            copies_and_backups(&phone, &dropbox),
            ["a (phone's conflicted copy).md"],
            "{seen}"
        );
    }
}

// ダウンロードとアップロードが競合コピーと見る名前は、コアが競合コピーとして取り込む名前と同じである。client-cloud-sync はコアに依存しないので、コアの判定を写して持っている。
#[test]
fn the_sync_knows_a_conflicted_copy_by_the_name_as_the_core_does() {
    use journal_core::infrastructure::export::path_mapper::conflicted_copy_of;
    for path in [
        "docs/notes.md",
        "docs/notes (phone's conflicted copy).md",
        "docs/notes (phone's conflicted copy 2).md",
        "docs/notes (Someone's Conflicted Copy 2026-12-01).md",
        "docs/notes (Someone の競合コピー 2026-12-01).md",
        "journals/2026-12-01 (phone's conflicted copy).md",
        "docs/sub/notes (phone's conflicted copy).md",
        "docs/notes (draft).md",
        "docs/notes (phone's conflicted copy) more.md",
        "docs/notes.conflict-3fa9c2-remote-20260102-030405.md",
        "docs/notes.conflict-remote-20260102-030405.md",
        "docs/notes(phone's conflicted copy).md",
    ] {
        assert_eq!(
            client_cloud_sync::MarkdownFolder::is_copy(path),
            conflicted_copy_of(path).is_some(),
            "{path}"
        );
    }
}
