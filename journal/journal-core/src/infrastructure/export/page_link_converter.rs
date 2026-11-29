//! Converts page links between the in-app form and the on-disk form of a page body.
//! In the app a body holds wikilinks (`[[path]]`, `[[path#id|label]]`) and hashtags (`#tag`).
//! On disk they become Markdown links whose destination is the path of the target file relative
//! to the file being written. Text inside fenced code blocks and inline code spans is never converted.

use std::sync::LazyLock;

use regex::{Captures, Regex};

use crate::domain::wikilink::PathRename;
use crate::domain::{hashtag, journal_name};

use super::path_mapper;

static WIKILINK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[\[([^\[\]|]+?)(?:\|([^\[\]]*))?\]\]").unwrap());
/// `(?<=^| )#tag`: the regex crate has no look-behind, so the preceding character is captured.
static HASHTAG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)(^| )#([\p{L}\p{N}_/-]+)").unwrap());
/// `(?<!!)[label](dest)`: the preceding character is captured and checked for `!`.
static MARKDOWN_LINK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(^|[^!])\[([^\[\]]*)\]\((<[^<>]*>|[^()\s]+)\)").unwrap());
/// A hashtag where the parser may see one: at the start of a text node, which is also right
/// after emphasis, or after a space.
static BODY_HASHTAG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)(^|[ *_~])#([\p{L}\p{N}_/-]+)").unwrap());
static INLINE_CODE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"`+").unwrap());
static FENCE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s{0,3}(```|~~~)").unwrap());

/// Rewrites wikilinks and hashtags as relative Markdown links for the file at `source_rel_path`.
pub fn to_markdown_links(body: &str, source_rel_path: &str) -> String {
    let source_dir = dir_of(source_rel_path);
    map_outside_code(body, &|text| {
        hashtags_to_links(&wikilinks_to_links(text, source_dir), source_dir)
    })
}

/// Rewrites relative Markdown links that point at a page file back into wikilinks and hashtags.
pub fn to_wikilinks(body: &str, source_rel_path: &str) -> String {
    let source_dir = dir_of(source_rel_path);
    map_outside_code(body, &|text| links_to_wikilinks(text, source_dir))
}

/// Renames the tag `old`, and the tags under it, in the hashtags of a body, as
/// `hashtag::renamed` says. Code stays as it is.
pub fn rename_hashtags(body: &str, old: &str, new: &str) -> String {
    map_outside_code(body, &|text| {
        BODY_HASHTAG
            .replace_all(text, |m: &Captures| {
                let whole = m.get(0).map(|g| g.as_str()).unwrap_or("");
                let lead = m.get(1).map(|g| g.as_str()).unwrap_or("");
                let raw = m.get(2).map(|g| g.as_str()).unwrap_or("");
                let tag = trim_trailing_slashes(raw);
                match hashtag::renamed(tag, old, new) {
                    Some(renamed) => format!("{lead}#{renamed}{}", &raw[tag.len()..]),
                    None => whole.to_string(),
                }
            })
            .into_owned()
    })
}

/// Gives the wikilinks of a body that name a renamed page the path they name it by now, as
/// `PathRename::renamed` says. Code stays as it is.
pub fn rename_wikilinks(body: &str, rename: &PathRename) -> String {
    map_outside_code(body, &|text| {
        WIKILINK
            .replace_all(text, |m: &Captures| {
                let whole = m.get(0).map(|g| g.as_str()).unwrap_or("");
                let target = m.get(1).map(|g| g.as_str()).unwrap_or("");
                let label = m.get(2).map(|g| format!("|{}", g.as_str()));
                let (path, item) = page_urls::split_wikilink(target);
                let item = item.map(|item| format!("#{item}"));
                match rename.renamed(path) {
                    Some(path) => format!(
                        "[[{path}{}{}]]",
                        item.unwrap_or_default(),
                        label.unwrap_or_default()
                    ),
                    None => whole.to_string(),
                }
            })
            .into_owned()
    })
}

// ---- export direction ----

fn wikilinks_to_links(text: &str, source_dir: &str) -> String {
    WIKILINK
        .replace_all(text, |m: &Captures| {
            let target = m.get(1).map(|g| g.as_str()).unwrap_or("");
            let label = m.get(2).map(|g| g.as_str());
            let (page_path, item) = page_urls::split_wikilink(target);
            let file = escaped_file(&relative_target(source_dir, page_path));
            let dest = match item {
                Some(item) => format!("{file}#{item}"),
                None => file,
            };
            markdown_link(label.unwrap_or(target), &dest)
        })
        .into_owned()
}

fn hashtags_to_links(text: &str, source_dir: &str) -> String {
    HASHTAG
        .replace_all(text, |m: &Captures| {
            let lead = m.get(1).map(|g| g.as_str()).unwrap_or("");
            let raw = m.get(2).map(|g| g.as_str()).unwrap_or("");
            let tag = trim_trailing_slashes(raw);
            if tag.is_empty() || tag.starts_with('/') {
                return m.get(0).map(|g| g.as_str()).unwrap_or("").to_string();
            }
            let rest = &raw[tag.len()..];
            format!(
                "{lead}{}{rest}",
                markdown_link(
                    &format!("#{tag}"),
                    &relativize(source_dir, &page_file_of(tag))
                )
            )
        })
        .into_owned()
}

/// The path of a file as a link writes it. A `#` of a name would start the item id, and a `%`
/// would be read back as the start of an escape, so both are escaped. Other characters stay,
/// so that a person can read the file (ADR 061).
fn escaped_file(path: &str) -> String {
    path.replace('%', "%25").replace('#', "%23")
}

/// The path of a file from a link, with `%23` and `%25` undone once: `%2523` gives `%23`.
fn unescaped_file(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    let mut rest = path;
    while let Some(pos) = rest.find('%') {
        out.push_str(&rest[..pos]);
        let after = &rest[pos..];
        if after.starts_with("%23") {
            out.push('#');
        } else if after.starts_with("%25") {
            out.push('%');
        } else {
            out.push_str(&after[..1]);
            rest = &after[1..];
            continue;
        }
        rest = &after[3..];
    }
    out.push_str(rest);
    out
}

fn markdown_link(label: &str, dest: &str) -> String {
    let needs_brackets = dest
        .chars()
        .any(|c| matches!(c, ' ' | '(' | ')' | '<' | '>'));
    if needs_brackets {
        format!("[{label}](<{dest}>)")
    } else {
        format!("[{label}]({dest})")
    }
}

/// The path of the file of a page, or of the folder that a path ending with `/` names, relative
/// to `source_dir`. A folder keeps its `/`, so that the link reads back as a folder.
fn relative_target(source_dir: &str, page_path: &str) -> String {
    if page_path.ends_with('/') {
        return format!("{}/", relativize(source_dir, &format!("docs/{page_path}")));
    }
    relativize(source_dir, &page_file_of(page_path))
}

/// Maps a page path (dirPath + name) to its file path under the markdown root.
fn page_file_of(page_path: &str) -> String {
    let (dir_path, name) = match page_path.rfind('/') {
        Some(pos) => (&page_path[..=pos], &page_path[pos + 1..]),
        None => ("", page_path),
    };
    let page_type = if dir_path.is_empty() && journal_name::is_journal_file_name(name) {
        "journal"
    } else {
        "doc"
    };
    path_mapper::to_rel_path(page_type, dir_path, name)
}

// ---- import direction ----

fn links_to_wikilinks(text: &str, source_dir: &str) -> String {
    MARKDOWN_LINK
        .replace_all(text, |m: &Captures| {
            let lead = m.get(1).map(|g| g.as_str()).unwrap_or("");
            let whole = m.get(0).map(|g| g.as_str()).unwrap_or("");
            let label = m.get(2).map(|g| g.as_str()).unwrap_or("");
            let dest = unwrap_brackets(m.get(3).map(|g| g.as_str()).unwrap_or(""));
            let (file, fragment) = match dest.find('#') {
                Some(pos) => (&dest[..pos], &dest[pos..]),
                None => (dest, ""),
            };
            match target_path_of(source_dir, &unescaped_file(file)) {
                None => whole.to_string(),
                Some(page_path) => {
                    format!("{lead}{}", wikilink_or_hashtag(label, &page_path, fragment))
                }
            }
        })
        .into_owned()
}

fn wikilink_or_hashtag(label: &str, page_path: &str, fragment: &str) -> String {
    if fragment.is_empty() && label == format!("#{page_path}") {
        return format!("#{page_path}");
    }
    let target = format!("{page_path}{fragment}");
    if label == target || label == page_path {
        return format!("[[{target}]]");
    }
    format!("[[{target}|{label}]]")
}

/// The page path a link destination names: a page file, or a folder under `docs/` when the
/// destination ends with `/`.
fn target_path_of(source_dir: &str, file: &str) -> Option<String> {
    let resolved = resolve(source_dir, file)?;
    if file.ends_with('/') {
        return resolved
            .strip_prefix("docs/")
            .map(|folder| format!("{folder}/"));
    }
    page_path_of(&resolved)
}

fn page_path_of(rel_path: &str) -> Option<String> {
    path_mapper::from_rel_path(rel_path).map(|loc| format!("{}{}", loc.dir_path, loc.name))
}

fn unwrap_brackets(dest: &str) -> &str {
    if dest.starts_with('<') && dest.ends_with('>') && dest.len() >= 2 {
        &dest[1..dest.len() - 1]
    } else {
        dest
    }
}

// ---- path helpers (POSIX style, independent of the host file system) ----

fn dir_of(rel_path: &str) -> &str {
    match rel_path.rfind('/') {
        Some(pos) => &rel_path[..pos],
        None => "",
    }
}

/// The path of `target_rel_path` relative to `source_dir`; both are root-relative.
pub fn relativize(source_dir: &str, target_rel_path: &str) -> String {
    let from = segments(source_dir);
    let to = segments(target_rel_path);
    let mut common = 0;
    while common < from.len() && common + 1 < to.len() && from[common] == to[common] {
        common += 1;
    }
    let mut sb = String::new();
    for _ in common..from.len() {
        sb.push_str("../");
    }
    sb.push_str(&to[common..].join("/"));
    sb
}

/// Resolves `relative` against `source_dir`; None when it escapes the root.
pub fn resolve(source_dir: &str, relative: &str) -> Option<String> {
    if relative.is_empty() || relative.starts_with('/') || relative.contains("://") {
        return None;
    }
    let mut stack: Vec<String> = segments(source_dir)
        .into_iter()
        .map(|s| s.to_string())
        .collect();
    for seg in relative.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." {
            stack.pop()?;
        } else {
            stack.push(seg.to_string());
        }
    }
    Some(stack.join("/"))
}

