use std::collections::HashSet;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use crate::cloud::SyncError;

/// The Markdown folder of the app: a copy of the pages and their images in the folder in the
/// cloud (ADR 030).
///
/// The cloud does not tell `Notes.md` from `notes.md`, and the file system of a phone does. So
/// a path of the cloud is looked up here without regard to case, and a file never lies here
/// under two spellings.
pub struct MarkdownFolder {
    root: PathBuf,
    temp: PathBuf,
    /// One file is placed at a time: two downloads may need the same new folder.
    placing: Mutex<()>,
    /// Names the files in `temp` apart.
    parts: AtomicU64,
}

impl MarkdownFolder {
    /// The extension of a page.
    pub const MARKDOWN: &'static str = ".md";
    /// The folder of the images of the pages, with the `/` after it.
    pub const ASSETS: &'static str = "assets/";
    /// What names the copy of a page set aside. It holds "conflicted copy", by which the core
    /// knows a conflicted copy ([`MarkdownFolder::is_copy`]).
    ///
    /// Why not the words of the language of the phone, as Dropbox writes them: the name is
    /// ours, not Dropbox's, so it is the same on every phone, and the core needs to know
    /// only this one.
    pub const COPY: &'static str = "phone's conflicted copy";
    /// The words by which the core knows a conflicted copy: those that Dropbox writes, in
    /// English and in Japanese (`COPY_MARKERS` in the `path_mapper.rs` of the core).
    const COPY_MARKERS: [&'static str; 2] = ["conflicted copy", "競合コピー"];
    /// The folders of the pages, in lower case: the documents and the journals.
    const PAGES: [&'static str; 2] = ["docs", "journals"];
    /// What a conflict backup of the core has in its name (ADR 105).
    const BACKUP: &'static str = ".conflict";
    /// The definitions of the properties, which the core takes in (ADR 046).
    pub const DEFINITIONS: &'static str = "settings/properties.json";

    /// `root` is the folder the journal core takes the files in from. `temp` is where a file
    /// is written before it is whole. It is not under `root`: the core must never take in
    /// half a file.
    pub fn new(root: impl Into<PathBuf>, temp: impl Into<PathBuf>) -> Self {
        MarkdownFolder {
            root: root.into(),
            temp: temp.into(),
            placing: Mutex::new(()),
            parts: AtomicU64::new(0),
        }
    }

    /// True for a file that the app copies from the cloud: a page, an image of a page, or the
    /// definitions of the properties. `path` is in lower case. The cloud holds more, such as
    /// the settings of other apps.
    pub fn keeps(path: &str) -> bool {
        path.ends_with(Self::MARKDOWN)
            || path.starts_with(Self::ASSETS)
            || path == Self::DEFINITIONS
    }

    /// Deletes the file, or the folder with all that is in it, but the files that `keep`
    /// wants: it gets the path of each file as it is spelled here. Nothing there is fine.
    pub fn remove(&self, path: &str, keep: impl Fn(&str) -> bool) {
        let Some(found) = find_without_case(&self.root, path) else {
            return;
        };
        for place in bottom_up(&found) {
            // A folder that still holds a kept file does not go, and that is right
            if place.is_dir() {
                let _ = fs::remove_dir(&place);
            } else if !keep(&self.spelled(&place)) {
                let _ = fs::remove_file(&place);
            }
        }
    }

    /// True for a file that is set aside when a download replaces it: a page, in one of
    /// the folders of the pages. `name` is the name of the file as it is spelled here.
    ///
    /// A conflict backup is none: the core could take a copy of it in as a new page (#1734).
    /// A copy is none: the core finds no page for the copy of a copy, and it would wait
    /// forever. A Markdown file outside the folders of the pages is none: the core never
    /// takes it in, so its copy would never go.
    fn is_set_aside(path: &str, name: &str) -> bool {
        let folder = parts(path).next().unwrap_or_default().to_lowercase();
        let name = name.to_lowercase();
        Self::PAGES.contains(&folder.as_str())
            && name.ends_with(Self::MARKDOWN)
            && !name.contains(Self::BACKUP)
            && !Self::is_copy(&name)
    }

    /// True for the path of a conflicted copy, as the core sees it (`conflicted_copy_of` in
    /// its `path_mapper.rs`): `<page> (<words with a marker>).md`. The copies of this app and
    /// those that Dropbox makes are such.
    ///
    /// Why not call the core: this crate does not depend on journal-core, which would bring
    /// its database and its search into a crate that only copies files. A test of
    /// client-shell-embedded, which has both, holds the two together.
    pub fn is_copy(path: &str) -> bool {
        let path = crate::fold(path);
        path.strip_suffix(Self::MARKDOWN)
            .and_then(|base| base.strip_suffix(')'))
            .and_then(|base| base.rsplit_once(" ("))
            .is_some_and(|(_, note)| Self::COPY_MARKERS.iter().any(|m| note.contains(m)))
    }

    /// The names of the conflicted copies of a page, in the order in which they are given,
    /// as a cloud folder gives them: `notes (phone's conflicted copy).md`, then with a
    /// number. The journal core takes such a file in as one more version of the page, and
    /// deletes it then.
    fn names_of_copies(page: &Path) -> impl Iterator<Item = PathBuf> + '_ {
        let name = page.file_name().unwrap_or_default().to_string_lossy();
        let stem = name[..name.len().saturating_sub(Self::MARKDOWN.len())].to_string();
        (1..)
            .map(move |number| match number {
                1 => format!("{stem} ({}){}", Self::COPY, Self::MARKDOWN),
                n => format!("{stem} ({} {n}){}", Self::COPY, Self::MARKDOWN),
            })
            .map(|name| page.with_file_name(name))
    }

    /// The copies of the page that are here.
    fn copies_of(page: &Path) -> impl Iterator<Item = PathBuf> + '_ {
        Self::names_of_copies(page).take_while(|copy| copy.exists())
    }

