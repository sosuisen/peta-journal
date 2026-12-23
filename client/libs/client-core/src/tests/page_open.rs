//! Opening a doc page by its URL.

use crate::app::{Event, Route};
use crate::effects::{ApiOutput, UiOp};
use crate::harness::{item, typed, Harness};
use crate::model::{BacklinkEntry, DocPage, Page, PageWithItems};
use crate::view::ScreenView;

fn doc(dir_path: &str, name: &str) -> Page {
    Page {
        id: format!("{dir_path}{name}"),
        dir_path: dir_path.into(),
        name: name.into(),
        page_type: "doc".into(),
        ..Default::default()
    }
}

fn visit(h: &mut Harness, name: &str, fragment: Option<&str>) {
    h.send(Event::Route {
        route: Route::Page {
            name: name.into(),
            fragment: fragment.map(str::to_string),
        },
        today: "2026-02-10".into(),
    });
}

/// The server answers the next page lookup with this page.
fn served(h: &mut Harness, page: Page, created: bool) {
    h.api.answer_next(
        "GetOrCreateDoc",
        Ok(ApiOutput::DocPage(DocPage {
            page,
            items: vec![],
            created,
        })),
    );
}

/// The server answers the next item load of a page with these items.
fn with_items(h: &mut Harness, page: Page, items: Vec<crate::model::Item>) {
    h.api.answer_next(
        "GetPageById",
        Ok(ApiOutput::Page(PageWithItems {
            page,
            items,
            transcluded_trees: Default::default(),
        })),
    );
}

fn titles(h: &Harness) -> Vec<String> {
    h.ui.iter()
        .filter_map(|op| match op {
            UiOp::SetTitle(t) => Some(t.clone()),
            _ => None,
        })
        .collect()
}

fn shown_page(h: &Harness) -> Option<Box<crate::view::PageView>> {
    match h.view().screen {
        ScreenView::Page(p) => p,
        other => panic!("not a page: {other:?}"),
    }
}

// ページを開くと、サーバーからページ・項目・バックリンクが読まれ、タイトルはフォルダ付きの名前になる。サイドバーの今のページもそのページになる。
#[test]
fn a_page_is_loaded_with_its_items_and_backlinks() {
    let mut h = Harness::new();
    served(&mut h, doc("notes/", "Idea"), false);
    with_items(&mut h, doc("notes/", "Idea"), vec![item("i1", 1, "hello")]);
    h.api.answer_next(
        "GetBacklinks",
        Ok(ApiOutput::Backlinks(vec![BacklinkEntry {
            source_page: doc("", "Other"),
            source_item: None,
        }])),
    );
    visit(&mut h, "notes/Idea", None);

    assert_eq!(titles(&h), ["notes/Idea"]);
    assert_eq!(h.items_ids(), ["i1"]);
    assert_eq!(shown_page(&h).unwrap().backlinks.len(), 1);
    assert_eq!(
        h.model.current_page.as_ref().map(|p| p.id.as_str()),
        Some("notes/Idea")
    );
}

// ページのウィンドウのタイトルは、フォルダ付きの名前である。次のページが届かないときは、前のタイトルのままである。
#[test]
fn the_window_title_of_a_page_is_its_name_with_its_folder() {
    let mut h = Harness::new();
    assert_eq!(h.view().title, "");
    served(&mut h, doc("notes/", "Idea"), false);
    visit(&mut h, "notes/Idea", None);
    assert_eq!(h.view().title, "notes/Idea");

    h.api.fail_next("GetOrCreateDoc", "the server is away");
    visit(&mut h, "notes/Other", None);
    assert_eq!(h.view().title, "notes/Idea");
}

// URL がページの正しいパスと違うときは、そのパスに置き換えて開き直す。たとえば `Quarkus` はフォルダ `Quarkus/` の index ページである。
#[test]
fn a_url_that_is_not_the_canonical_path_is_replaced_by_it() {
    let mut h = Harness::new();
    served(&mut h, doc("Quarkus/", "index"), false);
    visit(&mut h, "Quarkus", None);

    let last = h.navigations.last().unwrap();
    assert_eq!(
        (last.url.as_str(), last.replace),
        ("/pages/Quarkus/index", true)
    );
    assert!(titles(&h).is_empty());
    assert!(!h.api.called("GetPageById"));
}

