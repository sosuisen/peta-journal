//! A device with an empty database takes in a folder that another device filled: the pages it
//! makes on its own before the files come, the index pages and the tag pages, keep the dates
//! of the files, and the files stay as they are (#1322).

use std::path::Path;

use journal_core::domain::model::ItemPosition;

use crate::common::devices::{Device, INDEX};

const ROOT_INDEX: &str = "docs/index.md";
const PAGE: &str = "docs/d/a.md";
const TAG_PAGE: &str = "docs/tags/sample.md";
const TAG_INDEX: &str = "docs/tags/index.md";

/// A device whose folder holds the root index, the index of `d/`, the page `d/a` and the
/// page of the tag `sample`, which an item of `d/a` uses
fn device_with_a_tag(dir: &Path) -> Device {
    let a = Device::new(dir);
    let page = a.doc("a");
    a.core
        .item_service
        .create_item(&page, &ItemPosition::Last, 1, "x #sample", None)
        .unwrap();
    a.export();
    a
}

/// The files that the new device wrote differently from the device that made them
fn changed(new: &Device, from: &Device, rel_paths: &[&str]) -> Vec<String> {
    rel_paths
        .iter()
        .filter(|rel_path| new.file(rel_path) != from.file(rel_path))
        .map(|rel_path| format!("{rel_path}:\n{}", new.file(rel_path)))
        .collect()
}

// 空のDBで既存のフォルダーを取り込んでも、インデックスとタグのページのファイルは、作成日時も更新日時も変わらない。
#[test]
fn an_empty_database_takes_in_the_index_and_tag_pages_without_changing_their_files() {
    let dir = tempfile::tempdir().unwrap();
    let a = device_with_a_tag(&dir.path().join("a"));

    let b = Device::new_on_the_folder_of(&dir.path().join("b"), &a);
    b.scan();

    let files = [ROOT_INDEX, INDEX, PAGE, TAG_INDEX, TAG_PAGE];
    assert_eq!(changed(&b, &a, &files), Vec::<String>::new());
}
