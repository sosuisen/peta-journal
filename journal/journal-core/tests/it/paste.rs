//! Pasting a text into an item at the cursor: one piece goes into the body, several make
//! items below it.

use journal_core::error::AppError;
use journal_core::journal::PasteAnswer;
use serde_json::{json, Value};

use crate::common::items::{answer, field_of_each, id, input, vs};
use crate::common::pages::by_the_client;
use crate::common::Core;

impl Core {
    /// Pastes into an item the way an editor does: with the body and the cursor it has now
    fn paste(
        &self,
        item_id: &str,
        body: &str,
        cursor: usize,
        text: &str,
        mode: &str,
    ) -> Result<PasteAnswer, AppError> {
        self.core.journal.paste(
            item_id,
            input(json!({ "body": body, "cursor": cursor, "text": text, "mode": mode })),
            &by_the_client(),
        )
    }

    /// Pastes as `paste` does, and gives the answer as the JSON a client gets
    fn pasted(&self, item_id: &str, body: &str, cursor: usize, text: &str, mode: &str) -> Value {
        answer(self.paste(item_id, body, cursor, text, mode).unwrap())
    }

    /// The Flat Markdown a client keeps when it copies the items, and pastes in this app
    fn copied(&self, item_ids: &[String]) -> String {
        self.core
            .journal
            .export_tree_markdown(input(json!({ "itemIds": item_ids })))
            .unwrap()
            .flat_markdown
    }

    /// Gives the item a value of the key, as the client does
    fn set(&self, item: &Value, key: &str, value: &str) {
        self.set_item_property(
            &id(item),
            key,
            json!({ "valueType": "text", "value": value }),
        )
        .unwrap();
    }
}

// 1つの断片は、カーソルの位置で項目の本文に入り、カーソルはその直後に来る。
#[test]
fn one_pasted_piece_goes_into_the_body_at_the_cursor() {
    let notes = Core::new();
    let page = notes.new_doc_page("items-paste-one");
    let rows = notes.fill(&page, &["ab"]);

    let pasted = notes.pasted(&id(&rows[0]), "ab", 1, "X", "auto");

    assert_eq!(field_of_each(&pasted, "items", "body"), vec![json!("aXb")]);
    assert_eq!(
        pasted["cursor"],
        json!({ "itemId": id(&rows[0]), "position": 2 })
    );
    assert_eq!(notes.outline_of(&page), vs(&["1:aXb"]));
}

// 複数の断片は下に新しい項目になり、最後の断片がカーソルより後ろの文字を受け取る。
#[test]
fn several_pasted_pieces_become_items_below_and_the_last_takes_the_text_after_the_cursor() {
    let notes = Core::new();
    let page = notes.new_doc_page("items-paste-several");
    let rows = notes.fill(&page, &["ab", "  child", "next"]);

    let pasted = notes.pasted(&id(&rows[0]), "ab", 1, "X\n\nY\n\nZ", "auto");

    assert_eq!(
        field_of_each(&pasted, "items", "body"),
        vec![json!("aX"), json!("Y"), json!("Zb")]
    );
    let created = &pasted["items"][2];
    assert_eq!(
        pasted["cursor"],
        json!({ "itemId": created["id"], "position": 1 })
    );
    assert_eq!(
        notes.outline_of(&page),
        vs(&["1:aX", "1:Y", "1:Zb", "2:child", "1:next"])
    );
}

// メタデータの行が決める階層は、最初の断片からの差として、貼り付け先の項目の階層に足される。
#[test]
fn pasted_levels_are_added_to_the_level_of_the_item_as_the_distance_from_the_first_piece() {
    let notes = Core::new();
    let page = notes.new_doc_page("items-paste-levels");
    let rows = notes.fill(&page, &["top", "  host"]);

    let flat = "<!-- @@ -->\nA\n\n<!-- @@@ -->\nB\n\n<!-- @@@@ -->\nC";
    notes.pasted(&id(&rows[1]), "host", 4, flat, "auto");

    assert_eq!(
        notes.outline_of(&page),
        vs(&["1:top", "2:hostA", "3:B", "4:C"])
    );
}

