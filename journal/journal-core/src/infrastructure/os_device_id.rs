//! The id the OS gives this device, from which its name is made (ADR 113). A phone gives none
//! here: its shell reads the id and gives it to the core.

use std::path::Path;

/// The id the OS gives this device, or None when it cannot be read.
pub fn read() -> Option<String> {
    None
}

/// The id in the first of the files that holds one, trimmed.
fn first_id_in(files: &[&Path]) -> Option<String> {
    let _ = files;
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    // idは、idを持つ最初のファイルから読まれ、前後の空白と改行は除かれる。無いファイルと空のファイルは飛ばされる。
    #[test]
    fn the_id_is_read_from_the_first_file_that_holds_one() {
        let dir = tempfile::TempDir::new().unwrap();
        let missing = dir.path().join("missing");
        let empty = dir.path().join("empty");
        let first = dir.path().join("first");
        let second = dir.path().join("second");
        std::fs::write(&empty, "\n").unwrap();
        std::fs::write(&first, "0123456789abcdef0123456789abcdef\n").unwrap();
        std::fs::write(&second, "fedcba9876543210fedcba9876543210\n").unwrap();

        let id = first_id_in(&[&missing, &empty, &first, &second]);

        assert_eq!(id.as_deref(), Some("0123456789abcdef0123456789abcdef"));
    }

    // idを持つファイルが無ければ、idは無い。
    #[test]
    fn there_is_no_id_without_a_file_that_holds_one() {
        let dir = tempfile::TempDir::new().unwrap();

        assert_eq!(first_id_in(&[&dir.path().join("missing")]), None);
    }
}
