//! S1 of ADR 064: a boundary uses only the paths of the core that its allow list names.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use crate::s2::Language;

/// The paths of the crate `core` that `code` names, such as `client_core::view::Row`, in a `use`
/// or anywhere else. A path through a name that a `use` gives to a path of the crate is a path of
/// the crate too: the `cc::view::Row` after `use client_core as cc;`, or the `atlas::GroupLook`
/// after `use client_core::screens::atlas;`. Then the path that the `use` names, such as
/// `client_core::screens::atlas`, is no path of its own.
pub fn paths(code: &str, core: &str) -> Vec<String> {
    let mut tree = Tree {
        code,
        at: 0,
        core,
        in_use: false,
        found: Vec::new(),
        bindings: Vec::new(),
    };
    tree.read_paths_from(core, core);
    let mut through = Vec::new();
    let mut read = 0;
    while read < tree.bindings.len() {
        let Binding { name, path, import } = tree.bindings[read].clone();
        if tree.read_paths_from(&name, &path) {
            through.extend(import);
        }
        read += 1;
    }
    tree.found
        .into_iter()
        .enumerate()
        .filter(|(at, _)| !through.contains(at))
        .map(|(_, path)| path)
        .collect()
}

/// What S1 found for one boundary.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// The paths of the core that the boundary uses and that no allow list names.
    pub outside: Vec<String>,
    /// The entries of the lists of the boundary that no path uses, such as one that the core
    /// took over.
    pub unused: Vec<String>,
}

/// Checks that each of `paths` is under a path that `common`, the list for every boundary into
/// the core, or one of `own`, the lists of the boundary, names. Each list maps a path to the reason
/// why the boundary may use what is under it.
pub fn check(
    paths: &BTreeSet<String>,
    common: &BTreeMap<String, String>,
    own: &[&BTreeMap<String, String>],
) -> Report {
    let allowed = |path: &str| {
        std::iter::once(common)
            .chain(own.iter().copied())
            .any(|list| list.keys().any(|entry| is_under(path, entry)))
    };
    Report {
        outside: paths
            .iter()
            .filter(|path| !allowed(path))
            .cloned()
            .collect(),
        unused: own
            .iter()
            .flat_map(|list| list.keys())
            .filter(|entry| !paths.iter().any(|path| is_under(path, entry)))
            .cloned()
            .collect(),
    }
}

/// True when `path` is `entry` or under it, as `client_core::view::Row` is under
/// `client_core::view`. A glob, such as `client_core::view::*`, is the path before it.
fn is_under(path: &str, entry: &str) -> bool {
    let path = path.strip_suffix("::*").unwrap_or(path);
    path.strip_prefix(entry)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with("::"))
}

/// A reader of the trees of paths of the crate `core`, such as `client_core::{drag::DragMove, Event}`.
struct Tree<'a> {
    code: &'a str,
    at: usize,
    core: &'a str,
    /// True while the tree that is read is the tree of a `use`.
    in_use: bool,
    found: Vec<String>,
    /// The names that the `use`s give to the paths of the crate.
    bindings: Vec<Binding>,
}

/// A name that a `use` gives to a path of the crate, such as `atlas` to
/// `client_core::screens::atlas`, or `cc` to `client_core`.
#[derive(Clone, PartialEq)]
struct Binding {
    name: String,
    path: String,
    /// Where the path that the `use` names is in the paths found.
    import: Option<usize>,
}