fn segments(path: &str) -> Vec<&str> {
    path.split('/').filter(|s| !s.is_empty()).collect()
}

fn trim_trailing_slashes(s: &str) -> &str {
    s.trim_end_matches('/')
}

// ---- code protection ----

/// Applies `f` to every stretch of text that is outside fenced blocks and inline code.
fn map_outside_code(body: &str, f: &dyn Fn(&str) -> String) -> String {
    let mut out = String::new();
    let mut text_run = String::new();
    let mut in_fence = false;
    let lines: Vec<&str> = body.split('\n').collect();
    for (i, line) in lines.iter().enumerate() {
        let nl = if i < lines.len() - 1 { "\n" } else { "" };
        if FENCE.is_match(line) {
            flush(&mut out, &mut text_run, f);
            out.push_str(line);
            out.push_str(nl);
            in_fence = !in_fence;
        } else if in_fence {
            out.push_str(line);
            out.push_str(nl);
        } else {
            text_run.push_str(line);
            text_run.push_str(nl);
        }
    }
    flush(&mut out, &mut text_run, f);
    out
}

fn flush(out: &mut String, text_run: &mut String, f: &dyn Fn(&str) -> String) {
    if text_run.is_empty() {
        return;
    }
    // Inline code spans stay untouched; only the text between them is converted
    let text = std::mem::take(text_run);
    let mut last = 0;
    let mut pos = 0;
    while pos < text.len() {
        let Some(open) = INLINE_CODE.find_at(&text, pos) else {
            break;
        };
        let ticks = open.as_str();
        // The span closes at the next run of exactly the same number of backticks
        let mut close: Option<(usize, usize)> = None;
        let mut search = open.end();
        while let Some(m) = INLINE_CODE.find_at(&text, search) {
            if m.as_str().len() == ticks.len() {
                close = Some((m.start(), m.end()));
                break;
            }
            search = m.end();
        }
        match close {
            Some((cs, ce)) => {
                out.push_str(&f(&text[last..open.start()]));
                out.push_str(&text[open.start()..ce]);
                last = ce;
                pos = ce;
                let _ = cs;
            }
            None => {
                pos = open.end();
            }
        }
    }
    out.push_str(&f(&text[last..]));
}

