//! Brings the database up to the schema of this server, then seeds what every database has.
//!
//! The schema version is the `user_version` of the database file (see ADR 005). The
//! migrations are a list; the position of each is the version it brings the database to. A
//! migration runs once, in a transaction of its own that also writes the new version, so a
//! crash leaves no half-done version. A migration is never changed once it is in `main`: a
//! mistake is put right by the next one.
//!
//! The seeds (the root index page, the system keys) are no migrations: they run on every
//! start and keep the database as the server expects it.

use anyhow::Context;
use rusqlite::{params, Connection};

use crate::application::markdown_parser::MarkdownParser;
use crate::domain::hashtag;
use crate::domain::id_generator::IdGenerator;
use crate::domain::item_body::{ItemBody, TASK_TYPE};
use crate::domain::nfc::to_nfc;
use crate::domain::number_text::format_number;

use super::db::Db;

/// The migrations, in the order they run. The version of a database is the number of them
/// it has had.
const MIGRATIONS: &[fn(&Connection) -> rusqlite::Result<()>] = &[
    create_tables,
    create_deleted_items,
    put_names_in_nfc,
    add_last_synced,
    drop_item_asts,
    use_one_value_column,
    add_definition_dates,
    make_callouts_note_alerts,
    index_item_dates,
    raise_levels_below_one,
    add_item_date_to_deleted_items,
    add_in_file_dates,
    create_this_device,
];

pub fn initialize(db: &Db, ids: &IdGenerator) -> anyhow::Result<()> {
    let conn = db.conn()?;
    run(&conn, ids).context("Failed to initialize database")?;
    if let Some(date) = latest_date(&conn, db.latest_followed())? {
        db.sees(date);
    }
    tracing::info!("Database initialized");
    Ok(())
}

/// The latest date the database holds that is not after `limit`: of an item, a page, a
/// deleted item, a definition or a deleted definition. The clock starts from it, so that a
/// device does not forget the dates it took in when it starts again (ADR 105). A date past
/// the limit is one the clock ignores, here as when it is read from a file.
fn latest_date(conn: &Connection, limit: i64) -> rusqlite::Result<Option<i64>> {
    conn.query_row(
        "SELECT MAX(date) FROM (
             SELECT MAX(modified_date) AS date FROM items WHERE modified_date <= ?1
             UNION ALL SELECT MAX(modified_date) FROM pages WHERE modified_date <= ?1
             UNION ALL SELECT MAX(deleted_date) FROM deleted_items WHERE deleted_date <= ?1
             UNION ALL SELECT MAX(modified) FROM property_definitions WHERE modified <= ?1
             UNION ALL SELECT MAX(deleted_date) FROM deleted_property_definitions
                 WHERE deleted_date <= ?1
         )",
        [limit],
        |r| r.get(0),
    )
}

fn run(conn: &Connection, ids: &IdGenerator) -> anyhow::Result<()> {
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    migrate(conn)?;
    ensure_root_index(conn, ids)?;
    retire_atlas_page(conn)?;
    seed_system_keys(conn)?;
    type_user_keys_by_name(conn)?;
    Ok(())
}

/// Clean-up for #1325, to be removed once every device has started this version once: the
/// system key `atlas_page`, which named the page of a card on an atlas before the atlas became
/// a plain page (ADR 053), goes from the database with the values the items still have. No
/// file holds the key any more, so no import brings a value back, and the dates of the items
/// stay as they are. Only the system key goes: a definition a user makes under this name
/// later is no system key, and stays with its values.
fn retire_atlas_page(conn: &Connection) -> rusqlite::Result<()> {
    const WAS_SYSTEM_KEY: &str =
        "key = 'atlas_page' AND key IN (SELECT key FROM property_definitions WHERE is_system = 1)";
    conn.execute(
        &format!("DELETE FROM properties WHERE {WAS_SYSTEM_KEY}"),
        [],
    )?;
    conn.execute(
        "DELETE FROM property_definitions WHERE key = 'atlas_page' AND is_system = 1",
        [],
    )?;
    Ok(())
}

/// Gives each user definition the type its name gives (ADR 047). A device before ADR 047
/// could define `rating` as a number; its values stay as they are, as text. A list and a
/// scalar keep their types, as their values are in other tables; ADR 046 already made the
/// names of the lists end with `_list`.
fn type_user_keys_by_name(conn: &Connection) -> rusqlite::Result<()> {
    let mut stmt =
        conn.prepare("SELECT key, value_type FROM property_definitions WHERE is_system = 0")?;
    let definitions = stmt
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for (key, value_type) in definitions {
        let by_name = property_names::type_of(&key).as_str();
        if by_name != value_type && by_name != "list" && value_type != "list" {
            conn.execute(
                "UPDATE property_definitions SET value_type = ? WHERE key = ?",
                rusqlite::params![by_name, key],
            )?;
        }
    }
    Ok(())
}

/// Runs the migrations the database has not had yet. A database of a newer server is
/// refused: this server does not know its schema.
fn migrate(conn: &Connection) -> anyhow::Result<()> {
    let version = user_version(conn)?;
    let known = MIGRATIONS.len();
    if version > known {
        anyhow::bail!(
            "The database is at schema version {version}, which is newer than the version \
             {known} of this server. Update the server."
        );
    }
    for (i, migration) in MIGRATIONS.iter().enumerate().skip(version) {
        let next = i + 1;
        tracing::info!("Migrating the database to schema version {next}...");
        let tx = conn.unchecked_transaction()?;
        migration(&tx)?;
        tx.pragma_update(None, "user_version", next as i64)?;
        tx.commit()?;
    }
    Ok(())
}

/// Version 9: an index on the dates of the items, so that a start finds the latest date
/// without reading every item (ADR 105).
fn index_item_dates(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch("CREATE INDEX IF NOT EXISTS idx_items_modified ON items(modified_date);")
}

/// Version 10: an item is at level 1 or more (#1687). An item below level 1 is put at level 1;
/// the server refuses such a level from now on, and a level below 1 has no place in the
/// outline of a page.
fn raise_levels_below_one(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch("UPDATE items SET level = 1 WHERE level < 1;")
}

/// Version 11: the date an item had when the user deleted it, so that an edit of another
/// device that the deletion refuses is told from the item as it was (ADR 105). The rows
/// before have none. The column may be there already: a database put back to an older
/// version keeps its tables.
fn add_item_date_to_deleted_items(conn: &Connection) -> rusqlite::Result<()> {
    let there: i64 = conn.query_row(
        "SELECT COUNT(*) FROM pragma_table_info('deleted_items') \
         WHERE name = 'item_modified_date'",
        [],
        |r| r.get(0),
    )?;
    if there == 0 {
        conn.execute_batch("ALTER TABLE deleted_items ADD COLUMN item_modified_date INTEGER;")?;
    }
    Ok(())
}

/// Version 12: the date each item had when the file of its page last held it, as this
/// device knows (#1721, ADR 110). A device knew this only from dates before: an item not
/// changed after the last sync of its page counted as written to the file. The rows start
/// with that, so that the first file after the update is taken in as it was before. The
/// column may be there already: a database put back to an older version keeps its tables.
fn add_in_file_dates(conn: &Connection) -> rusqlite::Result<()> {
    let has_column = conn
        .prepare("SELECT 1 FROM pragma_table_info('items') WHERE name = 'in_file_date'")?
        .exists([])?;
    if has_column {
        return Ok(());
    }
    conn.execute_batch(
        "ALTER TABLE items ADD COLUMN in_file_date INTEGER;
         UPDATE items SET in_file_date = modified_date
         WHERE modified_date <= (SELECT MAX(last_synced) FROM file_sync_state
                                 WHERE file_sync_state.page_id = items.page_id);",
    )
}

/// Version 13: the name of this device, which the conflict backups it writes hold (ADR 113).
/// One row, made the first time the name is asked for and never made again; the name is not
/// synced. The table may be there already: a database put back to an older version keeps
/// its tables.
fn create_this_device(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS this_device (
             id          INTEGER PRIMARY KEY CHECK (id = 1),
             device_name TEXT NOT NULL
         );",
    )
}

fn user_version(conn: &Connection) -> rusqlite::Result<usize> {
    let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    Ok(version as usize)
}

/// Version 8: a callout of an atlas is an item whose body is a NOTE alert (ADR 097). It was
/// an item whose `atlas_type` is `callout` before, with its text as the body. The text is
/// wrapped in the alert, and the value of `atlas_type` goes. The definition of the key stays.
///
/// The item is dated one after its old date, and not now: every device makes the same item
/// of the same old one, so the file of a device that did this later changes nothing here. A
/// file of a device that has not done it yet holds the old date, and loses to the item.
fn make_callouts_note_alerts(conn: &Connection) -> rusqlite::Result<()> {
    const IS_CALLOUT: &str = "target_type = 'item' AND key = 'atlas_type' AND value = 'callout'";
    let callouts: Vec<(String, String, String, bool)> = conn
        .prepare(&format!(
            "SELECT id, page_id, body, transclude_item_id IS NULL FROM items \
             WHERE id IN (SELECT target_id FROM properties WHERE {IS_CALLOUT})"
        ))?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (id, page_id, body, has_own_body) in callouts {
        // The body of an item that shows another item is a copy of the body of that item,
        // and follows it: it stays
        if let Some(body) = callout_body(&body).filter(|_| has_own_body) {
            copy_to_transcluders(conn, &id, &body)?;
            write_body(conn, &id, body)?;
        }
        change_in(conn, &id, &page_id)?;
    }
    conn.execute(&format!("DELETE FROM properties WHERE {IS_CALLOUT}"), [])?;
    Ok(())
}

