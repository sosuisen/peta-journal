//! What waits beside the canvas: the pages that no card links to, and the items without a place.

use super::*;
use crate::app::Route;
use crate::model::DocPage;
use crate::view::UnplacedCard;

/// The atlas of `a/b/` that also knows the index page of the folder itself
fn atlas_with_index(pages: Vec<Page>, items: Vec<Item>) -> Harness {
    let mut h = atlas_of(pages, items);
    h.model.sidebar.index_page = Some(doc("a/b/", "index"));
    h
}

/// The ids of the pages that wait to be added
fn not_added(h: &Harness) -> Vec<String> {
    let waiting = h.view().atlas_unplaced.into_iter();
    waiting.filter(|c| !c.added).map(|c| c.id).collect()
}

/// The items that wait for a place
fn no_place(h: &Harness) -> Vec<UnplacedCard> {
    let waiting = h.view().atlas_unplaced.into_iter();
    waiting.filter(|c| c.added).collect()
}

fn waiting(id: &str, label: &str, path: Option<&str>, is_dir: bool) -> UnplacedCard {
    UnplacedCard {
        id: id.into(),
        label: label.into(),
        path: path.map(str::to_string),
        is_dir,
        added: true,
    }
}

// アトラスを開くと、コアはフォルダ自身のindexのページも受け取り、ほかのページより先に、未追加の項目に出す。
#[test]
fn the_index_of_the_folder_itself_waits_to_be_added_before_the_other_pages() {
    let mut h = Harness::new();
    let mut atlas = atlas_doc("a/b/");
    atlas.parent_id = "a/b/index".into();
    h.model
        .saved_views
        .insert(atlas.id.clone(), SavedView::Atlas);
    h.api.answer_next(
        "GetOrCreateDoc",
        Ok(ApiOutput::DocPage(DocPage {
            page: atlas,
            items: vec![],
            created: false,
        })),
    );
    h.api.answer_next(
        "GetPageById",
        Ok(ApiOutput::Page(PageWithItems {
            page: doc("a/b/", "index"),
            ..Default::default()
        })),
    );
    h.api.answer_next(
        "GetChildPages",
        Ok(ApiOutput::Pages(vec![
            child("one"),
            doc("a/b/", ATLAS_NAME),
        ])),
    );
    h.send(Event::Route {
        route: Route::Page {
            name: ATLAS_ID.into(),
            fragment: None,
        },
        today: "2031-01-05".into(),
    });

    assert_eq!(not_added(&h), ["a/b/index", "a/b/one"]);
}

// フォルダのindexを開いたときも、コアはそのindexのページを持つ。
#[test]
fn the_index_of_the_folder_is_kept_when_the_index_itself_is_open() {
    let mut h = Harness::new();
    h.api.answer_next(
        "GetOrCreateDoc",
        Ok(ApiOutput::DocPage(DocPage {
            page: doc("a/b/", "index"),
            items: vec![],
            created: false,
        })),
    );
    h.send(Event::Route {
        route: Route::Page {
            name: "a/b/index".into(),
            fragment: None,
        },
        today: "2031-01-05".into(),
    });

    let kept = h.model.sidebar.index_page.as_ref().map(|p| p.id.as_str());
    assert_eq!(kept, Some("a/b/index"));
}

// 未追加の項目は、どのカードからもリンクされていないページである。フォルダが先で、あとは一覧の並びである。
#[test]
fn the_pages_that_no_card_links_to_wait_to_be_added() {
    let h = atlas_of(
        vec![child("two"), child("one"), doc("a/b/c/", "index")],
        vec![card_item("two", 1, Some("1,2,0,40"))],
    );

    assert_eq!(not_added(&h), ["a/b/c/index", "a/b/one"]);
    let folder = h.view().atlas_unplaced.remove(0);
    assert_eq!(
        (folder.label.as_str(), folder.path.as_deref(), folder.is_dir),
        ("c/", Some("a/b/c/index"), true)
    );
}

