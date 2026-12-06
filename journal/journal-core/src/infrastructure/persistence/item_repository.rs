//! Item persistence.

use std::collections::BTreeMap;

use std::sync::Arc;

use anyhow::Context;
use hmtid::Hmtid;
use rusqlite::{params, Connection, OptionalExtension, Row};

use crate::domain::model::{Item, ItemPatch, ItemPlacement};
use crate::error::AppError;

use super::db::{placeholders, Db};
use super::page_repository::parse;

/// Not in the index alphabet, so a parked index never equals a real one.
const PARKED_IDX_PREFIX: &str = "~";

/// An index no real item holds, for an item that is to be arranged.
pub fn parked_idx(id: &Hmtid) -> String {
    format!("{PARKED_IDX_PREFIX}{id}")
}

/// The item columns `map_item` reads, joined with the page columns an item carries.
const SELECT_ITEMS: &str =
    "SELECT b.id, b.page_id, b.parent_id, b.created_date, b.modified_date, b.idx, b.level, b.body, b.collapsed, b.transclude_item_id, \
     p.dir_path, p.name, p.type \
     FROM items b JOIN pages p ON b.page_id = p.id ";

/// Leaves out the items that have a value for a property. A value is a row in one of the two
/// tables: `properties` for one value, and `property_list_items` for a list.
const WITHOUT_ITEM_PROPERTY: &str = "AND NOT EXISTS (\
       SELECT 1 FROM properties pr \
       WHERE pr.target_type = 'item' AND pr.target_id = b.id AND pr.key = ?) \
     AND NOT EXISTS (\
       SELECT 1 FROM property_list_items pl \
       WHERE pl.target_type = 'item' AND pl.target_id = b.id AND pl.key = ?) ";

/// An item and all its descendants, by a recursive query on parent_id, in page order.
const SELECT_ITEM_WITH_DESCENDANTS: &str = "WITH RECURSIVE descendants AS (\
       SELECT i.* FROM items i WHERE i.id = ? \
       UNION ALL \
       SELECT i.* FROM items i JOIN descendants d ON i.parent_id = d.id\
     ) \
     SELECT b.id, b.page_id, b.parent_id, b.created_date, b.modified_date, b.idx, b.level, b.body, b.collapsed, b.transclude_item_id, \
     p.dir_path, p.name, p.type \
     FROM descendants b JOIN pages p ON b.page_id = p.id ORDER BY b.idx";

/// The record of an item the user deleted here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Deletion {
    /// When the item was deleted.
    pub date: i64,
    /// The date the item had when it was deleted. A server before schema version 11 did not
    /// record it.
    pub item_date: Option<i64>,
}

#[derive(Debug, Clone)]
pub struct ItemRepository {
    db: Arc<Db>,
}

fn map_item(conn: &Connection, row: &Row<'_>) -> rusqlite::Result<Item> {
    let id: String = row.get(0)?;
    let page_id: String = row.get(1)?;
    let parent: Option<String> = row.get(2)?;
    let transclude: Option<String> = row.get(9)?;
    let collapsed: i64 = row.get(8)?;
    Ok(Item {
        id: parse(&id)?,
        page_id: parse(&page_id)?,
        parent_item_id: parent.as_deref().map(parse).transpose()?,
        dir_path: row.get(10)?,
        name: row.get(11)?,
        item_type: row.get(12)?,
        created_date: row.get(3)?,
        modified_date: row.get(4)?,
        idx: row.get(5)?,
        level: row.get(6)?,
        body: row.get(7)?,
        collapsed: collapsed != 0,
        types: load_types(conn, &id)?,
        transclude_item_id: transclude.as_deref().map(parse).transpose()?,
    })
}

fn load_types(conn: &Connection, item_id: &str) -> rusqlite::Result<Vec<String>> {
    let mut stmt = conn.prepare_cached("SELECT type FROM item_types WHERE item_id = ?")?;
    let rows = stmt.query_map([item_id], |r| r.get::<_, String>(0))?;
    rows.collect()
}

fn delete_types(conn: &Connection, item_id: &str) -> rusqlite::Result<()> {
    conn.execute("DELETE FROM item_types WHERE item_id = ?", [item_id])?;
    Ok(())
}

fn insert_type(conn: &Connection, id: &Hmtid, item_type: &str) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT OR IGNORE INTO item_types (item_id, type) VALUES (?, ?)",
        params![id.as_str(), item_type],
    )?;
    Ok(())
}

impl ItemRepository {
    pub fn new(db: Arc<Db>) -> ItemRepository {
        ItemRepository { db }
    }