/// Dates the item one after its old date, and queues its page for its file to be written. A
/// page that waits already keeps its place in the queue.
fn change_in(conn: &Connection, id: &str, page_id: &str) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE items SET modified_date = modified_date + 1 WHERE id = ?",
        [id],
    )?;
    conn.execute(
        "INSERT OR IGNORE INTO export_queue (page_id, queued_at) VALUES (?, 0)",
        [page_id],
    )?;
    Ok(())
}

/// Copies the new body of an item into the items that show it (its transcluders), as a save
/// of the item does: the file of a page is written from the copy.
fn copy_to_transcluders(conn: &Connection, source_id: &str, body: &str) -> rusqlite::Result<()> {
    let transcluders: Vec<(String, String)> = conn
        .prepare("SELECT id, page_id FROM items WHERE transclude_item_id = ?")?
        .query_map([source_id], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (id, page_id) in transcluders {
        conn.execute("UPDATE items SET body = ? WHERE id = ?", [body, &id])?;
        change_in(conn, &id, &page_id)?;
    }
    Ok(())
}

/// Gives the item the body. Its types and its tags follow the body, as when a client saves
/// it: a task stays a task, and the tags are the hashtags of the body.
///
/// Why not the repositories: they write the tables of the latest version, and this runs on
/// those of version 7.
fn write_body(conn: &Connection, id: &str, body: String) -> rusqlite::Result<()> {
    let body = ItemBody {
        text: body,
        task: false,
    };
    conn.execute(
        "UPDATE items SET body = ? WHERE id = ?",
        params![body.text, id],
    )?;
    conn.execute(
        "DELETE FROM item_types WHERE item_id = ? AND type <> ?",
        params![id, TASK_TYPE],
    )?;
    for item_type in body.text_types() {
        conn.execute(
            "INSERT INTO item_types (item_id, type) VALUES (?, ?)",
            params![id, item_type],
        )?;
    }
    conn.execute(
        "DELETE FROM property_list_items \
         WHERE target_type = 'item' AND target_id = ? AND key = 'tags'",
        [id],
    )?;
    let tags = hashtag::extract_hashtags(&MarkdownParser.parse(&body.text));
    for (order, tag) in tags.iter().enumerate() {
        conn.execute(
            "INSERT INTO property_list_items (target_type, target_id, key, sort_order, value) \
             VALUES ('item', ?, 'tags', ?, ?)",
            params![id, order as i64, tag],
        )?;
    }
    Ok(())
}

/// The body of a callout of the text an old callout has as its body. None for a body that
/// stays as it is: one that is a callout already, and one without a text, which the atlas
/// did not draw and does not draw as an empty alert either.
///
/// Both are in the form of the file, as the database holds a body: a blank line between two
/// blocks is a line of one backslash (ADR 070). The text is wrapped as a client wraps it:
/// with its blank lines, which are inside the alert then and stay blank lines.
fn callout_body(text: &str) -> Option<String> {
    let text = flatmarkdown::body_from_file(text);
    if text.trim().is_empty() || peta_atlas::callout::text(&text).is_some() {
        return None;
    }
    let body = peta_atlas::callout::body(&text);
    Some(flatmarkdown::body_to_file(&body))
}

/// Version 7: what the sync of the definitions through `settings/properties.json` needs
/// (ADR 046). Each definition has the date it was defined, and may be provisional: made here
/// only to read values that came without a definition. The definitions deleted here are kept
/// with the date, as `deleted_items` keeps the items. The user definitions there are now
/// are real ones of date 0, so a definition made on any device later wins over them.
fn add_definition_dates(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "ALTER TABLE property_definitions ADD COLUMN modified INTEGER NOT NULL DEFAULT 0;
         ALTER TABLE property_definitions ADD COLUMN provisional INTEGER NOT NULL DEFAULT 0;
         CREATE TABLE deleted_property_definitions (
             key TEXT PRIMARY KEY,
             deleted_date INTEGER NOT NULL
         );",
    )
}

/// Version 6: one column for the value of a property, as the text written in the files
/// (ADR 046). A type is how the text is read, so the value stays when the type changes. The
/// numbers and checkboxes come in as the export writes them.
fn use_one_value_column(conn: &Connection) -> rusqlite::Result<()> {
    let numbers: Vec<(i64, f64)> = conn
        .prepare("SELECT rowid, value_number FROM properties WHERE value_number IS NOT NULL")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (rowid, number) in numbers {
        conn.execute(
            "UPDATE properties SET value_text = ? WHERE rowid = ?",
            params![format_number(number), rowid],
        )?;
    }
    conn.execute_batch(
        "UPDATE properties SET value_text = CASE WHEN value_checkbox != 0 THEN 'true' ELSE 'false' END
             WHERE value_checkbox IS NOT NULL;
         DROP INDEX idx_props_key_number;
         DROP INDEX idx_props_key_text;
         ALTER TABLE properties DROP COLUMN value_number;
         ALTER TABLE properties DROP COLUMN value_checkbox;
         ALTER TABLE properties RENAME COLUMN value_text TO value;
         CREATE INDEX idx_props_key_value ON properties(key, value);",
    )
}

/// Version 5: no AST of an item. The journal parses a body when it needs what is in it, and
/// the REST API makes the AST of an item from its body (ADR 041).
fn drop_item_asts(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch("ALTER TABLE items DROP COLUMN ast;")
}

/// Version 4: until when each file and its page were in step. It was the mtime of the file
/// before, so the rows start with that.
fn add_last_synced(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "ALTER TABLE file_sync_state ADD COLUMN last_synced INTEGER NOT NULL DEFAULT 0;
         UPDATE file_sync_state SET last_synced = file_mtime;",
    )
}

/// Version 3: the names of pages and their files in NFC, see ADR 007. Rows are only updated.
/// Deleting a page would delete its items too. `OR IGNORE` leaves a row as it is when its NFC
/// name is taken, as a failure here would keep the server from starting.
fn put_names_in_nfc(conn: &Connection) -> rusqlite::Result<()> {
    let pages: Vec<(String, String, String)> = conn
        .prepare("SELECT id, dir_path, name FROM pages")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (id, dir_path, name) in pages {
        conn.execute(
            "UPDATE OR IGNORE pages SET dir_path = ?, name = ? WHERE id = ?",
            params![to_nfc(&dir_path), to_nfc(&name), id],
        )?;
    }
    let paths: Vec<String> = conn
        .prepare("SELECT rel_path FROM file_sync_state")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for path in paths {
        conn.execute(
            "UPDATE OR IGNORE file_sync_state SET rel_path = ? WHERE rel_path = ?",
            params![to_nfc(&path), path],
        )?;
    }
    Ok(())
}

/// Version 2: the items deleted here, so that taking in a file can tell them from items
/// this device has not seen yet.
fn create_deleted_items(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "CREATE TABLE deleted_items (id TEXT PRIMARY KEY, deleted_date INTEGER NOT NULL);",
    )
}

/// Version 1: the tables and the indexes.
fn create_tables(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        r#"
        CREATE TABLE pages (
            id TEXT PRIMARY KEY,
            parent_id TEXT,
            dir_path TEXT NOT NULL,
            name TEXT NOT NULL,
            type TEXT NOT NULL DEFAULT 'doc',
            created_date INTEGER NOT NULL,
            modified_date INTEGER NOT NULL
        );

        CREATE TABLE items (
            id TEXT PRIMARY KEY,
            page_id TEXT NOT NULL,
            parent_id TEXT,
            created_date INTEGER NOT NULL,
            modified_date INTEGER NOT NULL,
            idx TEXT NOT NULL,
            level INTEGER NOT NULL DEFAULT 0,
            body TEXT NOT NULL DEFAULT '',
            ast TEXT NOT NULL DEFAULT '',
            collapsed INTEGER NOT NULL DEFAULT 0,
            transclude_item_id TEXT REFERENCES items(id) ON DELETE SET NULL,
            FOREIGN KEY (page_id) REFERENCES pages(id) ON DELETE CASCADE
        );

        CREATE TABLE item_types (
            item_id TEXT NOT NULL,
            type TEXT NOT NULL,
            PRIMARY KEY (item_id, type),
            FOREIGN KEY (item_id) REFERENCES items(id) ON DELETE CASCADE
        );

        CREATE TABLE export_queue (
            page_id TEXT PRIMARY KEY,
            queued_at INTEGER NOT NULL,
            FOREIGN KEY (page_id) REFERENCES pages(id) ON DELETE CASCADE
        );

        CREATE TABLE file_sync_state (
            rel_path TEXT PRIMARY KEY,
            page_id TEXT NOT NULL,
            content_hash TEXT NOT NULL,
            file_size INTEGER NOT NULL,
            file_mtime INTEGER NOT NULL,
            synced_at INTEGER NOT NULL,
            status TEXT NOT NULL DEFAULT 'synced' CHECK(status IN ('synced', 'missing')),
            missing_since INTEGER
        );
        CREATE INDEX idx_fss_page_id ON file_sync_state(page_id);

        CREATE TABLE property_definitions (
            key TEXT PRIMARY KEY,
            value_type TEXT NOT NULL CHECK(value_type IN (
                'text', 'number', 'checkbox', 'date', 'datetime', 'bounds', 'list', 'tags'
            )),
            is_system INTEGER NOT NULL DEFAULT 0,
            for_page INTEGER NOT NULL DEFAULT 1
        );

        CREATE TABLE properties (
            target_type TEXT NOT NULL CHECK(target_type IN ('item', 'page')),
            target_id TEXT NOT NULL,
            key TEXT NOT NULL REFERENCES property_definitions(key),
            value_text TEXT,
            value_number REAL,
            value_checkbox INTEGER,
            PRIMARY KEY (target_type, target_id, key)
        );

        CREATE TABLE property_list_items (
            id INTEGER PRIMARY KEY,
            target_type TEXT NOT NULL CHECK(target_type IN ('item', 'page')),
            target_id TEXT NOT NULL,
            key TEXT NOT NULL REFERENCES property_definitions(key),
            sort_order REAL NOT NULL,
            value TEXT NOT NULL
        );

        CREATE UNIQUE INDEX idx_pages_type_dir_name ON pages(type, dir_path, name);
        CREATE INDEX idx_pages_modified ON pages(modified_date DESC);
        CREATE INDEX idx_pages_parent_id ON pages(parent_id);
        CREATE UNIQUE INDEX idx_items_page_id_idx ON items(page_id, idx);
        CREATE INDEX idx_items_parent_id ON items(parent_id);
        CREATE INDEX idx_items_body ON items(body);
        CREATE INDEX idx_items_transclude ON items(transclude_item_id) WHERE transclude_item_id IS NOT NULL;
        CREATE INDEX idx_props_key_text ON properties(key, value_text);
        CREATE INDEX idx_props_key_number ON properties(key, value_number);
        CREATE INDEX idx_pli_target ON property_list_items(target_type, target_id, key, sort_order);
        CREATE INDEX idx_pli_value ON property_list_items(key, value);
        "#,
    )
}

