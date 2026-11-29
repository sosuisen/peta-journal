//! S2 of ADR 064: every kind of `Event` shows in the sources of a shell, or is excluded with a
//! reason.

use std::collections::BTreeMap;

use serde::Deserialize;

/// The language of the sources of a shell, which says how they name a kind of `Event`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    /// The generated Swift types name `Event::PasteText` as `.pasteText`, an implicit member.
    Swift,
    /// The generated C# types name `Event::PasteText` as `Event.PasteText`, a nested class.
    CSharp,
    /// The generated Kotlin types name `Event::PasteText` as `Event.PasteText`, a nested class,
    /// and `Event::Undo` as the object `Event.Undo`.
    Kotlin,
    /// The generated TypeScript types name `Event::PasteText` as `{ kind: 'PasteText', ... }`.
    #[serde(rename = "typescript")]
    TypeScript,
    /// A shell in Rust names `Event::PasteText` as it is.
    Rust,
}

impl Language {
    /// True when the file `name` is a source in this language. In TypeScript the tests sit
    /// beside the sources, as `App.test.tsx` beside `App.tsx`, and are not read.
    pub fn reads(self, name: &str) -> bool {
        match self {
            Language::Swift => name.ends_with(".swift"),
            Language::CSharp => name.ends_with(".cs"),
            Language::Kotlin => name.ends_with(".kt"),
            Language::Rust => name.ends_with(".rs"),
            Language::TypeScript => {
                (name.ends_with(".ts") || name.ends_with(".tsx"))
                    && !name.ends_with(".test.ts")
                    && !name.ends_with(".test.tsx")
            }
        }
    }

    /// True when the test tool of a shell in this language takes the file `name` as a test,
    /// in a folder of its tests. Vitest takes only `.test.ts` and `.test.tsx`; the tools of the
    /// other languages take every source in the folders of the tests. The shell in Rust is the
    /// Emacs shell, which is half in Lisp (ADR 078): ERT runs its `.el` tests.
    pub fn names_a_test(self, name: &str) -> bool {
        match self {
            Language::TypeScript => name.ends_with(".test.ts") || name.ends_with(".test.tsx"),
            Language::Rust => self.reads(name) || name.ends_with(".el"),
            _ => self.reads(name),
        }
    }

    /// True when `text` names the kind `variant` of `Event`.
    ///
    /// In Swift the name is an implicit member such as `.pasteText`, given first to a function
    /// whose first parameter is an `Event`, such as `send(.pasteText(...))` after
    /// `func send(_ event: Event)`. A member of another enum with the same name, given to another
    /// function, does not count, such as the `.redo` of `SelectionKey` in `selection(.redo)`.
    /// The check reads text, not types: a call of another function of the same name, such as
    /// the `send` of `objectWillChange`, counts too.
    ///
    /// In C# and Kotlin the name is a nested class of `Event`, such as `Event.PasteText`. `Event`
    /// must be a whole name: the `Back` of `KeyEvent.Back` is not the event. In Rust the name
    /// is a variant of `Event`, such as `Event::PasteText`, and `SseEvent::Open` is not the
    /// event.
    ///
    /// In TypeScript the name is the string under the key `kind` of the object given to `send`,
    /// such as `core.send({ kind: 'PasteText', ... })`. The same string under another key, as an
    /// argument, in an object inside, or in an object given to another function, such as the
    /// `Typed` of `core.typed({ kind: 'Typed', ... })`, is not the event. Prettier writes
    /// the strings with single quotes. The name is also the generated function that makes the
    /// event, such as `eventPasteText(...)`.
    pub fn names(self, text: &str, variant: &str) -> bool {
        match self {
            Language::Swift => names_implicit_member(text, &lower_camel(variant)),
            Language::CSharp | Language::Kotlin => names_whole(text, &format!("Event.{variant}")),
            Language::Rust => names_whole(text, &format!("Event::{variant}")),
            Language::TypeScript => {
                names_kind(&objects_given_to_send(text), variant)
                    || names_whole(text, &format!("event{variant}"))
            }
        }
    }