// URL のフラグメントが項目を指すと、その項目が選ばれてスクロールされる。アウトラインにない項目ならスクロールしない。
#[test]
fn the_fragment_selects_and_scrolls_to_its_item() {
    let mut h = Harness::new();
    with_items(
        &mut h,
        doc("", "Idea"),
        vec![item("i1", 1, ""), item("i2", 1, "")],
    );
    visit(&mut h, "Idea", Some("i2"));
    assert!(h
        .ui
        .iter()
        .any(|op| matches!(op, UiOp::ScrollToItem { item_id, smooth: false } if item_id == "i2")));
    assert!(h.model.state.item_selection_mode());
    assert!(h.model.state.selected_item_ids().contains("i2"));

    let mut h = Harness::new();
    visit(&mut h, "Idea", Some("gone"));
    assert!(!h
        .ui
        .iter()
        .any(|op| matches!(op, UiOp::ScrollToItem { .. })));
}

// ページを読めなければ画面は空のままである。項目やバックリンクを読めなければ、その部分が空のままである。
#[test]
fn what_cannot_be_loaded_stays_empty() {
    let mut h = Harness::new();
    h.api.fail_next("GetOrCreateDoc", "offline");
    visit(&mut h, "Idea", None);
    assert!(shown_page(&h).is_none());
    assert!(titles(&h).is_empty());

    let mut h = Harness::new();
    h.api.fail_next("GetPageById", "offline");
    h.api.fail_next("GetBacklinks", "offline");
    visit(&mut h, "Idea", None);
    assert!(h.items_ids().is_empty());
    assert!(shown_page(&h).unwrap().backlinks.is_empty());
}

// ブラウザのタイトルは、フォルダの index ページならそのフォルダ、ルートの index なら (root)/ になる。
#[test]
fn an_index_page_is_titled_by_its_folder() {
    let mut h = Harness::new();
    served(&mut h, doc("notes/", "index"), false);
    visit(&mut h, "notes/index", None);
    served(&mut h, doc("", "index"), false);
    visit(&mut h, "index", None);

    assert_eq!(titles(&h), ["notes/", "(root)/"]);
}

// doc ページの見出しの項目は、サイドバーに段の深さとともに並ぶ。
#[test]
fn the_headings_of_a_doc_page_are_listed_in_the_sidebar() {
    let heading = |id: &str, body: &str| {
        crate::testing::item_with(id, 1, |i| {
            i.body = body.into();
            i.types = vec!["heading".into()];
        })
    };
    let mut h = Harness::new();
    with_items(
        &mut h,
        doc("", "Idea"),
        vec![
            heading("h1", "# Top"),
            item("p", 1, "text"),
            heading("h2", "## Next"),
        ],
    );
    visit(&mut h, "Idea", None);

    let headings: Vec<(String, u8)> = h
        .view()
        .headings
        .headings
        .iter()
        .map(|x| (x.text.clone(), x.level))
        .collect();
    assert_eq!(headings, [("Top".into(), 1), ("Next".into(), 2)]);
}

// 開いたことで作られたページは最近のページに出るので、最近のページが読み直される。既にあったページでは読み直さない。
#[test]
fn a_page_made_by_opening_it_refreshes_the_recent_pages() {
    for created in [true, false] {
        let mut h = Harness::new();
        served(&mut h, doc("notes/", "Idea"), created);

        visit(&mut h, "notes/Idea", None);

        assert_eq!(
            h.api.called("GetRecentPages"),
            created,
            "created: {created}"
        );
    }
}