    /// The database, for a service that runs several repository calls in one transaction.
    pub fn db(&self) -> &Db {
        &self.db
    }

    /// Runs a query whose result rows are items in the shape of `SELECT_ITEMS`.
    fn query_items(
        &self,
        sql: &str,
        params: &[&dyn rusqlite::ToSql],
    ) -> Result<Vec<Item>, AppError> {
        query_items_in(&*self.db.conn()?, sql, params)
    }

    pub fn find_by_id(&self, id: &Hmtid) -> Result<Option<Item>, AppError> {
        Self::find_by_id_in(&*self.db.conn()?, id)
    }

    pub fn find_by_id_in(conn: &Connection, id: &Hmtid) -> Result<Option<Item>, AppError> {
        Ok(query_items_in(
            conn,
            &format!("{SELECT_ITEMS}WHERE b.id = ?"),
            &[&id.as_str()],
        )?
        .into_iter()
        .next())
    }

    pub fn find_by_page_id(&self, page_id: &Hmtid) -> Result<Vec<Item>, AppError> {
        Self::find_by_page_id_in(&*self.db.conn()?, page_id)
    }

    pub fn find_by_page_id_in(conn: &Connection, page_id: &Hmtid) -> Result<Vec<Item>, AppError> {
        query_items_in(
            conn,
            &format!("{SELECT_ITEMS}WHERE b.page_id = ? ORDER BY b.idx"),
            &[&page_id.as_str()],
        )
    }

    /// The items whose body may hold a wikilink to the path: `[[path]]`, `[[path#id]]` or
    /// `[[path|label]]`. LIKE ignores the case of ASCII letters, as page paths are matched.
    /// The caller checks the parsed links, since `[[path/more]]` matches too.
    pub fn find_by_body_containing_link_to(&self, path: &str) -> Result<Vec<Item>, AppError> {
        let escaped = path
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_");
        let pattern = format!("%[[{escaped}%");
        self.query_items(
            &format!("{SELECT_ITEMS}WHERE b.body LIKE ? ESCAPE '\\'"),
            &[&pattern],
        )
    }

    /// The items whose body has the path of a file in `assets/`. The caller checks the links.
    pub fn find_by_body_containing_asset_path(&self) -> Result<Vec<Item>, AppError> {
        self.query_items(
            &format!("{SELECT_ITEMS}WHERE b.body LIKE '%../assets/%'"),
            &[],
        )
    }

    /// The items of the given types, newest first. With `without_property`, the items that
    /// have a value for that property are left out: the tasks that are not done are the tasks
    /// without `end`. They are left out here and not by the caller, because most tasks are done.
    pub fn find_by_types(
        &self,
        types: &[String],
        without_property: Option<&str>,
    ) -> Result<Vec<Item>, AppError> {
        if types.is_empty() {
            return Ok(Vec::new());
        }
        let mut params: Vec<&dyn rusqlite::ToSql> =
            types.iter().map(|t| t as &dyn rusqlite::ToSql).collect();
        let mut without = "";
        if let Some(key) = &without_property {
            without = WITHOUT_ITEM_PROPERTY;
            params.extend([key as &dyn rusqlite::ToSql, key]);
        }
        let sql = format!(
            "{SELECT_ITEMS}WHERE b.id IN (SELECT item_id FROM item_types WHERE type IN ({})) \
             {without}ORDER BY b.created_date DESC",
            placeholders(types.len())
        );
        self.query_items(&sql, &params)
    }

    /// All items that transclude the given source item.
    pub fn find_transcluders(&self, source_item_id: &Hmtid) -> Result<Vec<Item>, AppError> {
        Self::find_transcluders_in(&*self.db.conn()?, source_item_id)
    }

    pub fn find_transcluders_in(
        conn: &Connection,
        source_item_id: &Hmtid,
    ) -> Result<Vec<Item>, AppError> {
        query_items_in(
            conn,
            &format!("{SELECT_ITEMS}WHERE b.transclude_item_id = ?"),
            &[&source_item_id.as_str()],
        )
    }

    /// An item and all its descendants, using a recursive query on parent_id.
    pub fn find_item_with_descendants(&self, item_id: &Hmtid) -> Result<Vec<Item>, AppError> {
        Self::find_item_with_descendants_in(&*self.db.conn()?, item_id)
    }

    pub fn find_item_with_descendants_in(
        conn: &Connection,
        item_id: &Hmtid,
    ) -> Result<Vec<Item>, AppError> {
        query_items_in(conn, SELECT_ITEM_WITH_DESCENDANTS, &[&item_id.as_str()])
    }

