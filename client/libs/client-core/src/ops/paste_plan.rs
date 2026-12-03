//! What a paste makes of an item (ADR 098): the pieces a pasted text is cut into, joined with
//! the body around the cursor, each of one top-level block. It was `journal-core`'s
//! `application/paste.rs`. Nothing here reads or writes anything.

use std::collections::BTreeMap;

use crate::model::{PasteMode, PropertyValue};

/// A part of a paste that is one item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    /// The body, as the shell sees it.
    pub body: String,
    /// How many levels below the first piece this piece is; never above it.
    pub level: i32,
    /// The properties the item gets, from the metadata line of Flat Markdown copied in this
    /// app.
    pub properties: BTreeMap<String, PropertyValue>,
}

/// What to write for a paste. The first piece is the new body of the item pasted into, and
/// each piece after it is a new item below the one before.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PastePlan {
    pub pieces: Vec<Piece>,
    /// The piece with the cursor right after the pasted text.
    pub cursor_piece: usize,
    /// The cursor right after the pasted text, as a character index in its piece.
    pub cursor: usize,
}

/// Plans the paste of `text` at the character `cursor` of `body`, the text an editor has now.
pub fn plan(_body: &str, _cursor: usize, _text: &str, _mode: PasteMode) -> PastePlan {
    todo!()
}

