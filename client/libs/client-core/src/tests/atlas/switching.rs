//! The switch of an atlas page between its outline and its atlas (ADR 093): a page is an atlas
//! when its `atlas` property is true, and the browser keeps which side each page was seen at.

use super::*;
use crate::view::{AtlasSwitch, ScreenView};

/// A doc page whose `atlas` property is true
fn atlas_page(dir_path: &str, name: &str) -> Page {
    let mut page = doc(dir_path, name);
    page.properties.insert("atlas".into(), "true".into());
    page
}

/// The switch of the shown page
fn switch(h: &Harness) -> AtlasSwitch {
    match h.view().screen {
        ScreenView::Page(Some(p)) => p.atlas,
        _ => panic!("no page"),
    }
}

// atlasがtrueのページは、viewの記録がなければ、切り替えボタンを持つアウトラインとして開く。
#[test]
fn an_atlas_page_without_a_view_record_shows_its_outline_with_the_switch() {
    let h = showing(atlas_page("a/b/", "sample"));

    assert_eq!(switch(&h), AtlasSwitch::Outline);
}

// atlasのないページと、atlasがfalseのページは、名前がindex_atlasでも、切り替えボタンを持たない。
#[test]
fn a_page_without_atlas_true_has_no_switch_whatever_its_name() {
    let mut not_true = doc("a/b/", "sample");
    not_true.properties.insert("atlas".into(), "false".into());

    for page in [doc("a/b/", ATLAS_NAME), doc("a/b/", "index"), not_true] {
        assert_eq!(switch(&showing(page)), AtlasSwitch::NoAtlas);
    }
}
