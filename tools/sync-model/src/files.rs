//! The page file (`.md`) and the sync-info file (`.peta/sync/<page>.json`) of ADR 115.
//!
//! The model keeps two axes per item: the body and the position. The position is only the page
//! the item is on; the level and the order within the page are left out.

use std::collections::{BTreeMap, BTreeSet};
use std::hash::{DefaultHasher, Hash, Hasher};

use crate::ids::{Dot, EventId, ItemId, PageId, VersionVector};
use crate::rules::MovedFrom;

/// The line of one item in a page file: its body and its date (the `modified` of the metadata
/// line), which the rules compare in a true conflict.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ItemLine {
    pub body: EventId,
    pub date: u32,
}

impl ItemLine {
    /// The hash of the item, as `items.<id>.hash` of the sync-info file.
    pub fn hash(&self) -> u64 {
        hash_of(self)
    }
}

/// What a page file holds, as the rules read it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PageContent {
    pub page: PageId,
    pub items: BTreeMap<ItemId, ItemLine>,
}

impl PageContent {
    /// The hash of the page file, as `md_hash` of the sync-info file.
    pub fn hash(&self) -> u64 {
        hash_of(self)
    }
}

/// A page file. `history` is the ghost record: the user events this version holds. The rules
/// never read it; only the properties do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageFile {
    pub content: PageContent,
    pub history: BTreeSet<EventId>,
}

/// The dots of one item in a sync-info file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ItemDots {
    pub hash: u64,
    pub body: Dot,
    pub position: Dot,
    /// The date of the body's dot (`DateSource::DotDate`).
    pub body_date: u32,
    /// The date of the position's dot (`DateSource::DotDate`).
    pub position_date: u32,
}

/// A sync-info file (ADR 115, decision 2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyncFile {
    pub page: PageId,
    pub md_hash: u64,
    pub prev_md_hash: Option<u64>,
    pub dot: Dot,
    pub version_vector: VersionVector,
    pub items: BTreeMap<ItemId, ItemDots>,
    /// `MoveRule::SourceVector`: per item moved to this page, the page it left and the mover's
    /// vector of that page. Empty under the other rules.
    pub moved_from: BTreeMap<ItemId, MovedFrom>,
}

/// A file of the work folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum File {
    Page(PageFile),
    Sync(SyncFile),
}

impl File {
    /// The page the file belongs to.
    pub fn page(&self) -> PageId {
        match self {
            File::Page(file) => file.content.page,
            File::Sync(file) => file.page,
        }
    }
}

pub fn page_file_name(page: PageId) -> String {
    format!("{}.md", page.0)
}

pub fn sync_file_name(page: PageId) -> String {
    format!(".peta/sync/{}.json", page.0)
}

// DefaultHasher::new() has fixed keys, so the same content gives the same hash on every run
fn hash_of(value: &impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::DeviceName;

    fn content(body: u32) -> PageContent {
        let line = ItemLine {
            body: EventId(body),
            date: body,
        };
        PageContent {
            page: PageId('P'),
            items: BTreeMap::from([(ItemId('X'), line)]),
        }
    }

    // ページのファイルのハッシュは、中身が同じなら同じで、違えば違う。
    #[test]
    fn the_page_hash_follows_the_content() {
        assert_eq!(content(1).hash(), content(1).hash());
        assert_ne!(content(1).hash(), content(2).hash());
        let line = content(1).items[&ItemId('X')];
        assert_ne!(line.hash(), content(2).items[&ItemId('X')].hash());
    }

    // ファイルは、中身の属するページを答える。
    #[test]
    fn a_file_tells_its_page() {
        let page = File::Page(PageFile {
            content: content(1),
            history: BTreeSet::new(),
        });
        let sync = File::Sync(SyncFile {
            page: PageId('Q'),
            md_hash: 0,
            prev_md_hash: None,
            dot: Dot::new(DeviceName('a'), 1),
            version_vector: VersionVector::new(),
            items: BTreeMap::new(),
            moved_from: BTreeMap::new(),
        });
        assert_eq!((page.page(), sync.page()), (PageId('P'), PageId('Q')));
    }

    // ページのファイルと同期情報のファイルの名前は、ページのidから決まる。
    #[test]
    fn the_file_names_come_from_the_page_id() {
        assert_eq!(page_file_name(PageId('P')), "P.md");
        assert_eq!(sync_file_name(PageId('P')), ".peta/sync/P.json");
    }
}