/// Converts Tree Markdown (a nested list) into Flat Markdown.
pub fn tree_markdown_to_flat_markdown(_tree: &str) -> String {
    todo!()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bodies(plan: &PastePlan) -> Vec<&str> {
        plan.pieces.iter().map(|p| p.body.as_str()).collect()
    }

    fn levels(plan: &PastePlan) -> Vec<i32> {
        plan.pieces.iter().map(|p| p.level).collect()
    }

    fn texts(pairs: &[(&str, &str)]) -> BTreeMap<String, PropertyValue> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), PropertyValue::Text(v.to_string())))
            .collect()
    }

    // 1つの断片は、カーソルの位置で項目の本文に入り、カーソルはその直後に来る。
    #[test]
    fn one_pasted_piece_goes_into_the_body_at_the_cursor() {
        let plan = plan("ab", 1, "X", PasteMode::Auto);
        assert_eq!(bodies(&plan), ["aXb"]);
        assert_eq!((plan.cursor_piece, plan.cursor), (0, 2));
    }

    // 複数の断片は新しい項目になり、最後の断片がカーソルより後ろの文字を受け取る。
    #[test]
    fn several_pieces_and_the_last_takes_the_text_after_the_cursor() {
        let plan = plan("ab", 1, "X\n\nY\n\nZ", PasteMode::Auto);
        assert_eq!(bodies(&plan), ["aX", "Y", "Zb"]);
        assert_eq!(levels(&plan), [0, 0, 0]);
        assert_eq!((plan.cursor_piece, plan.cursor), (2, 1));
    }

    // メタデータの行が決める階層は、最初の断片からの差になる。
    #[test]
    fn the_levels_are_the_distance_from_the_first_piece() {
        let flat = "<!-- @@ -->\nA\n\n<!-- @@@ -->\nB\n\n<!-- @@@@ -->\nC";
        let plan = plan("host", 4, flat, PasteMode::Auto);
        assert_eq!(bodies(&plan), ["hostA", "B", "C"]);
        assert_eq!(levels(&plan), [0, 1, 2]);
    }

    // 最初の断片より浅い断片は、最初の断片と同じ階層になる。
    #[test]
    fn a_piece_above_the_first_one_gets_its_level() {
        let flat = "<!-- @@@ -->\nA\n\n<!-- @@ -->\nB";
        let plan = plan("host", 4, flat, PasteMode::Auto);
        assert_eq!(levels(&plan), [0, 0]);
    }

    // `auto`では、`- `で始まる文字列が木の形のMarkdownとして読まれ、字下げが階層になる。
    #[test]
    fn an_auto_paste_reads_text_that_starts_with_a_dash_as_tree_markdown() {
        let plan = plan("host", 4, "- A\n  - B\n- C", PasteMode::Auto);
        assert_eq!(bodies(&plan), ["hostA", "B", "C"]);
        assert_eq!(levels(&plan), [0, 1, 0]);
    }

    // `raw`では、木の形のMarkdownは変換されず、空行で段落を挟んだ文は1つの項目に入る。
    #[test]
    fn a_raw_paste_keeps_paragraphs_with_a_blank_line_in_one_item() {
        let plan = plan("ab", 1, "- X\n\nY", PasteMode::Raw);
        assert_eq!(bodies(&plan), ["a- X\n\nYb"]);
        assert_eq!((plan.cursor_piece, plan.cursor), (0, 7));
    }

    // `raw`でも、見出しのように空行のないブロックの境目では分かれる。
    #[test]
    fn a_raw_paste_is_split_where_a_block_ends_without_a_blank_line() {
        let plan = plan("", 0, "# Title\ntext", PasteMode::Raw);
        assert_eq!(bodies(&plan), ["# Title", "text"]);
        assert_eq!((plan.cursor_piece, plan.cursor), (1, 4));
    }

    // `raw`で貼った文がメタデータの行を持っていても、プロパティは作られない。印も本文の文字として入る。
    #[test]
    fn a_raw_paste_makes_no_properties() {
        let text = "<!-- @ plan=\"2026-03-01\" -->\nfirst";
        let plan = plan("", 0, text, PasteMode::Raw);
        assert!(plan.pieces.iter().all(|p| p.properties.is_empty()));
        assert!(plan.pieces[0].body.starts_with("<!-- @"), "{plan:?}");
    }

    // `flat`では、`- `で始まる文字列も木の形として読まれない。
    #[test]
    fn a_flat_paste_does_not_read_a_dash_as_tree_markdown() {
        let flat = "- A\n- B\n\n<!-- @@ -->\nC";
        let plan = plan("host", 4, flat, PasteMode::Flat);
        assert_eq!(bodies(&plan), ["host- A\n- B", "C"]);
        assert_eq!(levels(&plan), [0, 1]);
    }

    // `auto`で、閉じていないブロックの中に貼った文字列は分かれない。コードブロックでも、引用でも同じである。
    #[test]
    fn an_auto_paste_inside_a_block_is_not_split() {
        for (body, cursor) in [("```\ncode\n```", 8), (">>>\nquote\n>>>", 9)] {
            let plan = plan(body, cursor, "X\n\nY", PasteMode::Auto);
            let (before, after) = body.split_at(cursor);
            assert_eq!(bodies(&plan), [format!("{before}X\n\nY{after}")]);
            assert_eq!((plan.cursor_piece, plan.cursor), (0, cursor + 4));
        }
    }

    // 閉じていない本文に貼るときは、閉じる記号を補ってから貼る。貼る位置は変わらない（ADR 050）。
    #[test]
    fn a_paste_into_an_open_block_closes_the_body() {
        let plan = plan(">>>\nab", 6, "X", PasteMode::Auto);
        assert_eq!(bodies(&plan), [">>>\nabX\n>>>"]);
        assert_eq!(plan.cursor, 7);
    }

    // 空の文字列を貼ると、本文だけが残る。
    #[test]
    fn pasting_nothing_leaves_the_body() {
        let plan = plan("saved and typed", 5, "", PasteMode::Auto);
        assert_eq!(bodies(&plan), ["saved and typed"]);
        assert_eq!((plan.cursor_piece, plan.cursor), (0, 5));
    }

    // カーソルの前後の本文とつないだ断片が2つのブロックになると、さらに分ける。
    #[test]
    fn a_joined_piece_of_two_blocks_is_split_again() {
        let plan = plan("# H1\n", 5, "Para", PasteMode::Auto);
        assert_eq!(bodies(&plan), ["# H1", "Para"]);
        assert_eq!(levels(&plan), [0, 0]);
        assert_eq!((plan.cursor_piece, plan.cursor), (1, 4));
    }

    // 最後の断片とカーソルの後ろの本文が2つのブロックになると、カーソルは貼った文の終わりのブロックに来る。
    #[test]
    fn the_cursor_stays_at_the_end_of_the_pasted_text_when_the_last_piece_is_split() {
        let plan = plan("ab\n# H", 2, "X\n\nY\n", PasteMode::Auto);
        assert_eq!(bodies(&plan), ["abX", "Y", "# H"]);
        assert_eq!((plan.cursor_piece, plan.cursor), (1, 1));
    }

    // 段落の間の空行は、シェルの見る空行のまま本文に入る（ADR 070）。
    #[test]
    fn blank_lines_of_the_body_stay_blank_lines() {
        let plan = plan("a\n\nb", 4, "X", PasteMode::Auto);
        assert_eq!(bodies(&plan), ["a\n\nbX"]);
        assert_eq!(plan.cursor, 5);
    }

    // このアプリでコピーした文（`flat`）では、新しい項目がメタデータの行のプロパティを持つ。リストのキーはリストになる。
    #[test]
    fn a_flat_paste_gives_the_properties_of_the_metadata_lines() {
        let flat = "<!-- @ -->\nfirst\n\n<!-- @ plan=\"2026-03-01\" member_list=\"ann, bob\" -->\nsecond";
        let plan = plan("host", 4, flat, PasteMode::Flat);
        let mut expected = texts(&[("plan", "2026-03-01")]);
        expected.insert(
            "member_list".into(),
            PropertyValue::List(vec!["ann".into(), "bob".into()]),
        );
        assert_eq!(plan.pieces[1].properties, expected);
    }

    // 新しい項目は、コピー元のid、作成日、更新日、並びの値、畳み、トランスクルージョン、タグを写さない。
    #[test]
    fn a_flat_paste_does_not_copy_the_fields_of_the_item() {
        let copied = "2026-09-29-00-00-02-AAAAAAA";
        let flat = format!(
            "<!-- @ -->\nfirst\n\n<!-- @ {copied} id=\"{copied}\" created=\"2026-01-01T00:00:00Z\" modified=\"2026-01-02T00:00:00Z\" idx=\"a0\" collapsed=\"true\" transclude=\"{copied}\" tags=\"x\" plan=\"2026-03-01\" -->\nsecond"
        );
        let plan = plan("host", 4, &flat, PasteMode::Flat);
        assert_eq!(plan.pieces[1].properties, texts(&[("plan", "2026-03-01")]));
    }

    // キーにできない文字を持つキーは写さない。
    #[test]
    fn a_key_with_a_letter_a_key_cannot_have_is_left_out() {
        let flat = "<!-- @ -->\nfirst\n\n<!-- @ bad.key=\"x\" good_key=\"y\" -->\nsecond";
        let plan = plan("host", 4, flat, PasteMode::Flat);
        assert_eq!(plan.pieces[1].properties, texts(&[("good_key", "y")]));
    }

    // アプリの外から来た文（`auto`）は、メタデータの行を持っていても、プロパティを作らない。
    #[test]
    fn an_auto_paste_makes_no_properties() {
        let flat = "<!-- @ plan=\"2026-03-01\" -->\nfirst\n\n<!-- @@ plan=\"2026-03-02\" -->\nsecond";
        let plan = plan("", 0, flat, PasteMode::Auto);
        assert_eq!(bodies(&plan), ["first", "second"]);
        assert_eq!(levels(&plan), [0, 1]);
        assert!(plan.pieces.iter().all(|p| p.properties.is_empty()));
    }

    // 文のある項目に貼ると、その項目は自分のプロパティを保つ。1つ目の断片のプロパティは写さない。
    #[test]
    fn an_item_with_text_takes_no_properties_of_the_first_piece() {
        let flat = "<!-- @ plan=\"2026-03-01\" -->\nfirst";
        let plan = plan("host", 4, flat, PasteMode::Flat);
        assert!(plan.pieces[0].properties.is_empty());
    }

    // 空の項目や空白だけの項目は、1つ目の断片のプロパティを受け取る。
    #[test]
    fn an_empty_item_takes_the_properties_of_the_first_piece() {
        let flat = "<!-- @ plan=\"2026-03-01\" -->\nfirst";
        for body in ["", " \n\t"] {
            let plan = plan(body, char_count(body), flat, PasteMode::Flat);
            assert_eq!(plan.pieces[0].properties, texts(&[("plan", "2026-03-01")]));
        }
    }

    fn char_count(text: &str) -> usize {
        text.chars().count()
    }

    // 木のMarkdownは、レベルをマーカーにした平らなMarkdownになる。
    #[test]
    fn tree_markdown_becomes_flat_markdown_with_levels_as_markers() {
        let flat = tree_markdown_to_flat_markdown("- a\n  - b\n    second line\n- [ ] c");
        assert_eq!(flat, "a\n\n<!-- @@ -->\nb\nsecond line\n\n- [ ] c");
    }

    // タブの字下げも1つの階層で、CRは除かれる。
    #[test]
    fn a_tab_is_one_level_and_carriage_returns_are_dropped() {
        let flat = tree_markdown_to_flat_markdown("- a\r\n\t- [x] b");
        assert_eq!(flat, "a\n\n<!-- @@ -->\n- [x] b");
    }

    // 空の木のMarkdownからは、空の平らなMarkdownになる。
    #[test]
    fn empty_tree_markdown_gives_empty_flat_markdown() {
        assert_eq!(tree_markdown_to_flat_markdown(""), "");
    }
}
