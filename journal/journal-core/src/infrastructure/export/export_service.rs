//! Writes pages to the markdown folder. A file that changed on disk and was not taken in yet,
//! as one another device sent, is not written over: the page waits in the queue until the
//! import has taken the file in. After a while the file is kept as a conflict backup instead.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use hmtid::Hmtid;
use parking_lot::Mutex;

use crate::application::config_service::ConfigService;
use crate::application::flat_markdown_serializer;
use crate::domain::model::{Item, Page};
use crate::error::AppError;
use crate::infrastructure::files::{delete_quietly, write_atomic};
use crate::infrastructure::persistence::{ItemRepository, PageRepository, PropertyRepository};

use super::export_queue_repository::{ExportQueueRepository, BATCH};
use super::file_sync_state::{FileSyncState, FileSyncStateRepository};
use super::path_mapper::ConflictSide;
use super::{page_link_converter, path_mapper};

pub struct MarkdownExportService {
    config: Arc<ConfigService>,
    export_queue: ExportQueueRepository,
    file_sync_state: FileSyncStateRepository,
    pages: PageRepository,
    items: ItemRepository,
    properties: PropertyRepository,
    /// True while a scheduler run is writing files; a run that overlaps is skipped.
    processing: AtomicBool,
    warned_dir_unavailable: AtomicBool,
    /// How long a page waits for the import of its file before the file is written over.
    overwrite_wait: Duration,
    /// The pages that wait for the import of their file, and since when.
    waiting: Mutex<BTreeMap<Hmtid, Instant>>,
    /// The files of the pages and their sync state, changed together (`files`).
    files: FileGate,
    /// What runs once at a step of the next change of a file (`at_next`).
    #[cfg(feature = "test-hooks")]
    hooks: Mutex<Vec<(Step, Hook)>>,
}

/// What a test runs at a step (`MarkdownExportService::at_next`).
#[cfg(feature = "test-hooks")]
type Hook = Box<dyn FnOnce() + Send>;

/// A step in the middle of a change of a file and its record, where a test runs something.
#[doc(hidden)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// The export of a page that moved deleted the file at the old path, and not its record
    /// yet. The delete of a page removed its files, and not their records yet.
    OldFileGone,
    /// The export recorded that it writes the file, and has not written it yet.
    BeforeWrite,
    /// The export wrote the file, and has not recorded its size and time yet.
    AfterWrite,
}

/// One writer at a time for the files of the pages and their records in `file_sync_state`:
/// the export, the import of a file and the scan for missing files. Reentrant, as an import
/// writes the file of its page again on the same thread.
#[derive(Default)]
pub struct FileGate {
    lock: parking_lot::ReentrantMutex<()>,
    /// How many threads wait for the gate now; a test waits for a thread to be held here.
    #[cfg(feature = "test-hooks")]
    waiting: std::sync::atomic::AtomicUsize,
}

impl FileGate {
    /// Waits for the gate and holds it until the guard goes.
    pub fn hold(&self) -> parking_lot::ReentrantMutexGuard<'_, ()> {
        #[cfg(feature = "test-hooks")]
        self.waiting
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let held = self.lock.lock();
        #[cfg(feature = "test-hooks")]
        self.waiting
            .fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
        held
    }

    /// How many threads wait for the gate now.
    #[cfg(feature = "test-hooks")]
    pub fn waiting(&self) -> usize {
        self.waiting.load(std::sync::atomic::Ordering::SeqCst)
    }
}

impl MarkdownExportService {
    pub fn new(
        config: Arc<ConfigService>,
        export_queue: ExportQueueRepository,
        file_sync_state: FileSyncStateRepository,
        pages: PageRepository,
        items: ItemRepository,
        properties: PropertyRepository,
        overwrite_wait: Duration,
    ) -> MarkdownExportService {
        MarkdownExportService {
            config,
            export_queue,
            file_sync_state,
            pages,
            items,
            properties,
            processing: AtomicBool::new(false),
            warned_dir_unavailable: AtomicBool::new(false),
            overwrite_wait,
            waiting: Mutex::new(BTreeMap::new()),
            files: FileGate::default(),
            #[cfg(feature = "test-hooks")]
            hooks: Mutex::new(Vec::new()),
        }
    }