// 別のページを開いたあとに届いた、前のページの答え（ページ、項目、バックリンク）は、表示されない。
#[test]
fn the_answers_for_a_page_the_screen_has_left_are_not_shown() {
    let mut h = Harness::new();
    served(&mut h, doc("", "Now"), false);
    with_items(&mut h, doc("", "Now"), vec![item("now1", 1, "now")]);
    visit(&mut h, "Now", None);

    h.send(Event::PageLoaded {
        page: doc("", "Old"),
        created: false,
    });
    h.send(Event::PageItemsLoaded {
        page_id: "Old".into(),
        loaded: Box::new(PageWithItems {
            page: doc("", "Old"),
            items: vec![item("old1", 1, "old")],
            transcluded_trees: Default::default(),
        }),
    });
    h.send(Event::BacklinksLoaded {
        page_id: "Old".into(),
        entries: vec![BacklinkEntry {
            source_page: doc("", "Other"),
            source_item: None,
        }],
    });

    assert_eq!(titles(&h), ["Now"]);
    assert_eq!(h.items_ids(), ["now1"]);
    assert!(shown_page(&h).unwrap().backlinks.is_empty());
    assert_eq!(
        h.model.current_page.as_ref().map(|p| p.id.as_str()),
        Some("Now")
    );
}

// フォルダの中のページは、根からそのフォルダまでの道を持つ。道の1つずつが、名前と、そこまでのパスと、そのフォルダの index ページのパスを持つ。
#[test]
fn a_page_in_a_folder_shows_the_way_to_its_folder() {
    let mut h = Harness::new();
    served(&mut h, doc("a/b/", "notes"), false);

    visit(&mut h, "a/b/notes", None);

    let ScreenView::Page(Some(page)) = h.view().screen else {
        panic!("the page is not shown");
    };
    let way: Vec<(&str, &str, &str)> = page
        .dir_segments
        .iter()
        .map(|segment| {
            (
                segment.name.as_str(),
                segment.path.as_str(),
                segment.index_path.as_str(),
            )
        })
        .collect();
    assert_eq!(way, [("a", "a", "a/index"), ("b", "a/b", "a/b/index")]);
}

// ページのビューは、URLの形のページの道を持つ。フォルダの中のページはフォルダからの道で、根のページは名前だけである。
#[test]
fn the_view_of_a_page_has_the_path_of_the_page_as_in_its_url() {
    let path_of = |dir_path: &str, name: &str| {
        let mut h = Harness::new();
        served(&mut h, doc(dir_path, name), false);
        visit(&mut h, &format!("{dir_path}{name}"), None);
        match h.view().screen {
            ScreenView::Page(Some(page)) => page.path.clone(),
            _ => panic!("the page is not shown"),
        }
    };

    assert_eq!(path_of("a/b/", "notes"), "a/b/notes");
    assert_eq!(path_of("", "notes"), "notes");
}

// ルートのindexだけが一番上の目次で、題名は名前のままである。フォルダのindexの題名は、最後のフォルダの名前である。
#[test]
fn only_the_index_of_the_root_is_the_top_index_and_a_folder_index_is_titled_by_its_folder() {
    use crate::app::{PageState, Screen};
    use crate::screens::page::page_title;
    let top_of = |page: Page| {
        let mut h = Harness::new();
        h.model.screen = Screen::Page(PageState {
            page_name: page.id.clone(),
            page: Some(page),
            ..PageState::default()
        });
        match h.view().screen {
            ScreenView::Page(Some(p)) => p.is_root_index,
            _ => panic!("no page"),
        }
    };

    assert!(top_of(doc("", "index")));
    assert!(!top_of(doc("a/", "index")));
    assert!(!top_of(doc("", "sample")));
    assert_eq!(page_title(&doc("", "index")), "index");
    assert_eq!(page_title(&doc("a/b/", "index")), "b/");
}

// ページを開き直す間、前の項目が画面に残っている間に項目を編集し始めると、読み込みが返っても編集が続き、フラグメントの項目は選ばれず、画面もそこへ動かない（#1839）。
#[test]
fn an_item_edited_while_the_page_opens_again_stays_edited_and_the_fragment_neither_selects_nor_scrolls(
) {
    let mut h = Harness::new();
    let items = || vec![item("i1", 1, ""), item("i2", 1, "")];
    served(&mut h, doc("", "Idea"), false);
    with_items(&mut h, doc("", "Idea"), items());
    visit(&mut h, "Idea", None);
    served(&mut h, doc("", "Idea"), false);
    with_items(&mut h, doc("", "Idea"), items());
    h.hold("GetPageById");
    visit(&mut h, "Idea", Some("i2"));
    h.send(Event::EditRequested {
        item_id: "i1".into(),
        place: crate::app::EditPlace::Unplaced,
    });
    h.ui.clear();

    h.release_held();

    assert_eq!(h.model.state.input_item_id(), Some("i1"));
    assert!(!h.model.state.item_selection_mode());
    assert!(!h
        .ui
        .iter()
        .any(|op| matches!(op, UiOp::ScrollToItem { .. })));
}