// 最初の断片より浅い断片は、貼り付け先の項目と同じ階層になる。
#[test]
fn a_pasted_piece_above_the_first_one_gets_the_level_of_the_item() {
    let notes = Core::new();
    let page = notes.new_doc_page("items-paste-shallow");
    let rows = notes.fill(&page, &["top", "  host"]);

    let flat = "<!-- @@@ -->\nA\n\n<!-- @@ -->\nB";
    notes.pasted(&id(&rows[1]), "host", 4, flat, "auto");

    assert_eq!(notes.outline_of(&page), vs(&["1:top", "2:hostA", "2:B"]));
}

// 貼り付け先の本文は、保存済みのものではなく、要求が運んできたものである。まだ保存されていない文字も残る。
#[test]
fn the_paste_goes_into_the_body_the_request_carries_not_the_stored_one() {
    let notes = Core::new();
    let page = notes.new_doc_page("items-paste-unsaved");
    let rows = notes.fill(&page, &["saved"]);

    notes.pasted(&id(&rows[0]), "saved and typed", 15, "!", "auto");

    assert_eq!(notes.outline_of(&page), vs(&["1:saved and typed!"]));
}

// `auto`では、`- `で始まる文字列がツリー形式として読まれ、字下げが階層になる。
#[test]
fn a_paste_in_auto_mode_reads_text_that_starts_with_a_dash_as_tree_markdown() {
    let notes = Core::new();
    let page = notes.new_doc_page("items-paste-tree");
    let rows = notes.fill(&page, &["host"]);

    notes.pasted(&id(&rows[0]), "host", 4, "- A\n  - B\n- C", "auto");

    assert_eq!(notes.outline_of(&page), vs(&["1:hostA", "2:B", "1:C"]));
}

// `raw`では、文字列は変換も分割もされずに、そのまま項目の本文に入る。
#[test]
fn a_raw_paste_puts_the_text_into_the_body_as_it_is() {
    let notes = Core::new();
    let page = notes.new_doc_page("items-paste-raw");
    let rows = notes.fill(&page, &[""]);

    // A loose list: one block, which `auto` would read as tree Markdown and split
    let pasted = notes.pasted(&id(&rows[0]), "", 0, "- X\n\n- Y", "raw");

    assert_eq!(notes.outline_of(&page), vs(&["1:- X\n\n- Y"]));
    assert_eq!(
        pasted["cursor"],
        json!({ "itemId": id(&rows[0]), "position": 8 })
    );
}

// `flat`では、`- `で始まる文字列もツリー形式として読まれず、Flat Markdownとして分かれる。
#[test]
fn a_flat_paste_does_not_read_a_dash_as_tree_markdown() {
    let notes = Core::new();
    let page = notes.new_doc_page("items-paste-flat");
    let rows = notes.fill(&page, &[""]);

    let flat = "- A\n- B\n\n<!-- @@ -->\nC";
    notes.pasted(&id(&rows[0]), "", 0, flat, "flat");

    assert_eq!(notes.outline_of(&page), vs(&["1:- A\n- B", "2:C"]));
}

// `auto`では、ブロックの中に貼った文字列は分割されない。コードブロックでも、複数行の引用でも同じである。
#[test]
fn a_paste_in_auto_mode_inside_a_block_is_not_split() {
    let notes = Core::new();
    let page = notes.new_doc_page("items-paste-fence");
    let rows = notes.fill(&page, &["x"]);

    for (body, cursor) in [("```\ncode\n```", 8), (">>>\nquote\n>>>", 9)] {
        let pasted = notes.pasted(&id(&rows[0]), body, cursor, "X\n\nY", "auto");

        let (before, after) = body.split_at(cursor);
        assert_eq!(
            field_of_each(&pasted, "items", "body"),
            vec![json!(format!("{before}X\n\nY{after}"))]
        );
        assert_eq!(
            pasted["cursor"],
            json!({ "itemId": id(&rows[0]), "position": cursor + 4 })
        );
    }
}

