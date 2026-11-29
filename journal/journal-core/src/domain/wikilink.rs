//! Extracts the target paths of wikilinks from a parsed AST.

use flatmarkdown_ast::Node;

use crate::domain::hashtag;
use crate::domain::model::Page;

/// Collects the page path of every wikilink under `ast`, deduplicated and in order.
/// `[[a/b#<item id>|label]]` gives `a/b`: the item id names an item, not the page. Any other
/// `#` is a part of the name, as in `[[C#]]`.
pub fn extract_wikilink_paths(ast: &Node) -> Vec<String> {
    let mut paths: Vec<String> = Vec::new();
    collect(ast, &mut paths);
    paths
}

fn collect(node: &Node, paths: &mut Vec<String>) {
    if let Node::Wikilink { url, .. } = node {
        let path = page_urls::split_wikilink(url).0.trim();
        if !path.is_empty() && !paths.iter().any(|p| p == path) {
            paths.push(path.to_string());
        }
    }
    for child in node.children() {
        collect(child, paths);
    }
}

/// The paths a wikilink may name the page by. An index page is named by its folder too, as
/// opening `[[a]]` shows `a/index`; a journal by its name alone.
pub fn link_paths_of(page: &Page) -> Vec<String> {
    let dir = page.dir_path.trim_end_matches('/');
    if page.page_type == "doc" && page.is_index() && !dir.is_empty() {
        return vec![dir.to_string(), page.title()];
    }
    vec![link_path_of(page)]
}

/// The path a new wikilink names the page by: a journal by its name alone.
fn link_path_of(page: &Page) -> String {
    if page.page_type != "doc" {
        return page.name.clone();
    }
    page.title()
}

/// How the paths of the wikilinks to a page change when the page is renamed or moved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PathRename {
    /// A link that names the page by one of the `old` paths names it by `new`.
    Exact { old: Vec<String>, new: String },
    /// The page is the index page of the folder `old`, which is now `new`: a link to the
    /// folder, to its index page, or to anything under it names the same thing under `new`.
    Folder { old: String, new: String },
}

impl PathRename {
    /// How the links to the page `old` change when it becomes `new`. None when no link does.
    pub fn of(old: &Page, new: &Page) -> Option<PathRename> {
        let folder = |page: &Page| page.dir_path.trim_end_matches('/').to_string();
        if !(old.is_index() && new.is_index()) {
            // An index page that becomes a plain page leaves its folder with no page in it
            let (old, new) = (link_paths_of(old), link_path_of(new));
            return (!old.iter().all(|o| *o == new)).then_some(PathRename::Exact { old, new });
        }
        let (old, new) = (folder(old), folder(new));
        (old != new).then_some(PathRename::Folder { old, new })
    }

    /// The paths that a link to the page starts with.
    pub fn old_paths(&self) -> Vec<&str> {
        match self {
            PathRename::Exact { old, .. } => old.iter().map(String::as_str).collect(),
            PathRename::Folder { old, .. } => vec![old.as_str()],
        }
    }