    /// `text` without its comments, so that a name in a comment does not count. A line comment
    /// goes up to the end of its line, which stays. A block comment becomes one space.
    ///
    /// A comment mark inside a string is no comment, such as the `//` of `"https://..."`. The
    /// strings are read simply: in `"`, and in TypeScript in `'` and `` ` `` too, with a
    /// backslash before a quote that does not end it. Where this goes wrong, as in a regular
    /// expression of TypeScript with a quote in it, more is taken as code or as a comment than
    /// should be. A comment taken as code can only let a kind pass that the comment names.
    pub fn without_comments(self, text: &str) -> String {
        let bytes = text.as_bytes();
        let mut code = String::with_capacity(text.len());
        let mut kept = 0;
        let mut at = 0;
        while at < bytes.len() {
            match (bytes[at], bytes.get(at + 1)) {
                (b'/', Some(b'/')) => {
                    code.push_str(&text[kept..at]);
                    at = text[at..].find('\n').map_or(text.len(), |end| at + end);
                    kept = at;
                }
                (b'/', Some(b'*')) => {
                    code.push_str(&text[kept..at]);
                    code.push(' ');
                    at = self.end_of_block_comment(text, at + 2);
                    kept = at;
                }
                (b'"', _) => at = end_of_string(bytes, at + 1, b'"'),
                (quote @ (b'\'' | b'`'), _) if self == Language::TypeScript => {
                    at = end_of_string(bytes, at + 1, quote);
                }
                (b'\'', _) => at = end_of_char(bytes, at + 1),
                _ => at += 1,
            }
        }
        code.push_str(&text[kept..]);
        code
    }

    /// Where the block comment whose text begins at `from` ends: after its `*/`, or at the end
    /// of `text`. In Swift, Kotlin and Rust a block comment may hold others.
    pub(crate) fn end_of_block_comment(self, text: &str, from: usize) -> usize {
        let nests = matches!(self, Language::Swift | Language::Kotlin | Language::Rust);
        let bytes = text.as_bytes();
        let mut depth = 1;
        let mut at = from;
        while at < bytes.len() {
            match (bytes[at], bytes.get(at + 1)) {
                (b'*', Some(b'/')) => {
                    depth -= 1;
                    at += 2;
                    if depth == 0 {
                        return at;
                    }
                }
                (b'/', Some(b'*')) if nests => {
                    depth += 1;
                    at += 2;
                }
                _ => at += 1,
            }
        }
        text.len()
    }
}

/// Where the string whose text begins at `from` ends: after its closing `quote`, or at the end
/// of its line. A backslash keeps the next character in the string. Only a template literal of
/// TypeScript, in `` ` ``, goes on across lines. Why the others do not: a multi-line string, such
/// as `"""` of Swift and Kotlin, is then read as code, where a comment mark in it only hides a
/// name; a string that does not end would hide all the code after it.
fn end_of_string(bytes: &[u8], from: usize, quote: u8) -> usize {
    let mut at = from;
    while at < bytes.len() {
        match bytes[at] {
            b'\\' => at += 2,
            b if b == quote => return at + 1,
            b'\n' if quote != b'`' => return at,
            _ => at += 1,
        }
    }
    bytes.len()
}

/// Where what follows a `'` at `from` ends, in a language whose `'` makes a char literal, such
/// as `'"'` or `'\''`: after the literal. A `'` that makes no literal, such as the lifetime `'a`
/// of Rust, ends at once.
fn end_of_char(bytes: &[u8], from: usize) -> usize {
    match bytes.get(from) {
        Some(b'\\') => end_of_string(bytes, from + 2, b'\''),
        Some(_) if bytes.get(from + 1) == Some(&b'\'') => from + 2,
        _ => from,
    }
}

/// `name` starts with an ASCII letter, as every kind of `Event` does.
fn lower_camel(name: &str) -> String {
    let mut lower = name.to_string();
    lower[..1].make_ascii_lowercase();
    lower
}

/// True when `text` has `name` with no name character just before or after it.
fn names_whole(text: &str, name: &str) -> bool {
    text.match_indices(name).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + name.len()..].chars().next();
        !before.is_some_and(is_name_char) && !after.is_some_and(is_name_char)
    })
}

fn names_kind(text: &str, variant: &str) -> bool {
    let needle = format!("'{variant}'");
    text.match_indices(&needle).any(|(at, _)| {
        let Some(key) = text[..at].trim_end().strip_suffix(':') else {
            return false;
        };
        let Some(before) = key.trim_end().strip_suffix("kind") else {
            return false;
        };
        !before.chars().next_back().is_some_and(is_name_char)
    })
}