// 途中の項目が作れないと、貼り付けの全体が取り消される。貼り付け先の本文も変わらない。
#[test]
fn a_paste_that_cannot_create_one_of_its_items_changes_nothing() {
    let notes = Core::new();
    let page = notes.new_doc_page("items-paste-atomic");
    let rows = notes.fill(&page, &["ab"]);

    // The second piece is two levels below the first, which no item can be
    let flat = "X\n\n<!-- @@@ -->\nY";
    let pasted = notes.paste(&id(&rows[0]), "ab", 1, flat, "flat");

    assert!(matches!(pasted, Err(AppError::BadRequest(_))), "{pasted:?}");
    assert_eq!(notes.outline_of(&page), vs(&["1:ab"]));
}

// 空の文字列を貼り付けると、項目は増えず、要求が運んできた本文だけが保存される。
#[test]
fn pasting_nothing_saves_the_body_the_request_carries_and_adds_no_item() {
    let notes = Core::new();
    let page = notes.new_doc_page("items-paste-empty");
    let rows = notes.fill(&page, &["saved"]);

    let pasted = notes.pasted(&id(&rows[0]), "saved and typed", 5, "", "auto");

    assert_eq!(
        pasted["cursor"],
        json!({ "itemId": id(&rows[0]), "position": 5 })
    );
    assert_eq!(notes.outline_of(&page), vs(&["1:saved and typed"]));
}

// 項目をいくつ作る貼り付けでも、ページの変更は1回だけクライアントに知らされる。
#[test]
fn the_clients_hear_of_the_page_once_however_many_items_a_paste_creates() {
    let notes = Core::new();
    let page = notes.new_doc_page("items-paste-event");
    let rows = notes.fill(&page, &["ab"]);

    let told = notes.times_told(&[&page], || {
        notes.pasted(&id(&rows[0]), "ab", 1, "X\n\nY\n\nZ", "auto");
    });

    assert_eq!(told, [1]);
}

// トランスクルードされている項目に貼り付けると、その写しを見せているページの変更も知らされる。
#[test]
fn the_clients_hear_of_the_pages_that_transclude_the_item_pasted_into() {
    let notes = Core::new();
    let (_, source, page, _) = notes.transcluded_rows("items-paste-transcluder", &["ab"]);

    let told = notes.times_told(&[&page], || {
        notes.pasted(&id(&source[0]), "ab", 1, "X", "auto");
    });

    assert_ne!(told, [0]);
    assert_eq!(notes.items(&page)[0]["body"], json!("aXb"));
}

// トランスクルージョンへの貼り付けは、元の項目への貼り付けになる。入力が元の項目に保存されるのと同じである。
#[test]
fn a_paste_into_a_transclusion_goes_into_its_source_item() {
    let notes = Core::new();
    let (source_page, source, page, host) =
        notes.transcluded_rows("items-paste-into-copy", &["ab"]);

    let pasted = notes.pasted(&host, "ab", 1, "X", "auto");

    assert_eq!(
        field_of_each(&pasted, "items", "id"),
        vec![json!(id(&source[0]))]
    );
    assert_eq!(
        pasted["cursor"],
        json!({ "itemId": id(&source[0]), "position": 2 })
    );
    assert_eq!(notes.outline_of(&source_page), vs(&["1:aXb"]));
    // The copy the transclusion keeps follows its source
    assert_eq!(notes.outline_of(&page), vs(&["1:aXb"]));
}

// トランスクルージョンへの貼り付けが作る項目は、必ず元の項目のページに、元の項目の階層を基準に作られる。写している側のページには作られない。
#[test]
fn the_items_a_paste_into_a_transclusion_makes_go_on_the_source_page() {
    let notes = Core::new();
    let source_page = notes.new_doc_page("items-paste-copy-several-source");
    let source = notes.fill(&source_page, &["ab", "next"]);
    let page = notes.new_doc_page("items-paste-copy-several");
    let host = id(&notes.fill(&page, &["top", "  placeholder"])[1]);
    notes.transclude(&host, &id(&source[0]));

    notes.pasted(&host, "ab", 1, "X\n\nY", "auto");

    assert_eq!(
        notes.outline_of(&source_page),
        vs(&["1:aX", "1:Yb", "1:next"])
    );
    assert_eq!(notes.outline_of(&page), vs(&["1:top", "2:aX"]));
}