#[cfg(test)]
mod tests {
    use super::*;

    const JOURNAL: &str = "journals/2026-09-27.md";
    const NESTED: &str = "docs/a/b.md";

    // ウィキリンクはMarkdownのリンクになり、元に戻る。
    #[test]
    fn a_wikilink_becomes_a_markdown_link_and_back() {
        assert_eq!(
            to_markdown_links("see [[My Page]]", JOURNAL),
            "see [My Page](../docs/My%20Page.md)"
                .replace("%20", " ")
                .replace("(../docs/My Page.md)", "(<../docs/My Page.md>)")
        );
        assert_eq!(
            to_markdown_links("[[My Page]]", NESTED),
            "[My Page](<../My Page.md>)"
        );
        assert_eq!(
            to_wikilinks("[My Page](<../My Page.md>)", NESTED),
            "[[My Page]]"
        );
        assert_eq!(
            to_wikilinks("[label](../docs/x.md#frag)", JOURNAL),
            "[[x#frag|label]]"
        );
        assert_eq!(
            to_markdown_links("[[2026-09-27]]", NESTED),
            "[2026-09-27](../../journals/2026-09-27.md)"
        );
    }

    // ハッシュタグはタグページへのリンクになり、元に戻る。
    #[test]
    fn a_hashtag_becomes_a_link_to_its_tag_page_and_back() {
        assert_eq!(
            to_markdown_links("note #test here", JOURNAL),
            "note [#test](../docs/test.md) here"
        );
        assert_eq!(
            to_markdown_links("#a/b\n#x/", JOURNAL),
            "[#a/b](../docs/a/b.md)\n[#x](../docs/x.md)/"
        );
        let body = "foo#bar \\#esc https://x/#frag";
        assert_eq!(to_markdown_links(body, JOURNAL), body);
        assert_eq!(to_wikilinks("[#test](../docs/test.md)", JOURNAL), "#test");
    }

