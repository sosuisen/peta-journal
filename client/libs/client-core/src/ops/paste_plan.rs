//! What a paste makes of an item (ADR 098): the pieces a pasted text is cut into, joined with
//! the body around the cursor, each of one top-level block. It was `journal-core`'s
//! `application/paste.rs`. Nothing here reads or writes anything.

use std::collections::BTreeMap;

use flatmarkdown::BodyOptions;
use property_names::ValueType;

use crate::file_body::{body_and_cursor_in_file, moved_cursor};
use crate::model::{PasteMode, PropertyValue};
use crate::util::{char_len, split_at_char};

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

/// The keys of a metadata line that a pasted item does not take: the fields of the item,
/// which are not properties, its id and dates, which are the new item's own, and the tags,
/// which come from the hashtags of the body.
const KEYS_NOT_COPIED: [&str; 7] = [
    "idx",
    "collapsed",
    "transclude",
    "id",
    "created",
    "modified",
    "tags",
];

/// Plans the paste of `text` at the character `cursor` of `body`, the text an editor has now.
/// The first piece joins the text before the cursor, and the last piece takes the text after
/// it. A joined piece of two top-level blocks or more is split again (ADR 098).
///
/// Only Flat Markdown copied in this app brings properties. An item with text keeps its own,
/// so the first piece brings its properties only into a `body` that is empty or white space.
pub fn plan(body: &str, cursor: usize, text: &str, mode: PasteMode) -> PastePlan {
    // The closing lines go after the body, so the cursor stays where it is (ADR 050)
    let closed = flatmarkdown::close_blocks(body);
    let (mut fragments, end) = match mode {
        // Text pasted as it is reads as typed text: its blank lines are in the item (ADR 075)
        PasteMode::Raw => {
            let (before, after) = split_at_char(&closed, cursor);
            let joined = format!("{before}{text}{after}");
            let (file, end) = body_and_cursor_in_file(&joined, char_len(before) + char_len(text));
            (vec![Fragment::whole(file)], end)
        }
        PasteMode::Auto | PasteMode::Flat => {
            let (file, cursor) = body_and_cursor_in_file(&closed, cursor);
            let (before, after) = split_at_char(&file, cursor);
            let mut fragments = fragments_of(before, text, mode);
            let last = fragments.len() - 1;
            let mut end = char_len(&fragments[last].body);
            if last == 0 {
                end += char_len(before);
            }
            fragments[0].body.insert_str(0, before);
            fragments[last].body.push_str(after);
            (fragments, end)
        }
    };
    if !body.trim().is_empty() {
        // An item with text keeps its own properties. An empty one takes those of the piece
        fragments[0].properties.clear();
    }
    let last = fragments.len() - 1;
    let mut pieces = Vec::new();
    let (mut cursor_piece, mut cursor) = (0, 0);
    for (i, fragment) in fragments.into_iter().enumerate() {
        let mut blocks = flatmarkdown::split_into_blocks(&fragment.body);
        if blocks.is_empty() {
            blocks.push(String::new());
        }
        if i == last {
            let (block, at) = locate(&fragment.body, &blocks, end);
            let shown = flatmarkdown::body_from_file(&blocks[block]);
            cursor_piece = pieces.len() + block;
            cursor = moved_cursor(&blocks[block], &shown, at);
        }
        let mut properties = Some(fragment.properties);
        pieces.extend(blocks.iter().map(|block| Piece {
            body: flatmarkdown::body_from_file(block),
            level: fragment.level,
            // The first block keeps the properties of its fragment
            properties: properties.take().unwrap_or_default(),
        }));
    }
    PastePlan {
        pieces,
        cursor_piece,
        cursor,
    }
}

/// A part of a pasted text, as the file has it, before it is split into blocks.
struct Fragment {
    body: String,
    level: i32,
    properties: BTreeMap<String, PropertyValue>,
}

impl Fragment {
    fn whole(body: String) -> Fragment {
        Fragment {
            body,
            level: 0,
            properties: BTreeMap::new(),
        }
    }
}

/// Cuts a pasted text into fragments, as the file has them. `before` is the text before the
/// cursor in the file.
fn fragments_of(before: &str, text: &str, mode: PasteMode) -> Vec<Fragment> {
    let mut fragments = match mode {
        PasteMode::Auto if text.trim_start().starts_with("- ") => {
            from_page(&tree_markdown_to_flat_markdown(text))
        }
        // Plain text pasted into a block is in the block: its blank lines do not end an item
        PasteMode::Auto if flatmarkdown::has_unclosed_block(before) => {
            vec![Fragment::whole(text.to_string())]
        }
        _ => from_page(text),
    };
    if mode != PasteMode::Flat {
        // Only what this app copied brings properties: text from outside makes none
        for fragment in &mut fragments {
            fragment.properties.clear();
        }
    }
    fragments
}

/// Cuts Flat Markdown into items as a page is cut. The levels count from the first item.
fn from_page(flat: &str) -> Vec<Fragment> {
    let items = flatmarkdown::parse_page_with(flat, &BodyOptions::relative_page_links()).items;
    let Some(top) = items.first().map(|item| item.level) else {
        // Nothing to paste: the body is still written, as it may hold text not saved yet
        return vec![Fragment::whole(String::new())];
    };
    items
        .into_iter()
        .map(|item| Fragment {
            level: item.level.saturating_sub(top) as i32,
            properties: copied_properties(&item.properties),
            body: item.body,
        })
        .collect()
}