// トランスクルージョンへの貼り付けは、それを見せているページの変更としても知らされる。
#[test]
fn the_clients_hear_of_the_page_of_the_transclusion_pasted_into() {
    let notes = Core::new();
    let (_, _, page, host) = notes.transcluded_rows("items-paste-copy-told", &["ab"]);

    let told = notes.times_told(&[&page], || {
        notes.pasted(&host, "ab", 1, "X", "auto");
    });

    assert_ne!(told, [0]);
}

// 知らないモードの貼り付けは断られ、何も変わらない。
#[test]
fn a_paste_in_an_unknown_mode_is_refused() {
    let notes = Core::new();
    let page = notes.new_doc_page("items-paste-mode");
    let rows = notes.fill(&page, &["ab"]);

    let pasted = notes.paste(&id(&rows[0]), "ab", 1, "X", "plain");

    assert!(matches!(pasted, Err(AppError::BadRequest(_))), "{pasted:?}");
    assert_eq!(notes.outline_of(&page), vs(&["1:ab"]));
}

// もう無い項目への貼り付けは断られる。ほかの項目の操作と同じ答えである。
#[test]
fn a_paste_into_an_item_that_is_gone_is_refused() {
    let notes = Core::new();
    let page = notes.new_doc_page("items-paste-gone");
    let rows = notes.fill(&page, &["ab", "other"]);
    notes.delete_item(&id(&rows[0]));

    let pasted = notes.paste(&id(&rows[0]), "ab", 1, "X", "auto");

    assert!(matches!(pasted, Err(AppError::BadRequest(_))), "{pasted:?}");
    assert_eq!(notes.outline_of(&page), vs(&["1:other"]));
}

// このアプリでコピーした項目を貼ると、新しい項目はコピー元のスカラーのプロパティを持つ。
#[test]
fn an_item_made_by_a_flat_paste_has_the_scalar_properties_of_the_copied_item() {
    let notes = Core::new();
    let page = notes.new_doc_page("items-paste-scalar");
    let rows = notes.fill(&page, &["first", "second", "host"]);
    notes.set(&rows[1], "plan", "2026-03-01");
    notes.set(&rows[1], "zoom", "1.5");
    let flat = notes.copied(&[id(&rows[0]), id(&rows[1])]);

    let pasted = notes.pasted(&id(&rows[2]), "host", 4, &flat, "flat");

    assert_eq!(
        field_of_each(&pasted, "items", "body"),
        vec![json!("hostfirst"), json!("second")]
    );
    assert_eq!(
        pasted["items"][1]["properties"],
        json!({ "plan": "2026-03-01", "zoom": "1.5" })
    );
}

// このアプリでコピーした項目を貼ると、新しい項目はコピー元のリストのプロパティを持つ。タグは本文のハッシュタグから作られる。
#[test]
fn an_item_made_by_a_flat_paste_has_the_list_properties_of_the_copied_item() {
    let notes = Core::new();
    notes.define_key("member_list");
    let page = notes.new_doc_page("items-paste-list");
    let rows = notes.fill(&page, &["first", "second #sample", "host"]);
    notes.set(&rows[1], "member_list", "ann, bob");
    let flat = notes.copied(&[id(&rows[0]), id(&rows[1])]);

    let pasted = notes.pasted(&id(&rows[2]), "host", 4, &flat, "flat");

    assert_eq!(
        pasted["items"][1]["properties"],
        json!({ "member_list": ["ann", "bob"], "tags": ["sample"] })
    );
}

// 貼り付けで作られた項目のid、作成日、更新日は、その項目のものである。コピー元の`id`、`created`、`modified`は写されない。
#[test]
fn an_item_made_by_a_flat_paste_has_its_own_id_and_dates() {
    let notes = Core::new();
    let page = notes.new_doc_page("items-paste-own");
    let rows = notes.fill(&page, &["host"]);
    let copied_id = "2026-09-29-00-00-02-AAAAAAA";
    let flat = format!(
        "<!-- @ -->\nfirst\n\n<!-- @ {copied_id} id=\"{copied_id}\" created=\"2026-01-01T00:00:00Z\" modified=\"2026-01-02T00:00:00Z\" plan=\"2026-03-01\" -->\nsecond"
    );

    let pasted = notes.pasted(&id(&rows[0]), "host", 4, &flat, "flat");

    let made = &pasted["items"][1];
    assert_ne!(made["id"], json!(copied_id));
    assert_eq!(made["properties"], json!({ "plan": "2026-03-01" }));
}