    /// The first name of a copy of the page that is free.
    fn copy_of(page: &Path) -> PathBuf {
        Self::names_of_copies(page)
            .find(|copy| !copy.exists())
            .unwrap_or_else(|| page.to_path_buf())
    }

    /// The hash of the content of the file, as `of` makes it: each cloud has its own way.
    /// `None` when the file is not here, or cannot be read.
    pub fn content_hash(
        &self,
        path: &str,
        of: impl Fn(&Path) -> io::Result<String>,
    ) -> Option<String> {
        find_without_case(&self.root, path)
            .filter(|found| found.is_file())
            .and_then(|found| of(&found).ok())
    }

    /// The paths of the files that the app writes, as they are spelled here, in order: the
    /// files it copies from the cloud. The images are among them: the user pastes them in
    /// the app (ADR 071).
    pub fn written(&self) -> Vec<String> {
        let mut written: Vec<String> = bottom_up(&self.root)
            .into_iter()
            .filter(|place| place.is_file())
            .map(|file| self.spelled(&file))
            .filter(|path| Self::keeps(&crate::fold(path)))
            .collect();
        written.sort();
        written
    }

    /// The file at a path that [`MarkdownFolder::written`] gave.
    pub fn file(&self, path: &str) -> PathBuf {
        self.root.join(path)
    }

    /// Puts a file at the path, with the spelling of the path. `write` gets the path of a file
    /// to write its content to. The file appears whole or not at all.
    pub fn put(
        &self,
        path: &str,
        write: impl FnOnce(&Path) -> Result<(), SyncError>,
    ) -> Result<(), SyncError> {
        self.put_over(path, false, write)
    }

    /// Puts a file as [`MarkdownFolder::put`] does. With `aside`, a page that is at the path
    /// is not lost: a conflicted copy of it is made first, when the content is whole.
    ///
    /// Why not make the copy before `write`: a download that fails would leave a copy of a
    /// page that nothing replaced.
    pub fn put_over(
        &self,
        path: &str,
        aside: bool,
        write: impl FnOnce(&Path) -> Result<(), SyncError>,
    ) -> Result<(), SyncError> {
        fs::create_dir_all(&self.temp)?;
        let number = self.parts.fetch_add(1, Ordering::Relaxed);
        let part = self
            .temp
            .join(format!("download-{}-{number}.part", std::process::id()));
        let placed = write(&part).and_then(|()| self.place(&part, path, aside));
        let _ = fs::remove_file(&part);
        placed
    }