    /// The gate of the files of the pages and their records.
    pub fn files(&self) -> &FileGate {
        &self.files
    }

    /// Runs `then` once, at `step` of the next change of a file. A test takes the folder in
    /// at that moment, as a scan may (#1436), or stops there, as a crash would.
    /// Only for tests; ADR 106 plans seams for such orders (#1657), which replace this one.
    #[cfg(feature = "test-hooks")]
    pub fn at_next(&self, step: Step, then: impl FnOnce() + Send + 'static) {
        self.hooks.lock().push((step, Box::new(then)));
    }

    /// Runs what a test asked for at this step, if anything.
    #[cfg(feature = "test-hooks")]
    fn reach(&self, step: Step) {
        let due: Vec<_> = {
            let mut hooks = self.hooks.lock();
            let (due, later) = std::mem::take(&mut *hooks)
                .into_iter()
                .partition(|(s, _)| *s == step);
            *hooks = later;
            due
        };
        for (_, then) in due {
            then();
        }
    }

    #[cfg(not(feature = "test-hooks"))]
    fn reach(&self, _step: Step) {}

    /// Forgets what a test asked for at a step that this change does not reach.
    #[cfg(feature = "test-hooks")]
    fn skip(&self, step: Step) {
        self.hooks.lock().retain(|(s, _)| *s != step);
    }

    #[cfg(not(feature = "test-hooks"))]
    fn skip(&self, _step: Step) {}

    pub fn queue_export(&self, page_id: &Hmtid) {
        if let Err(e) = self.export_queue.enqueue(page_id) {
            tracing::warn!("Failed to queue export of page {page_id}: {e}");
        }
    }

    /// Queues every page when the markdown directory holds no .md file yet.
    pub fn export_all_if_empty(&self, dir: &str) {
        if dir.trim().is_empty() {
            return;
        }
        let path = Path::new(dir);
        if !path.is_dir() {
            return;
        }
        match has_markdown_files(path) {
            Ok(true) => return,
            Ok(false) => {}
            Err(e) => {
                tracing::warn!("Failed to scan directory {dir}: {e}");
                return;
            }
        }
        let Ok(all_pages) = self.pages.find_all() else {
            return;
        };
        for page in &all_pages {
            self.queue_export(&page.id);
        }
        tracing::info!(
            "Directory empty, queued {} pages for export",
            all_pages.len()
        );
    }

    /// The markdown root if it is configured and currently reachable. None when Dropbox (or the
    /// drive) is not mounted; callers must not create it.
    pub fn markdown_root(&self) -> Option<PathBuf> {
        let markdown_dir = self.config.markdown_dir();
        if markdown_dir.trim().is_empty() {
            return None;
        }
        let root = PathBuf::from(&markdown_dir);
        if !root.is_dir() {
            if !self.warned_dir_unavailable.swap(true, Ordering::SeqCst) {
                tracing::warn!("Markdown directory is not available: {}", root.display());
            }
            return None;
        }
        if self.warned_dir_unavailable.swap(false, Ordering::SeqCst) {
            tracing::info!("Markdown directory is available again: {}", root.display());
        }
        Some(root)
    }

    /// The folder that holds the markdown file of a page. None when the markdown root is not
    /// configured or not reachable.
    pub fn export_folder_of(&self, page: &Page) -> Option<PathBuf> {
        let root = self.markdown_root()?;
        Some(path_mapper::export_folder(&root, page))
    }

    /// Writes every queued page. Skipped when a run is already in progress.
    pub fn process_export_queue(&self) {
        if self.processing.swap(true, Ordering::SeqCst) {
            tracing::debug!("Export queue processing already in progress, skipping this run");
            return;
        }
        let page_ids = match self.export_queue.dequeue_all() {
            Ok(ids) => ids,
            Err(e) => {
                tracing::warn!("Failed to dequeue exports: {e}");
                self.processing.store(false, Ordering::SeqCst);
                return;
            }
        };
        for page_id in page_ids {
            if let Err(e) = self.export_page(&page_id) {
                tracing::warn!("Failed to export page {page_id}: {e}");
                // Re-queue for retry
                self.queue_export(&page_id);
            }
        }
        self.processing.store(false, Ordering::SeqCst);
    }

