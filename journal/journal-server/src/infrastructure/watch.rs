//! Watches the markdown folder and feeds changed files to the import service. Events are debounced
//! per file so a burst (Dropbox catching up, an editor saving in several steps) turns into one
//! import once the file has been quiet for a while.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use journal_core::infrastructure::export::reconcile_service::MissingFilesPrompt;
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use parking_lot::Mutex;

use super::now_millis;
use crate::config::WatchTimes;
use journal_core::domain::search::SearchIndex;

use super::pending_delete_prompt::PendingDeletePrompt;
use journal_core::infrastructure::export::definitions_file::SETTINGS_DIR;
use journal_core::infrastructure::export::export_service::MarkdownExportService;
use journal_core::infrastructure::export::file_sync_state::FileSyncStateRepository;
use journal_core::infrastructure::export::import_service::{self, MarkdownImportService, Outcome};
use journal_core::infrastructure::export::path_mapper;
use journal_core::infrastructure::export::reconcile_service::MarkdownReconcileService;
use journal_core::journal::FolderWatch;

const MAX_RETRIES: i32 = 3;

/// What the watcher needs of the import: taking in one file. The import service does it.
/// A test gives the watcher an import that fails, as a locked file makes the real one fail.
pub trait FileImport: Send + Sync {
    fn sync_file(&self, root: &Path, rel_path: &str) -> Outcome;
}

impl FileImport for MarkdownImportService {
    fn sync_file(&self, root: &Path, rel_path: &str) -> Outcome {
        MarkdownImportService::sync_file(self, root, rel_path)
    }
}

struct WatchState {
    watcher: Option<RecommendedWatcher>,
    root: Option<PathBuf>,
}

pub struct MarkdownFolderWatcher {
    import_enabled: bool,
    debounce_ms: i64,
    times: WatchTimes,
    export: Arc<MarkdownExportService>,
    import: Arc<dyn FileImport>,
    reconcile: Arc<MarkdownReconcileService>,
    file_sync_state: FileSyncStateRepository,
    prompt: Arc<PendingDeletePrompt>,
    search: Arc<dyn SearchIndex>,
    /// rel_path -> time of the last event (millis)
    pending: Mutex<HashMap<String, i64>>,
    /// rel_path -> failed attempts so far; we give up after MAX_RETRIES and leave it to the scan
    retries: Mutex<HashMap<String, i32>>,
    state: Mutex<WatchState>,
}