/// The keys the app reserves, with their types, and whether they can be set on a page. The
/// task dates and times and the zoom are item-only; `created` and `modified` are the page's
/// own dates, which a page property write changes in place; `published` is the date-time
/// the user publishes a page at, which the sidebar can sort pages by. The `atlas_` keys are
/// on the items of an atlas page: where a card or a callout lies, what an item that is no
/// card is, the side of a title or a bubble, and the color of a plain card. `atlas` is on
/// a page: the page is an atlas when it is true (ADR 093).
pub const SYSTEM_KEYS: [(&str, &str, bool); 16] = [
    ("tags", "tags", true),
    ("begin", "datetime", false),
    ("end", "datetime", false),
    ("plan", "date", false),
    ("due", "date", false),
    ("cancelled", "date", false),
    ("zoom", "number", false),
    ("id", "text", false),
    ("created", "datetime", true),
    ("modified", "datetime", true),
    ("published", "datetime", true),
    ("atlas_bounds", "bounds", false),
    ("atlas_type", "text", false),
    ("atlas_side", "text", false),
    ("atlas_color", "text", false),
    ("atlas", "checkbox", true),
];

/// Creates the root index page with one empty item when the database has none.
fn ensure_root_index(conn: &Connection, ids: &IdGenerator) -> rusqlite::Result<()> {
    let exists: Option<String> = conn
        .query_row(
            "SELECT id FROM pages WHERE dir_path = '' AND name = 'index' LIMIT 1",
            [],
            |r| r.get(0),
        )
        .ok();
    if exists.is_some() {
        return Ok(());
    }
    tracing::info!("Creating root index page...");
    let root_id = ids.generate_page_id().to_string();
    let now = ids.now_millis();
    conn.execute(
        "INSERT INTO pages (id, parent_id, dir_path, name, type, created_date, modified_date) \
         VALUES (?, NULL, '', 'index', 'doc', ?, ?)",
        params![root_id, now, now],
    )?;
    let item_id = ids.generate_item_id().to_string();
    conn.execute(
        "INSERT INTO items (id, page_id, parent_id, created_date, modified_date, idx, level, body, collapsed) \
         VALUES (?, ?, NULL, ?, ?, 'a0', 1, '', 0)",
        params![item_id, root_id, now, now],
    )?;
    tracing::info!("Root index page created: {root_id}");
    Ok(())
}