// ページを開き直す間に項目を編集して終え、その保存の答えより先に読み込みが返ると、フラグメントの項目は選ばれず、画面もそこへ動かず、項目は保存を待ち続ける。保存の答えが返っても、選び直さない（#1853）。
#[test]
fn a_page_read_while_an_item_awaits_its_save_neither_selects_nor_scrolls_to_the_fragment() {
    let mut h = Harness::new();
    let items = || vec![item("i1", 1, ""), item("i2", 1, "")];
    served(&mut h, doc("", "Idea"), false);
    with_items(&mut h, doc("", "Idea"), items());
    visit(&mut h, "Idea", None);
    served(&mut h, doc("", "Idea"), false);
    with_items(&mut h, doc("", "Idea"), items());
    h.hold("GetPageById");
    visit(&mut h, "Idea", Some("i2"));
    h.send(Event::EditRequested {
        item_id: "i1".into(),
        place: crate::app::EditPlace::Unplaced,
    });
    typed(&mut h, "i1", "hello");
    h.hold_too("UpdateItem");
    h.send(Event::EditFinished {
        item_id: "i1".into(),
    });
    h.ui.clear();

    h.release_held_of("GetPageById");

    assert!(!h.model.state.item_selection_mode());
    assert!(h.model.state.awaiting_save().contains_key("i1"));
    assert!(!h
        .ui
        .iter()
        .any(|op| matches!(op, UiOp::ScrollToItem { .. })));
    h.release_held();
    assert!(!h.model.state.item_selection_mode());
    assert!(h.model.state.awaiting_save().is_empty());
}

/// The mode as `Read`, `Select` or `Input(item)`.
fn mode_of(h: &Harness) -> String {
    let state = &h.model.state;
    match (state.item_selection_mode(), state.input_item_id()) {
        (true, _) => "Select".to_string(),
        (false, Some(item)) => format!("Input({item})"),
        (false, None) => "Read".to_string(),
    }
}

// 項目を編集して終え、ほかのページを開いたあと、Readに預けたキーは、前のページの項目への注文で戻らず、Readのままである（ADR 104、3a「ページを移ったとき」）。
#[test]
fn a_key_held_in_read_after_another_page_opened_goes_to_no_item_of_the_page_before() {
    let mut h = Harness::new();
    served(&mut h, doc("", "One"), false);
    with_items(&mut h, doc("", "One"), vec![item("p1", 1, "one")]);
    visit(&mut h, "One", None);
    h.send(Event::EditRequested {
        item_id: "p1".into(),
        place: crate::app::EditPlace::Unplaced,
    });
    assert_eq!(mode_of(&h), "Input(p1)");
    h.send(Event::EditFinished {
        item_id: "p1".into(),
    });
    assert_eq!(mode_of(&h), "Read");
    served(&mut h, doc("", "Two"), false);
    with_items(&mut h, doc("", "Two"), vec![item("q1", 1, "two")]);
    visit(&mut h, "Two", None);
    assert_eq!(h.items_ids(), ["q1"]);
    assert_eq!(mode_of(&h), "Read");
    h.ui.clear();

    h.send(Event::KeyHeld(crate::model::DeferredKey {
        key: "x".into(),
        code: "KeyX".into(),
        shift_key: false,
        ctrl_key: false,
        alt_key: false,
        meta_key: false,
    }));

    assert!(
        !h.ui.iter().any(|op| matches!(op, UiOp::FocusEditor { .. })),
        "{:?}",
        h.ui
    );
    assert_eq!(mode_of(&h), "Read");
}
