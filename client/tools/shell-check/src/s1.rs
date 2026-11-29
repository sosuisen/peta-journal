//! S1 of ADR 064: a boundary uses only the paths of the core that its allow list names.

/// The paths of the crate `core` that `code` names, such as `client_core::view::Row`.
pub fn paths(code: &str, core: &str) -> Vec<String> {
    let _ = (code, core);
    Vec::new()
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
}