    /// The first half of putting a file over a page that is set aside: the page gets its
    /// conflicted copy. Nothing is done for a file that is not set aside, or is not here.
    /// It is apart for the tests, which stop between the two halves.
    ///
    /// Why not `#[cfg(test)]`: the tests in `tests/` and those of client-shell-embedded build
    /// this crate without `cfg(test)`. It is hidden from the docs, as no app calls it.
    #[doc(hidden)]
    pub fn keep_copy(&self, path: &str) -> io::Result<()> {
        let _one = self.placing.lock().unwrap();
        match find_without_case(&self.root, path) {
            Some(found) => self.keep(&found, path),
            None => Ok(()),
        }
    }

    fn keep(&self, page: &Path, path: &str) -> io::Result<()> {
        let name = page.file_name().unwrap_or_default().to_string_lossy();
        if !page.is_file() || !Self::is_set_aside(path, &name) {
            return Ok(());
        }
        // After a stop between the two halves, the copy of this very version is here already
        let content = fs::read(page)?;
        if Self::copies_of(page).any(|copy| fs::read(copy).is_ok_and(|kept| kept == content)) {
            return Ok(());
        }
        // Why not rename the page: a stop before the new version is placed would leave the
        // page without a file, and the core deletes such a page at the next start (#1740).
        // The copy appears whole, as a downloaded file does
        fs::create_dir_all(&self.temp)?;
        let number = self.parts.fetch_add(1, Ordering::Relaxed);
        let part = self
            .temp
            .join(format!("copy-{}-{number}.part", std::process::id()));
        let copied = fs::File::create(&part)
            .and_then(|mut file| file.write_all(&content).and_then(|()| file.sync_all()))
            .and_then(|()| fs::rename(&part, Self::copy_of(page)));
        let _ = fs::remove_file(&part);
        copied
    }

    fn place(&self, part: &Path, path: &str, aside: bool) -> Result<(), SyncError> {
        let _one = self.placing.lock().unwrap();
        let mut folders: Vec<&str> = parts(path).collect();
        // A path without a name makes no file: the root is a folder
        let last = folders.pop().unwrap_or_default();
        let mut dir = self.root.clone();
        for name in folders {
            dir = match child(&dir, name) {
                Some(found) => found,
                None => {
                    let made = dir.join(name);
                    fs::create_dir(&made)?;
                    made
                }
            };
        }
        let new = dir.join(last);
        // The spelling that the file system keeps, when it takes the new one for the same name
        let mut kept = None;
        // The same file under another spelling, as after it was renamed in the cloud
        if let Some(old) = child(&dir, last) {
            if aside {
                self.keep(&old, path)?;
            }
            // Under its own spelling, or one that the file system takes for it, the page is
            // replaced in one step: it always has a file
            if !is_same_file(&old, &new) {
                let _ = fs::remove_file(old);
            } else if old != new {
                kept = Some(old);
            }
        }
        fs::rename(part, &new)?;
        // A rename over a file keeps the spelling that the file system holds (APFS: the case
        // on a Mac and in the simulator, the composed or apart letters also on an iPhone), and
        // the page would keep its old name. A second rename gives it the new spelling. The
        // page has a file all along: the second rename only changes the name of the file that
        // the first one put. When it fails, the file holds the new content under the old
        // spelling, as every such download left it before (#1813). The error is not returned,
        // as for the removal above: the download has put what it brought
        if let Some(old) = kept {
            let _ = fs::rename(old, new);
        }
        Ok(())
    }

    /// Deletes every file that the app copies and whose path is not in `paths`, which are in
    /// lower case. It is for a list of all that the cloud holds: what is not in it has gone.
    /// A file that `keep` wants stays: it gets the path as it is spelled here.
    pub fn keep_only(&self, paths: &HashSet<String>, keep: impl Fn(&str) -> bool) {
        for file in bottom_up(&self.root)
            .into_iter()
            .filter(|place| place.is_file())
        {
            let path = self.spelled(&file);
            let lower = crate::fold(&path);
            if Self::keeps(&lower) && !paths.contains(&lower) && !keep(&path) {
                let _ = fs::remove_file(&file);
            }
        }
    }

