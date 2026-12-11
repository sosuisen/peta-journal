//! Maps pages to file paths inside the markdown directory and back.
//! Layout: `{type}s/{dirPath}{name}.md`, e.g. `docs/proj/a.md`, `journals/2026-09-27.md`.
//! Also decides which files in the folder are ours to look at.

use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::domain::model::Page;
use crate::domain::nfc::to_nfc;

pub const MD_EXT: &str = ".md";
const CONFLICT_MARKER: &str = ".conflict";
/// What Dropbox writes in the name of a conflicted copy, by the language of its app.
const COPY_MARKERS: [&str; 2] = ["conflicted copy", "競合コピー"];

/// Location of a page's markdown file, decoded from a relative path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageLocation {
    pub page_type: String,
    pub dir_path: String,
    pub name: String,
}

/// Relative path (with '/') for a page.
pub fn to_rel_path_of(page: &Page) -> String {
    to_rel_path(&page.page_type, &page.dir_path, &page.name)
}

pub fn to_rel_path(page_type: &str, dir_path: &str, name: &str) -> String {
    format!("{page_type}s/{dir_path}{name}{MD_EXT}")
}

/// The folder under `root` that holds the markdown file of a page.
pub fn export_folder(root: &Path, page: &Page) -> PathBuf {
    let file = root.join(to_rel_path_of(page));
    file.parent().map(Path::to_path_buf).unwrap_or(file)
}

/// Decodes a relative path into (type, dirPath, name). None if the path is not a page file we manage.
pub fn from_rel_path(rel_path: &str) -> Option<PageLocation> {
    if !rel_path.ends_with(MD_EXT) {
        return None;
    }
    let slash = rel_path.find('/')?;
    if slash == 0 {
        return None;
    }
    let page_type = match &rel_path[..slash] {
        "docs" => "doc",
        "journals" => "journal",
        _ => return None,
    };
    let rest = &rel_path[slash + 1..rel_path.len() - MD_EXT.len()];
    if rest.is_empty() {
        return None;
    }
    let (dir_path, name) = match rest.rfind('/') {
        Some(pos) => (&rest[..=pos], &rest[pos + 1..]),
        None => ("", rest),
    };
    if name.is_empty() {
        return None;
    }
    Some(PageLocation {
        page_type: page_type.to_string(),
        dir_path: dir_path.to_string(),
        name: name.to_string(),
    })
}

/// Relative path of `file` under `root`, always using '/', in NFC. macOS can return a name in
/// NFD. The NFC path still opens the file there, as ADR 007 expects. Windows and Linux would
/// not open it, but they get no NFD names, as peta-journal makes all the names.
pub fn relativize(root: &Path, file: &Path) -> String {
    let rel = file.strip_prefix(root).unwrap_or(file);
    let path = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/");
    to_nfc(&path)
}

/// Files we must never import: temp/partial files from editors and Dropbox, names that
/// look like a conflicted copy without being one, our own conflict backups, and anything
/// not .md. A real conflicted copy comes through; see `conflicted_copy_of`.
pub fn is_ignored(rel_path: &str) -> bool {
    if !rel_path.ends_with(MD_EXT) {
        return true;
    }
    if has_ignored_segment(rel_path) {
        return true;
    }
    let name = rel_path.rsplit('/').next().unwrap_or(rel_path);
    let base = &name[..name.len() - MD_EXT.len()];
    if base.contains(CONFLICT_MARKER) {
        return true;
    }
    if has_copy_marker(base) {
        return conflicted_copy_of(rel_path).is_none();
    }
    false
}

/// True when any path segment is a hidden/temp entry: .dropbox, .dropbox.cache, .sb-xxxx, ~$lock files.
pub fn has_ignored_segment(rel_path: &str) -> bool {
    rel_path
        .split('/')
        .filter(|s| !s.is_empty())
        .any(|s| s.starts_with('.') || s.starts_with("~$"))
}

