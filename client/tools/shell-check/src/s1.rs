//! S1 of ADR 064: a boundary uses only the paths of the core that its allow list names.

/// The paths of the crate `core` that `code` names, such as `client_core::view::Row`.
pub fn paths(code: &str, core: &str) -> Vec<String> {
    let mut found = Vec::new();
    for (at, _) in code.match_indices(core) {
        let mut path = core.to_string();
        let mut rest = &code[at + core.len()..];
        while let Some(after) = rest.strip_prefix("::") {
            let name = &after[..after.len() - after.trim_start_matches(is_name_char).len()];
            path.push_str("::");
            path.push_str(name);
            rest = &after[name.len()..];
        }
        found.push(path);
    }
    found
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
}