    // 名前に#を含むページへのリンクは、ファイルのパスの#と%を符号化して書かれ、元に戻る。
    #[test]
    fn a_link_to_a_page_with_a_hash_in_its_name_encodes_the_hash_and_comes_back() {
        let id = "20260426035700_QZ998PX";
        let cases = [
            (
                "[[C#入門]]".to_string(),
                "[C#入門](C%23入門.md)".to_string(),
            ),
            (format!("[[C##{id}]]"), format!("[C##{id}](C%23.md#{id})")),
            ("[[100%]]".to_string(), "[100%](100%25.md)".to_string()),
        ];
        for (wikilink, markdown) in cases {
            assert_eq!(to_markdown_links(&wikilink, "docs/x.md"), markdown);
            assert_eq!(to_wikilinks(&markdown, "docs/x.md"), wikilink);
        }
    }

    // 末尾が/のウィキリンクは、フォルダーへのリンクになり、元に戻る。
    #[test]
    fn a_wikilink_to_a_folder_becomes_a_link_to_the_folder_and_back() {
        let markdown = to_markdown_links("[[Projects/sss-music-player/]]", JOURNAL);
        assert_eq!(
            markdown,
            "[Projects/sss-music-player/](../docs/Projects/sss-music-player/)"
        );
        assert_eq!(
            to_wikilinks(&markdown, JOURNAL),
            "[[Projects/sss-music-player/]]"
        );
    }

    // ファイルのパスの%25と%23は、1回だけ戻される。
    #[test]
    fn the_escapes_of_a_file_path_are_undone_once() {
        assert_eq!(
            to_wikilinks("[a%23b](a%2523b.md)", "docs/x.md"),
            "[[a%23b]]"
        );
    }

    // ハッシュタグが改名される。
    #[test]
    fn renames_hashtags() {
        assert_eq!(
            rename_hashtags("#old and #Old/x, #older", "old", "new"),
            "#new and #new/x, #older"
        );
        assert_eq!(
            rename_hashtags("**#old** foo#old \\#old", "old", "new"),
            "**#new** foo#old \\#old"
        );
        assert_eq!(
            rename_hashtags("#old/\n```\n#old\n```\n`#old`", "old", "new"),
            "#new/\n```\n#old\n```\n`#old`"
        );
    }

    /// The rename of the page `a/Old` to `b/New`
    fn old_to_new() -> PathRename {
        PathRename::Exact {
            old: vec!["a/Old".to_string()],
            new: "b/New".to_string(),
        }
    }

    // ラベルのないページへのリンクは、新しいパスになる。
    #[test]
    fn a_link_without_a_label_takes_the_new_path() {
        assert_eq!(
            rename_wikilinks("see [[a/Old]] here", &old_to_new()),
            "see [[b/New]] here"
        );
    }