// ページカードの項目に`atlas_bounds`がなければ、そのページは、座標のない項目ではなく、未追加の項目（Pages）に出る。ページカードは、いつもPagesに戻るためである。同じページが2つのグループに出ることはない。
#[test]
fn a_page_whose_card_has_no_bounds_waits_among_the_pages_and_not_unplaced() {
    let h = atlas_with(&[("one", None)]);

    assert_eq!(not_added(&h), ["a/b/one"]);
    assert!(no_place(&h).is_empty());
}

// 親の項目だけからリンクされているページも、リンクされている。未追加の項目に出ない。
#[test]
fn a_page_that_only_a_parent_links_to_does_not_wait_to_be_added() {
    let h = atlas_of(
        vec![child("one"), child("two")],
        vec![
            card_item("one", 1, None),
            card_item("two", 2, Some("1,2,0,40")),
        ],
    );

    assert!(not_added(&h).is_empty());
}

// コールアウトの本文のリンクは、カードのリンクではない。そのページは未追加の項目に出る。
#[test]
fn a_page_that_only_a_callout_names_waits_to_be_added() {
    let h = atlas_of(
        vec![child("one")],
        vec![atlas_item(
            "c",
            1,
            "[[a/b/one]]",
            &[("atlas_type", "callout"), ("atlas_bounds", "1,2,0,40")],
        )],
    );

    assert_eq!(not_added(&h), ["a/b/one"]);
}

// フォルダ自身のindexへのカードがあれば、そのindexは未追加の項目に出ず、ページのカードとして置かれる。
#[test]
fn the_index_of_the_folder_itself_has_a_card_as_any_page_of_the_folder() {
    let h = atlas_with_index(
        vec![],
        vec![atlas_item(
            "i",
            1,
            "[[a/b/index]]",
            &[("atlas_bounds", "1,2,0,40")],
        )],
    );

    assert!(not_added(&h).is_empty());
    assert_eq!(bounds_of(&h, "a/b/index").map(|b| b.x), Some(1.0));
    assert!(h.view().atlas_links.is_empty());
}

// 座標のない項目（Not on Atlas）は、アトラスのページにあって置かれていないリンクカード、ノーマルカード、コールアウトである。項目の順に並ぶ。置かれていないページカードは、ページとしてPagesに並ぶ。
#[test]
fn the_cards_and_callouts_without_a_place_wait_in_the_order_of_their_items() {
    let h = atlas_of(
        vec![child("one"), doc("a/b/c/", "index")],
        vec![
            atlas_item("out", 1, "[[x/far|Far]]\nmore", &[]),
            atlas_item("gone", 1, "[[a/b/gone]]", &[]),
            atlas_item("text", 1, "plain **text**\nmore", &[]),
            card_item("one", 1, None),
            atlas_item("call", 1, " Hi \nthere", &[("atlas_type", "callout")]),
            atlas_item("f", 1, "[[a/b/c/index|Folder]]", &[]),
            atlas_item("placed", 1, "placed", &[("atlas_bounds", "1,2,0,40")]),
        ],
    );
    let mut h = h;
    h.model.sidebar.index_state = crate::view::LoadState::Loaded;

    assert_eq!(
        no_place(&h),
        [
            waiting("out", "Far", Some("x/far"), false),
            waiting("gone", "gone", None, false),
            waiting("text", "plain text", None, false),
            waiting("call", "Hi", None, false),
        ]
    );
    assert_eq!(not_added(&h), ["a/b/c/index", "a/b/one"]);
}