    /// True when the page has a change that its file does not hold yet: it waits in the queue.
    pub fn waits(&self, page_id: &Hmtid) -> bool {
        self.export_queue.holds(page_id).unwrap_or(false)
    }

    /// Writes every page that waits now, however many they are. A page that cannot be written
    /// goes back to the queue, and it stays there for the next call.
    pub fn process_whole_queue(&self) {
        let waiting = self.export_queue.waiting().unwrap_or(0);
        for _ in 0..waiting.div_ceil(BATCH) {
            self.process_export_queue();
        }
    }

    /// Writes the markdown file of one page right now, without going through the queue.
    /// Unchanged files are left alone. A page that no longer exists only loses its sync state.
    pub fn export_page(&self, page_id: &Hmtid) -> Result<(), AppError> {
        let root = self
            .markdown_root()
            .ok_or_else(|| AppError::internal("Markdown directory not available"))?;
        // The file and its record change together: a scan sees them before or after
        let _files = self.files.hold();
        let Some(page) = self.pages.find_by_id(page_id)? else {
            self.file_sync_state.delete_by_page_id(page_id)?;
            return Ok(());
        };
        let items = self.items.find_by_page_id(page_id)?;
        let markdown = self.serialize_to_outline_markdown(&page, &items)?;
        let rel_path = path_mapper::to_rel_path_of(&page);
        let hash = path_mapper::sha256(&markdown);

        let file_path = root.join(&rel_path);
        let before = self.file_sync_state.find_by_path(&rel_path)?;
        // The page was renamed or moved: the files at its old locations go
        let stale: Vec<_> = self
            .file_sync_state
            .find_by_page_id(page_id)?
            .into_iter()
            .filter(|s| s.rel_path != rel_path)
            .collect();
        if let Some(state) = &before {
            if stale.is_empty()
                && !state.is_missing()
                && !state.is_being_written()
                && hash == state.content_hash
                && file_path.exists()
            {
                tracing::debug!("Page {} unchanged on disk, skipping export", page.name);
                return Ok(());
            }
        }

        // Marked first: a device that stops before the export ends finds the mark at its next
        // scan, and the scan meanwhile waits for the export (#1436). The mark comes before the
        // check of the file on disk, as it may wait for the database
        self.file_sync_state.mark_writing(&rel_path, page_id)?;
        for old in stale {
            let old_path = root.join(&old.rel_path);
            // A change in the old file that was not taken in is kept, as a file written over is
            // (ADR 105, decision 4), and not waited for: the import would read the old file as
            // the page moved back there, and undo the rename (#1707)
            if self.has_changes_not_taken_in(&old_path, &old.rel_path, &markdown)? {
                // Named after the old file, as a file taken in is (ADR 105, decision 4): a
                // backup of the file at the new path may come in the same second
                let old_name = path_mapper::from_rel_path(&old.rel_path)
                    .map_or_else(|| page.name.clone(), |location| location.name);
                let backup = backup_before_overwrite(&old_path, &old_name)?;
                tracing::warn!(
                    "{} was not taken in; kept it as {} and deleted it, as its page was renamed",
                    old_path.display(),
                    backup.display()
                );
            }
            delete_quietly(&old_path);
            self.reach(Step::OldFileGone);
            self.file_sync_state.delete_by_path(&old.rel_path)?;
        }

        if self.has_changes_not_taken_in(&file_path, &rel_path, &markdown)? {
            let since = *self
                .waiting
                .lock()
                .entry(page_id.clone())
                .or_insert_with(Instant::now);
            if since.elapsed() < self.overwrite_wait {
                tracing::debug!("{rel_path} changed on disk, waiting for the import");
                self.put_back(&rel_path, before.as_ref())?;
                self.queue_export(page_id);
                return Ok(());
            }
            let backup = backup_before_overwrite(&file_path, &page.name)?;
            tracing::warn!(
                "{} was not taken in; kept it as {} and wrote the page over it",
                file_path.display(),
                backup.display()
            );
        }
        self.waiting.lock().remove(page_id);

        if let Some(parent) = file_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let content_date = items
            .iter()
            .map(|i| i.modified_date)
            .fold(page.modified_date, i64::max);
        self.reach(Step::BeforeWrite);
        if let Err(e) = write_atomic(&file_path, &markdown) {
            self.skip(Step::AfterWrite);
            self.put_back(&rel_path, before.as_ref())?;
            // File locked by another process, write to alternate name
            let alt = file_path.with_file_name(format!("{}.conflict.md", page.name));
            tracing::warn!(
                "Cannot write {} ({e}), writing to alternate: {}",
                file_path.display(),
                alt.display()
            );
            std::fs::write(&alt, &markdown)?;
            return Ok(());
        }

        self.reach(Step::AfterWrite);
        let meta = std::fs::metadata(&file_path)?;
        self.file_sync_state.upsert_synced(
            &rel_path,
            page_id,
            &hash,
            meta.len() as i64,
            mtime_millis(&meta),
            content_date,
        )?;
        tracing::debug!("Exported page {} to {}", page.name, file_path.display());
        Ok(())
    }