impl Tree<'_> {
    /// Reads every path that begins with the name `name` of the path `path` of the crate. True
    /// when there is one.
    fn read_paths_from(&mut self, name: &str, path: &str) -> bool {
        let mut any = false;
        for (at, _) in self.code.match_indices(name) {
            if starts_a_path(self.code, at, name) {
                let before = self.code[..at].trim_end();
                let before = before.strip_suffix("::").unwrap_or(before).trim_end();
                self.in_use = before
                    .strip_suffix("use")
                    .is_some_and(|rest| !rest.ends_with(is_name_char));
                self.at = at + name.len();
                self.rest(path.to_string());
                any = true;
            }
        }
        any
    }

    /// Takes `token` after any white space, if it is there.
    fn eat(&mut self, token: &str) -> bool {
        let rest = self.code[self.at..].trim_start();
        let found = rest.starts_with(token);
        if found {
            self.at = self.code.len() - rest.len() + token.len();
        }
        found
    }

    /// Takes a name after any white space, if one is there.
    fn name(&mut self) -> Option<String> {
        let rest = self.code[self.at..].trim_start();
        let after = rest.trim_start_matches(is_name_char);
        let name = &rest[..rest.len() - after.len()];
        if name.is_empty() {
            return None;
        }
        self.at = self.code.len() - after.len();
        Some(name.to_string())
    }

    /// Reads what follows the path `path`, and keeps each path that it ends in.
    fn rest(&mut self, mut path: String) {
        while self.eat("::") {
            if self.eat("{") {
                self.group(&path);
                return;
            }
            if self.eat("*") {
                path.push_str("::*");
                break;
            }
            let Some(name) = self.name() else { break };
            path = format!("{path}::{name}");
        }
        let alias = self.alias();
        let import = (path != self.core).then_some(self.found.len());
        if self.in_use && !path.ends_with("::*") {
            let name = alias.unwrap_or_else(|| path.rsplit("::").next().unwrap_or("").to_string());
            let binding = Binding {
                name,
                path: path.clone(),
                import,
            };
            if binding.name != self.core && !self.bindings.contains(&binding) {
                self.bindings.push(binding);
            }
        }
        if import.is_some() {
            self.found.push(path);
        }
    }

    /// Takes `as <name>`, if it is there, and gives the name.
    fn alias(&mut self) -> Option<String> {
        let before = self.at;
        if self.name().as_deref() == Some("as") {
            if let Some(alias) = self.name() {
                return Some(alias);
            }
        }
        self.at = before;
        None
    }

    /// Reads the trees of a group after `path::{`, up to its `}`.
    fn group(&mut self, path: &str) {
        while !self.eat("}") {
            if self.eat("{") {
                self.group(path);
            } else if let Some(name) = self.name() {
                let named = if name == "self" {
                    path.to_string()
                } else {
                    format!("{path}::{name}")
                };
                self.rest(named);
            } else if !self.eat(",") {
                return;
            }
        }
    }
}

/// True when the name `name` at `at` of `code` is a whole name that begins a path, as in
/// `client_core::view`, `::client_core::view` or `client_core as cc`, not in `my_client_core` or
/// `other::client_core`.
fn starts_a_path(code: &str, at: usize, name: &str) -> bool {
    let before = &code[..at];
    let after_a_path = before
        .strip_suffix("::")
        .is_some_and(|path| path.ends_with(|c| is_name_char(c) || c == '>'));
    let after = &code[at + name.len()..];
    let rest = after.trim_start();
    !before.ends_with(is_name_char)
        && !after_a_path
        && !after.starts_with(is_name_char)
        && (rest.starts_with("::") || rest.starts_with("as "))
}

/// The code of a file of Rust without its tests.
pub struct WithoutTests {
    /// The code without the items under `#[cfg(test)]`.
    pub code: String,
    /// The modules under `#[cfg(test)]` whose code is in a file of its own.
    modules: Vec<ModuleFile>,
}

/// A module whose code is in a file of its own, as `mod tests;` declares it.
struct ModuleFile {
    name: String,
    /// The file that `#[path = "..."]` names, from the folder of the file that declares it.
    path: Option<PathBuf>,
}

impl WithoutTests {
    /// The files and folders of the modules under `#[cfg(test)]` that `file` declares, where
    /// Rust looks for them: `tests.rs` and the folder `tests/`, beside `file` when it is a
    /// `lib.rs`, `main.rs` or `mod.rs`, or else in the folder of its name.
    pub fn test_files(&self, file: &Path) -> Vec<PathBuf> {
        let folder = file.parent().unwrap_or(Path::new(""));
        let owns_its_folder = file.file_name().is_some_and(|name| {
            ["lib.rs", "main.rs", "mod.rs"].contains(&name.to_str().unwrap_or(""))
        });
        let base = if owns_its_folder {
            folder.to_path_buf()
        } else {
            folder.join(file.file_stem().unwrap_or_default())
        };
        let mut files = Vec::new();
        for module in &self.modules {
            match &module.path {
                Some(path) => files.push(folder.join(path)),
                None => {
                    files.push(base.join(format!("{}.rs", module.name)));
                    files.push(base.join(&module.name));
                }
            }
        }
        files
    }
}

const CFG_TEST: &[u8] = b"#[cfg(test)]";