// アプリの外から来た文字列（`auto`）がプロパティの印を持っていても、プロパティは作られない。分かれ方と階層は、今までどおりである。
#[test]
fn a_paste_in_auto_mode_makes_no_properties_from_the_marks_of_the_text() {
    let notes = Core::new();
    let page = notes.new_doc_page("items-paste-outside");
    let rows = notes.fill(&page, &["host"]);
    let flat = "<!-- @ plan=\"2026-03-01\" -->\nfirst\n\n<!-- @@ plan=\"2026-03-02\" unknown_key=\"x\" -->\nsecond";

    let pasted = notes.pasted(&id(&rows[0]), "", 0, flat, "auto");

    assert_eq!(
        field_of_each(&pasted, "items", "properties"),
        vec![json!({}), json!({})]
    );
    assert_eq!(notes.outline_of(&page), vs(&["1:first", "2:second"]));
}

// `raw`で貼った文字列がプロパティの印を持っていても、プロパティは作られない。印も、本文の文字として入る。
#[test]
fn a_raw_paste_makes_no_properties_from_the_marks_of_the_text() {
    let notes = Core::new();
    let page = notes.new_doc_page("items-paste-raw-marks");
    let empty = notes.items(&page)[0].clone();
    let text = "<!-- @ plan=\"2026-03-01\" -->\nfirst";

    let pasted = notes.pasted(&id(&empty), "", 0, text, "raw");

    assert_eq!(pasted["items"][0]["properties"], json!({}));
    assert_eq!(pasted["items"][0]["body"], json!(text));
}

impl Core {
    /// A page with one item `first`, which has a plan and a zoom, copied as Flat Markdown
    fn copied_item_with_a_plan_and_a_zoom(&self, title: &str) -> String {
        let source = self.new_doc_page(title);
        let rows = self.fill(&source, &["first"]);
        self.set(&rows[0], "plan", "2026-03-01");
        self.set(&rows[0], "zoom", "1.5");
        self.copied(&[id(&rows[0])])
    }
}

// 空でない項目に貼ると、その項目は自分のプロパティを保つ。1つ目の断片のプロパティは写されない。
#[test]
fn an_item_with_text_keeps_its_own_properties_when_pasted_into() {
    let notes = Core::new();
    let flat = notes.copied_item_with_a_plan_and_a_zoom("items-paste-kept-source");
    let page = notes.new_doc_page("items-paste-kept");
    let rows = notes.fill(&page, &["host"]);
    notes.set(&rows[0], "plan", "2026-04-01");

    let pasted = notes.pasted(&id(&rows[0]), "host", 4, &flat, "flat");

    assert_eq!(pasted["items"][0]["body"], json!("hostfirst"));
    assert_eq!(
        pasted["items"][0]["properties"],
        json!({ "plan": "2026-04-01" })
    );
}

// 空の項目に貼ると、1つ目の断片のプロパティが、その項目のプロパティを上書きする。断片にないキーの値は残る。
#[test]
fn the_first_piece_overwrites_the_properties_of_an_empty_item() {
    let notes = Core::new();
    let flat = notes.copied_item_with_a_plan_and_a_zoom("items-paste-empty-source");
    let page = notes.new_doc_page("items-paste-empty");
    let empty = notes.items(&page)[0].clone();
    notes.set(&empty, "plan", "2026-04-01");
    notes.set(&empty, "due", "2026-05-01");

    let pasted = notes.pasted(&id(&empty), "", 0, &flat, "flat");

    assert_eq!(pasted["items"][0]["body"], json!("first"));
    assert_eq!(
        pasted["items"][0]["properties"],
        json!({ "plan": "2026-03-01", "zoom": "1.5", "due": "2026-05-01" })
    );
}

