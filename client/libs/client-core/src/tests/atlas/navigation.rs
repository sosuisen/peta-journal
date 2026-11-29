//! Opening an atlas: the map button, the up button and the view a folder opens at.

use super::*;

// index_atlasのページも、アトラスのページも、ほかのページと同じく、名前を題名にする。
#[test]
fn an_index_atlas_page_and_an_atlas_page_are_titled_by_their_names() {
    use crate::screens::page::full_page_title;
    for page in [doc("a/b/", ATLAS_NAME), atlas_doc("a/b/")] {
        assert_eq!(page_title(&page), "index_atlas");
        assert_eq!(full_page_title(&page), "a/b/index_atlas");
    }
    assert_eq!(page_title(&atlas_doc("")), "index_atlas");
}

/// The demotions sent, each the page and whether it may overwrite
fn demotions(h: &Harness) -> Vec<(String, bool)> {
    h.api
        .calls
        .iter()
        .filter_map(|op| match op {
            ApiOp::DemotePage { page_id, overwrite } => Some((page_id.clone(), *overwrite)),
            _ => None,
        })
        .collect()
}

// インデックスページの降格は、確認なしに1つの要求で送られる。
#[test]
fn an_index_page_is_demoted_with_one_request_without_a_question() {
    let mut h = showing(doc("a/b/", "index"));
    h.send(Event::DemoteIndex);

    assert!(!h.ui.iter().any(|op| matches!(op, UiOp::Confirm(_))));
    assert_eq!(demotions(&h), [("a/b/index".to_string(), false)]);
}

// 降格先の名前を別のページが持っていれば、上書きを確認し、承諾後に上書きの降格を送る。
#[test]
fn a_demotion_to_a_taken_name_asks_and_then_overwrites() {
    let mut h = showing(doc("a/b/", "index"));
    h.confirm = true;
    h.api
        .answer_next("DemotePage", Ok(ApiOutput::PageNameTaken("taken".into())));
    h.send(Event::DemoteIndex);

    assert!(h.ui.iter().any(
        |op| matches!(op, UiOp::Confirm(m) if m.starts_with("A page named \"a/b\" already exists"))
    ));
    assert_eq!(
        demotions(&h),
        [
            ("a/b/index".to_string(), false),
            ("a/b/index".to_string(), true)
        ]
    );
    assert_eq!(h.navigations.last().unwrap().url, "/pages/a/b");
}

// 上書きの確認に「いいえ」と答えると、上書きの降格は送られず、ページは移らない。
#[test]
fn a_no_to_overwriting_sends_no_second_demotion() {
    let mut h = showing(doc("a/b/", "index"));
    h.confirm = false;
    h.api
        .answer_next("DemotePage", Ok(ApiOutput::PageNameTaken("taken".into())));
    h.send(Event::DemoteIndex);

    assert_eq!(demotions(&h), [("a/b/index".to_string(), false)]);
    assert!(h.navigations.is_empty());
}

// サーバーが降格を断ると、理由が出て、ページは移らない。
#[test]
fn a_refused_demotion_is_told_and_the_page_stays() {
    let mut h = showing(doc("a/b/", "index"));
    h.api.fail_next("DemotePage", "has child pages");
    h.send(Event::DemoteIndex);

    assert!(h
        .ui
        .iter()
        .any(|op| matches!(op, UiOp::Alert(m) if m == "has child pages")));
    assert!(h.navigations.is_empty());
}

// アトラスの上へボタンは、一つ上のフォルダのindexを、ページとして開く。フォルダのカードと同じである。
#[test]
fn the_up_button_of_an_atlas_opens_the_index_of_the_folder_above() {
    let mut h = showing(atlas_doc("a/b/"));
    h.send(Event::AtlasUp);

    assert_eq!(h.navigations.len(), 1);
    assert_eq!(h.navigations[0].url, "/pages/a/index");
}

// 最上位のフォルダの上へボタンは、ルートのindexを開く。
#[test]
fn the_up_button_of_a_top_folder_opens_the_root_index() {
    let mut h = showing(atlas_doc("a/"));
    h.send(Event::AtlasUp);

    assert_eq!(h.navigations.len(), 1);
    assert_eq!(h.navigations[0].url, "/pages/index");
}

// ルートのアトラスには上のディレクトリがなく、上へボタンでは遷移しない。
#[test]
fn the_root_atlas_has_no_directory_above() {
    let mut h = showing(atlas_doc(""));
    h.send(Event::AtlasUp);

    assert!(h.navigations.is_empty());
}

// atlasのないindex_atlasのページでは、上へボタンは何もしない。名前ではアトラスにならないからである。
#[test]
fn the_up_button_does_nothing_on_a_page_that_is_no_atlas() {
    let mut h = showing(doc("a/b/", ATLAS_NAME));
    h.send(Event::AtlasUp);

    assert!(h.navigations.is_empty());
}

// アトラスの上へボタンが開くのは、一つ上のフォルダのindexのページである。最上位のフォルダでは、ルートのindexである。
#[test]
fn the_up_button_goes_to_the_index_of_the_folder_above() {
    use crate::screens::atlas::parent_index_path;
    assert_eq!(parent_index_path("a/b/"), "a/index");
    assert_eq!(parent_index_path("a/"), "index");
}

// 上へボタンには一つ上のディレクトリ名が表示される。最上位ディレクトリでは "(root)/" である。
#[test]
fn the_up_button_names_the_directory_above() {
    use crate::screens::atlas::parent_dir_label;
    assert_eq!(parent_dir_label("a/b/"), "a/");
    assert_eq!(parent_dir_label("a/b/c/"), "a/b/");
    assert_eq!(parent_dir_label("a/"), "(root)/");
}
