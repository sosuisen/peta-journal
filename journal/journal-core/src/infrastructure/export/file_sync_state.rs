//! What we last knew about each markdown file in the export directory, so that the folder -> DB
//! sync can tell our own writes from external edits.

use std::sync::Arc;

use anyhow::Context;
use hmtid::Hmtid;
use rusqlite::types::{FromSql, FromSqlError, FromSqlResult, ToSqlOutput, ValueRef};
use rusqlite::{named_params, Connection, OptionalExtension, Row, ToSql};

use crate::domain::sync_status::SyncStatus;
use crate::error::AppError;
use crate::infrastructure::persistence::db::Db;
use crate::infrastructure::persistence::page_repository::parse;
use crate::infrastructure::persistence::ItemRepository;

/// The file time of a record whose file this device began to write and did not finish: it
/// stopped in the middle (#1436). The rest of the record is still that of the file before.
pub const NOT_WRITTEN_YET: i64 = -1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileSyncState {
    /// Path relative to the markdown directory, using '/' as separator.
    pub rel_path: String,
    pub page_id: Hmtid,
    /// SHA-256 of the file content as last read or written by us.
    pub content_hash: String,
    pub file_size: i64,
    /// File mtime (epoch millis) at that time.
    pub file_mtime: i64,
    /// Until when the page and the file were in step: the later of the file mtime and the
    /// latest date the content holds. The clock of the file system can be behind the clock
    /// that dates the items, so the mtime alone may be before a date written in the file.
    /// A date of the content after the time of the sync counts as that time.
    pub last_synced: i64,
    pub synced_at: i64,
    pub status: SyncStatus,
    /// When the file was first seen missing (epoch millis).
    pub missing_since: Option<i64>,
}

impl FileSyncState {
    pub fn is_missing(&self) -> bool {
        self.status == SyncStatus::Missing
    }

    /// This device began to write the file and did not finish (`NOT_WRITTEN_YET`).
    pub fn is_being_written(&self) -> bool {
        self.file_mtime == NOT_WRITTEN_YET
    }
}

/// The status is stored as its name; the CHECK of the table takes the same names.
impl ToSql for SyncStatus {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        Ok(ToSqlOutput::from(self.as_str()))
    }
}

impl FromSql for SyncStatus {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<SyncStatus> {
        let text = value.as_str()?;
        SyncStatus::ALL
            .into_iter()
            .find(|status| status.as_str() == text)
            .ok_or_else(|| FromSqlError::Other(format!("No sync status: {text}").into()))
    }
}

const COLUMNS: &str = "rel_path, page_id, content_hash, file_size, file_mtime, last_synced, \
    synced_at, status, missing_since";

fn map(row: &Row<'_>) -> rusqlite::Result<FileSyncState> {
    let page_id: String = row.get(1)?;
    Ok(FileSyncState {
        rel_path: row.get(0)?,
        page_id: parse(&page_id)?,
        content_hash: row.get(2)?,
        file_size: row.get(3)?,
        file_mtime: row.get(4)?,
        last_synced: row.get(5)?,
        synced_at: row.get(6)?,
        status: row.get(7)?,
        missing_since: row.get(8)?,
    })
}

/// Until when a file and its page were in step; see `FileSyncState::last_synced`.
///
/// Why not the date of the content as it is: the clock of another device may be ahead, and
/// nothing was seen here after now. An item made here before the date of that device would
/// count as seen, and would go with the next file that does not hold it.
fn last_synced(file_mtime: i64, content_date: i64, now: i64) -> i64 {
    file_mtime.max(content_date.min(now))
}

#[derive(Debug, Clone)]
pub struct FileSyncStateRepository {
    db: Arc<Db>,
}

impl FileSyncStateRepository {
    pub fn new(db: Arc<Db>) -> FileSyncStateRepository {
        FileSyncStateRepository { db }
    }

    /// The database, for the clock that dates its rows.
    pub fn db(&self) -> &Db {
        &self.db
    }