    // ラベルのあるリンクは、ラベルを残して新しいパスになる。
    #[test]
    fn a_link_with_a_label_keeps_its_label() {
        assert_eq!(
            rename_wikilinks("[[a/Old|the label]]", &old_to_new()),
            "[[b/New|the label]]"
        );
    }

    // 項目へのリンクは、#IDとラベルを残して新しいパスになる。
    #[test]
    fn a_link_to_an_item_keeps_the_item_id_and_the_label() {
        let id = "20260426035700_QZ998PX";
        assert_eq!(
            rename_wikilinks(
                &format!("[[a/Old#{id}]] [[a/Old#{id}|the label]]"),
                &old_to_new()
            ),
            format!("[[b/New#{id}]] [[b/New#{id}|the label]]")
        );
    }

    // 大文字と小文字だけが違うリンクも書き換わる。
    #[test]
    fn a_link_that_differs_only_in_case_is_rewritten() {
        assert_eq!(rename_wikilinks("[[A/OLD]]", &old_to_new()), "[[b/New]]");
    }

    // 名前の前の部分だけが同じリンクは変わらない。
    #[test]
    fn a_link_whose_path_only_starts_with_the_old_path_stays() {
        let body = "[[a/Oldish]] [[a/Old/x]] [[x/a/Old]]";
        assert_eq!(rename_wikilinks(body, &old_to_new()), body);
    }

    // コードブロックとインラインコードの中のリンクは変わらない。
    #[test]
    fn a_link_in_code_stays() {
        assert_eq!(
            rename_wikilinks("```\n[[a/Old]]\n```\n`[[a/Old]]` [[a/Old]]", &old_to_new()),
            "```\n[[a/Old]]\n```\n`[[a/Old]]` [[b/New]]"
        );
    }

    /// Any body made of the pieces of links, code and folders, with or without the old path
    fn any_body() -> impl proptest::strategy::Strategy<Value = String> {
        use proptest::prelude::*;
        let piece = prop::sample::select(vec![
            "[[", "]]", "|", "#", "`", "```", "\n", "a", "A", "/", "Old", "x", " ", "index",
        ]);
        prop::collection::vec(piece, 0..24).prop_map(|pieces| pieces.concat())
    }

    proptest::proptest! {
        // 古いパスへのリンクを持たない本文は、ページの名前を変えても変わらない。
        #[test]
        fn a_body_without_a_link_to_the_old_path_stays(body in any_body()) {
            let lower = body.to_ascii_lowercase();
            let folder = PathRename::Folder { old: "a".to_string(), new: "b".to_string() };
            if !lower.contains("a/old") {
                proptest::prop_assert_eq!(rename_wikilinks(&body, &old_to_new()), body.clone());
            }
            if !lower.contains("[[a") {
                proptest::prop_assert_eq!(rename_wikilinks(&body, &folder), body.clone());
            }
        }
    }

    // コードの中は変換されない。
    #[test]
    fn code_is_untouched() {
        let body = "```\n[[x]]\n```\n`[[y]]` and [[z]]";
        assert_eq!(
            to_markdown_links(body, JOURNAL),
            "```\n[[x]]\n```\n`[[y]]` and [z](../docs/z.md)"
        );
    }

    // 画像と外部リンクはそのまま残る。
    #[test]
    fn images_and_external_links_stay() {
        assert_eq!(
            to_wikilinks("![img](../docs/x.md)", JOURNAL),
            "![img](../docs/x.md)"
        );
        assert_eq!(
            to_wikilinks("[a](https://x.y/z.md)", JOURNAL),
            "[a](https://x.y/z.md)"
        );
        assert_eq!(
            to_wikilinks("[a](../../etc.md)", JOURNAL),
            "[a](../../etc.md)"
        );
    }

    // パスは相対にされ、また解決される。
    #[test]
    fn a_path_is_made_relative_and_resolved_again() {
        assert_eq!(relativize("docs/a", "docs/b.md"), "../b.md");
        assert_eq!(relativize("journals", "docs/x.md"), "../docs/x.md");
        assert_eq!(relativize("docs", "docs/x.md"), "x.md");
        assert_eq!(resolve("docs/a", "../b.md"), Some("docs/b.md".to_string()));
        assert_eq!(resolve("docs", "../../x.md"), None);
    }
}