/// `code` without the items under `#[cfg(test)]`, such as `mod tests { ... }`. The comments and
/// the literals are read as Rust reads them, so that a brace or a `;` in them ends no item.
pub fn without_tests(code: &str) -> WithoutTests {
    let bytes = code.as_bytes();
    let mut kept = String::with_capacity(code.len());
    let mut modules = Vec::new();
    let mut from = 0;
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at..].starts_with(CFG_TEST) {
            kept.push_str(&code[from..at]);
            let item = at + CFG_TEST.len();
            at = end_of_item(code, item);
            modules.extend(module_file(&code[item..at]));
            from = at;
        } else {
            at = next_token(code, at);
        }
    }
    kept.push_str(&code[from..]);
    WithoutTests {
        code: kept,
        modules,
    }
}

/// The module whose file `item` declares, such as `mod tests;` or `#[path = "a.rs"] mod a;`,
/// with its attributes. None when `item` is no such module.
fn module_file(item: &str) -> Option<ModuleFile> {
    let mut rest = item.trim_start();
    let mut path = None;
    while rest.starts_with("#[") {
        let end = after_close(rest, "#[".len(), b'[', b']');
        let attribute = &rest[..end];
        if let Some(value) = attribute.strip_prefix("#[path") {
            path = value.split('"').nth(1).map(PathBuf::from);
        }
        rest = rest[end..].trim_start();
    }
    if let Some(after) = rest.strip_prefix("pub") {
        rest = after.trim_start();
        if rest.starts_with('(') {
            rest = rest[rest.find(')')? + 1..].trim_start();
        }
    }
    let name = rest.strip_prefix("mod ")?.trim_start();
    let (name, end) = name.split_at(name.find(|c| !is_name_char(c))?);
    (end.trim_start() == ";").then(|| ModuleFile {
        name: name.to_string(),
        path,
    })
}

/// Where the item whose text, with its other attributes, begins at `from` ends: after its `;` or
/// its block.
fn end_of_item(code: &str, from: usize) -> usize {
    let bytes = code.as_bytes();
    let mut depth = 0usize;
    let mut at = from;
    while at < bytes.len() {
        match bytes[at] {
            b'(' | b'[' => depth += 1,
            b')' | b']' => depth = depth.saturating_sub(1),
            b';' if depth == 0 => return at + 1,
            b'{' if depth == 0 => return after_close(code, at + 1, b'{', b'}'),
            _ => {}
        }
        at = next_token(code, at);
    }
    bytes.len()
}

/// Where the text that begins at `from`, after an `open` such as `{`, ends: after the `close`
/// that closes that `open`, such as `}`.
fn after_close(code: &str, from: usize, open: u8, close: u8) -> usize {
    let bytes = code.as_bytes();
    let mut depth = 1usize;
    let mut at = from;
    while at < bytes.len() {
        match bytes[at] {
            b if b == open => depth += 1,
            b if b == close && depth == 1 => return at + 1,
            b if b == close => depth -= 1,
            _ => {}
        }
        at = next_token(code, at);
    }
    bytes.len()
}

/// Where what begins at `at` ends: a comment, a string, a raw string or a char literal as a
/// whole, or else one character.
fn next_token(code: &str, at: usize) -> usize {
    let bytes = code.as_bytes();
    match (bytes[at], bytes.get(at + 1)) {
        (b'/', Some(b'/')) => code[at..].find('\n').map_or(code.len(), |end| at + end),
        (b'/', Some(b'*')) => Language::Rust.end_of_block_comment(code, at + 2),
        (b'"', _) => end_of_rust_string(bytes, at + 1),
        (b'r', Some(b'"' | b'#')) => end_of_raw_string(bytes, at + 1).unwrap_or(at + 1),
        (b'\'', _) => end_of_char(code, at + 1),
        _ => at + code[at..].chars().next().map_or(1, char::len_utf8),
    }
}

/// Where the string whose text begins at `from` ends: after its `"`. It may go on across lines.
fn end_of_rust_string(bytes: &[u8], from: usize) -> usize {
    let mut at = from;
    while at < bytes.len() {
        match bytes[at] {
            b'\\' => at += 2,
            b'"' => return at + 1,
            _ => at += 1,
        }
    }
    bytes.len()
}