/// The properties a metadata line gives to a pasted item. A key with a letter a key cannot
/// have is left out.
fn copied_properties(written: &BTreeMap<String, String>) -> BTreeMap<String, PropertyValue> {
    written
        .iter()
        .filter(|(key, _)| !KEYS_NOT_COPIED.contains(&key.as_str()) && is_key(key))
        .map(|(key, value)| {
            let value = match property_names::type_of(key) {
                ValueType::List => PropertyValue::List(list_values(value)),
                _ => PropertyValue::Text(value.clone()),
            };
            (key.clone(), value)
        })
        .collect()
}

/// Whether a name can be a key: letters, digits, `_` and `-` (journal-core's `validate_key`).
fn is_key(name: &str) -> bool {
    !name.is_empty() && (name.chars()).all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// The values of a list written in a metadata line: separated by commas.
fn list_values(value: &str) -> Vec<String> {
    (value.split(','))
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_string)
        .collect()
}

/// The block of `blocks`, the blocks of `file` in their order, that holds the character
/// `cursor` of `file`, and the place of the cursor in it. A block is the lines of `file` from
/// its first line on: the blank lines between blocks are in no block, and a cursor there goes
/// to the end of the block above.
pub(crate) fn locate(file: &str, blocks: &[String], cursor: usize) -> (usize, usize) {
    let head: String = file.chars().take(cursor).collect();
    let row = head.matches('\n').count();
    let column = head.rsplit('\n').next().map_or(0, char_len);
    let lines: Vec<&str> = file.split('\n').collect();
    let (mut found, mut start, mut from) = (0, 0, 0);
    for (i, block) in blocks.iter().enumerate() {
        let first = block.split('\n').next().unwrap_or_default();
        let Some(at) = (from..lines.len()).find(|&l| lines[l] == first) else {
            break;
        };
        if at > row {
            break;
        }
        (found, start) = (i, at);
        from = at + block.split('\n').count();
    }
    let block = &blocks[found];
    let above: usize = (block.split('\n').take(row - start))
        .map(|line| char_len(line) + 1)
        .sum();
    (found, (above + column).min(char_len(block)))
}

/// Converts Tree Markdown (a nested list) into Flat Markdown. Each list item becomes an item;
/// an item deeper than the top level gets a metadata line whose number of `@` is its level.
pub fn tree_markdown_to_flat_markdown(tree: &str) -> String {
    let text = tree.replace('\r', "");
    let mut items: Vec<String> = Vec::new();
    let mut current: Option<(String, usize)> = None;
    let mut prefix_len = 0;
    for line in text.split('\n') {
        if let Some((pos, level)) = list_marker(line) {
            if let Some((body, level)) = current.take() {
                items.push(flat_item(&body, level));
            }
            // The indent and "- "
            prefix_len = pos + 2;
            let mut first_line = line[prefix_len..].to_string();
            // A task keeps its "- ", so that it is read as a task
            if first_line.starts_with("[ ] ") || first_line.starts_with("[x] ") {
                first_line.insert_str(0, "- ");
            }
            current = Some((first_line, level));
        } else if let Some((body, _)) = current.as_mut() {
            if char_len(line) >= prefix_len {
                // A line that goes on: the prefix of its item is cut
                body.push('\n');
                body.extend(line.chars().skip(prefix_len));
            }
        }
    }
    if let Some((body, level)) = current {
        items.push(flat_item(&body, level));
    }
    items.join("\n\n")
}

/// One Flat Markdown item: the body, with a metadata line when it is nested.
fn flat_item(body: &str, level: usize) -> String {
    match level {
        0 | 1 => body.to_string(),
        _ => format!("<!-- {} -->\n{body}", "@".repeat(level)),
    }
}

/// The place of the "- " of a list item after its indent, two spaces or a tab a level, and
/// its level.
fn list_marker(line: &str) -> Option<(usize, usize)> {
    let bytes = line.as_bytes();
    let (mut pos, mut level) = (0, 1);
    loop {
        match bytes.get(pos..pos + 2) {
            Some(b"- ") => return Some((pos, level)),
            Some(b"  ") => pos += 2,
            _ if bytes.get(pos) == Some(&b'\t') => pos += 1,
            _ => return None,
        }
        level += 1;
    }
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
        let plan = plan("", 0, flat, PasteMode::Flat);
        assert_eq!(bodies(&plan), ["- A\n- B", "C"]);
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

    // 同じ行で始まる2つ目のブロックの中に貼ると、カーソルはそのブロックの中の、貼った文の直後に来る。
    #[test]
    fn the_cursor_is_found_in_a_later_block_that_starts_with_the_same_line() {
        let body = "```\na\n```\n```\n\n```";
        let plan = plan(body, "```\na\n```\n```\n".len(), "b", PasteMode::Auto);
        assert_eq!(bodies(&plan), ["```\na\n```", "```\nb\n```"]);
        assert_eq!((plan.cursor_piece, plan.cursor), (1, 5));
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
        let flat =
            "<!-- @ -->\nfirst\n\n<!-- @ plan=\"2026-03-01\" member_list=\"ann, bob\" -->\nsecond";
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
        let flat =
            "<!-- @ plan=\"2026-03-01\" -->\nfirst\n\n<!-- @@ plan=\"2026-03-02\" -->\nsecond";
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