    /// Puts the record of the file back as it was before a write that failed.
    fn put_back(&self, rel_path: &str, before: Option<&FileSyncState>) -> Result<(), AppError> {
        match before {
            Some(state) => self.file_sync_state.restore(state),
            None => self.file_sync_state.delete_by_path(rel_path),
        }
    }

    /// Whether the file has content that was neither written here nor taken in: it differs
    /// from what the sync state recorded, and from what is to be written.
    fn has_changes_not_taken_in(
        &self,
        file: &Path,
        rel_path: &str,
        markdown: &str,
    ) -> Result<bool, AppError> {
        let Ok(meta) = std::fs::metadata(file) else {
            return Ok(false);
        };
        let state = self.file_sync_state.find_by_path(rel_path)?;
        if let Some(s) = &state {
            if !s.is_missing()
                && s.file_size == meta.len() as i64
                && s.file_mtime == mtime_millis(&meta)
            {
                return Ok(false);
            }
        }
        // Content that is not text cannot be taken in either; it is kept as a backup too
        let content = std::fs::read_to_string(file).unwrap_or_default();
        if content == markdown {
            return Ok(false);
        }
        let hash = path_mapper::sha256(&content);
        Ok(match &state {
            Some(s) => s.is_missing() || s.content_hash != hash,
            None => true,
        })
    }

    /// Removes the markdown file of a page that was deleted from the DB. Safe when the file is gone.
    pub fn delete_page_file(&self, page: &Page) {
        let _files = self.files.hold();
        if let Some(root) = self.markdown_root() {
            delete_quietly(&root.join(path_mapper::to_rel_path_of(page)));
            if let Ok(states) = self.file_sync_state.find_by_page_id(&page.id) {
                for state in states {
                    delete_quietly(&root.join(&state.rel_path));
                }
            }
        }
        self.reach(Step::OldFileGone);
        if let Err(e) = self.file_sync_state.delete_by_page_id(&page.id) {
            tracing::warn!("Failed to delete file sync state of page {}: {e}", page.id);
        }
    }

    pub fn serialize_to_outline_markdown(
        &self,
        page: &Page,
        items: &[Item],
    ) -> Result<String, AppError> {
        let mut sb = String::new();
        let page_id = page.id.to_string();
        let page_scalars = self
            .properties
            .find_scalar_by_targets("page", std::slice::from_ref(&page_id))?;
        let page_lists = self
            .properties
            .find_list_by_targets("page", std::slice::from_ref(&page_id))?;
        append_frontmatter(
            &mut sb,
            page,
            page_scalars.get(&page_id),
            page_lists.get(&page_id),
        );
        let item_ids: Vec<String> = items.iter().map(|i| i.id.to_string()).collect();
        let scalar_props = self.properties.find_scalar_by_targets("item", &item_ids)?;
        let list_props = self.properties.find_list_by_targets("item", &item_ids)?;
        // Links are written relative to this file so the exported Markdown works on its own
        let rel_path = path_mapper::to_rel_path_of(page);
        sb.push_str(&flat_markdown_serializer::serialize_with(
            items,
            &scalar_props,
            &list_props,
            &|body| page_link_converter::to_markdown_links(body, &rel_path),
            &|item| Some(format_instant(item.modified_date)),
        ));
        Ok(sb)
    }
}