    /// Records that the file at rel_path now matches the given content (read or written by us).
    /// `content_date` is the latest date the content holds, of the page or of an item.
    pub fn upsert_synced(
        &self,
        rel_path: &str,
        page_id: &Hmtid,
        content_hash: &str,
        file_size: i64,
        file_mtime: i64,
        content_date: i64,
    ) -> Result<(), AppError> {
        let conn = self.db.conn()?;
        self.upsert_in(
            &conn,
            rel_path,
            page_id,
            content_hash,
            file_size,
            file_mtime,
            content_date,
        )
    }

    /// Records that the file at rel_path was written from the page, and that it holds the
    /// items as they were at the dates given, in one transaction. With the record alone, the
    /// next scan would not take the file in, and the items would stay as never held by the
    /// file (#1721).
    #[allow(clippy::too_many_arguments)]
    pub fn upsert_written(
        &self,
        rel_path: &str,
        page_id: &Hmtid,
        content_hash: &str,
        file_size: i64,
        file_mtime: i64,
        content_date: i64,
        in_file: &[(Hmtid, i64)],
    ) -> Result<(), AppError> {
        let mut conn = self.db.conn()?;
        let tx = conn.immediate()?;
        self.upsert_in(
            &tx,
            rel_path,
            page_id,
            content_hash,
            file_size,
            file_mtime,
            content_date,
        )?;
        for (id, date) in in_file {
            ItemRepository::mark_in_file_in(&tx, id, *date)?;
        }
        tx.commit()?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn upsert_in(
        &self,
        conn: &Connection,
        rel_path: &str,
        page_id: &Hmtid,
        content_hash: &str,
        file_size: i64,
        file_mtime: i64,
        content_date: i64,
    ) -> Result<(), AppError> {
        let now = self.db.now_millis();
        let last_synced = last_synced(file_mtime, content_date, now);
        conn.execute(
            &format!(
                "INSERT INTO file_sync_state ({COLUMNS}) VALUES (:rel_path, :page_id, :content_hash, \
                 :file_size, :file_mtime, :last_synced, :now, 'synced', NULL) \
                 ON CONFLICT(rel_path) DO UPDATE SET page_id=:page_id, content_hash=:content_hash, \
                 file_size=:file_size, file_mtime=:file_mtime, last_synced=:last_synced, \
                 synced_at=:now, status='synced', missing_since=NULL"
            ),
            named_params! {
                ":rel_path": rel_path,
                ":page_id": page_id.as_str(),
                ":content_hash": content_hash,
                ":file_size": file_size,
                ":file_mtime": file_mtime,
                ":last_synced": last_synced,
                ":now": now,
            },
        )
        .with_context(|| format!("Failed to upsert file sync state: {rel_path}"))?;
        Ok(())
    }

    /// Records that this device begins to write the file. Only the file time changes: the
    /// hash, the size and `last_synced` stay those of the file before, so the next scan of a
    /// device that stopped before the write ended tells the file before (nothing was written)
    /// from any other file, which it takes in item by item. A file not recorded before gets
    /// a record of no content, dated never.
    pub fn mark_writing(&self, rel_path: &str, page_id: &Hmtid) -> Result<(), AppError> {
        let now = self.db.now_millis();
        let conn = self.db.conn()?;
        conn.execute(
            &format!(
                "INSERT INTO file_sync_state ({COLUMNS}) VALUES (:rel_path, :page_id, '', 0, \
                 :file_mtime, 0, :now, 'synced', NULL) \
                 ON CONFLICT(rel_path) DO UPDATE SET file_mtime=excluded.file_mtime, \
                 page_id=excluded.page_id"
            ),
            named_params! {
                ":rel_path": rel_path,
                ":page_id": page_id.as_str(),
                ":file_mtime": NOT_WRITTEN_YET,
                ":now": now,
            },
        )
        .with_context(|| format!("Failed to mark {rel_path} as being written"))?;
        Ok(())
    }

    /// Puts back a record as it was, every column.
    pub fn restore(&self, state: &FileSyncState) -> Result<(), AppError> {
        let conn = self.db.conn()?;
        conn.execute(
            &format!(
                "INSERT OR REPLACE INTO file_sync_state ({COLUMNS}) VALUES (:rel_path, :page_id, \
                 :content_hash, :file_size, :file_mtime, :last_synced, :synced_at, :status, \
                 :missing_since)"
            ),
            named_params! {
                ":rel_path": state.rel_path,
                ":page_id": state.page_id.as_str(),
                ":content_hash": state.content_hash,
                ":file_size": state.file_size,
                ":file_mtime": state.file_mtime,
                ":last_synced": state.last_synced,
                ":synced_at": state.synced_at,
                ":status": state.status,
                ":missing_since": state.missing_since,
            },
        )
        .with_context(|| format!("Failed to put back the record of {}", state.rel_path))?;
        Ok(())
    }

    /// Marks the file as missing. Keeps the original missing_since if already missing.
    pub fn mark_missing(&self, rel_path: &str) -> Result<(), AppError> {
        let now = self.db.now_millis();
        let conn = self.db.conn()?;
        conn.execute(
            "UPDATE file_sync_state SET status='missing', synced_at=:now, \
             missing_since=COALESCE(missing_since, :now) WHERE rel_path = :rel_path",
            named_params! { ":now": now, ":rel_path": rel_path },
        )?;
        Ok(())
    }

    pub fn find_by_path(&self, rel_path: &str) -> Result<Option<FileSyncState>, AppError> {
        let conn = self.db.conn()?;
        Ok(conn
            .query_row(
                &format!("SELECT {COLUMNS} FROM file_sync_state WHERE rel_path = :rel_path"),
                named_params! { ":rel_path": rel_path },
                map,
            )
            .optional()?)
    }

    fn query(
        &self,
        sql: &str,
        params: &[(&str, &dyn ToSql)],
    ) -> Result<Vec<FileSyncState>, AppError> {
        let conn = self.db.conn()?;
        let mut stmt = conn.prepare(sql)?;
        let rows = stmt.query_map(params, map)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn find_by_page_id(&self, page_id: &Hmtid) -> Result<Vec<FileSyncState>, AppError> {
        self.query(
            &format!("SELECT {COLUMNS} FROM file_sync_state WHERE page_id = :page_id"),
            named_params! { ":page_id": page_id.as_str() },
        )
    }

    pub fn find_all(&self) -> Result<Vec<FileSyncState>, AppError> {
        self.query(&format!("SELECT {COLUMNS} FROM file_sync_state"), &[])
    }

    pub fn find_missing(&self) -> Result<Vec<FileSyncState>, AppError> {
        self.query(
            &format!("SELECT {COLUMNS} FROM file_sync_state WHERE status = 'missing' ORDER BY missing_since"),
            &[],
        )
    }

    pub fn delete_by_path(&self, rel_path: &str) -> Result<(), AppError> {
        let conn = self.db.conn()?;
        conn.execute(
            "DELETE FROM file_sync_state WHERE rel_path = :rel_path",
            named_params! { ":rel_path": rel_path },
        )?;
        Ok(())
    }

    /// Gives the records of the files of a page the new id of the page, on the given
    /// connection, as part of the transaction that changes the id of the page.
    pub fn rekey_page_in(
        conn: &Connection,
        old_id: &Hmtid,
        new_id: &Hmtid,
    ) -> Result<(), AppError> {
        conn.execute(
            "UPDATE file_sync_state SET page_id = :new_id WHERE page_id = :old_id",
            named_params! { ":new_id": new_id.as_str(), ":old_id": old_id.as_str() },
        )?;
        Ok(())
    }

    pub fn delete_by_page_id(&self, page_id: &Hmtid) -> Result<(), AppError> {
        let conn = self.db.conn()?;
        conn.execute(
            "DELETE FROM file_sync_state WHERE page_id = :page_id",
            named_params! { ":page_id": page_id.as_str() },
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::SteppedClock;
    use crate::domain::id_generator::IdGenerator;
    use crate::infrastructure::persistence::database_initializer::initialize;

    // なくなったファイルは、なくなったと記録される。もう一度記録しても、最初に気づいた時刻は変わらない。
    #[test]
    fn a_missing_file_keeps_the_time_it_was_first_found_missing() {
        let dir = tempfile::TempDir::new().unwrap();
        let clock = Arc::new(SteppedClock::default());
        let db = Arc::new(Db::open(&dir.path().join("journal.db"), clock.clone()).unwrap());
        let ids = IdGenerator::default();
        initialize(&db, &ids).unwrap();
        let page = ids.generate_page_id();
        db.conn()
            .unwrap()
            .execute(
                "INSERT INTO pages (id, dir_path, name, created_date, modified_date) \
                 VALUES (:page_id, '', 'notes', 0, 0)",
                named_params! { ":page_id": page.as_str() },
            )
            .unwrap();
        let states = FileSyncStateRepository::new(db);
        states
            .upsert_synced("docs/notes.md", &page, "hash", 1, 0, 0)
            .unwrap();
        assert!(!states
            .find_by_path("docs/notes.md")
            .unwrap()
            .unwrap()
            .is_missing());

        states.mark_missing("docs/notes.md").unwrap();
        let first = states.find_by_path("docs/notes.md").unwrap().unwrap();
        assert!(first.is_missing());
        clock.advance(5);
        states.mark_missing("docs/notes.md").unwrap();
        let second = states.find_by_path("docs/notes.md").unwrap().unwrap();
        assert_eq!(second.missing_since, first.missing_since);
        assert!(first.missing_since.is_some());
    }

    /// A database with one page, and the repository of its files.
    fn states_of_a_page() -> (tempfile::TempDir, Arc<Db>, FileSyncStateRepository, Hmtid) {
        let dir = tempfile::TempDir::new().unwrap();
        let db = Arc::new(
            Db::open(
                &dir.path().join("journal.db"),
                Arc::new(SteppedClock::default()),
            )
            .unwrap(),
        );
        let ids = IdGenerator::default();
        initialize(&db, &ids).unwrap();
        let page = ids.generate_page_id();
        db.conn()
            .unwrap()
            .execute(
                "INSERT INTO pages (id, dir_path, name, created_date, modified_date) \
                 VALUES (:page_id, '', 'notes', 0, 0)",
                named_params! { ":page_id": page.as_str() },
            )
            .unwrap();
        (dir, db.clone(), FileSyncStateRepository::new(db), page)
    }

    // 同期の状態のどの値も、テーブルに入り、そのまま読み戻せる。
    #[test]
    fn the_table_takes_every_status() {
        let (_dir, _db, states, page) = states_of_a_page();

        for status in SyncStatus::ALL {
            let state = FileSyncState {
                rel_path: format!("docs/{}.md", status.as_str()),
                page_id: page.clone(),
                content_hash: "hash".into(),
                file_size: 1,
                file_mtime: 2,
                last_synced: 3,
                synced_at: 4,
                status,
                missing_since: Some(5),
            };
            states.restore(&state).unwrap();

            assert_eq!(states.find_by_path(&state.rel_path).unwrap(), Some(state));
        }
    }

    // 同期の状態にない文字は、テーブルが拒む。
    #[test]
    fn the_table_refuses_a_status_that_is_no_sync_status() {
        let (_dir, db, _states, page) = states_of_a_page();

        let result = db.conn().unwrap().execute(
            &format!(
                "INSERT INTO file_sync_state ({COLUMNS}) \
                 VALUES ('docs/notes.md', :page_id, 'hash', 1, 2, 3, 4, :status, NULL)"
            ),
            named_params! { ":page_id": page.as_str(), ":status": "elsewhere" },
        );

        assert!(result.is_err());
    }

    // 同期の状態にない文字は、同期の状態として読めない。
    #[test]
    fn a_text_that_is_no_sync_status_is_not_read_as_one() {
        let read = SyncStatus::column_result(ValueRef::Text(b"elsewhere"));

        assert!(read.is_err());
    }

    // ページのidが変わると、そのページのファイルの記録は、新しいidのものになる。
    #[test]
    fn the_records_of_the_files_of_a_page_take_its_new_id() {
        let (_dir, db, states, page) = states_of_a_page();
        states
            .upsert_synced("docs/notes.md", &page, "hash", 1, 2, 3)
            .unwrap();
        let new_id = IdGenerator::default().generate_page_id();

        FileSyncStateRepository::rekey_page_in(&db.conn().unwrap(), &page, &new_id).unwrap();

        let state = states.find_by_path("docs/notes.md").unwrap().unwrap();
        assert_eq!(state.page_id, new_id);
    }

    // 中の日付がファイルの更新時刻より遅ければ、前回の同期は中の日付になる。
    #[test]
    fn the_last_sync_is_the_date_of_the_content_when_the_mtime_is_behind_it() {
        assert_eq!(last_synced(10, 20, 30), 20);
    }

    // ファイルの更新時刻が中の日付より遅ければ、前回の同期は更新時刻になる。
    #[test]
    fn the_last_sync_is_the_mtime_when_it_is_after_the_date_of_the_content() {
        assert_eq!(last_synced(20, 10, 30), 20);
    }

    // 今より先の中の日付は、今として数える。
    #[test]
    fn a_date_of_the_content_after_now_counts_as_now() {
        assert_eq!(last_synced(10, 99, 30), 30);
    }

    /// A database with a page and one item of it, dated 5, that no file holds yet.
    fn db_with_an_item() -> (tempfile::TempDir, Arc<Db>, Hmtid, Hmtid) {
        let dir = tempfile::TempDir::new().unwrap();
        let clock = Arc::new(SteppedClock::default());
        let db = Arc::new(Db::open(&dir.path().join("journal.db"), clock).unwrap());
        let ids = IdGenerator::default();
        initialize(&db, &ids).unwrap();
        let page = ids.generate_page_id();
        let item = ids.generate_item_id();
        let conn = db.conn().unwrap();
        conn.execute(
            "INSERT INTO pages (id, dir_path, name, created_date, modified_date) \
             VALUES (:page_id, '', 'notes', 0, 0)",
            named_params! { ":page_id": page.as_str() },
        )
        .unwrap();
        conn.execute(
            "INSERT INTO items (id, page_id, created_date, modified_date, idx, body) \
             VALUES (:item_id, :page_id, 5, 5, 'a0', 'x')",
            named_params! { ":item_id": item.as_str(), ":page_id": page.as_str() },
        )
        .unwrap();
        drop(conn);
        (dir, db, page, item)
    }

    fn in_file_date(db: &Db, item: &Hmtid) -> Option<i64> {
        let conn = db.conn().unwrap();
        conn.query_row(
            "SELECT in_file_date FROM items WHERE id = :item_id",
            named_params! { ":item_id": item.as_str() },
            |r| r.get(0),
        )
        .unwrap()
    }

    // 書いたファイルの記録と、「ファイルにこの項目がある」という印は、一緒に付く。
    #[test]
    fn the_record_of_a_written_file_and_the_marks_of_its_items_are_made_together() {
        let (_dir, db, page, item) = db_with_an_item();
        let states = FileSyncStateRepository::new(db.clone());

        states
            .upsert_written(
                "docs/notes.md",
                &page,
                "hash",
                1,
                0,
                0,
                &[(item.clone(), 5)],
            )
            .unwrap();

        assert!(states.find_by_path("docs/notes.md").unwrap().is_some());
        assert_eq!(in_file_date(&db, &item), Some(5));
    }

    // 印を付けられなければ、ファイルの記録も残らない。片方だけが残ることはない。
    // 記録だけが残ると、次の走査はファイルを取り込まず、項目は「ファイルにあったことがない」ままになる。
    #[test]
    fn a_written_file_is_not_recorded_when_its_items_cannot_be_marked() {
        let (_dir, db, page, item) = db_with_an_item();
        let states = FileSyncStateRepository::new(db.clone());
        db.conn()
            .unwrap()
            .execute("ALTER TABLE items RENAME COLUMN in_file_date TO gone", [])
            .unwrap();

        let result = states.upsert_written("docs/notes.md", &page, "hash", 1, 0, 0, &[(item, 5)]);

        assert!(result.is_err());
        assert!(states.find_by_path("docs/notes.md").unwrap().is_none());
    }

    // 印が同じ項目の行は、書き直さない。変わる行だけを書く。
    #[test]
    fn an_item_whose_mark_stays_the_same_is_not_written_again() {
        let (_dir, db, page, item) = db_with_an_item();
        let states = FileSyncStateRepository::new(db.clone());
        let marks = [(item.clone(), 5)];
        states
            .upsert_written("docs/notes.md", &page, "hash", 1, 0, 0, &marks)
            .unwrap();

        let written = ItemRepository::mark_in_file_in(&db.conn().unwrap(), &item, 5).unwrap();

        assert_eq!(written, 0);
    }
}
