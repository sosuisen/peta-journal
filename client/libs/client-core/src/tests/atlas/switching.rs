//! The switch of an atlas page between its outline and its atlas (ADR 093): a page is an atlas
//! when its `atlas` property is true, and the browser keeps which side each page was seen at.

use super::*;
use crate::view::{AtlasSwitch, ScreenView};
use std::collections::HashMap;

/// A doc page whose `atlas` property is true
fn atlas_page(dir_path: &str, name: &str) -> Page {
    Page {
        name: name.into(),
        id: format!("{dir_path}{name}"),
        ..atlas_doc(dir_path)
    }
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

// atlasのないページと、atlasがfalseのページは、名前がアトラスのページと同じでも、切り替えボタンを持たない。
#[test]
fn a_page_without_atlas_true_has_no_switch_whatever_its_name() {
    let mut not_true = doc("a/b/", "sample");
    not_true.properties.insert("atlas".into(), "false".into());

    for page in [doc("a/b/", ATLAS_NAME), doc("a/b/", "index"), not_true] {
        assert_eq!(switch(&showing(page)), AtlasSwitch::NoAtlas);
    }
}

/// The views of the pages that the shell was told to keep last
fn kept_views(h: &Harness) -> Option<HashMap<String, SavedView>> {
    h.ui.iter().rev().find_map(|op| match op {
        UiOp::SaveViews(views) => Some(views.clone()),
        _ => None,
    })
}

// アトラスのページの切り替えボタンは、別のページへ移らずに、同じページをアトラスとして描き、そのページの`view: atlas`を記録させる。
#[test]
fn the_switch_draws_the_same_page_as_an_atlas_and_keeps_its_view() {
    let mut h = showing(atlas_page("a/b/", "sample"));

    h.send(Event::ToggleAtlas);

    assert_eq!(switch(&h), AtlasSwitch::Atlas);
    assert!(h.navigations.is_empty());
    assert_eq!(
        kept_views(&h),
        Some(HashMap::from([(
            "a/b/sample".to_string(),
            SavedView::Atlas
        )]))
    );
}

// アトラスとして描いているページの切り替えボタンは、同じページをアウトラインに戻し、そのページのviewの記録を消させる。
#[test]
fn the_switch_of_an_atlas_shows_its_outline_again_and_drops_its_view() {
    let mut h = showing(atlas_page("a/b/", "sample"));
    h.send(Event::ToggleAtlas);

    h.send(Event::ToggleAtlas);

    assert_eq!(switch(&h), AtlasSwitch::Outline);
    assert!(h.navigations.is_empty());
    assert_eq!(kept_views(&h), Some(HashMap::new()));
}

// アトラスでないページでは、indexのページでも、切り替えは何もしない。
#[test]
fn the_switch_does_nothing_on_a_page_that_is_no_atlas() {
    for page in [
        doc("a/b/", "index"),
        doc("", "index"),
        doc("a/b/", ATLAS_NAME),
    ] {
        let mut h = showing(page);

        h.send(Event::ToggleAtlas);

        assert_eq!(switch(&h), AtlasSwitch::NoAtlas);
        assert!(h.navigations.is_empty());
        assert_eq!(kept_views(&h), None);
    }
}

// シェルが記録していた`view: atlas`を戻すと、そのページはアトラスとして描かれる。ほかのアトラスのページは、アウトラインのままである。
#[test]
fn a_page_whose_view_the_shell_kept_shows_as_an_atlas() {
    let mut h = showing(atlas_page("a/b/", "sample"));

    h.send(Event::SavedViewsRestored(HashMap::from([(
        "a/b/sample".to_string(),
        SavedView::Atlas,
    )])));

    assert_eq!(switch(&h), AtlasSwitch::Atlas);
    assert_eq!(
        switch(&showing(atlas_page("a/b/", "other"))),
        AtlasSwitch::Outline
    );
}

// アトラスのページと同じ名前でも、atlasのないページは、カードを描かない。名前ではアトラスにならないからである。
#[test]
fn a_page_named_as_an_atlas_without_the_property_draws_no_card() {
    let mut h = showing(doc("a/b/", ATLAS_NAME));
    h.model.sidebar.index_pages = vec![child("a")];
    let items = vec![card_item("a", 1, Some("0,0,0,40"))];
    let _ = crate::ops::steps::set_items(&mut h.model, items);

    assert!(crate::screens::atlas::cards(&h.model).is_empty());
    assert!(crate::screens::atlas::unplaced(&h.model).is_empty());
}

// 「このページをアトラスにする」は、ページに`atlas: true`を付け、`view: atlas`を記録させるので、すぐにアトラスとして描かれる。
#[test]
fn making_a_page_an_atlas_sets_atlas_true_and_draws_it_as_an_atlas_at_once() {
    let mut h = showing(doc("a/b/", "sample"));

    h.send(Event::MakeAtlas);

    assert!(h.api.calls.iter().any(|op| matches!(
        op,
        ApiOp::UpsertPageProperty { page_id, key, value_type, value }
            if page_id == "a/b/sample" && key == "atlas" && value_type == "checkbox" && value == "true"
    )));
    assert_eq!(switch(&h), AtlasSwitch::Atlas);
    assert_eq!(
        kept_views(&h),
        Some(HashMap::from([(
            "a/b/sample".to_string(),
            SavedView::Atlas
        )]))
    );
}

// 「このアトラスをページに戻す」は、ページの`atlas`を消し、`view: atlas`の記録を消させるので、すぐにアウトラインとして描かれる。
#[test]
fn turning_an_atlas_back_into_a_page_drops_atlas_and_its_view() {
    let mut h = showing_atlas(atlas_page("a/b/", "sample"));

    h.send(Event::TurnAtlasIntoPage);

    assert!(h.api.calls.iter().any(|op| matches!(
        op,
        ApiOp::DeletePageProperty { page_id, key } if page_id == "a/b/sample" && key == "atlas"
    )));
    assert_eq!(switch(&h), AtlasSwitch::NoAtlas);
    assert_eq!(kept_views(&h), Some(HashMap::new()));
}

// プロパティの欄で手で`atlas: true`を足しても、viewの記録は変わらない。ページはアウトラインのままで、切り替えボタンが出る。
#[test]
fn atlas_true_set_by_hand_keeps_the_outline_and_shows_the_switch() {
    let mut h = showing(doc("a/b/", "sample"));

    h.send(Event::SetPageProperty {
        key: "atlas".into(),
        value_type: "checkbox".into(),
        value: "true".into(),
    });

    assert_eq!(switch(&h), AtlasSwitch::Outline);
    assert_eq!(kept_views(&h), None);
}

// atlasがtrueでないページを開くと、そのページのviewの記録は消えて保存される。ほかのページの記録は残る。そのあと手で`atlas: true`を足すと、アウトラインで開く。
#[test]
fn opening_a_page_that_is_no_atlas_drops_its_view_record_and_atlas_true_by_hand_then_shows_its_outline(
) {
    let page = doc("a/b/", "sample");
    let mut h = showing_atlas(page.clone());
    h.model
        .saved_views
        .insert("a/b/other".into(), SavedView::Atlas);

    h.send(Event::PageLoaded {
        page,
        created: false,
    });
    h.send(Event::SetPageProperty {
        key: "atlas".into(),
        value_type: "checkbox".into(),
        value: "true".into(),
    });

    assert_eq!(
        kept_views(&h),
        Some(HashMap::from([("a/b/other".into(), SavedView::Atlas)]))
    );
    assert_eq!(switch(&h), AtlasSwitch::Outline);
}

// atlasがtrueのページを開いても、viewの記録は残る。記録のないページを開いても、保存させない。
#[test]
fn opening_an_atlas_page_keeps_its_view_record_and_a_page_without_a_record_saves_nothing() {
    let atlas = atlas_page("a/b/", "sample");
    let mut h = showing_atlas(atlas.clone());
    h.send(Event::PageLoaded {
        page: atlas,
        created: false,
    });
    let plain = doc("a/b/", "plain");
    let mut other = showing(plain.clone());
    other.send(Event::PageLoaded {
        page: plain,
        created: false,
    });

    assert_eq!(switch(&h), AtlasSwitch::Atlas);
    assert_eq!(kept_views(&h), None);
    assert_eq!(kept_views(&other), None);
}