// 空白だけの項目も、空の項目である。1つ目の断片のプロパティを受け取る。
#[test]
fn an_item_of_white_space_only_is_empty_and_takes_the_properties_of_the_first_piece() {
    let notes = Core::new();
    let flat = notes.copied_item_with_a_plan_and_a_zoom("items-paste-blank-source");
    let page = notes.new_doc_page("items-paste-blank");
    let empty = notes.items(&page)[0].clone();

    let pasted = notes.pasted(&id(&empty), " \n\t", 3, &flat, "flat");

    assert_eq!(
        pasted["items"][0]["properties"],
        json!({ "plan": "2026-03-01", "zoom": "1.5" })
    );
}

// アトラスの親と子をコピーして貼ると、階層も、アトラスの属性も、そのまま写る。座標はずらされない。
#[test]
fn a_parent_and_a_child_of_an_atlas_are_pasted_with_their_levels_and_atlas_properties() {
    let notes = Core::new();
    let source = notes.new_doc_page("items-paste-atlas-source");
    let rows = notes.fill(&source, &["group", "  note"]);
    notes.set(&rows[0], "atlas_bounds", "120,-80,0,40");
    notes.set(&rows[0], "atlas_side", "left");
    notes.set(&rows[1], "atlas_bounds", "24,36,200,60");
    notes.set(&rows[1], "atlas_type", "callout");
    notes.set(&rows[1], "atlas_side", "bottom");
    let flat = notes.copied(&[id(&rows[0]), id(&rows[1])]);
    let page = notes.new_doc_page("items-paste-atlas");
    let empty = notes.items(&page)[0].clone();

    let pasted = notes.pasted(&id(&empty), "", 0, &flat, "flat");

    assert_eq!(notes.outline_of(&page), vs(&["1:group", "2:note"]));
    assert_eq!(
        field_of_each(&pasted, "items", "properties"),
        vec![
            json!({ "atlas_bounds": "120,-80,0,40", "atlas_side": "left" }),
            json!({
                "atlas_bounds": "24,36,200,60", "atlas_type": "callout", "atlas_side": "bottom"
            }),
        ]
    );
}

// 切り取って貼ると、コピーして貼ったときと同じに、プロパティが写る。切り取りは、コピーのあとに元の項目を消すことである。
#[test]
fn items_cut_and_pasted_keep_their_properties() {
    let notes = Core::new();
    let source = notes.new_doc_page("items-paste-cut-source");
    let rows = notes.fill(&source, &["stays", "first", "second"]);
    notes.set(&rows[1], "plan", "2026-03-01");
    notes.set(&rows[2], "zoom", "1.5");
    let flat = notes.copied(&[id(&rows[1]), id(&rows[2])]);
    notes.delete_item(&id(&rows[1]));
    notes.delete_item(&id(&rows[2]));
    let page = notes.new_doc_page("items-paste-cut");
    let empty = notes.items(&page)[0].clone();

    let pasted = notes.pasted(&id(&empty), "", 0, &flat, "flat");

    assert_eq!(notes.outline_of(&source), vs(&["1:stays"]));
    assert_eq!(notes.outline_of(&page), vs(&["1:first", "1:second"]));
    assert_eq!(
        field_of_each(&pasted, "items", "properties"),
        vec![json!({ "plan": "2026-03-01" }), json!({ "zoom": "1.5" })]
    );
}

// 定義のないキーのプロパティも写る。ファイルの取り込みと同じに、キーは名前が決める型の仮の定義を得る。
#[test]
fn a_property_whose_key_has_no_definition_is_pasted_as_a_file_brings_it_in() {
    let notes = Core::new();
    let page = notes.new_doc_page("items-paste-undefined");
    let rows = notes.fill(&page, &["host"]);
    let flat = "<!-- @ -->\nfirst\n\n<!-- @ sample_key=\"x\" sample_list=\"a,b\" -->\nsecond";

    let pasted = notes.pasted(&id(&rows[0]), "host", 4, flat, "flat");

    assert_eq!(
        pasted["items"][1]["properties"],
        json!({ "sample_key": "x", "sample_list": ["a", "b"] })
    );
}