    /// The path a link names once the page is renamed. None when the link does not name the
    /// page.
    pub fn renamed(&self, path: &str) -> Option<String> {
        match self {
            PathRename::Exact { old, new } => old
                .iter()
                .any(|o| o.eq_ignore_ascii_case(path))
                .then(|| new.clone()),
            // The same rule as a tag under a renamed tag
            PathRename::Folder { old, new } => hashtag::renamed(path, old, new),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::application::markdown_parser::MarkdownParser;

    // パスは項目のidを除いて、重複なく集められる。
    #[test]
    fn collects_the_paths_without_the_item_id() {
        let ast = MarkdownParser.parse("[[Wiki]] [[a/b#20260426035700_QZ998PX|label]] [[Wiki]]");
        assert_eq!(extract_wikilink_paths(&ast), vec!["Wiki", "a/b"]);
    }

    // 名前の#はページ名の一部で、項目のidの前の#だけが区切りである。
    #[test]
    fn a_hash_is_a_part_of_the_name_unless_an_item_id_follows_it() {
        let ast = MarkdownParser.parse("[[C#]] [[C##20260426035700_QZ998PX]] [[F#入門]]");
        assert_eq!(extract_wikilink_paths(&ast), vec!["C#", "F#入門"]);
    }

    /// A document page in the folder
    fn doc(dir_path: &str, name: &str) -> Page {
        let id = hmtid::Hmtid::parse("2026-11-29-00-00-00-AAAAAAA").unwrap();
        Page::new(id, dir_path, name, "doc", 0)
    }

    /// The path a link names once the page `old` becomes `new`
    fn renamed(old: &Page, new: &Page, link: &str) -> Option<String> {
        PathRename::of(old, new)?.renamed(link)
    }

    // 普通のページの名前を変えると、そのパスへのリンクだけが新しいパスになる。フォルダーへのリンクは変わらない。
    #[test]
    fn a_renamed_plain_page_takes_only_the_links_to_its_path_along() {
        let (old, new) = (doc("a/", "Old"), doc("b/", "New"));
        assert_eq!(renamed(&old, &new, "a/old"), Some("b/New".to_string()));
        assert_eq!(renamed(&old, &new, "a"), None);
    }

    // 普通のページをindexページにすると、そのパスへのリンクだけが新しいパスになる。
    #[test]
    fn a_plain_page_made_an_index_page_takes_only_the_links_to_its_path_along() {
        let (old, new) = (doc("a/", "Old"), doc("c/", "index"));
        assert_eq!(renamed(&old, &new, "a/Old"), Some("c/index".to_string()));
        assert_eq!(renamed(&old, &new, "a/x"), None);
    }

    // ジャーナルへのリンクは、名前で書き換わる。フォルダーは名前に入らない。
    #[test]
    fn a_link_to_a_journal_follows_its_name() {
        let id = hmtid::Hmtid::parse("2026-11-29-00-00-00-AAAAAAA").unwrap();
        let old = Page::new(id.clone(), "x/", "2026-11-28", "journal", 0);
        let new = Page::new(id, "y/", "2026-11-29", "journal", 0);
        assert_eq!(
            renamed(&old, &new, "2026-11-28"),
            Some("2026-11-29".to_string())
        );
    }

    // パスが変わらなければ、書き換えはない。
    #[test]
    fn a_page_whose_links_name_it_as_before_rewrites_nothing() {
        let id = hmtid::Hmtid::parse("2026-11-29-00-00-00-AAAAAAA").unwrap();
        let journal = |dir: &str| Page::new(id.clone(), dir, "2026-11-28", "journal", 0);
        let index = doc("a/", "index");
        let plain = doc("a/", "Old");
        assert_eq!(PathRename::of(&plain, &plain), None);
        assert_eq!(PathRename::of(&index, &index), None);
        assert_eq!(PathRename::of(&journal("x/"), &journal("y/")), None);
    }

    // indexページを動かすと、[[a]]と[[a/index]]は、書き方を保って新しいフォルダーになる。
    #[test]
    fn a_moved_index_page_keeps_the_form_of_each_link() {
        let (old, new) = (doc("a/", "index"), doc("b/c/", "index"));
        assert_eq!(renamed(&old, &new, "a"), Some("b/c".to_string()));
        assert_eq!(
            renamed(&old, &new, "a/index"),
            Some("b/c/index".to_string())
        );
    }

    // indexページを動かすと、下のページへのリンクとフォルダーへのリンクも新しいフォルダーになる。
    #[test]
    fn a_moved_index_page_takes_the_links_under_its_folder_along() {
        let (old, new) = (doc("a/", "index"), doc("b/c/", "index"));
        assert_eq!(renamed(&old, &new, "A/x"), Some("b/c/x".to_string()));
        assert_eq!(renamed(&old, &new, "a/"), Some("b/c/".to_string()));
        assert_eq!(renamed(&old, &new, "a/x/"), Some("b/c/x/".to_string()));
        assert_eq!(renamed(&old, &new, "ab"), None);
    }

    // indexページを普通のページにすると、[[a]]と[[a/index]]は新しいパスになり、フォルダーへのリンクは変わらない。
    #[test]
    fn an_index_page_made_a_plain_page_takes_both_its_links_along_but_not_its_folder() {
        let (old, new) = (doc("a/b/", "index"), doc("a/", "b"));
        assert_eq!(renamed(&old, &new, "a/b"), Some("a/b".to_string()));
        assert_eq!(renamed(&old, &new, "a/b/index"), Some("a/b".to_string()));
        assert_eq!(renamed(&old, &new, "a/b/"), None);
    }

    // 空の本文からはパスが取れない。
    #[test]
    fn an_empty_body_gives_no_paths() {
        assert!(extract_wikilink_paths(&MarkdownParser.parse("")).is_empty());
    }
}