/// The page a file is a conflicted copy of, as Dropbox names them.
pub fn conflicted_copy_of(rel_path: &str) -> Option<PageLocation> {
    if has_ignored_segment(rel_path) {
        return None;
    }
    let base = rel_path.strip_suffix(MD_EXT)?.strip_suffix(')')?;
    let (page, note) = base.rsplit_once(" (")?;
    if !has_copy_marker(note) {
        return None;
    }
    from_rel_path(&format!("{page}{MD_EXT}"))
}

pub fn has_copy_marker(text: &str) -> bool {
    let text = text.to_lowercase();
    COPY_MARKERS.iter().any(|m| text.contains(m))
}

/// The side a conflict backup is a copy of: the side that loses and goes away (ADR 105).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictSide {
    /// The page of this device, as it was before the take-in.
    Local,
    /// The file on the side of the folder: one that arrived, or one edited by hand.
    Remote,
}

impl ConflictSide {
    fn as_str(self) -> &'static str {
        match self {
            ConflictSide::Local => "local",
            ConflictSide::Remote => "remote",
        }
    }
}

/// Name for a conflict backup written next to the page file by the device `device`:
/// `name.conflict-<device>-<side>-<timestamp>.md` (ADR 113). The side is as that device sees it.
pub fn conflict_file_name(name: &str, device: &str, side: ConflictSide, timestamp: &str) -> String {
    let side = side.as_str();
    format!("{name}{CONFLICT_MARKER}-{device}-{side}-{timestamp}{MD_EXT}")
}

/// The time in the name of a conflict backup: the time given, in milliseconds since 1970, as
/// the local time of this device to the second, `yyyyMMdd-HHmmss`.
pub fn conflict_time(millis: i64) -> String {
    use chrono::TimeZone;
    let time = chrono::Local.timestamp_millis_opt(millis).single();
    time.map(|t| t.format("%Y%m%d-%H%M%S").to_string())
        .unwrap_or_default()
}

pub fn sha256(content: &str) -> String {
    hex::encode(Sha256::digest(content.as_bytes()))
}