/// The front matter: the page's id and dates, then its properties. A list property is
/// written as a YAML list, which is what `outline_parser` reads back.
pub fn append_frontmatter(
    sb: &mut String,
    page: &Page,
    scalars: Option<&BTreeMap<String, String>>,
    lists: Option<&BTreeMap<String, Vec<String>>>,
) {
    sb.push_str("---\n");
    sb.push_str(&format!("id: {}\n", page.id));
    sb.push_str(&format!("created: {}\n", format_instant(page.created_date)));
    sb.push_str(&format!(
        "modified: {}\n",
        format_instant(page.modified_date)
    ));
    for (key, value) in scalars.into_iter().flatten() {
        sb.push_str(&format!("{key}: {}\n", yaml_scalar(value)));
    }
    for (key, values) in lists.into_iter().flatten() {
        sb.push_str(&format!("{key}:\n"));
        for value in values {
            sb.push_str(&format!("  - {}\n", yaml_scalar(value)));
        }
    }
    sb.push_str("---\n\n");
}

/// Quotes a value that YAML would otherwise misread: an empty value, a `#` comment, a `: `
/// mapping, quotes, or spaces at either end. A date-time like `2026-01-02T03:04:05Z` stays
/// plain. `outline_parser` strips the quotes again.
fn yaml_scalar(value: &str) -> String {
    let plain = !value.is_empty()
        && !value.contains(['"', '\\'])
        && !value.contains(": ")
        && !value.contains(" #")
        && !value.starts_with('#')
        && !value.ends_with(':')
        && value.trim() == value
        && !value.starts_with(['-', '[', '{', '&', '*', '!', '|', '>', '%', '@', '`', '\'']);
    if plain {
        value.to_string()
    } else {
        format!("\"{}\"", value.replace('"', "\\\""))
    }
}

/// Formats epoch millis like Java's `Instant.toString()`: ISO-8601 UTC with the fraction only
/// when it is not zero.
pub fn format_instant(millis: i64) -> String {
    use chrono::{DateTime, Utc};
    let dt = DateTime::<Utc>::from_timestamp_millis(millis).unwrap_or_default();
    if millis.rem_euclid(1000) == 0 {
        dt.format("%Y-%m-%dT%H:%M:%SZ").to_string()
    } else {
        dt.format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string()
    }
}

/// Modification time of a file as epoch millis.
/// Keeps the file that is to be written over as a conflict backup next to it. The file is
/// not written over when this fails.
/// Copies `file`, not taken in, beside it under the name of a backup made from `name`, and
/// returns where. What is done with the file then is the caller's to tell.
fn backup_before_overwrite(file: &Path, name: &str) -> std::io::Result<PathBuf> {
    let ts = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    let backup = file.with_file_name(path_mapper::conflict_file_name(
        name,
        ConflictSide::Remote,
        &ts,
    ));
    std::fs::copy(file, &backup)?;
    Ok(backup)
}

pub fn mtime_millis(meta: &std::fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn has_markdown_files(dir: &Path) -> std::io::Result<bool> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            if has_markdown_files(&path)? {
                return Ok(true);
            }
        } else if path.is_file() && path.to_string_lossy().ends_with(".md") {
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    // 時刻はJavaと同じ形式に整形される。
    #[test]
    fn formats_instants_like_java() {
        assert_eq!(format_instant(0), "1970-01-01T00:00:00Z");
        assert_eq!(
            format_instant(1_700_000_000_123),
            "2023-11-14T22:13:20.123Z"
        );
    }
}
