//! Holds src/lib.rs to what ADR 095 lets the facade have: `pub use`, modules with a body that
//! holds only these, attributes and comments. A function, type, `impl`, `trait`, `const`,
//! `static` or macro would let a judgement that is kept out of the bridges gather here instead.

use std::path::PathBuf;

use syn::{Item, Visibility};

/// What `code` holds outside the rule, one line for each item, with the modules it is in.
fn problems(code: &str) -> Vec<String> {
    let file = syn::parse_file(code).expect("src/lib.rs is Rust");
    let mut found = Vec::new();
    check(&file.items, "crate", &mut found);
    found
}

fn check(items: &[Item], within: &str, found: &mut Vec<String>) {
    for item in items {
        match item {
            Item::Use(item) if matches!(item.vis, Visibility::Public(_)) => {}
            Item::Mod(item) => match &item.content {
                Some((_, inner)) => check(inner, &format!("{within}::{}", item.ident), found),
                None => found.push(format!(
                    "{within}: `mod {};` has its body in another file",
                    item.ident
                )),
            },
            other => found.push(format!("{within}: {}", kind(other))),
        }
    }
}

fn kind(item: &Item) -> &'static str {
    match item {
        Item::Use(_) => "a `use` that is not `pub`",
        Item::Const(_) => "a `const`",
        Item::Enum(_) => "an `enum`",
        Item::ExternCrate(_) => "an `extern crate`",
        Item::Fn(_) => "a function",
        Item::ForeignMod(_) => "an `extern` block",
        Item::Impl(_) => "an `impl`",
        Item::Macro(_) => "a macro",
        Item::Static(_) => "a `static`",
        Item::Struct(_) => "a `struct`",
        Item::Trait(_) => "a `trait`",
        Item::TraitAlias(_) => "a trait alias",
        Item::Type(_) => "a `type`",
        Item::Union(_) => "a `union`",
        _ => "an item that is not `pub use`",
    }
}

// 窓口のlib.rsには、pub useと、pub useだけを持つmodと、属性とコメントのほかに何もない（ADR 095）。
#[test]
fn the_facade_holds_only_pub_use_and_modules_of_pub_use() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/lib.rs");
    let code = std::fs::read_to_string(&path).unwrap();

    let found = problems(&code);

    assert!(
        found.is_empty(),
        "{} holds more than `pub use` (ADR 095):\n{}\n\
         Leave the work to client-core, and export it here with `pub use` and its reason.",
        path.display(),
        found.join("\n")
    );
}

// 属性とコメントと、入れ子のmodのpub useは、決まりの内にある。
#[test]
fn attributes_comments_and_nested_modules_of_pub_use_pass() {
    let code = "//! The facade.\n#![allow(unused)]\n// Why.\npub use a::B;\n\
                /// Docs.\npub mod m {\n    #[doc(hidden)]\n    pub mod n {\n        pub use a::c::{d, e as f};\n    }\n}\n";

    assert_eq!(problems(code), Vec::<String>::new());
}

// cfg属性の付いた、pub useだけを持つmodは、決まりの内にあり、その中の関数は決まりの外として出る。
#[test]
fn a_module_under_cfg_passes_with_pub_use_and_not_with_a_function() {
    let passing = "#[cfg(feature = \"testing\")]\npub mod testing {\n    pub use a::B;\n}\n";
    let failing = "#[cfg(feature = \"testing\")]\npub mod testing {\n    pub fn f() {}\n}\n";

    assert_eq!(problems(passing), Vec::<String>::new());
    assert_eq!(problems(failing), ["crate::testing: a function"]);
}

// 関数、型、impl、trait、const、static、マクロは、入れ子のmodの中でも、それぞれ決まりの外として出る。
#[test]
fn each_item_that_is_not_pub_use_is_found_even_in_a_nested_module() {
    let code = "pub fn f() {}\npub struct S;\nimpl S {}\npub trait T {}\npub const C: u8 = 1;\n\
                static X: u8 = 1;\nmacro_rules! m { () => {} }\npub type A = u8;\n\
                pub mod m {\n    pub mod n {\n        pub enum E {}\n    }\n}\n";

    assert_eq!(
        problems(code),
        [
            "crate: a function",
            "crate: a `struct`",
            "crate: an `impl`",
            "crate: a `trait`",
            "crate: a `const`",
            "crate: a `static`",
            "crate: a macro",
            "crate: a `type`",
            "crate::m::n: an `enum`",
        ]
    );
}

// pubでないuseと、本体を別のファイルに持つmodは、決まりの外として出る。
#[test]
fn a_use_that_is_not_pub_and_a_module_in_another_file_are_found() {
    let code = "use a::B;\npub(crate) use a::C;\npub mod elsewhere;\n";

    assert_eq!(
        problems(code),
        [
            "crate: a `use` that is not `pub`",
            "crate: a `use` that is not `pub`",
            "crate: `mod elsewhere;` has its body in another file",
        ]
    );
}