/// Where the raw string whose hashes begin at `from`, such as the `#"…"#` of `r#"…"#`, ends:
/// after its last hash. None when no raw string begins there.
fn end_of_raw_string(bytes: &[u8], from: usize) -> Option<usize> {
    let hashes = bytes[from..].iter().take_while(|&&b| b == b'#').count();
    let open = from + hashes;
    if bytes.get(open) != Some(&b'"') {
        return None;
    }
    let mut close = vec![b'"'];
    close.extend(std::iter::repeat_n(b'#', hashes));
    let end = bytes[open + 1..]
        .windows(close.len())
        .position(|w| w == close.as_slice())
        .map_or(bytes.len(), |end| open + 1 + end + close.len());
    Some(end)
}

/// Where what follows a `'` at `from` ends: after a char literal such as `'}'` or `'\''`, or at
/// once after a lifetime such as `'a`.
fn end_of_char(code: &str, from: usize) -> usize {
    let bytes = code.as_bytes();
    if bytes.get(from) == Some(&b'\\') {
        let mut at = from + 2;
        while at < bytes.len() && bytes[at] != b'\'' {
            at += 1;
        }
        return (at + 1).min(bytes.len());
    }
    match code[from..].chars().next() {
        Some(c) if bytes.get(from + c.len_utf8()) == Some(&b'\'') => from + c.len_utf8() + 1,
        _ => from,
    }
}