    /// The path of a file under the root, with `/` between its parts.
    fn spelled(&self, file: &Path) -> String {
        let relative = file.strip_prefix(&self.root).unwrap_or(file);
        relative
            .components()
            .map(|part| part.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/")
    }
}

/// The file or folder at the path under `root`, however its name is spelled there. The path of
/// the cloud, and the path that a page writes for its image, may differ from it in case.
///
/// Empty parts of the path are left out, so a path may start with `/` (ADR 054).
pub fn find_without_case(root: &Path, path: &str) -> Option<PathBuf> {
    parts(path).try_fold(root.to_path_buf(), |dir, name| child(&dir, name))
}

fn parts(path: &str) -> impl Iterator<Item = &str> {
    path.split('/').filter(|name| !name.is_empty())
}

fn child(dir: &Path, name: &str) -> Option<PathBuf> {
    let name = crate::fold(name);
    fs::read_dir(dir)
        .ok()?
        .flatten()
        .find(|entry| crate::fold(&entry.file_name().to_string_lossy()) == name)
        .map(|entry| entry.path())
}

/// True when the two paths name one file: the same path, or two spellings that the file
/// system takes for one name. The device and the inode tell it. APFS on an iPhone takes the
/// letters composed and apart (NFC and NFD) for one name, and tells the case apart; APFS on a
/// Mac by default, and so in the simulator, takes both for one name (Apple File System Guide,
/// FAQ: "case-sensitive on iOS", "normalization-insensitive" since iOS 11).
///
/// Why not on other systems: the app runs on Android and iOS only. Elsewhere, two spellings
/// count as two files, and the old one is deleted before the new one is put.
fn is_same_file(a: &Path, b: &Path) -> bool {
    if a == b {
        return true;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if let (Ok(a), Ok(b)) = (fs::metadata(a), fs::metadata(b)) {
            return a.dev() == b.dev() && a.ino() == b.ino();
        }
    }
    false
}

/// The place, and all that is in it when it is a folder: the files and folders in a folder
/// come before the folder.
fn bottom_up(place: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    if place.is_dir() {
        for entry in fs::read_dir(place).into_iter().flatten().flatten() {
            found.extend(bottom_up(&entry.path()));
        }
    }
    found.push(place.to_path_buf());
    found
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    // 1つのファイルの2つの名前（ハードリンク）は、同じファイルと見なされる。大文字小文字や、文字の合成の形だけが違う名前を1つと見るファイルシステム（iOS）で、ページを先に消さずに、1回の名前の変更で置きかえるためである。ext4 ではその2つの名前が別のファイルになるので、ハードリンクで同じ形を作る。
    #[test]
    fn two_names_of_one_file_are_the_same_file() {
        let dir = tempfile::tempdir().unwrap();
        let page = dir.path().join("notes.md");
        fs::write(&page, "- a").unwrap();
        let other = dir.path().join("Notes.md");
        // 大文字小文字を区別しないファイルシステム（macOS の APFS、iOS）では、`Notes.md` はもう同じファイルの名前である。守りたい場合そのものなので、そのまま確かめる。区別するファイルシステム（ext4）では、ハードリンクで同じ形を作る
        if !other.exists() {
            fs::hard_link(&page, &other).unwrap();
        }
        assert!(is_same_file(&page, &other));
    }

    // 中身が同じでも、別のファイルは同じファイルと見なされない。名前の大文字小文字を区別するファイルシステム（Android）では、古い名前のファイルを消してから置く。
    #[test]
    fn two_files_with_the_same_content_are_not_the_same_file() {
        let dir = tempfile::tempdir().unwrap();
        let page = dir.path().join("notes.md");
        fs::write(&page, "- a").unwrap();
        // 大文字小文字を区別するファイルシステム（ext4）では、大文字小文字だけが違う 2 つの名前で 2 つのファイルを作る。区別しないファイルシステム（macOS の APFS）では、その 2 つの名前は 1 つのファイルにしかなれないので、ほかの文字も違う名前で作る
        let other = if dir.path().join("Notes.md").exists() {
            dir.path().join("Notes copy.md")
        } else {
            dir.path().join("Notes.md")
        };
        fs::write(&other, "- a").unwrap();
        assert!(!is_same_file(&page, &other));
    }
}