impl MarkdownFolderWatcher {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        import_enabled: bool,
        debounce_ms: u64,
        times: WatchTimes,
        export: Arc<MarkdownExportService>,
        import: Arc<dyn FileImport>,
        reconcile: Arc<MarkdownReconcileService>,
        file_sync_state: FileSyncStateRepository,
        prompt: Arc<PendingDeletePrompt>,
        search: Arc<dyn SearchIndex>,
    ) -> MarkdownFolderWatcher {
        MarkdownFolderWatcher {
            import_enabled,
            debounce_ms: debounce_ms as i64,
            times,
            export,
            import,
            reconcile,
            file_sync_state,
            prompt,
            search,
            pending: Mutex::new(HashMap::new()),
            retries: Mutex::new(HashMap::new()),
            state: Mutex::new(WatchState {
                watcher: None,
                root: None,
            }),
        }
    }

    /// Starts the periodic tasks, at the times of [`WatchTimes`]: flushing debounced events, and
    /// (re)attaching the watcher until the folder is configured and mounted.
    ///
    /// The tasks hold the watcher weakly and end once it is let go: a task that held it kept
    /// it, the folders it watched and the database open after the state of the server was let
    /// go, and Windows could not remove the folder (#1445).
    pub fn start(self: &Arc<Self>) {
        if !self.import_enabled {
            tracing::info!("Folder -> DB import is disabled (import.enabled=false)");
            return;
        }
        let times = self.times;
        let me = Arc::downgrade(self);
        tokio::spawn(async move {
            let mut flush = tokio::time::interval(times.flush_every);
            loop {
                flush.tick().await;
                let Some(w) = me.upgrade() else { return };
                let _ = tokio::task::spawn_blocking(move || w.flush_pending()).await;
            }
        });
        let me = Arc::downgrade(self);
        tokio::spawn(async move {
            tokio::time::sleep(times.first_look_after).await;
            let mut ensure = tokio::time::interval(times.look_every);
            loop {
                ensure.tick().await;
                let Some(w) = me.upgrade() else { return };
                let _ = tokio::task::spawn_blocking(move || w.ensure_watching()).await;
            }
        });
    }

    /// Whether the watcher watches the folder: its `docs/` or `journals/`, and its `settings/`.
    pub fn is_watching(&self) -> bool {
        self.state.lock().watcher.is_some()
    }

    /// Called when the markdown directory setting changes.
    pub fn restart(self: &Arc<Self>) {
        self.stop_watching();
        self.ensure_watching();
    }

    fn ensure_watching(self: &Arc<Self>) {
        let Some(new_root) = self.export.markdown_root() else {
            if self.state.lock().watcher.is_some() {
                self.stop_watching();
            }
            return;
        };
        {
            let st = self.state.lock();
            if st.watcher.is_some() && st.root.as_deref() == Some(new_root.as_path()) {
                return;
            }
        }
        self.stop_watching();

        // The folder is watched at its real path, with the links on the way followed. FSEvents
        // of macOS names the files of its events so, and the settings may name the folder
        // through a link, as `~/Dropbox` links to `~/Library/CloudStorage/Dropbox`. The path
        // of an event would not be under the folder as the settings name it, and the change
        // would be dropped as a file outside the folder
        let watched = new_root.canonicalize().unwrap_or_else(|_| new_root.clone());
        // Held weakly: the watcher keeps the callback, so a callback that held the watcher
        // would keep both for good
        let me = Arc::downgrade(self);
        let root_for_events = watched.clone();
        let watcher = notify::recommended_watcher(move |res: Result<Event, notify::Error>| {
            let Some(me) = me.upgrade() else { return };
            match res {
                Ok(event) => me.handle(&root_for_events, event),
                Err(e) => {
                    tracing::debug!("Watch error, requesting full scan: {e}");
                    me.reconcile.request_scan();
                }
            }
        });
        let mut watcher = match watcher {
            Ok(w) => w,
            Err(e) => {
                tracing::warn!("Cannot watch {}: {e}", new_root.display());
                return;
            }
        };
        let mut any = false;
        for top in ["docs", "journals"] {
            let dir = watched.join(top);
            if dir.is_dir() {
                match watcher.watch(&dir, RecursiveMode::Recursive) {
                    Ok(_) => any = true,
                    Err(e) => tracing::warn!("Cannot watch {}: {e}", dir.display()),
                }
            }
        }
        if !any {
            // Not kept as watching, so that the next try watches the folders once they come:
            // a new folder has neither until its first page is written out
            tracing::debug!(
                "Cannot watch {} yet: no docs/ or journals/ folder",
                new_root.display()
            );
            return;
        }
        // The definitions of another device come in settings/, which a device that has
        // defined nothing yet does not have; it is made so that it can be watched
        let settings = watched.join(SETTINGS_DIR);
        if let Err(e) = std::fs::create_dir_all(&settings)
            .map_err(notify::Error::io)
            .and_then(|_| watcher.watch(&settings, RecursiveMode::NonRecursive))
        {
            tracing::warn!("Cannot watch {}: {e}", settings.display());
        }
        {
            let mut st = self.state.lock();
            st.watcher = Some(watcher);
            st.root = Some(new_root.clone());
        }
        tracing::info!("Watching markdown folder: {}", new_root.display());
        self.reconcile.request_scan();
    }

    fn stop_watching(&self) {
        let mut st = self.state.lock();
        st.watcher = None;
        st.root = None;
    }

    fn handle(&self, root: &Path, event: Event) {
        match event.kind {
            EventKind::Other | EventKind::Any => {
                self.reconcile.request_scan();
                return;
            }
            _ => {}
        }
        for path in event.paths {
            if path.is_dir() {
                // A new or removed directory: pick up the files that came with it
                self.reconcile.request_scan();
                continue;
            }
            let rel = path_mapper::relativize(root, &path);
            if matches!(event.kind, EventKind::Remove(_)) && !rel.ends_with(path_mapper::MD_EXT) {
                // Could be a directory we were watching
                self.reconcile.request_scan();
                continue;
            }
            if !import_service::takes_in(&rel) {
                continue;
            }
            self.pending.lock().insert(rel, now_millis());
        }
    }

    /// Imports files that have been quiet for the debounce period.
    fn flush_pending(&self) {
        let root = match self.state.lock().root.clone() {
            Some(r) => r,
            None => return,
        };
        let cutoff = now_millis() - self.debounce_ms;
        let due: Vec<String> = {
            let mut pending = self.pending.lock();
            if pending.is_empty() {
                return;
            }
            let due: Vec<String> = pending
                .iter()
                .filter(|(_, t)| **t <= cutoff)
                .map(|(rel, _)| rel.clone())
                .collect();
            for rel in &due {
                pending.remove(rel);
            }
            due
        };
        let mut new_missing = 0;
        let mut index_changed = false;
        for rel in due {
            let outcome = self.import.sync_file(&root, &rel);
            match outcome {
                Outcome::Imported | Outcome::Conflict => {
                    index_changed = true;
                    self.retries.lock().remove(&rel);
                }
                Outcome::Missing => {
                    // A file that waited for this one may have come in as the page moved
                    index_changed = true;
                    if let Ok(Some(state)) = self.file_sync_state.find_by_path(&rel) {
                        if !state.is_missing() {
                            if let Err(e) = self.file_sync_state.mark_missing(&rel) {
                                tracing::warn!("Cannot mark {rel} missing: {e}");
                            } else {
                                new_missing += 1;
                            }
                        }
                    }
                    self.retries.lock().remove(&rel);
                }
                Outcome::Error => {
                    let n = {
                        let mut retries = self.retries.lock();
                        let n = retries.entry(rel.clone()).or_insert(0);
                        *n += 1;
                        *n
                    };
                    if n <= MAX_RETRIES {
                        self.pending.lock().entry(rel).or_insert_with(now_millis);
                    // try again after the next quiet period
                    } else {
                        self.retries.lock().remove(&rel);
                        tracing::warn!("Giving up on {rel} for now; the periodic scan will retry");
                    }
                }
                _ => {
                    self.retries.lock().remove(&rel);
                }
            }
        }
        if index_changed {
            self.search.flush();
        }
        if new_missing > 0 {
            tracing::info!("{new_missing} markdown file(s) deleted; asking the user what to do");
            self.prompt.notify_new_missing();
        }
    }
}

/// Lets the journal restart the watcher when the markdown directory setting changes.
///
/// The watcher is made of services of the journal core, and the core is built with this. So
/// the watcher is put in after both are built.
#[derive(Default)]
pub struct WatcherRestart(std::sync::OnceLock<Arc<MarkdownFolderWatcher>>);

impl WatcherRestart {
    pub fn set(&self, watcher: Arc<MarkdownFolderWatcher>) {
        // Set once, by the build of the state
        let _ = self.0.set(watcher);
    }
}

impl FolderWatch for WatcherRestart {
    fn restart(&self) {
        if let Some(watcher) = self.0.get() {
            watcher.restart();
        }
    }
}