/// The text of each object given first to a call of `send` in TypeScript, such as the
/// `{ kind: 'Undo' }` of `core.send({ kind: 'Undo' })`, without the objects inside it.
fn objects_given_to_send(text: &str) -> String {
    let mut objects = String::new();
    for (at, _) in text.match_indices("send") {
        if text[..at].chars().next_back().is_some_and(is_name_char) {
            continue;
        }
        let Some(call) = text[at + "send".len()..].trim_start().strip_prefix('(') else {
            continue;
        };
        let Some(object) = call.trim_start().strip_prefix('{') else {
            continue;
        };
        let mut depth = 1;
        for c in object.chars() {
            match c {
                '{' => depth += 1,
                '}' if depth == 1 => break,
                '}' => depth -= 1,
                _ if depth == 1 => objects.push(c),
                _ => {}
            }
        }
        objects.push('\n');
    }
    objects
}

fn names_implicit_member(text: &str, member: &str) -> bool {
    let functions = functions_of_an_event(text);
    let needle = format!(".{member}");
    text.match_indices(&needle).any(|(at, _)| {
        let after = text[at + needle.len()..].chars().next();
        let Some(call) = text[..at].trim_end().strip_suffix('(') else {
            return false;
        };
        let function = &call[call.trim_end_matches(is_name_char).len()..];
        !after.is_some_and(is_name_char) && functions.contains(&function)
    })
}

/// The names of the functions in Swift whose first parameter is an `Event`, such as `send` of
/// `func send(_ event: Event)`.
fn functions_of_an_event(text: &str) -> Vec<&str> {
    text.match_indices("func ")
        .filter_map(|(at, _)| {
            let rest = &text[at + "func ".len()..];
            let params = rest.trim_start_matches(is_name_char);
            let name = &rest[..rest.len() - params.len()];
            let params = params.strip_prefix('(')?;
            let first = &params[..params.find([',', ')'])?];
            (first.split_once(':')?.1.trim() == "Event").then_some(name)
        })
        .collect()
}

fn is_name_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// What S2 found for one shell.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// The kinds of `Event` that the sources do not name and that no list excludes.
    pub missing: Vec<String>,
    /// The names in the exclusion lists that are no kind of `Event`, such as one that was
    /// renamed or removed from the core.
    pub unknown_exclusions: Vec<String>,
}

impl Report {
    /// True when S2 found nothing.
    pub fn is_clean(&self) -> bool {
        self.missing.is_empty() && self.unknown_exclusions.is_empty()
    }
}