/// Defines the system keys and marks them. Runs on every start, so a key that became a
/// system key is flagged too, and gets the reserved type even when a user had defined it
/// with another one.
fn seed_system_keys(conn: &Connection) -> rusqlite::Result<()> {
    for (key, value_type, for_page) in SYSTEM_KEYS {
        conn.execute(
            "INSERT OR IGNORE INTO property_definitions (key, value_type, is_system, for_page) VALUES (?, ?, 1, ?)",
            rusqlite::params![key, value_type, for_page as i64],
        )?;
        conn.execute(
            "UPDATE property_definitions SET is_system = 1, for_page = ?, value_type = ? WHERE key = ?",
            rusqlite::params![for_page as i64, value_type, key],
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::clock::{Clock, SteppedClock, RISE_LIMIT_MILLIS};

    fn count(conn: &Connection, sql: &str) -> i64 {
        conn.query_row(sql, [], |r| r.get(0)).unwrap()
    }

    // 新しいデータベースは、すべてのマイグレーションを通り、最新の版になる。
    #[test]
    fn a_new_database_goes_through_every_migration_to_the_latest_version() {
        let conn = Connection::open_in_memory().unwrap();

        run(&conn, &IdGenerator::default()).unwrap();

        assert_eq!(user_version(&conn).unwrap(), MIGRATIONS.len());
        assert_eq!(
            count(
                &conn,
                "SELECT COUNT(*) FROM pages WHERE dir_path = '' AND name = 'index'"
            ),
            1
        );
        assert_eq!(
            count(
                &conn,
                "SELECT COUNT(*) FROM property_definitions WHERE is_system = 1"
            ),
            SYSTEM_KEYS.len() as i64
        );
    }

    // 最新の版のデータベースを開き直しても、マイグレーションは走らない。
    #[test]
    fn a_database_at_the_latest_version_is_opened_again_without_a_migration() {
        let conn = Connection::open_in_memory().unwrap();
        run(&conn, &IdGenerator::default()).unwrap();
        conn.execute(
            "INSERT INTO property_definitions (key, value_type) VALUES ('owner', 'text')",
            [],
        )
        .unwrap();

        run(&conn, &IdGenerator::default()).unwrap();

        assert_eq!(user_version(&conn).unwrap(), MIGRATIONS.len());
        assert_eq!(
            count(
                &conn,
                "SELECT COUNT(*) FROM property_definitions WHERE key = 'owner'"
            ),
            1
        );
    }

    // 起動するたびに、名前と型の合わないユーザー定義は、名前から決まる型になる。ADR 047より前の端末で定義されたキーである。
    #[test]
    fn a_user_definition_whose_type_does_not_fit_its_name_takes_the_type_of_its_name_on_start() {
        let conn = Connection::open_in_memory().unwrap();
        run(&conn, &IdGenerator::default()).unwrap();
        conn.execute(
            "INSERT INTO property_definitions (key, value_type) VALUES ('rating', 'number'), ('score_n', 'text')",
            [],
        )
        .unwrap();

        run(&conn, &IdGenerator::default()).unwrap();

        let type_of = |key: &str| -> String {
            conn.query_row(
                "SELECT value_type FROM property_definitions WHERE key = ?",
                [key],
                |r| r.get(0),
            )
            .unwrap()
        };
        assert_eq!(type_of("rating"), "text");
        assert_eq!(type_of("score_n"), "number");
    }

    // 起動しても、リストとスカラーの間では型を変えない。値は別の表にあるからである。ADR 046より前の端末では、名前が_listで終わらないリストのキーがありうる。
    #[test]
    fn a_list_and_a_scalar_keep_their_types_on_start() {
        let conn = Connection::open_in_memory().unwrap();
        run(&conn, &IdGenerator::default()).unwrap();
        conn.execute(
            "INSERT INTO property_definitions (key, value_type) VALUES ('members', 'list'), ('owner_list', 'text')",
            [],
        )
        .unwrap();

        run(&conn, &IdGenerator::default()).unwrap();

        let type_of = |key: &str| -> String {
            conn.query_row(
                "SELECT value_type FROM property_definitions WHERE key = ?",
                [key],
                |r| r.get(0),
            )
            .unwrap()
        };
        assert_eq!(type_of("members"), "list");
        assert_eq!(type_of("owner_list"), "text");
    }

    /// A database as a version before #1325 left it: `atlas_page` is a system key, and an
    /// item has a value of it next to a value of another key
    fn with_the_system_key_atlas_page(conn: &Connection) {
        run(conn, &IdGenerator::default()).unwrap();
        conn.execute_batch(
            "INSERT OR REPLACE INTO property_definitions (key, value_type, is_system, for_page)
                 VALUES ('atlas_page', 'text', 1, 0);
             INSERT INTO properties (target_type, target_id, key, value)
                 VALUES ('item', 'i1', 'atlas_page', 'p1'), ('item', 'i1', 'atlas_side', 'left');",
        )
        .unwrap();
    }

    fn keys_of_values(conn: &Connection) -> Vec<String> {
        let mut stmt = conn
            .prepare("SELECT key FROM properties ORDER BY key")
            .unwrap();
        let keys = stmt.query_map([], |r| r.get(0)).unwrap();
        keys.collect::<rusqlite::Result<_>>().unwrap()
    }

    // 起動すると、システムのキーだったatlas_pageの定義と、その値が消える。ほかのキーの値は残る。
    #[test]
    fn the_retired_system_key_atlas_page_and_its_values_go_on_start() {
        let conn = Connection::open_in_memory().unwrap();
        with_the_system_key_atlas_page(&conn);

        run(&conn, &IdGenerator::default()).unwrap();

        assert_eq!(
            count(
                &conn,
                "SELECT COUNT(*) FROM property_definitions WHERE key = 'atlas_page'"
            ),
            0
        );
        assert_eq!(keys_of_values(&conn), ["atlas_side"]);
    }

    // ユーザーがあとで定義したatlas_pageと、その値は、起動しても残る。システムのキーにも戻らない。
    #[test]
    fn a_user_definition_named_atlas_page_and_its_values_stay_on_start() {
        let conn = Connection::open_in_memory().unwrap();
        with_the_system_key_atlas_page(&conn);
        run(&conn, &IdGenerator::default()).unwrap();
        conn.execute_batch(
            "INSERT INTO property_definitions (key, value_type) VALUES ('atlas_page', 'text');
             INSERT INTO properties (target_type, target_id, key, value)
                 VALUES ('item', 'i1', 'atlas_page', 'p1');",
        )
        .unwrap();

        run(&conn, &IdGenerator::default()).unwrap();

        assert_eq!(
            count(
                &conn,
                "SELECT COUNT(*) FROM property_definitions WHERE key = 'atlas_page' AND is_system = 0"
            ),
            1
        );
        assert_eq!(keys_of_values(&conn), ["atlas_page", "atlas_side"]);
    }

    // 版1のデータベースを開くと、消した項目の表ができ、版が上がる。
    #[test]
    fn a_database_at_version_1_gets_the_table_of_deleted_items() {
        let conn = Connection::open_in_memory().unwrap();
        run(&conn, &IdGenerator::default()).unwrap();
        conn.execute_batch("DROP TABLE deleted_items").unwrap();
        set_version(&conn, 1);

        run(&conn, &IdGenerator::default()).unwrap();

        assert_eq!(user_version(&conn).unwrap(), MIGRATIONS.len());
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM deleted_items"), 0);
    }

    fn indexes_of_items(conn: &Connection) -> Vec<String> {
        let mut stmt = conn
            .prepare("SELECT name FROM sqlite_master WHERE type = 'index' AND tbl_name = 'items'")
            .unwrap();
        let names = stmt.query_map([], |r| r.get(0)).unwrap();
        names.map(Result::unwrap).collect()
    }

    // 新しいデータベースには、項目の日付の索引がある。
    #[test]
    fn a_new_database_has_the_index_on_the_dates_of_the_items() {
        let conn = Connection::open_in_memory().unwrap();

        run(&conn, &IdGenerator::default()).unwrap();

        assert!(indexes_of_items(&conn).contains(&"idx_items_modified".to_string()));
    }

    // 版8のデータベースを開くと、項目の日付の索引ができ、版が上がる。項目はそのまま残る。
    #[test]
    fn a_database_at_version_8_gets_the_index_on_the_dates_of_the_items() {
        let conn = Connection::open_in_memory().unwrap();
        run(&conn, &IdGenerator::default()).unwrap();
        add_page_with_file(&conn, "p1", "", "a");
        set_version(&conn, 8);
        assert!(!indexes_of_items(&conn).contains(&"idx_items_modified".to_string()));

        run(&conn, &IdGenerator::default()).unwrap();

        assert_eq!(user_version(&conn).unwrap(), MIGRATIONS.len());
        assert!(indexes_of_items(&conn).contains(&"idx_items_modified".to_string()));
        assert_eq!(
            count(&conn, "SELECT COUNT(*) FROM items WHERE id = 'item-p1'"),
            1
        );
    }

    // 版11のデータベースを開くと、前回の同期より後に変えていない項目は、ファイルにあったものとして始まる。
    // 後に変えた項目は、ファイルにあったことのないものとして始まる。前の版が日付から推し量っていたとおりである。
    #[test]
    fn a_database_at_version_11_starts_with_the_items_not_changed_after_the_last_sync_as_held_by_the_file(
    ) {
        let conn = Connection::open_in_memory().unwrap();
        run(&conn, &IdGenerator::default()).unwrap();
        add_page_with_file(&conn, "p1", "", "a");
        conn.execute(
            "INSERT INTO items (id, page_id, created_date, modified_date, idx, body) \
             VALUES ('item-new', 'p1', 9, 9, 'a1', 'new')",
            [],
        )
        .unwrap();
        conn.execute("UPDATE file_sync_state SET last_synced = 7", [])
            .unwrap();
        set_version(&conn, 11);

        run(&conn, &IdGenerator::default()).unwrap();

        assert_eq!(user_version(&conn).unwrap(), MIGRATIONS.len());
        assert_eq!(
            count(&conn, "SELECT in_file_date FROM items WHERE id = 'item-p1'"),
            2
        );
        assert_eq!(
            count(
                &conn,
                "SELECT COUNT(*) FROM items WHERE id = 'item-new' AND in_file_date IS NULL"
            ),
            1
        );
    }

    fn has_this_device(conn: &Connection) -> bool {
        count(
            conn,
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'this_device'",
        ) == 1
    }

    // 新しいデータベースには、この端末の端末名を置く、空の表がある。
    #[test]
    fn a_new_database_has_an_empty_table_for_the_name_of_this_device() {
        let conn = Connection::open_in_memory().unwrap();

        run(&conn, &IdGenerator::default()).unwrap();

        assert!(has_this_device(&conn));
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM this_device"), 0);
    }

    // 版12のデータベースを開くと、端末名の表ができ、版が上がる。項目はそのまま残る。
    #[test]
    fn a_database_at_version_12_gets_the_table_for_the_name_of_this_device() {
        let conn = Connection::open_in_memory().unwrap();
        run(&conn, &IdGenerator::default()).unwrap();
        add_page_with_file(&conn, "p1", "", "a");
        set_version(&conn, 12);
        assert!(!has_this_device(&conn));

        run(&conn, &IdGenerator::default()).unwrap();

        assert_eq!(user_version(&conn).unwrap(), MIGRATIONS.len());
        assert!(has_this_device(&conn));
        assert_eq!(
            count(&conn, "SELECT COUNT(*) FROM items WHERE id = 'item-p1'"),
            1
        );
    }

    // 端末名の表がもうあるデータベースで版だけが古いときも、移行は失敗せず、置いた端末名はそのまま残る。
    #[test]
    fn the_table_for_the_name_of_this_device_may_be_there_before_its_migration() {
        let conn = Connection::open_in_memory().unwrap();
        run(&conn, &IdGenerator::default()).unwrap();
        conn.execute(
            "INSERT INTO this_device (id, device_name) VALUES (1, 'aaaaaa')",
            [],
        )
        .unwrap();
        conn.pragma_update(None, "user_version", 12).unwrap();

        run(&conn, &IdGenerator::default()).unwrap();

        assert_eq!(user_version(&conn).unwrap(), MIGRATIONS.len());
        let name: String = conn
            .query_row("SELECT device_name FROM this_device", [], |r| r.get(0))
            .unwrap();
        assert_eq!(name, "aaaaaa");
    }

    // 端末名の表は1行だけである。
    #[test]
    fn the_table_for_the_name_of_this_device_holds_one_row() {
        let conn = Connection::open_in_memory().unwrap();
        run(&conn, &IdGenerator::default()).unwrap();
        conn.execute(
            "INSERT INTO this_device (id, device_name) VALUES (1, 'aaaaaa')",
            [],
        )
        .unwrap();

        let second = conn.execute(
            "INSERT INTO this_device (id, device_name) VALUES (2, 'bbbbbb')",
            [],
        );

        assert!(second.is_err());
    }

    fn columns_of_deleted_items(conn: &Connection) -> Vec<String> {
        let mut stmt = conn
            .prepare("SELECT name FROM pragma_table_info('deleted_items')")
            .unwrap();
        let names = stmt.query_map([], |r| r.get(0)).unwrap();
        names.map(Result::unwrap).collect()
    }

    // 新しいデータベースの消した項目の表には、消したときの項目の日付の列がある。
    #[test]
    fn a_new_database_keeps_the_date_an_item_had_when_it_was_deleted() {
        let conn = Connection::open_in_memory().unwrap();

        run(&conn, &IdGenerator::default()).unwrap();

        assert_eq!(
            columns_of_deleted_items(&conn),
            ["id", "deleted_date", "item_modified_date"]
        );
    }

    // 版9のデータベースを開くと、消したときの項目の日付の列ができ、版が上がる。前からある削除の記録は残り、その日付は空である。
    #[test]
    fn a_database_at_version_9_gets_the_column_for_the_date_of_a_deleted_item() {
        let conn = Connection::open_in_memory().unwrap();
        run(&conn, &IdGenerator::default()).unwrap();
        set_version(&conn, 9);
        assert_eq!(columns_of_deleted_items(&conn), ["id", "deleted_date"]);
        conn.execute_batch("INSERT INTO deleted_items (id, deleted_date) VALUES ('i1', 70);")
            .unwrap();

        run(&conn, &IdGenerator::default()).unwrap();

        assert_eq!(user_version(&conn).unwrap(), MIGRATIONS.len());
        let row: (i64, Option<i64>) = conn
            .query_row(
                "SELECT deleted_date, item_modified_date FROM deleted_items WHERE id = 'i1'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(row, (70, None));
    }

    // 列がもうあるデータベースで版だけが古いときも、移行は失敗せず、記録した日付はそのまま残る。
    #[test]
    fn the_column_for_the_date_of_a_deleted_item_may_be_there_before_its_migration() {
        let conn = Connection::open_in_memory().unwrap();
        run(&conn, &IdGenerator::default()).unwrap();
        conn.execute_batch(
            "INSERT INTO deleted_items (id, deleted_date, item_modified_date) \
             VALUES ('i1', 70, 60);",
        )
        .unwrap();
        conn.pragma_update(None, "user_version", 9).unwrap();

        run(&conn, &IdGenerator::default()).unwrap();

        assert_eq!(user_version(&conn).unwrap(), MIGRATIONS.len());
        assert_eq!(
            count(
                &conn,
                "SELECT item_modified_date FROM deleted_items WHERE id = 'i1'"
            ),
            60
        );
    }

    /// The level of the item `id` on the page `p1`.
    fn level_of(conn: &Connection, id: &str) -> i64 {
        conn.query_row("SELECT level FROM items WHERE id = ?", [id], |r| r.get(0))
            .unwrap()
    }

    /// An item of the level `level` on the page `p1`. Its index is its id.
    fn add_item_at_level(conn: &Connection, id: &str, level: i64) {
        conn.execute(
            "INSERT INTO items (id, page_id, created_date, modified_date, idx, level, body) \
             VALUES (?, 'p1', 1, 2, ?, ?, ?)",
            params![id, id, level, id],
        )
        .unwrap();
    }

    // 版9のデータベースを開くと、レベルが0と-1の項目はレベル1になり、版は最新になる（#1687）。
    #[test]
    fn a_database_at_version_9_puts_the_items_below_level_1_at_level_1() {
        let conn = Connection::open_in_memory().unwrap();
        run(&conn, &IdGenerator::default()).unwrap();
        add_page_with_file(&conn, "p1", "", "a");
        add_item_at_level(&conn, "zero", 0);
        add_item_at_level(&conn, "minus", -1);
        set_version(&conn, 9);

        run(&conn, &IdGenerator::default()).unwrap();

        assert_eq!(user_version(&conn).unwrap(), MIGRATIONS.len());
        assert_eq!(level_of(&conn, "zero"), 1);
        assert_eq!(level_of(&conn, "minus"), 1);
    }

    // 版9のデータベースで、レベルが1以上の項目は、起動しても、レベルが変わらない。
    #[test]
    fn a_database_at_version_9_keeps_the_items_at_level_1_or_more() {
        let conn = Connection::open_in_memory().unwrap();
        run(&conn, &IdGenerator::default()).unwrap();
        add_page_with_file(&conn, "p1", "", "a");
        add_item_at_level(&conn, "one", 1);
        add_item_at_level(&conn, "three", 3);
        set_version(&conn, 9);

        run(&conn, &IdGenerator::default()).unwrap();

        assert_eq!(level_of(&conn, "one"), 1);
        assert_eq!(level_of(&conn, "three"), 3);
    }

    // いちばん後の日付は、項目の日付の索引で探す。表の全部は読まない。
    #[test]
    fn the_latest_date_of_the_items_is_found_by_the_index() {
        let conn = Connection::open_in_memory().unwrap();
        run(&conn, &IdGenerator::default()).unwrap();

        let plan: String = conn
            .query_row(
                "EXPLAIN QUERY PLAN SELECT MAX(modified_date) FROM items WHERE modified_date <= 5",
                [],
                |r| r.get(3),
            )
            .unwrap();

        assert!(plan.contains("idx_items_modified"), "{plan}");
    }

    /// The time the clock under the database stands at in the tests of a start
    const NOW: i64 = 1_700_000_000_000;

    /// The first date a database gives after it starts with the rows the SQL puts in. The
    /// clock under it stands at `NOW`, and the rows a new database has are dated `NOW`.
    fn first_date_after_a_start_with(sql: &str) -> i64 {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("journal.db");
        let clock: Arc<dyn Clock> = Arc::new(SteppedClock::stopped_at(NOW));
        let ids = IdGenerator::new(Arc::clone(&clock));
        let db = Db::open(&path, Arc::clone(&clock)).unwrap();
        initialize(&db, &ids).unwrap();
        db.conn().unwrap().execute_batch(sql).unwrap();
        drop(db);

        let db = Db::open(&path, clock).unwrap();
        initialize(&db, &ids).unwrap();
        db.now_millis()
    }

    fn item_dated(id: &str, date: i64) -> String {
        format!(
            "INSERT INTO items (id, page_id, created_date, modified_date, idx, body) \
             SELECT '{id}', id, 1, {date}, '{id}', '' FROM pages LIMIT 1;"
        )
    }

    // 起動した端末は、DBのいちばん後の日付より後の日付を付ける。下の時計がそれより遅れていても同じ。
    #[test]
    fn a_database_starts_its_clock_after_the_latest_date_it_holds() {
        assert_eq!(first_date_after_a_start_with(""), NOW + 1);
        assert_eq!(
            first_date_after_a_start_with(&item_dated("i1", NOW + 5_000)),
            NOW + 5_001
        );
    }

    // いちばん後の日付は、項目、ページ、消した項目、定義、消した定義のどこにあっても読む。
    #[test]
    fn the_latest_date_is_read_from_every_table_that_holds_dates() {
        let page = format!(
            "INSERT INTO pages (id, dir_path, name, type, created_date, modified_date) \
             VALUES ('p1', 'd/', 'a', 'doc', 1, {});",
            NOW + 5_000
        );
        let deleted_item = format!(
            "INSERT INTO deleted_items (id, deleted_date) VALUES ('i1', {});",
            NOW + 5_000
        );
        let definition = format!(
            "INSERT INTO property_definitions (key, value_type, modified) \
             VALUES ('owner', 'text', {});",
            NOW + 5_000
        );
        let deleted_definition = format!(
            "INSERT INTO deleted_property_definitions (key, deleted_date) VALUES ('owner', {});",
            NOW + 5_000
        );

        for sql in [page, deleted_item, definition, deleted_definition] {
            assert_eq!(first_date_after_a_start_with(&sql), NOW + 5_001, "{sql}");
        }
    }

    // 上限（起動したときの今 + 10分）ちょうどの日付からは始める。それより後の日付は除く。
    #[test]
    fn a_start_takes_a_date_at_the_limit_and_leaves_out_a_date_past_it() {
        let limit = NOW + RISE_LIMIT_MILLIS;

        assert_eq!(
            first_date_after_a_start_with(&item_dated("i1", limit)),
            limit + 1
        );
        assert_eq!(
            first_date_after_a_start_with(&item_dated("i1", limit + 1)),
            NOW + 1
        );
    }

    // 上限より後の日付があっても、上限の内でいちばん後の日付から始める。
    #[test]
    fn a_start_takes_the_latest_date_inside_the_limit_when_a_later_one_is_past_it() {
        let sql = item_dated("i1", NOW + 86_400_000) + &item_dated("i2", NOW + 5_000);

        assert_eq!(first_date_after_a_start_with(&sql), NOW + 5_001);
    }

    // どの表でも、上限より後の日付は除く。
    #[test]
    fn a_date_past_the_limit_is_left_out_in_every_table() {
        let far = NOW + 86_400_000;
        let sql = format!(
            "INSERT INTO pages (id, dir_path, name, type, created_date, modified_date) \
                 VALUES ('p1', 'd/', 'a', 'doc', 1, {far});
             INSERT INTO deleted_items (id, deleted_date) VALUES ('i1', {far});
             INSERT INTO property_definitions (key, value_type, modified) \
                 VALUES ('owner', 'text', {far});
             INSERT INTO deleted_property_definitions (key, deleted_date) VALUES ('rank', {far});"
        );

        assert_eq!(first_date_after_a_start_with(&sql), NOW + 1);
    }

    fn add_page_with_file(conn: &Connection, id: &str, dir_path: &str, name: &str) {
        conn.execute(
            "INSERT INTO pages (id, dir_path, name, type, created_date, modified_date) \
             VALUES (?, ?, ?, 'doc', 1, 2)",
            params![id, dir_path, name],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO items (id, page_id, created_date, modified_date, idx, body) \
             VALUES (?, ?, 1, 2, 'a0', ?)",
            params![format!("item-{id}"), id, name],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO file_sync_state (rel_path, page_id, content_hash, file_size, file_mtime, synced_at) \
             VALUES (?, ?, 'hash', 1, 1, 1)",
            params![format!("docs/{dir_path}{name}.md"), id],
        )
        .unwrap();
    }

    /// Puts a database of the latest version back to an older one, of 1 to 12. The table of
    /// version 13 goes. The column of version 12 goes for a version below 12. The column of version 11 goes for a version below 11. The index of version 9 goes for a version below 9. The value
    /// columns of the properties before version 6 come back. The column of version 5 comes
    /// back for a version below 5, as its migration drops it. The column of version 4 goes
    /// for a version below 4, as its migration cannot add a column that is there.
    fn set_version(conn: &Connection, version: i64) {
        conn.execute_batch("DROP TABLE IF EXISTS this_device")
            .unwrap();
        if version < 12 {
            conn.execute_batch("ALTER TABLE items DROP COLUMN in_file_date")
                .unwrap();
        }
        if (2..11).contains(&version) {
            // Below version 2 the table itself is not there
            conn.execute_batch("ALTER TABLE deleted_items DROP COLUMN item_modified_date")
                .unwrap();
        }
        if version < 9 {
            conn.execute_batch("DROP INDEX IF EXISTS idx_items_modified")
                .unwrap();
        }
        if version < 7 {
            conn.execute_batch(
                "ALTER TABLE property_definitions DROP COLUMN modified;
                 ALTER TABLE property_definitions DROP COLUMN provisional;
                 DROP TABLE deleted_property_definitions;",
            )
            .unwrap();
        }
        if version < 6 {
            conn.execute_batch(
                "DROP INDEX idx_props_key_value;
                 ALTER TABLE properties RENAME COLUMN value TO value_text;
                 ALTER TABLE properties ADD COLUMN value_number REAL;
                 ALTER TABLE properties ADD COLUMN value_checkbox INTEGER;
                 CREATE INDEX idx_props_key_text ON properties(key, value_text);
                 CREATE INDEX idx_props_key_number ON properties(key, value_number);",
            )
            .unwrap();
        }
        if version < 5 {
            conn.execute_batch("ALTER TABLE items ADD COLUMN ast TEXT NOT NULL DEFAULT ''")
                .unwrap();
        }
        if version < 4 {
            conn.execute_batch("ALTER TABLE file_sync_state DROP COLUMN last_synced")
                .unwrap();
        }
        conn.pragma_update(None, "user_version", version).unwrap();
    }

    /// A database at version 7, before the callouts of an atlas became alerts (ADR 097), with
    /// the page `p1` of the date 50 and no item on it.
    fn at_version_7() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        run(&conn, &IdGenerator::default()).unwrap();
        set_version(&conn, 7);
        conn.execute(
            "INSERT INTO pages (id, dir_path, name, type, created_date, modified_date) \
             VALUES ('p1', 'd/', 'index_atlas', 'doc', 1, 50)",
            [],
        )
        .unwrap();
        conn
    }

    /// An item on the page `p1` of the date 20, with the properties given. Its index is its
    /// id.
    fn add_item(conn: &Connection, id: &str, body: &str, props: &[(&str, &str)]) {
        conn.execute(
            "INSERT INTO items (id, page_id, created_date, modified_date, idx, body) \
             VALUES (?, 'p1', 1, 20, ?, ?)",
            params![id, id, body],
        )
        .unwrap();
        for (key, value) in props {
            conn.execute(
                "INSERT INTO properties (target_type, target_id, key, value) \
                 VALUES ('item', ?, ?, ?)",
                params![id, key, value],
            )
            .unwrap();
        }
    }

    const CALLOUT: (&str, &str) = ("atlas_type", "callout");

    fn body_of(conn: &Connection, id: &str) -> String {
        text(conn, "SELECT body FROM items WHERE id = ?", id)
    }

    /// The properties of the item, each as `key=value`, in the order of the keys
    fn props_of(conn: &Connection, id: &str) -> Vec<String> {
        conn.prepare(
            "SELECT key || '=' || value FROM properties \
             WHERE target_type = 'item' AND target_id = ? ORDER BY key",
        )
        .unwrap()
        .query_map([id], |r| r.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
    }

    // 版7のデータベースを開くと、吹き出しの項目（atlas_typeがcallout）の本文は、`>>> [!NOTE]`の行と`>>>`の行で包まれ、atlas_typeの値は消える。ほかのプロパティと、atlas_typeの定義は残る。
    #[test]
    fn a_database_at_version_7_wraps_the_body_of_a_callout_in_a_note_alert_and_drops_its_type() {
        let conn = at_version_7();
        let props = [CALLOUT, ("atlas_bounds", "1,2,3,4"), ("atlas_side", "top")];
        add_item(&conn, "i1", "Hello", &props);

        run(&conn, &IdGenerator::default()).unwrap();

        assert_eq!(user_version(&conn).unwrap(), MIGRATIONS.len());
        assert_eq!(body_of(&conn, "i1"), ">>> [!NOTE]\nHello\n>>>");
        assert_eq!(
            props_of(&conn, "i1"),
            ["atlas_bounds=1,2,3,4", "atlas_side=top"]
        );
        assert_eq!(
            count(
                &conn,
                "SELECT is_system FROM property_definitions WHERE key = 'atlas_type'"
            ),
            1
        );
    }

    fn modified_of(conn: &Connection, id: &str) -> i64 {
        conn.query_row("SELECT modified_date FROM items WHERE id = ?", [id], |r| {
            r.get(0)
        })
        .unwrap()
    }

    // 置き換えた吹き出しの項目の更新日時は、元の値に1を足した値になる。今の時刻にはならない。ほかの項目とページの更新日時は変わらない。
    #[test]
    fn a_callout_made_an_alert_is_dated_one_after_its_old_date_and_its_page_keeps_its_date() {
        let conn = at_version_7();
        add_item(&conn, "i1", "Hello", &[CALLOUT]);
        add_item(&conn, "i2", "A card", &[("atlas_bounds", "1,2,3,4")]);

        run(&conn, &IdGenerator::default()).unwrap();

        assert_eq!(modified_of(&conn, "i1"), 21);
        assert_eq!(modified_of(&conn, "i2"), 20);
        assert_eq!(
            count(&conn, "SELECT modified_date FROM pages WHERE id = 'p1'"),
            50
        );
    }

    /// The pages that wait for their file to be written, in the order of their ids
    fn queued(conn: &Connection) -> Vec<String> {
        conn.prepare("SELECT page_id FROM export_queue ORDER BY page_id")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }

    // 吹き出しを置き換えたページは、ファイルへの書き出しを待つ。すでに待っているページは、待つ順を変えない。吹き出しのないページは、待たない。
    #[test]
    fn the_page_of_a_callout_made_an_alert_waits_for_its_file_to_be_written() {
        let conn = at_version_7();
        conn.execute_batch(
            "INSERT INTO pages (id, dir_path, name, type, created_date, modified_date) VALUES
                 ('p2', 'e/', 'index_atlas', 'doc', 1, 50), ('p3', 'e/', 'a', 'doc', 1, 50);
             INSERT INTO items (id, page_id, created_date, modified_date, idx, body) VALUES
                 ('i3', 'p2', 1, 20, 'a0', 'There'), ('i4', 'p3', 1, 20, 'a0', 'No callout');
             INSERT INTO properties (target_type, target_id, key, value) VALUES
                 ('item', 'i3', 'atlas_type', 'callout');
             INSERT INTO export_queue (page_id, queued_at) VALUES ('p2', 7);",
        )
        .unwrap();
        add_item(&conn, "i1", "Hello", &[CALLOUT]);
        add_item(&conn, "i2", "Again", &[CALLOUT]);

        run(&conn, &IdGenerator::default()).unwrap();

        assert_eq!(queued(&conn), ["p1", "p2"]);
        assert_eq!(
            count(
                &conn,
                "SELECT queued_at FROM export_queue WHERE page_id = 'p2'"
            ),
            7
        );
    }

    /// The body the migration makes of the body of a callout
    fn migrated(body: &str) -> String {
        let conn = at_version_7();
        add_item(&conn, "i1", body, &[CALLOUT]);
        run(&conn, &IdGenerator::default()).unwrap();
        body_of(&conn, "i1")
    }

    /// Whether Markdown reads the body as one NOTE alert and nothing else
    fn is_one_note_alert(body: &str) -> bool {
        use flatmarkdown_ast::{AlertType, Node};
        let Node::Document { children } = MarkdownParser.parse(body) else {
            return false;
        };
        matches!(
            &children[..],
            [Node::Alert {
                alert_type: AlertType::Note,
                ..
            }]
        )
    }

    // 複数行の本文と、複数の段落の本文は、クライアントが書くのと同じ形に包まれる。データベースの本文はファイルの形で、段落の間の空行は`\`だけの行である。包んだあとは、アラートの中の空行になる。クライアントが受け取る本文は、NOTEのアラート1つで、その文は元の文である。
    #[test]
    fn a_callout_of_many_lines_or_paragraphs_is_wrapped_as_a_client_writes_it() {
        for (old, new) in [
            ("one\ntwo", ">>> [!NOTE]\none\ntwo\n>>>"),
            ("one\n\\\ntwo", ">>> [!NOTE]\none\n\ntwo\n>>>"),
            (
                "one\n\\\n- a\n- b\n\\\n\\\nthree",
                ">>> [!NOTE]\none\n\n- a\n- b\n\n\nthree\n>>>",
            ),
            // A line of one backslash that the user wrote is a line of two in the file
            ("one\n\\\\\ntwo", ">>> [!NOTE]\none\n\\\\\ntwo\n>>>"),
        ] {
            let stored = migrated(old);

            assert_eq!(stored, new, "{old:?}");
            let received = flatmarkdown::body_from_file(&stored);
            assert_eq!(
                peta_atlas::callout::text(&received),
                Some(flatmarkdown::body_from_file(old)),
                "{old:?}"
            );
            assert!(is_one_note_alert(&received), "{old:?}");
            assert_eq!(flatmarkdown::body_to_file(&received), stored, "{old:?}");
        }
    }

    /// The types of the item, in their order
    fn types_of(conn: &Connection, id: &str) -> Vec<String> {
        conn.prepare("SELECT type FROM item_types WHERE item_id = ? ORDER BY type")
            .unwrap()
            .query_map([id], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }

    // 包んだ本文の項目の型は、その本文から決まる型（blockquote）になる。元の本文から決まっていた型は消える。タスクの型は残る。
    #[test]
    fn a_callout_made_an_alert_has_the_types_of_its_new_body_and_stays_a_task() {
        let conn = at_version_7();
        add_item(&conn, "i1", "# Title", &[CALLOUT]);
        add_item(&conn, "i2", "```\ncode\n```", &[CALLOUT]);
        add_item(&conn, "i3", "> quote", &[("atlas_bounds", "1,2,3,4")]);
        conn.execute_batch(
            "INSERT INTO item_types (item_id, type) VALUES
                 ('i1', 'heading'), ('i1', 'task'), ('i2', 'code'), ('i3', 'blockquote'),
                 ('i3', 'task');",
        )
        .unwrap();

        run(&conn, &IdGenerator::default()).unwrap();

        assert_eq!(types_of(&conn, "i1"), ["blockquote", "task"]);
        assert_eq!(types_of(&conn, "i2"), ["blockquote"]);
        assert_eq!(types_of(&conn, "i3"), ["blockquote", "task"]);
    }

    // 本文がすでにNOTEのアラート1つである吹き出しの項目は、包み直されない。atlas_typeの値は消え、更新日時は1つ進み、ページは書き出しを待つ。型は、本文を変えないので、そのままである。
    #[test]
    fn a_callout_whose_body_is_a_note_alert_already_only_loses_its_type() {
        for body in [
            ">>> [!NOTE]\nHello\n>>>",
            ">>> [!NOTE]\none\n\ntwo\n>>>",
            ">>> [!note] Title\nHello\n>>>",
            "> [!NOTE]\n> Hello",
        ] {
            let conn = at_version_7();
            add_item(&conn, "i1", body, &[CALLOUT, ("atlas_side", "top")]);
            conn.execute("INSERT INTO item_types VALUES ('i1', 'task')", [])
                .unwrap();

            run(&conn, &IdGenerator::default()).unwrap();

            assert_eq!(body_of(&conn, "i1"), body);
            assert_eq!(props_of(&conn, "i1"), ["atlas_side=top"], "{body:?}");
            assert_eq!(modified_of(&conn, "i1"), 21, "{body:?}");
            assert_eq!(queued(&conn), ["p1"], "{body:?}");
            assert_eq!(types_of(&conn, "i1"), ["task"], "{body:?}");
        }
    }

    // 本文が空か、空白だけの吹き出しの項目は、本文がそのままである。前のアトラスは、その項目を描かなかったからである。atlas_typeの値は消え、更新日時は1つ進む。
    #[test]
    fn a_callout_without_a_text_keeps_its_body_and_only_loses_its_type() {
        for body in ["", " \t", "\\\n "] {
            let conn = at_version_7();
            add_item(&conn, "i1", body, &[CALLOUT]);

            run(&conn, &IdGenerator::default()).unwrap();

            assert_eq!(body_of(&conn, "i1"), body);
            assert!(props_of(&conn, "i1").is_empty(), "{body:?}");
            assert_eq!(modified_of(&conn, "i1"), 21, "{body:?}");
            assert!(types_of(&conn, "i1").is_empty(), "{body:?}");
        }
    }

    // atlas_typeがほかの値の項目、値のない項目、calloutという値をほかのキーに持つ項目は、本文も、プロパティも、更新日時もそのままである。そのページは、書き出しを待たない。
    #[test]
    fn an_item_that_is_no_callout_stays_as_it_is() {
        let conn = at_version_7();
        conn.execute(
            "INSERT INTO property_definitions (key, value_type) VALUES ('kind', 'text')",
            [],
        )
        .unwrap();
        add_item(&conn, "i1", "Title", &[("atlas_type", "group")]);
        add_item(&conn, "i2", "A card", &[("atlas_bounds", "1,2,3,4")]);
        add_item(&conn, "i3", "Other", &[("kind", "callout")]);

        run(&conn, &IdGenerator::default()).unwrap();

        assert_eq!(body_of(&conn, "i1"), "Title");
        assert_eq!(body_of(&conn, "i2"), "A card");
        assert_eq!(body_of(&conn, "i3"), "Other");
        assert_eq!(props_of(&conn, "i1"), ["atlas_type=group"]);
        assert_eq!(props_of(&conn, "i2"), ["atlas_bounds=1,2,3,4"]);
        assert_eq!(props_of(&conn, "i3"), ["kind=callout"]);
        for id in ["i1", "i2", "i3"] {
            assert_eq!(modified_of(&conn, id), 20, "{id}");
        }
        assert!(queued(&conn).is_empty());
    }

    // `>>>`だけの行を持つ文も、そのまま包まれる。包んだ本文はNOTEのアラート1つにならず、アトラスではふつうのカードになる（#1433で扱う）。
    #[test]
    fn a_text_that_closes_the_alert_is_wrapped_as_it_is() {
        let old = "a\n>>>\nb\n>>>";
        let stored = migrated(old);

        assert_eq!(stored, ">>> [!NOTE]\na\n>>>\nb\n>>>\n>>>");
        let received = flatmarkdown::body_from_file(&stored);
        assert_eq!(peta_atlas::callout::text(&received), None);
        assert!(!is_one_note_alert(&received));
    }

    // 脚注の定義の行を持つ文も、そのまま包まれ、書いたとおりの文の吹き出しのままである。flatmarkdownは脚注の定義をブロックに数えず、本文はアラート1つのままだからである（ADR 097）。
    #[test]
    fn a_text_that_defines_a_footnote_stays_a_callout_with_its_text_as_written() {
        let stored = migrated("a[^1]\n\\\n[^1]: note");

        assert_eq!(stored, ">>> [!NOTE]\na[^1]\n\n[^1]: note\n>>>");
        let received = flatmarkdown::body_from_file(&stored);
        assert_eq!(
            peta_atlas::callout::text(&received).as_deref(),
            Some("a[^1]\n\n[^1]: note")
        );
    }

    // 同じ吹き出しの項目を持つ2つのデータベースは、別々に置き換えても、同じ本文、同じ更新日時、同じ型、同じプロパティになる。
    #[test]
    fn two_databases_with_the_same_callout_make_the_same_item_of_it() {
        let migrated = || {
            let conn = at_version_7();
            add_item(
                &conn,
                "i1",
                "one\n\\\ntwo",
                &[CALLOUT, ("atlas_side", "top")],
            );
            run(&conn, &IdGenerator::default()).unwrap();
            (
                body_of(&conn, "i1"),
                modified_of(&conn, "i1"),
                types_of(&conn, "i1"),
                props_of(&conn, "i1"),
            )
        };

        let first = migrated();
        let second = migrated();

        assert_eq!(first, second);
        assert_eq!(first.0, ">>> [!NOTE]\none\n\ntwo\n>>>");
        assert_eq!(first.1, 21);
    }

    /// An item on a page `p2` of its own that shows the item given (a transclusion), with a
    /// copy of its body, of the date 30
    fn add_transclusion_of(conn: &Connection, id: &str, source: &str) {
        conn.execute_batch(
            "INSERT OR IGNORE INTO pages (id, dir_path, name, type, created_date, modified_date)
             VALUES ('p2', 'e/', 'a', 'doc', 1, 50);",
        )
        .unwrap();
        conn.execute(
            "INSERT INTO items (id, page_id, created_date, modified_date, idx, body, transclude_item_id) \
             SELECT ?1, 'p2', 1, 30, ?1, body, id FROM items WHERE id = ?2",
            params![id, source],
        )
        .unwrap();
    }

    // 吹き出しを写している項目（トランスクルージョン）が持つ本文の写しは、包んだ本文になる。ファイルは、この写しから書かれるからである。写している項目の更新日時は1つ進み、そのページは書き出しを待つ。
    #[test]
    fn the_copy_of_a_callout_in_an_item_that_shows_it_follows_the_new_body() {
        let conn = at_version_7();
        add_item(&conn, "i1", "Hello", &[CALLOUT]);
        add_item(&conn, "i2", "A card", &[]);
        add_transclusion_of(&conn, "t1", "i1");
        add_transclusion_of(&conn, "t2", "i2");

        run(&conn, &IdGenerator::default()).unwrap();

        assert_eq!(body_of(&conn, "t1"), ">>> [!NOTE]\nHello\n>>>");
        assert_eq!(modified_of(&conn, "t1"), 31);
        assert_eq!(body_of(&conn, "t2"), "A card");
        assert_eq!(modified_of(&conn, "t2"), 30);
        assert_eq!(queued(&conn), ["p1", "p2"]);
    }

    // ほかの項目を写している吹き出しの項目は、包まれない。その本文は元の項目の本文の写しで、元の項目に従うからである。atlas_typeの値は消え、更新日時は1つ進む。元の項目は、そのままである。
    #[test]
    fn a_callout_that_shows_another_item_keeps_the_copy_of_its_body() {
        let conn = at_version_7();
        add_item(&conn, "i1", "Source", &[]);
        add_transclusion_of(&conn, "t1", "i1");
        conn.execute(
            "INSERT INTO properties (target_type, target_id, key, value) \
             VALUES ('item', 't1', 'atlas_type', 'callout')",
            [],
        )
        .unwrap();

        run(&conn, &IdGenerator::default()).unwrap();

        assert_eq!(body_of(&conn, "t1"), "Source");
        assert!(props_of(&conn, "t1").is_empty());
        assert_eq!(modified_of(&conn, "t1"), 31);
        assert_eq!(body_of(&conn, "i1"), "Source");
        assert_eq!(modified_of(&conn, "i1"), 20);
        assert_eq!(queued(&conn), ["p2"]);
    }

    /// The tags of the item, in their order
    fn tags_of(conn: &Connection, id: &str) -> Vec<String> {
        conn.prepare(
            "SELECT value FROM property_list_items \
             WHERE target_type = 'item' AND target_id = ? AND key = 'tags' ORDER BY sort_order",
        )
        .unwrap()
        .query_map([id], |r| r.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
    }

    // 包んだ本文の項目のタグは、その本文のハッシュタグになる。クライアントが保存したときと同じである。空行のあとの字下げした行は、包む前は`\`の行に続く段落で、包んだあとはコードになるので、そのハッシュタグはタグでなくなる。
    #[test]
    fn a_callout_made_an_alert_has_the_hashtags_of_its_new_body_as_its_tags() {
        let conn = at_version_7();
        add_item(&conn, "i1", "see #b and #a", &[CALLOUT]);
        add_item(&conn, "i2", "#a text\n\\\n    #e", &[CALLOUT]);
        add_item(&conn, "i3", "#c", &[]);
        conn.execute_batch(
            "INSERT INTO property_list_items (target_type, target_id, key, sort_order, value) VALUES
                 ('item', 'i1', 'tags', 0, 'b'), ('item', 'i1', 'tags', 1, 'a'),
                 ('item', 'i2', 'tags', 0, 'a'), ('item', 'i2', 'tags', 1, 'e'),
                 ('item', 'i3', 'tags', 0, 'c');",
        )
        .unwrap();

        run(&conn, &IdGenerator::default()).unwrap();

        assert_eq!(tags_of(&conn, "i1"), ["b", "a"]);
        assert_eq!(tags_of(&conn, "i2"), ["a"]);
        assert_eq!(tags_of(&conn, "i3"), ["c"]);
    }

    // 版5のデータベースを開くと、数と真偽値のプロパティの値は、書き出しと同じ形の文字列としてvalueの列に移り、値の列はvalueだけになる。
    #[test]
    fn a_database_at_version_5_moves_numbers_and_checkboxes_into_the_one_value_column_as_text() {
        let conn = Connection::open_in_memory().unwrap();
        run(&conn, &IdGenerator::default()).unwrap();
        set_version(&conn, 5);
        conn.execute_batch(
            "INSERT INTO property_definitions (key, value_type) VALUES
                 ('score', 'number'), ('done', 'checkbox'), ('owner', 'text');
             INSERT INTO properties (target_type, target_id, key, value_text, value_number, value_checkbox) VALUES
                 ('page', 'p1', 'score', NULL, 12.0, NULL),
                 ('page', 'p2', 'score', NULL, 1.5, NULL),
                 ('item', 'i1', 'done', NULL, NULL, 1),
                 ('item', 'i2', 'done', NULL, NULL, 0),
                 ('item', 'i3', 'owner', 'me', NULL, NULL);",
        )
        .unwrap();

        run(&conn, &IdGenerator::default()).unwrap();

        assert_eq!(user_version(&conn).unwrap(), MIGRATIONS.len());
        let columns: Vec<String> = conn
            .prepare("SELECT name FROM pragma_table_info('properties') ORDER BY cid")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(columns, ["target_type", "target_id", "key", "value"]);
        let value = |id: &str| {
            text(
                &conn,
                "SELECT value FROM properties WHERE target_id = ?",
                id,
            )
        };
        assert_eq!(value("p1"), "12");
        assert_eq!(value("p2"), "1.5");
        assert_eq!(value("i1"), "true");
        assert_eq!(value("i2"), "false");
        assert_eq!(value("i3"), "me");
    }

    // 版6のデータベースを開くと、定義は日時と仮の定義かどうかを持ち、消した定義の表ができる。今あるユーザー定義は、日時0の本物の定義になる。
    #[test]
    fn a_database_at_version_6_keeps_its_user_definitions_as_real_ones_of_date_0() {
        let conn = Connection::open_in_memory().unwrap();
        run(&conn, &IdGenerator::default()).unwrap();
        set_version(&conn, 6);
        conn.execute(
            "INSERT INTO property_definitions (key, value_type) VALUES ('owner', 'text')",
            [],
        )
        .unwrap();

        run(&conn, &IdGenerator::default()).unwrap();

        assert_eq!(user_version(&conn).unwrap(), MIGRATIONS.len());
        let (modified, provisional): (i64, i64) = conn
            .query_row(
                "SELECT modified, provisional FROM property_definitions WHERE key = 'owner'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!((modified, provisional), (0, 0));
        assert_eq!(
            count(&conn, "SELECT COUNT(*) FROM deleted_property_definitions"),
            0
        );
    }

    // 版4のデータベースを開くと、項目のASTの列がなくなり、本文はそのままである。
    #[test]
    fn a_database_at_version_4_loses_the_ast_of_its_items_and_keeps_their_bodies() {
        let conn = Connection::open_in_memory().unwrap();
        run(&conn, &IdGenerator::default()).unwrap();
        set_version(&conn, 4);
        add_page_with_file(&conn, "p1", "", "a");

        run(&conn, &IdGenerator::default()).unwrap();

        assert_eq!(user_version(&conn).unwrap(), MIGRATIONS.len());
        assert_eq!(
            count(
                &conn,
                "SELECT COUNT(*) FROM pragma_table_info('items') WHERE name = 'ast'"
            ),
            0
        );
        assert_eq!(
            text(&conn, "SELECT body FROM items WHERE id = ?", "item-p1"),
            "a"
        );
    }

    // 版3のデータベースを開くと、前回の同期の日時は、ファイルの更新時刻で始まる。
    #[test]
    fn a_database_at_version_3_starts_the_last_sync_of_a_file_at_its_mtime() {
        let conn = Connection::open_in_memory().unwrap();
        run(&conn, &IdGenerator::default()).unwrap();
        set_version(&conn, 3);
        add_page_with_file(&conn, "p1", "", "a");
        conn.execute("UPDATE file_sync_state SET file_mtime = 7", [])
            .unwrap();

        run(&conn, &IdGenerator::default()).unwrap();

        assert_eq!(user_version(&conn).unwrap(), MIGRATIONS.len());
        assert_eq!(count(&conn, "SELECT last_synced FROM file_sync_state"), 7);
    }

    fn text(conn: &Connection, sql: &str, id: &str) -> String {
        conn.query_row(sql, [id], |r| r.get(0)).unwrap()
    }

    // 版2のデータベースを開くと、NFDのページ名と同期パスはNFCになり、項目、日付、idはそのままである。
    #[test]
    fn a_database_at_version_2_gets_nfc_page_names_and_paths_and_keeps_the_rest() {
        let conn = Connection::open_in_memory().unwrap();
        run(&conn, &IdGenerator::default()).unwrap();
        add_page_with_file(&conn, "p1", "\u{30c6}\u{3099}/", "\u{30ab}\u{3099}");
        set_version(&conn, 2);

        run(&conn, &IdGenerator::default()).unwrap();

        assert_eq!(user_version(&conn).unwrap(), MIGRATIONS.len());
        let name_of = "SELECT name FROM pages WHERE id = ?";
        assert_eq!(text(&conn, name_of, "p1"), "\u{30ac}");
        let dir_of = "SELECT dir_path FROM pages WHERE id = ?";
        assert_eq!(text(&conn, dir_of, "p1"), "\u{30c7}/");
        let path_of = "SELECT rel_path FROM file_sync_state WHERE page_id = ?";
        assert_eq!(text(&conn, path_of, "p1"), "docs/\u{30c7}/\u{30ac}.md");
        // The body is what the user wrote, so it keeps its form
        let body_of = "SELECT body FROM items WHERE page_id = ?";
        assert_eq!(text(&conn, body_of, "p1"), "\u{30ab}\u{3099}");
        assert_eq!(
            count(&conn, "SELECT modified_date FROM pages WHERE id = 'p1'"),
            2
        );
    }

    // NFCにすると別の行と同じ名前になる行は、項目も含めてそのまま残り、データベースは開ける。
    #[test]
    fn a_row_that_would_take_the_name_of_another_row_stays_as_it_is() {
        let conn = Connection::open_in_memory().unwrap();
        run(&conn, &IdGenerator::default()).unwrap();
        add_page_with_file(&conn, "p1", "", "\u{30ac}");
        add_page_with_file(&conn, "p2", "", "\u{30ab}\u{3099}");
        set_version(&conn, 2);

        run(&conn, &IdGenerator::default()).unwrap();

        assert_eq!(user_version(&conn).unwrap(), MIGRATIONS.len());
        let name_of = "SELECT name FROM pages WHERE id = ?";
        assert_eq!(text(&conn, name_of, "p1"), "\u{30ac}");
        assert_eq!(text(&conn, name_of, "p2"), "\u{30ab}\u{3099}");
        let path_of = "SELECT rel_path FROM file_sync_state WHERE page_id = ?";
        assert_eq!(text(&conn, path_of, "p1"), "docs/\u{30ac}.md");
        assert_eq!(text(&conn, path_of, "p2"), "docs/\u{30ab}\u{3099}.md");
        assert_eq!(
            count(
                &conn,
                "SELECT COUNT(*) FROM items WHERE page_id IN ('p1', 'p2')"
            ),
            2
        );
    }

    // 新しいサーバーのデータベースは、開かれない。
    #[test]
    fn a_database_of_a_newer_server_is_refused() {
        let conn = Connection::open_in_memory().unwrap();
        run(&conn, &IdGenerator::default()).unwrap();
        conn.pragma_update(None, "user_version", MIGRATIONS.len() as i64 + 1)
            .unwrap();

        assert!(run(&conn, &IdGenerator::default()).is_err());
    }

    // 途中で失敗したマイグレーションは、版を進めない。
    #[test]
    fn a_migration_that_fails_leaves_the_version_as_it_was() {
        let conn = Connection::open_in_memory().unwrap();
        // A table in the way of the first migration
        conn.execute("CREATE TABLE pages (id TEXT)", []).unwrap();

        assert!(run(&conn, &IdGenerator::default()).is_err());

        assert_eq!(user_version(&conn).unwrap(), 0);
    }
}