fn is_name_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths_of(code: &str) -> Vec<String> {
        paths(code, "client_core")
    }

    // `use client_core::a::B;`の道が、コアの道として取り出される。
    #[test]
    fn a_use_names_a_path_of_the_core() {
        assert_eq!(
            paths_of("use client_core::view::Row;\nuse std::fmt;\n"),
            ["client_core::view::Row"]
        );
    }

    // `{}`のまとまりと入れ子のまとまりが、1つずつの道に分かれる。
    #[test]
    fn a_group_and_a_nested_group_name_a_path_each() {
        assert_eq!(
            paths_of(
                "use client_core::{\n    drag::{DragMove, ItemDrag},\n    keys::Key,\n    Event,\n};"
            ),
            [
                "client_core::drag::DragMove",
                "client_core::drag::ItemDrag",
                "client_core::keys::Key",
                "client_core::Event",
            ]
        );
    }

    // まとまりの中の`self`は、まとまりの前の道を指す。`*`は、その前の道の全体として出る。
    #[test]
    fn self_names_the_path_before_its_group_and_a_glob_names_all_of_it() {
        assert_eq!(
            paths_of("use client_core::typing::{self, Typing};\nuse client_core::view::*;"),
            [
                "client_core::typing",
                "client_core::typing::Typing",
                "client_core::view::*",
            ]
        );
    }

    // `as`の別名は、道を変えない。
    #[test]
    fn an_alias_does_not_change_the_path() {
        assert_eq!(
            paths_of("use client_core::screens::atlas::{self as core_atlas, Callout as C};"),
            [
                "client_core::screens::atlas",
                "client_core::screens::atlas::Callout",
            ]
        );
    }

    // `use`なしで式や型の中に書いた道も取り出される。
    #[test]
    fn a_path_in_an_expression_or_a_type_is_taken_too() {
        assert_eq!(
            paths_of(
                "let n = client_core::util::utf16::chars_of_utf16(&text, units);\n\
                 pub type App = client_core::PetaApp<client_core::RichText>;\n\
                 let v = client_core::view::Row { id };\n\
                 let d = client_core::drag::edge_step::<f64>(y);"
            ),
            [
                "client_core::util::utf16::chars_of_utf16",
                "client_core::PetaApp",
                "client_core::RichText",
                "client_core::view::Row",
                "client_core::drag::edge_step",
            ]
        );
    }

    // ほかの名前の中や、ほかの道の後ろにある同じ名前は、コアの道に数えない。
    #[test]
    fn the_same_name_in_another_name_or_after_another_path_is_no_path_of_the_core() {
        assert_eq!(
            paths_of(
                "use my_client_core::a;\nuse client_core_extra::b;\nuse other::client_core::c;\n\
                 let x = ::client_core::Event::Undo;"
            ),
            ["client_core::Event::Undo"]
        );
    }

    // クレートの別名（`use client_core as cc;`）を通した道も、コアの道として出る。別名そのものは道ではない。
    #[test]
    fn a_path_through_an_alias_of_the_core_is_a_path_of_the_core() {
        assert_eq!(
            paths_of(
                "use client_core as cc;\nuse ::client_core::{self as core};\n\
                 let a = cc::util::date::today();\nuse core::drag::{DragMove};\n\
                 let b = my_cc::x;"
            ),
            [
                "client_core::util::date::today",
                "client_core::drag::DragMove",
            ]
        );
    }

    // `use`で取り込んだコアのモジュールを通した道は、モジュールの中の道として出る。モジュールそのものは道として出ない。ほかの道の後ろの同じ名前は数えない。
    #[test]
    fn a_path_through_a_module_of_the_core_taken_in_by_a_use_is_a_path_in_the_module() {
        assert_eq!(
            paths_of(
                "use client_core::screens::atlas::{self as core_atlas, Callout};\n\
                 use client_core::typing::{self, Typing};\n\
                 let a = core_atlas::GroupLook::Text;\n\
                 let e = typing::event_of(t);\n\
                 let p = client_core::screens::atlas::parent_dir_label(d);\n\
                 let x = crate::typing::y;"
            ),
            [
                "client_core::screens::atlas::Callout",
                "client_core::typing::Typing",
                "client_core::screens::atlas::parent_dir_label",
                "client_core::screens::atlas::GroupLook::Text",
                "client_core::typing::event_of",
            ]
        );
    }

    // `#[cfg(test)]`の付いた項目は読まない。中の文字列や文字の括弧で、項目の終わりを誤らない。
    #[test]
    fn an_item_under_cfg_test_is_not_read() {
        let code = "use client_core::Event;\n\
            #[cfg(test)]\n#[allow(dead_code)]\nuse client_core::testing::plain_item;\n\
            #[cfg(test)]\nmod tests {\n    use client_core::Model;\n    \
            fn f(a: [u8; 2]) { let s = \"}\"; let r = r#\"}\"#; let c = '}'; let l: &'static str = \"{\"; }\n}\n\
            use client_core::view::Row;\n";
        assert_eq!(
            paths_of(&without_tests(code).code),
            ["client_core::Event", "client_core::view::Row"]
        );
    }

    // `#[cfg(test)]`の付いた`mod tests;`のファイルとフォルダーは読まない。`#[path]`があれば、そのファイルを読まない。
    #[test]
    fn the_files_of_a_module_under_cfg_test_are_not_read() {
        let code =
            "#[cfg(test)]\nmod tests;\n#[cfg(test)]\n#[path = \"cloud_tests.rs\"]\nmod cloud;\n";
        let skipped = |file: &str| without_tests(code).test_files(Path::new(file));
        assert_eq!(
            skipped("src/lib.rs"),
            [
                PathBuf::from("src/tests.rs"),
                PathBuf::from("src/tests"),
                PathBuf::from("src/cloud_tests.rs"),
            ]
        );
        assert_eq!(
            skipped("src/bridge/mod.rs")[..2],
            [
                PathBuf::from("src/bridge/tests.rs"),
                PathBuf::from("src/bridge/tests")
            ]
        );
        assert_eq!(
            skipped("src/atlas.rs")[..2],
            [
                PathBuf::from("src/atlas/tests.rs"),
                PathBuf::from("src/atlas/tests")
            ]
        );
    }

    fn list(entries: &[&str]) -> BTreeMap<String, String> {
        entries
            .iter()
            .map(|entry| (entry.to_string(), "a reason".to_string()))
            .collect()
    }

    fn set(paths: &[&str]) -> BTreeSet<String> {
        paths.iter().map(|path| path.to_string()).collect()
    }

    // 許可リストの道で始まる道は許され、外の道が出る。道は`::`の区切りで照合するので、`view`は`viewer`を許さない。`*`の道は、その前の道が許されていれば許される。
    #[test]
    fn a_path_under_an_allowed_path_passes_and_any_other_is_outside() {
        let report = check(
            &set(&[
                "client_core::view::Row",
                "client_core::view",
                "client_core::viewer::Map",
                "client_core::view::*",
                "client_core::*",
                "client_core::Event",
                "client_core::util::date::today",
            ]),
            &list(&["client_core::view", "client_core::Event"]),
            &[],
        );
        assert_eq!(
            report.outside,
            [
                "client_core::*",
                "client_core::util::date::today",
                "client_core::viewer::Map"
            ]
        );
    }

    // 境界のルールの項目で、どの道にも使われないものが、使われない項目として出る。共通の一覧の項目は出ない。
    #[test]
    fn an_entry_of_the_boundary_that_no_path_uses_is_unused() {
        let report = check(
            &set(&["client_core::view::Row", "client_core::drag::edge_step"]),
            &list(&["client_core::view", "client_core::effects"]),
            &[
                &list(&["client_core::drag::edge_step", "client_core::policy"]),
                &list(&["client_core::util::utf16"]),
            ],
        );
        assert!(report.outside.is_empty());
        assert_eq!(
            report.unused,
            ["client_core::policy", "client_core::util::utf16"]
        );
    }

    // `#[cfg(test)]`の項目は、中のコメント、文字列、生の文字列、文字のリテラル、ライフタイム、かっこの中の`;`や`{`があっても、その項目の終わりまでが消える。
    #[test]
    fn an_item_under_cfg_test_goes_up_to_its_own_end() {
        let code = "keep();\n\
            #[cfg(test)]\nmod tests {\n    // }\n    /* } { */\n    \
            fn f(a: [u8; 2]) {\n        \
            let s = \"\\\"}\";\n        \
            let r = r##\"}\"#{\"##;\n        \
            let b = br\"}\";\n        \
            let c = ['}', '\\'', '\\u{7d}', '日', '}'];\n        \
            let l: &'a str = x;\n    }\n}\n\
            #[cfg(test)]\nconst A: [u8; 2] = [{ 1 }, 2];\n\
            #[cfg(test)]\nfn g(a: [u8; 2]) {}\n\
            kept();\n";
        assert_eq!(without_tests(code).code, "keep();\n\n\n\nkept();\n");
    }

    // 閉じていない文字列やブロックのある`#[cfg(test)]`の項目は、テキストの終わりまで消える。
    #[test]
    fn an_item_under_cfg_test_left_open_goes_up_to_the_end_of_the_text() {
        for code in [
            "a();\n#[cfg(test)]\nmod t { \"open",
            "a();\n#[cfg(test)]\nmod t { r#\"open",
            "a();\n#[cfg(test)]\nmod t { '\\",
            "a();\n#[cfg(test)]\nmod t { {",
            "a();\n#[cfg(test)]\nconst A: [u8; 2",
        ] {
            assert_eq!(without_tests(code).code, "a();\n", "{code:?}");
        }
    }

    // `pub(crate)`の付いた`#[cfg(test)]`の`mod`のファイルも読まない。ファイルを持たない項目は、ファイルの一覧に入らない。
    #[test]
    fn the_files_of_a_public_module_under_cfg_test_are_not_read() {
        let code = "#[cfg(test)]\npub(crate) mod fixtures;\n#[cfg(test)]\nfn f() {}\n#[cfg(test)]\nmod inline {}\n";
        assert_eq!(
            without_tests(code).test_files(Path::new("src/lib.rs")),
            [
                PathBuf::from("src/fixtures.rs"),
                PathBuf::from("src/fixtures")
            ]
        );
    }

    // `use`でない、式の中の道は、名前をつけない。同じ名前のほかの道は、コアの道に数えない。
    #[test]
    fn a_path_in_an_expression_gives_no_name() {
        assert_eq!(
            paths_of("let r = client_core::view::Row { id };\nlet s = Row::other();"),
            ["client_core::view::Row"]
        );
    }

    // 空白のない並びの文字のリテラルや、エスケープのある文字のリテラルや生の文字列でも、`#[cfg(test)]`の項目の終わりを誤らない。
    #[test]
    fn literals_side_by_side_end_no_item_under_cfg_test() {
        let code = "#[cfg(test)]\nfn f() { let c = ['}','{','\\u{7d}','\\\\','日','}']; let r = (r\"}\",r#\"{\"#); let r#type = 1; r#\"{\"#}\nkept();";
        assert_eq!(without_tests(code).code, "\nkept();");
        assert_eq!(
            without_tests("a();\n#[cfg(test)]\nmod t { '\\x").code,
            "a();\n"
        );
    }

    // `use client_core::{self};`のように、クレートそのものにつけた名前は、同じ道を二度出さない。
    #[test]
    fn the_crate_named_by_itself_finds_no_path_twice() {
        assert_eq!(
            paths_of("use ::client_core::{self};\nuse client_core::view::Row;"),
            ["client_core::view::Row"]
        );
    }
}