/// Checks that each of `variants` is named in `sources`, or is excluded by one of `exclusions`.
/// Each exclusion list maps a kind to the reason why the shell need not name it.
pub fn check(
    variants: &[String],
    sources: &str,
    language: Language,
    exclusions: &[&BTreeMap<String, String>],
) -> Report {
    let excluded = |name: &str| exclusions.iter().any(|list| list.contains_key(name));
    let missing = variants
        .iter()
        .filter(|variant| !excluded(variant) && !language.names(sources, variant))
        .cloned()
        .collect();
    let unknown_exclusions = exclusions
        .iter()
        .flat_map(|list| list.keys())
        .filter(|name| !variants.contains(name))
        .cloned()
        .collect();
    Report {
        missing,
        unknown_exclusions,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|name| name.to_string()).collect()
    }

    fn exclusions(list: &[&str]) -> BTreeMap<String, String> {
        list.iter()
            .map(|name| (name.to_string(), "a reason".to_string()))
            .collect()
    }

    // Swiftでは、`Event::PasteText`は暗黙のメンバー`.pasteText`として書かれる。
    #[test]
    fn swift_names_a_kind_as_an_implicit_member() {
        assert!(Language::Swift.names(&format!("{SEND}send(.pasteText(itemId: id))"), "PasteText"));
        assert!(Language::Swift.names(&format!("{SEND}send(.undo)"), "Undo"));
    }

    // Swiftでは、`Event`を受ける関数に渡す暗黙のメンバーだけが、種類に数えられる。ほかの関数に渡す、名前が同じほかの型の値は数えない。
    #[test]
    fn swift_counts_only_an_implicit_member_given_to_a_function_of_an_event() {
        let declared = "func send(_ event: Event) {}\nprivate func turn(_ event: Event) {}\n";
        let names =
            |code: &str, variant| Language::Swift.names(&format!("{declared}{code}"), variant);
        assert!(names("send(.undo)", "Undo"));
        assert!(names("turn(\n    .back\n)", "Back"));
        assert!(!names("_ = onKey?(.undo, self)", "Undo"));
        assert!(!names("typed(.typed(itemId: id))", "Typed"));
        assert!(!names("send(.selectionKey(.undo))", "Undo"));
        assert!(!Language::Swift.names("send(.undo)", "Undo"));
    }

    // Swiftで、名前やかっこの後のドットはメソッドやプロパティなので、`Event`の種類に数えない。
    #[test]
    fn swift_does_not_count_a_member_of_a_value() {
        let names = |code: &str, variant| Language::Swift.names(&format!("{SEND}{code}"), variant);
        assert!(!names("send(core.pasteImage(file))", "PasteImage"));
        assert!(!names("send(shell().back())", "Back"));
        assert!(!names("send(items[0].undo)", "Undo"));
    }

    // Swiftで、長い名前の頭が一致しても、別の名前なので数えない。
    #[test]
    fn swift_does_not_count_a_longer_name() {
        assert!(!Language::Swift.names(&format!("{SEND}send(.pasteTextLater)"), "PasteText"));
    }

    // C#では、`Event::PasteText`は入れ子のクラス`Event.PasteText`として書かれる。
    #[test]
    fn csharp_names_a_kind_as_a_nested_class_of_event() {
        assert!(Language::CSharp.names("Send(new Event.PasteText(id, text));", "PasteText"));
        assert!(Language::CSharp.names("Turn(new Event.Back(Today()))", "Back"));
        assert!(Language::CSharp.names("if (sent is Event.Undo)", "Undo"));
    }

    // C#で、`Event`で終わる別の名前の中の同じ名前は、`Event`の種類に数えない。
    #[test]
    fn csharp_does_not_count_a_member_of_another_name() {
        assert!(!Language::CSharp.names("new KeyEvent.Back()", "Back"));
        assert!(!Language::CSharp.names("core.PasteImage(file)", "PasteImage"));
    }

    // C#で、長い名前の頭が一致しても、別の名前なので数えない。
    #[test]
    fn csharp_does_not_count_a_longer_name() {
        assert!(!Language::CSharp.names("new Event.PasteTextLater()", "PasteText"));
    }

    // Kotlinでは、`Event::PasteText`は入れ子のクラス`Event.PasteText`として書かれる。中身のない種類は、`Event.Undo`のようにobjectとして書かれる。
    #[test]
    fn kotlin_names_a_kind_as_a_nested_class_of_event() {
        assert!(Language::Kotlin.names("send(Event.PasteText(itemId, text))", "PasteText"));
        assert!(Language::Kotlin.names("fun undo() = send(Event.Undo)\n", "Undo"));
    }

    // Kotlinで、`Event`で終わる別の名前の中の同じ名前や、長い名前は、`Event`の種類に数えない。
    #[test]
    fn kotlin_does_not_count_another_name() {
        assert!(!Language::Kotlin.names("KeyEvent.Back", "Back"));
        assert!(!Language::Kotlin.names("Event.PasteTextLater()", "PasteText"));
    }

    // TypeScriptでは、`Event::PasteText`は`kind: 'PasteText'`として書かれる。複数行のオブジェクトでも同じである。
    #[test]
    fn typescript_names_a_kind_as_the_kind_of_an_object() {
        assert!(Language::TypeScript
            .names("core.send({ kind: 'PasteText', item_id: id })", "PasteText"));
        assert!(Language::TypeScript.names("core.send({ kind: 'Undo' });", "Undo"));
        assert!(Language::TypeScript.names(
            "core.send({\n      kind: 'SetPageProperty',\n      key,\n    })",
            "SetPageProperty"
        ));
    }

    // TypeScriptでは、`send(`に渡すオブジェクトの`kind`だけが、種類に数えられる。ほかの関数に渡すオブジェクトや、入れ子のオブジェクトや、後のオブジェクトの`kind`は数えない。入れ子のオブジェクトより後の`kind`は数える。
    #[test]
    fn typescript_counts_only_the_kind_of_an_object_given_to_send() {
        let names = |code, variant| Language::TypeScript.names(code, variant);
        assert!(names("core.send({ kind: 'Undo' })", "Undo"));
        assert!(names(
            "send(\n  {\n    item_id: id,\n    kind: 'PasteText',\n  })",
            "PasteText"
        ));
        assert!(!names("core.typed({ kind: 'Typed', item_id })", "Typed"));
        assert!(!names(
            "core.send({ kind: 'SelectionKey', key: { kind: 'Undo' } })",
            "Undo"
        ));
        assert!(!names("const sent = { kind: 'Undo' };", "Undo"));
        assert!(!names(
            "core.send({ kind: 'Start' });\nconst sent = { kind: 'Undo' };",
            "Undo"
        ));
        assert!(names(
            "core.send({ key: { a: { b: 1 }, c: 2 }, kind: 'Undo' })",
            "Undo"
        ));
    }

    // TypeScriptで、長い名前や、`kind`でないキーの同じ名前は、`Event`の種類に数えない。
    #[test]
    fn typescript_does_not_count_another_name_or_key() {
        assert!(!Language::TypeScript.names("{ kind: 'PasteTextLater' }", "PasteText"));
        assert!(!Language::TypeScript.names("core.drag({ kind: 'Pressed' })", "Moved"));
        assert!(!Language::TypeScript.names("{ key: 'Undo' }", "Undo"));
        assert!(!Language::TypeScript.names("{ subkind: 'Undo' }", "Undo"));
        assert!(!Language::TypeScript.names("label('Undo')", "Undo"));
    }

    // TypeScriptでは、`Event::PasteText`は、生成された関数`eventPasteText(...)`としても書かれる。長い名前や、別の名前の中の同じ名前は、`Event`の種類に数えない。
    #[test]
    fn typescript_names_a_kind_by_the_function_that_makes_it() {
        assert!(Language::TypeScript.names(
            "core.send(eventPasteText(id, text, html, cursor, raw));",
            "PasteText"
        ));
        assert!(Language::TypeScript.names("  eventLinkClicked,\n", "LinkClicked"));
        assert!(!Language::TypeScript.names("eventPasteTextLater(id)", "PasteText"));
        assert!(!Language::TypeScript.names("preventPasteText(id)", "PasteText"));
    }

    // TypeScriptのシェルでは、`.ts`と`.tsx`のファイルが読まれ、テストのファイルは読まれない。
    #[test]
    fn typescript_reads_ts_and_tsx_but_no_tests() {
        assert!(Language::TypeScript.reads("core.ts"));
        assert!(Language::TypeScript.reads("App.tsx"));
        assert!(!Language::TypeScript.reads("core.test.ts"));
        assert!(!Language::TypeScript.reads("App.test.tsx"));
        assert!(!Language::TypeScript.reads("styles.css"));
    }

    // Rustでは、`Event::PasteText`は`Event::PasteText`として書かれる。
    #[test]
    fn rust_names_a_kind_as_a_variant_of_event() {
        assert!(Language::Rust.names(
            "self.send(Event::PasteText {\n    item_id: id,\n})",
            "PasteText"
        ));
        assert!(Language::Rust.names("self.send(Event::Undo),", "Undo"));
        assert!(Language::Rust.names("Event::SelectionKey(key.into())", "SelectionKey"));
    }

    // Rustで、`Event`で終わる別の名前の中の同じ名前や、長い名前は、`Event`の種類に数えない。
    #[test]
    fn rust_does_not_count_another_name() {
        assert!(!Language::Rust.names("heard(SseEvent::Open)", "Open"));
        assert!(!Language::Rust.names("Event::PasteTextLater", "PasteText"));
    }

    // Rustのシェルでは、`.rs`のファイルが読まれる。
    #[test]
    fn rust_reads_rs_files() {
        assert!(Language::Rust.reads("shell.rs"));
        assert!(!Language::Rust.reads("peta-journal.el"));
    }

    /// A function in Swift that takes an `Event`, so that an implicit member given to it counts.
    const SEND: &str = "func send(_ event: Event) {}\n";

    const LANGUAGES: [Language; 5] = [
        Language::Swift,
        Language::CSharp,
        Language::Kotlin,
        Language::TypeScript,
        Language::Rust,
    ];

    // どの言語でも、行コメントは行の終わりまで消え、改行は残る。
    #[test]
    fn a_line_comment_is_removed_up_to_the_end_of_the_line() {
        for language in LANGUAGES {
            assert_eq!(
                language.without_comments("a(); // send(.undo)\nb();\n"),
                "a(); \nb();\n",
                "{language:?}"
            );
        }
    }

    // どの言語でも、ブロックコメントは複数行でも消え、1つの空白になる。閉じていないブロックコメントは、ファイルの終わりまで続く。
    #[test]
    fn a_block_comment_is_removed_as_one_space() {
        for language in LANGUAGES {
            assert_eq!(
                language.without_comments("a(/* .undo */b);\n/**\n * .redo\n */\nc();"),
                "a( b);\n \nc();",
                "{language:?}"
            );
            assert_eq!(
                language.without_comments("a(); /* .undo\n"),
                "a();  ",
                "{language:?}"
            );
        }
    }

    // Swift、Kotlin、Rustでは、ブロックコメントは入れ子になり、外側の終わりまでがコメントである。C#とTypeScriptでは、最初の`*/`で終わる。
    #[test]
    fn a_block_comment_nests_in_swift_kotlin_and_rust_only() {
        let text = "a(/* x /* y */ .undo */b);";
        for language in [Language::Swift, Language::Kotlin, Language::Rust] {
            assert_eq!(language.without_comments(text), "a( b);", "{language:?}");
        }
        for language in [Language::CSharp, Language::TypeScript] {
            assert_eq!(
                language.without_comments(text),
                "a(  .undo */b);",
                "{language:?}"
            );
        }
    }

    // どの言語でも、`"`の文字列の中の`//`や`/*`は、コメントの始まりではない。`\"`は文字列を閉じない。閉じていない文字列は、行かテキストの終わりで終わる。
    #[test]
    fn a_comment_mark_in_a_string_is_no_comment() {
        for language in LANGUAGES {
            assert_eq!(
                language.without_comments("a(\"http://x\", \"/*\"); // .undo\nb();"),
                "a(\"http://x\", \"/*\"); \nb();",
                "{language:?}"
            );
            assert_eq!(
                language.without_comments("let quote = \"\\\"//\"; // .undo"),
                "let quote = \"\\\"//\"; ",
                "{language:?}"
            );
            assert_eq!(
                language.without_comments("a(\"x\n// .undo\nb(\"// .redo"),
                "a(\"x\n\nb(\"// .redo",
                "{language:?}"
            );
        }
    }

    // TypeScriptでは、`'`の文字列と、複数行にわたる`` ` ``の文字列の中の`//`や`/*`も、コメントの始まりではない。
    #[test]
    fn a_comment_mark_in_a_typescript_string_is_no_comment() {
        assert_eq!(
            Language::TypeScript
                .without_comments("a('http://x', `/*\n${b}//`); // kind: 'Undo'\nc('\\'//');"),
            "a('http://x', `/*\n${b}//`); \nc('\\'//');"
        );
    }

    // Rust、Kotlin、C#では、`'"'`のような文字のリテラルは、文字列の始まりではない。Rustのライフタイムの`'a`も同じである。
    #[test]
    fn a_char_literal_starts_no_string() {
        for language in [Language::Rust, Language::Kotlin, Language::CSharp] {
            assert_eq!(
                language.without_comments("let quote = '\"'; // .undo\nb('\\'', '\\\"'); // .redo"),
                "let quote = '\"'; \nb('\\'', '\\\"'); ",
                "{language:?}"
            );
        }
        assert_eq!(
            Language::Rust.without_comments(
                "fn f(x: &'a str) {} // .undo\n\"'\" // .redo\nstruct S<'a/* .undo */>;"
            ),
            "fn f(x: &'a str) {} \n\"'\" \nstruct S<'a >;"
        );
    }

    // ソースに出てこず、除外リストにも無い種類が、問題として出る。
    #[test]
    fn a_kind_neither_named_nor_excluded_is_missing() {
        let report = check(
            &names(&["Start", "PasteText", "PageLoaded"]),
            &format!("{SEND}send(.start)"),
            Language::Swift,
            &[&exclusions(&["PageLoaded"])],
        );
        assert_eq!(report.missing, names(&["PasteText"]));
        assert!(report.unknown_exclusions.is_empty());
    }

    // 除外リストが複数あれば、どれか1つにある種類は問題にならない。
    #[test]
    fn a_kind_in_any_exclusion_list_is_not_missing() {
        let report = check(
            &names(&["PageLoaded", "Indent"]),
            "",
            Language::Swift,
            &[&exclusions(&["PageLoaded"]), &exclusions(&["Indent"])],
        );
        assert!(report.is_clean());
    }

    // `Event`に無い名前が除外リストにあれば、問題として出る。
    #[test]
    fn an_exclusion_that_is_no_kind_of_event_is_reported() {
        let report = check(
            &names(&["Start"]),
            &format!("{SEND}send(.start)"),
            Language::Swift,
            &[&exclusions(&["Removed"])],
        );
        assert_eq!(report.unknown_exclusions, names(&["Removed"]));
        assert!(!report.is_clean());
    }
}