/// True when a file is at `other`, and it is not the file at `rel_path`. A file system that
/// takes two spellings for one name (the case on a Mac and on Windows, the letters composed or
/// apart on APFS) finds the file at `rel_path` under the other spelling too, after it was
/// renamed to it: then no other file is there (#1658). The path the system gives back for
/// each tells the two apart, as it has the spelling that the disk holds (`realpath` on a Mac,
/// the final path of the handle on Windows; not tried on Windows yet). The standard library
/// has no file id on Windows. When the path of a file there cannot be read, the file counts
/// as another, as it did before: the page then waits as for a copy.
pub fn another_file_at(root: &Path, other: &str, rel_path: &str) -> bool {
    let other = root.join(other);
    match std::fs::canonicalize(&other) {
        Err(_) => other.exists(),
        Ok(found) => std::fs::canonicalize(root.join(rel_path)).map_or(true, |file| file != found),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(page_type: &str, dir_path: &str, name: &str) -> Page {
        let id = hmtid::Hmtid::parse("2026-09-29-00-00-00-AAAAAAA").unwrap();
        Page::new(id, dir_path, name, page_type, 0)
    }

    // エクスポート先のフォルダは、型のフォルダにdirPathを加えたものである。
    #[test]
    fn the_export_folder_is_the_type_folder_plus_the_dir_path() {
        let root = Path::new("/md");
        assert_eq!(
            export_folder(root, &page("doc", "proj/sub/", "a")),
            root.join("docs").join("proj").join("sub")
        );
        assert_eq!(
            export_folder(root, &page("journal", "", "2026-09-27")),
            root.join("journals")
        );
    }

    // ページの場所は相対パスになり、元に戻る。
    #[test]
    fn a_page_location_becomes_a_relative_path_and_back() {
        assert_eq!(to_rel_path("doc", "proj/", "a"), "docs/proj/a.md");
        let loc = from_rel_path("docs/proj/a.md").unwrap();
        assert_eq!(loc.page_type, "doc");
        assert_eq!(loc.dir_path, "proj/");
        assert_eq!(loc.name, "a");
        let loc = from_rel_path("journals/2026-09-27.md").unwrap();
        assert_eq!(loc.page_type, "journal");
        assert_eq!(loc.dir_path, "");
        assert!(from_rel_path("other/a.md").is_none());
        assert!(from_rel_path("docs/a.txt").is_none());
        assert!(from_rel_path("docs/.md").is_none());
    }

    // ファイルシステムがNFDで返した名前は、NFCの相対パスになる。
    #[test]
    fn a_name_the_file_system_returns_in_nfd_becomes_an_nfc_relative_path() {
        let root = Path::new("/md");
        let file = root
            .join("docs")
            .join("\u{30c6}\u{3099}ir")
            .join("\u{30ab}\u{3099}.md");

        assert_eq!(relativize(root, &file), "docs/\u{30c7}ir/\u{30ac}.md");
    }

    // ファイルシステムがNFDで返したconflicted copyの名前も、コピーと分かる。
    #[test]
    fn a_conflicted_copy_the_file_system_returns_in_nfd_is_known_as_a_copy() {
        let root = Path::new("/md");
        let file = root
            .join("docs")
            .join("a (PC の競合コヒ\u{309a}ー 2026-11-05).md");

        let rel = relativize(root, &file);

        assert_eq!(conflicted_copy_of(&rel), from_rel_path("docs/a.md"));
        assert!(!is_ignored(&rel));
    }

    // 写しの名前は、写しを書いた端末の端末名と、どちらの側の写しかを言う。
    #[test]
    fn the_name_of_a_conflict_backup_says_the_device_and_the_side() {
        assert_eq!(
            conflict_file_name("a", "3fa9c2", ConflictSide::Remote, "20260927-101500"),
            "a.conflict-3fa9c2-remote-20260927-101500.md"
        );
        assert_eq!(
            conflict_file_name("a", "3fa9c2", ConflictSide::Local, "20260927-101500"),
            "a.conflict-3fa9c2-local-20260927-101500.md"
        );
    }

    // 控えの名前の日時は、渡した時刻を、この端末のローカル時刻で秒まで書いたものである。
    #[test]
    fn the_time_in_the_name_of_a_conflict_backup_is_the_local_time_to_the_second() {
        use chrono::TimeZone;
        let stamp = conflict_time(1_700_000_000_123);

        let read = chrono::NaiveDateTime::parse_from_str(&stamp, "%Y%m%d-%H%M%S").unwrap();
        let local = chrono::Local.from_local_datetime(&read).single().unwrap();
        assert_eq!(local.timestamp_millis(), 1_700_000_000_000);
        assert_eq!(stamp.len(), "20231114-221320".len());
    }

    // 写しの名前は、同期が無視する名前である。
    #[test]
    fn a_conflict_backup_of_either_side_is_ignored() {
        for side in [ConflictSide::Remote, ConflictSide::Local] {
            let name = conflict_file_name("a", "3fa9c2", side, "20260927-101500");
            assert!(is_ignored(&format!("docs/{name}")), "{name}");
        }
    }

    // 競合ファイル、一時ファイル、Markdown以外のファイルは無視される。
    #[test]
    fn conflict_temp_and_non_markdown_files_are_ignored() {
        assert!(is_ignored(
            "docs/a.conflict-3fa9c2-remote-20260927-101500.md"
        ));
        assert!(is_ignored(
            "docs/a.conflict-3fa9c2-local-20260927-101500-2.md"
        ));
        // The names before ADR 113, and before ADR 105: such files stay in the folders of the
        // users
        assert!(is_ignored("docs/a.conflict-remote-20260927-101500.md"));
        assert!(is_ignored("docs/a.conflict-local-20260927-101500.md"));
        assert!(is_ignored("docs/a.conflict-20260927-101500.md"));
        // The place of a page that could not be written to its own file
        assert!(is_ignored("docs/a.conflict.md"));
        assert!(is_ignored("docs/a conflicted copy.md"));
        assert!(is_ignored("docs/.sb-123/a.md"));
        assert!(is_ignored("docs/~$a.md"));
        assert!(is_ignored("docs/a.txt"));
        assert!(!is_ignored("docs/a.md"));
    }

    // Dropboxのconflicted copyの名前から、元のページの場所が分かり、無視されない。
    #[test]
    fn a_conflicted_copy_names_the_page_it_is_a_version_of() {
        let names = [
            "docs/d/a (PC's conflicted copy 2026-11-05).md",
            "docs/d/a (PC の競合コピー 2026-11-05).md",
            "docs/d/a (Conflicted Copy).md",
        ];
        for name in names {
            assert_eq!(conflicted_copy_of(name), from_rel_path("docs/d/a.md"));
            assert!(!is_ignored(name));
        }
    }

    // conflicted copyの形でない名前は、コピーとして扱わない。
    #[test]
    fn other_names_are_no_conflicted_copy() {
        let names = [
            "docs/d/a.md",
            "docs/d/a (draft).md",
            "docs/d/a conflicted copy.md",
            "docs/d/a (conflicted copy) old.md",
            "docs/d/ (conflicted copy).md",
            "docs/d/a (conflicted copy).txt",
            "docs/.sb-1/a (conflicted copy).md",
            "other/a (conflicted copy).md",
        ];
        for name in names {
            assert_eq!(conflicted_copy_of(name), None, "{name}");
        }
    }

    // 空文字列のSHA-256は既知のダイジェストである。
    #[test]
    fn sha256_of_an_empty_string_is_the_known_digest() {
        assert_eq!(
            sha256(""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }

    // 文字列のSHA-256は、UTF-8のバイト列の既知のダイジェストを小文字の16進数で書いたものである。
    // ファイルの状態に保存するハッシュなので、crateを替えても変わってはならない。
    #[test]
    fn sha256_of_text_is_the_known_digest_of_its_utf8_bytes() {
        assert_eq!(
            sha256("abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256("日記"),
            "1130700ce280eec8eec08ee99239f1525c027d5ac3f307387aebad224b756ceb"
        );
    }

    // 2つの名前に別々のファイルがあれば、もう1つの名前には別のファイルがある。
    #[test]
    fn two_files_are_another_file_to_each_other() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.md"), "- a").unwrap();
        std::fs::write(dir.path().join("b.md"), "- a").unwrap();
        assert!(another_file_at(dir.path(), "a.md", "b.md"));
    }

    // もう1つの名前にファイルがなければ、別のファイルはない。
    #[test]
    fn no_file_is_no_other_file() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("b.md"), "- a").unwrap();
        assert!(!another_file_at(dir.path(), "a.md", "b.md"));
    }

    // 比べる名前にファイルがなくても、もう1つの名前のファイルは別のファイルである。
    #[test]
    fn a_file_is_another_file_when_the_one_to_compare_is_gone() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.md"), "- a").unwrap();
        assert!(another_file_at(dir.path(), "a.md", "b.md"));
    }

    // 同じファイルの、大文字と小文字だけが違う名前には、別のファイルはない。区別しないファイルシステム（Mac、Windows）では、前の名前でも同じファイルが見えるので、ここを確かめる。区別するファイルシステム（ext4）では、前の名前にファイルがないので、上のテストと同じ枝になる。
    #[test]
    fn the_same_file_under_another_case_is_no_other_file() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("Notes.md"), "- a").unwrap();
        assert!(!another_file_at(dir.path(), "notes.md", "Notes.md"));
    }
}