    /// Inserts or updates an item on the given connection, as part of a larger transaction.
    pub fn save_in(tx: &Connection, item: &Item) -> Result<(), AppError> {
        let parent = item.parent_item_id.as_ref().map(|p| p.to_string());
        let transclude = item.transclude_item_id.as_ref().map(|p| p.to_string());
        tx.execute(
            "INSERT INTO items (id, page_id, parent_id, created_date, modified_date, idx, level, body, collapsed, transclude_item_id) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?) \
             ON CONFLICT(id) DO UPDATE SET page_id=?, parent_id=?, modified_date=?, idx=?, level=?, body=?, collapsed=?, transclude_item_id=?",
            params![
                item.id.as_str(),
                item.page_id.as_str(),
                parent,
                item.created_date,
                item.modified_date,
                item.idx,
                item.level,
                item.body,
                item.collapsed as i64,
                transclude,
                item.page_id.as_str(),
                parent,
                item.modified_date,
                item.idx,
                item.level,
                item.body,
                item.collapsed as i64,
                transclude,
            ],
        )
        .with_context(|| format!("Failed to save item: {}", item.id))?;
        delete_types(tx, item.id.as_str())?;
        for t in &item.types {
            insert_type(tx, &item.id, t)?;
        }
        Ok(())
    }

    /// Writes only the fields set in the patch, on the given connection, as part of a larger
    /// transaction. Returns whether the item exists.
    pub fn patch_in(tx: &Connection, id: &Hmtid, patch: &ItemPatch) -> Result<bool, AppError> {
        let found = patch_columns(tx, id, patch)?;
        if found {
            patch_types(tx, id, patch)?;
        }
        Ok(found)
    }

    /// Writes the body of the item, when it says the same as the one before, as when a file
    /// it links to got a new name. Why not `patch_in`: the item was not edited, so its modified date stays, and
    /// so do its types.
    pub fn rewrite_body_in(tx: &Connection, item: &Item) -> Result<(), AppError> {
        tx.execute(
            "UPDATE items SET body = ? WHERE id = ?",
            params![item.body, item.id.as_str()],
        )?;
        Ok(())
    }

    /// Adds delta to the level of every given item, on the given connection, as part of a
    /// larger transaction. A level never goes below 1.
    pub fn shift_levels_in(
        tx: &Connection,
        ids: &[Hmtid],
        delta: i32,
        modified_date: i64,
    ) -> Result<(), AppError> {
        let mut stmt = tx.prepare(
            "UPDATE items SET level = MAX(1, level + ?), modified_date = ? WHERE id = ?",
        )?;
        for id in ids {
            stmt.execute(params![delta, modified_date, id.as_str()])?;
        }
        Ok(())
    }

    /// Moves items to their new places on a page, on the given connection, as part of a larger
    /// transaction.
    pub fn move_items_in(
        tx: &Connection,
        target_page_id: &Hmtid,
        placements: &[ItemPlacement],
        level_delta: i32,
        modified_date: i64,
    ) -> Result<(), AppError> {
        // (page_id, idx) is unique and checked per statement. A moving item may take the index
        // that another moving item still holds, so all of them leave their index first.
        {
            let mut stmt = tx.prepare("UPDATE items SET idx = ? WHERE id = ?")?;
            for p in placements {
                let n = stmt.execute(params![parked_idx(&p.item_id), p.item_id.as_str()])?;
                if n == 0 {
                    return Err(AppError::bad_request(format!(
                        "Item not found: {}",
                        p.item_id
                    )));
                }
            }
        }
        {
            let mut stmt = tx.prepare(
                "UPDATE items SET page_id = ?, parent_id = NULL, idx = ?, level = MAX(1, level + ?), \
                 modified_date = ? WHERE id = ?",
            )?;
            for p in placements {
                stmt.execute(params![
                    target_page_id.as_str(),
                    p.idx,
                    level_delta,
                    modified_date,
                    p.item_id.as_str()
                ])
                .with_context(|| {
                    format!(
                        "Failed to move item {} to page: {target_page_id}",
                        p.item_id
                    )
                })?;
            }
        }
        Ok(())
    }

    /// `arrange` on the given connection, as part of a larger transaction.
    pub fn arrange_in(
        tx: &Connection,
        page_id: &Hmtid,
        rows: &[(Hmtid, String, i32)],
    ) -> Result<(), AppError> {
        // (page_id, idx) is unique and checked per statement, as in `move_items`
        {
            let mut stmt = tx.prepare("UPDATE items SET idx = ? WHERE id = ?")?;
            for (id, _, _) in rows {
                stmt.execute(params![parked_idx(id), id.as_str()])?;
            }
        }
        {
            let mut stmt = tx.prepare(
                "UPDATE items SET idx = ?, level = ?, parent_id = NULL WHERE id = ? AND page_id = ?",
            )?;
            for (id, idx, level) in rows {
                stmt.execute(params![idx, level, id.as_str(), page_id.as_str()])?;
            }
        }
        Ok(())
    }