// `atlas_bounds`のない親は描かれず、座標のない項目に出る。その下の項目もすべて、自分の`atlas_bounds`の有無によらず、座標のない項目に出て、アトラスには描かれない。座標のある親の下では、座標のない項目だけが出る。
#[test]
fn a_parent_without_bounds_waits_for_a_place_with_everything_under_it() {
    let placed = [("atlas_bounds", "1,2,0,40")];
    let h = atlas_of(
        vec![child("one")],
        vec![
            atlas_item("g", 1, "Tools", &[]),
            atlas_item("in", 2, "[[x/far|Far]]", &placed),
            card_item("one", 3, Some("1,2,0,40")),
            atlas_item("put", 2, "put", &placed),
            atlas_item(
                "call",
                2,
                "[[x/far]]",
                &[("atlas_type", "callout"), ("atlas_bounds", "1,2,0,40")],
            ),
            atlas_item("p", 1, "Placed", &placed),
            atlas_item("shown", 2, "shown", &placed),
            atlas_item("not", 2, "not", &[]),
        ],
    );

    assert_eq!(
        no_place(&h),
        [
            waiting("g", "Tools", None, false),
            waiting("in", "Far", Some("x/far"), false),
            waiting("a/b/one", "one", Some("a/b/one"), false),
            waiting("put", "put", None, false),
            // The text of a callout is no link, whatever it looks like
            waiting("call", "[[x/far]]", None, false),
            waiting("not", "not", None, false),
        ]
    );
    let view = h.view();
    assert_eq!(bounds_of(&h, "a/b/one"), None);
    let links: Vec<&str> = view
        .atlas_links
        .iter()
        .map(|l| l.item_id.as_str())
        .collect();
    assert_eq!(links, ["shown"]);
    assert!(view.atlas_callouts.is_empty());
}

// アトラスでないページでは、何も待たない。
#[test]
fn nothing_waits_on_a_page_that_is_no_atlas() {
    let mut h = showing(doc("a/b/", "index"));
    h.model.sidebar.index_pages = vec![child("one")];

    assert!(h.view().atlas_unplaced.is_empty());
}

// 座標のないリンクカードとノーマルカードを、キャンバスの点に置くと、その項目に位置が付く。新しい項目は作られない。
#[test]
fn a_link_card_and_a_plain_card_without_a_place_dropped_on_the_atlas_get_their_places() {
    let mut h = atlas_of(
        vec![],
        vec![
            atlas_item("out", 1, "[[x/far]]", &[]),
            atlas_item("text", 1, "plain", &[]),
        ],
    );
    place(&mut h, "out", 1.0, 2.0);
    place(&mut h, "text", 3.0, 4.0);

    assert_eq!(
        upserts(&h),
        vec![
            ("out".into(), "atlas_bounds".into(), "1,2,0,40".into()),
            ("text".into(), "atlas_bounds".into(), "3,4,0,40".into()),
        ]
    );
    assert!(batches(&h).is_empty());
    assert!(no_place(&h).is_empty());
}

// フォルダ自身のindexのカードのパスも、子のフォルダのカードのパスも、そのindexのページである。
#[test]
fn the_card_of_the_index_of_the_folder_itself_names_the_index_page() {
    let h = atlas_with_index(vec![doc("a/b/c/", "index")], vec![]);

    let paths: Vec<Option<String>> = h
        .view()
        .atlas_unplaced
        .into_iter()
        .map(|c| c.path)
        .collect();
    assert_eq!(
        paths,
        [
            Some("a/b/index".to_string()),
            Some("a/b/c/index".to_string())
        ]
    );
}

// 右サイドバーのPagesは、アトラスのページ自身だけを外す。同じフォルダーのほかのアトラスのページや、アトラスのページと同じ名前のatlasのないページは出す。
#[test]
fn pages_leave_out_only_the_atlas_page_itself() {
    let mut other_atlas = child("other");
    other_atlas.properties.insert("atlas".into(), "true".into());
    let pages = vec![
        child("one"),
        other_atlas,
        atlas_doc("a/b/"),
        child("sample"),
    ];
    let mut h = atlas_with_index(pages, vec![]);
    let index = h.model.sidebar.index_page.clone().unwrap();
    assert_eq!(
        not_added(&h),
        ["a/b/index", "a/b/one", "a/b/other", "a/b/sample"]
    );

    // An index page that is the atlas leaves out itself, and shows a page named as the atlas of
    // the other tests
    let mut index_as_atlas = index.clone();
    index_as_atlas
        .properties
        .insert("atlas".into(), "true".into());
    h.model
        .saved_views
        .insert(index.id.clone(), SavedView::Atlas);
    h.model.screen = Screen::Page(PageState {
        page_name: index.canonical_path(),
        page: Some(index_as_atlas),
        ..PageState::default()
    });
    h.model.sidebar.index_pages = vec![child("one"), doc("a/b/", ATLAS_NAME)];
    assert_eq!(not_added(&h), ["a/b/map", "a/b/one"]);
}