    /// The date each item of the page had when the file of the page last held it, as this
    /// device knows: it wrote the item to the file with that date, or took it in from the
    /// file. An item that is not here was never in the file as this device knows (#1721).
    pub fn find_in_file_dates_in(
        conn: &Connection,
        page_id: &Hmtid,
    ) -> Result<BTreeMap<String, i64>, AppError> {
        let mut stmt = conn.prepare(
            "SELECT id, in_file_date FROM items WHERE page_id = ? AND in_file_date IS NOT NULL",
        )?;
        let rows = stmt.query_map([page_id.as_str()], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// The date the item had when a file of its page last held it, as this device knows.
    pub fn in_file_date_in(conn: &Connection, id: &Hmtid) -> Result<Option<i64>, AppError> {
        let mut stmt = conn.prepare_cached("SELECT in_file_date FROM items WHERE id = ?")?;
        let date = stmt.query_row([id.as_str()], |r| r.get(0)).optional()?;
        Ok(date.flatten())
    }

    /// Remembers that the file of the page holds the item as it was at the date. A row that
    /// says so already is not written again. Returns the number of rows written.
    pub fn mark_in_file_in(conn: &Connection, id: &Hmtid, date: i64) -> Result<usize, AppError> {
        let mut stmt = conn.prepare_cached(
            "UPDATE items SET in_file_date = ?1 WHERE id = ?2 AND in_file_date IS NOT ?1",
        )?;
        Ok(stmt.execute(params![date, id.as_str()])?)
    }

    /// The items among the given ones that the file of the page is not known to hold as they
    /// are, with their dates: what a file written from the items has to be marked with. Reads
    /// only, so that a file that changes nothing takes no write lock.
    pub fn not_in_file_yet(
        &self,
        page_id: &Hmtid,
        items: &[Item],
    ) -> Result<Vec<(Hmtid, i64)>, AppError> {
        let conn = self.db().conn()?;
        let known = ItemRepository::find_in_file_dates_in(&conn, page_id)?;
        Ok(items
            .iter()
            .filter(|i| known.get(i.id.as_str()) != Some(&i.modified_date))
            .map(|i| (i.id.clone(), i.modified_date))
            .collect())
    }

    /// Remembers that the file of the page holds the items as they were at the dates given.
    pub fn mark_in_file(&self, in_file: &[(Hmtid, i64)]) -> Result<(), AppError> {
        if in_file.is_empty() {
            return Ok(());
        }
        let mut conn = self.db().conn()?;
        let tx = conn.immediate()?;
        for (id, date) in in_file {
            ItemRepository::mark_in_file_in(&tx, id, *date)?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Deletes an item on the given connection, as part of a larger transaction.
    pub fn delete_in(tx: &Connection, id: &Hmtid) -> Result<(), AppError> {
        // Foreign keys are not enforced on these connections, so the types are removed by hand
        delete_types(tx, id.as_str())?;
        tx.execute("DELETE FROM items WHERE id = ?", [id.as_str()])?;
        Ok(())
    }

    /// Gives an item a new index on the given connection, as part of a larger transaction.
    /// Remembers that the user deleted the item here, for the files that still hold it.
    /// `item_date` is the date the item had then: a file that holds the item with a later
    /// date holds an edit the user did not see when deleting it (ADR 105).
    pub fn record_deleted_in(
        conn: &Connection,
        id: &Hmtid,
        date: i64,
        item_date: i64,
    ) -> Result<(), AppError> {
        conn.execute(
            "INSERT OR REPLACE INTO deleted_items (id, deleted_date, item_modified_date) \
             VALUES (?, ?, ?)",
            params![id.as_str(), date, item_date],
        )?;
        Ok(())
    }

    /// Forgets that the user deleted the item here, as the item is made again.
    pub fn forget_deleted_in(conn: &Connection, id: &Hmtid) -> Result<(), AppError> {
        conn.execute("DELETE FROM deleted_items WHERE id = ?", [id.as_str()])?;
        Ok(())
    }

    /// When the user deleted the item here, if so.
    pub fn deleted_date_in(conn: &Connection, id: &Hmtid) -> Result<Option<i64>, AppError> {
        Ok(Self::deletion_in(conn, id)?.map(|deletion| deletion.date))
    }

    /// The record of the user deleting the item here, if so.
    pub fn deletion_in(conn: &Connection, id: &Hmtid) -> Result<Option<Deletion>, AppError> {
        let deletion = conn
            .query_row(
                "SELECT deleted_date, item_modified_date FROM deleted_items WHERE id = ?",
                [id.as_str()],
                |r| {
                    Ok(Deletion {
                        date: r.get(0)?,
                        item_date: r.get(1)?,
                    })
                },
            )
            .optional()?;
        Ok(deletion)
    }

    /// Gives an item a new modified date, for a change kept outside the item row.
    pub fn touch_in(
        conn: &Connection,
        item_id: &Hmtid,
        modified_date: i64,
    ) -> Result<(), AppError> {
        conn.execute(
            "UPDATE items SET modified_date = ? WHERE id = ?",
            params![modified_date, item_id.as_str()],
        )?;
        Ok(())
    }

    pub fn update_index_in(
        conn: &Connection,
        item_id: &Hmtid,
        new_idx: &str,
    ) -> Result<(), AppError> {
        conn.execute(
            "UPDATE items SET idx = ? WHERE id = ?",
            params![new_idx, item_id.as_str()],
        )?;
        Ok(())
    }

    /// Recalculates the parents of a page's items on the given connection, as part of a
    /// larger transaction.
    pub fn recalculate_parent_ids_in(tx: &Connection, page_id: &Hmtid) -> Result<(), AppError> {
        let items: Vec<(String, i32)> = {
            let mut stmt =
                tx.prepare("SELECT id, level FROM items WHERE page_id = ? ORDER BY idx")?;
            let rows = stmt.query_map([page_id.as_str()], |r| Ok((r.get(0)?, r.get(1)?)))?;
            rows.collect::<Result<_, _>>()?
        };
        {
            let mut update = tx.prepare("UPDATE items SET parent_id = ? WHERE id = ?")?;
            // The parent of an item is the nearest item above it with a smaller level
            for i in 0..items.len() {
                let level = items[i].1;
                let mut parent: Option<&str> = None;
                if level > 1 {
                    for j in (0..i).rev() {
                        if items[j].1 < level {
                            parent = Some(&items[j].0);
                            break;
                        }
                    }
                }
                update.execute(params![parent, items[i].0])?;
            }
        }
        Ok(())
    }
}

/// Runs a query whose result rows are items in the shape of `SELECT_ITEMS`.
fn query_items_in(
    conn: &Connection,
    sql: &str,
    params: &[&dyn rusqlite::ToSql],
) -> Result<Vec<Item>, AppError> {
    let mut stmt = conn.prepare(sql)?;
    let mut rows = stmt.query(params)?;
    let mut items = Vec::new();
    while let Some(row) = rows.next()? {
        items.push(map_item(conn, row)?);
    }
    Ok(items)
}

fn patch_columns(conn: &Connection, id: &Hmtid, patch: &ItemPatch) -> rusqlite::Result<bool> {
    let mut sql = String::from("UPDATE items SET modified_date = ?");
    let mut values: Vec<Box<dyn rusqlite::ToSql>> = vec![Box::new(patch.modified_date)];
    if patch.changes_body() {
        sql.push_str(", body = ?");
        values.push(Box::new(patch.body.clone().unwrap_or_default()));
    }
    if let Some(level) = patch.level {
        sql.push_str(", level = ?");
        values.push(Box::new(level));
    }
    if let Some(collapsed) = patch.collapsed {
        sql.push_str(", collapsed = ?");
        values.push(Box::new(collapsed as i64));
    }
    sql.push_str(" WHERE id = ?");
    values.push(Box::new(id.to_string()));
    let refs: Vec<&dyn rusqlite::ToSql> = values.iter().map(|v| v.as_ref()).collect();
    Ok(conn.execute(&sql, refs.as_slice())? > 0)
}

fn patch_types(conn: &Connection, id: &Hmtid, patch: &ItemPatch) -> rusqlite::Result<()> {
    if patch.changes_body() {
        conn.execute(
            "DELETE FROM item_types WHERE item_id = ? AND type <> ?",
            params![id.as_str(), ItemPatch::TASK_TYPE],
        )?;
        for t in patch.body_types.iter().flatten() {
            insert_type(conn, id, t)?;
        }
    }
    match patch.task {
        Some(true) => insert_type(conn, id, ItemPatch::TASK_TYPE)?,
        Some(false) => {
            conn.execute(
                "DELETE FROM item_types WHERE item_id = ? AND type = ?",
                params![id.as_str(), ItemPatch::TASK_TYPE],
            )?;
        }
        None => {}
    }
    Ok(())
}
