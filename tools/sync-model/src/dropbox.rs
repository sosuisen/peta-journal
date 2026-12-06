//! The cloud storage, as the rules of Dropbox say (ADR 116).
//!
//! - The server keeps a version per file name.
//! - Each device folder keeps, per name, the content, the server version it is based on, and
//!   whether it has a change not uploaded yet.
//! - An upload is accepted when its base is the server version. Otherwise the content goes to the
//!   server under a conflicted-copy name, and the device's file takes that name.
//! - A device replaces its file with the server version only when it has no change to upload.
//! - Files move one at a time: each call moves one file.

use std::collections::BTreeMap;

#[derive(Clone, Debug)]
struct ServerFile<C> {
    version: u64,
    content: C,
}

/// The server of the cloud storage.
#[derive(Clone, Debug)]
pub struct Server<C> {
    files: BTreeMap<String, ServerFile<C>>,
    copies: u32,
}

/// A file in a device folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalFile<C> {
    pub content: C,
    /// The server version the content is based on; `None` before it ever reached the server.
    pub base: Option<u64>,
    /// The device changed the file and has not uploaded it yet.
    pub unuploaded: bool,
    /// Grows each time the file changes in the folder, so that a device can tell what it saw.
    pub revision: u64,
}

/// The folder of one device.
#[derive(Clone, Debug)]
pub struct Folder<C> {
    files: BTreeMap<String, LocalFile<C>>,
    revisions: u64,
}

/// What an upload did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Upload {
    Accepted,
    /// The base was not the server version: the content went to the server under this name.
    ConflictedCopy(String),
    /// The file has no change to upload.
    Nothing,
}

impl<C: Clone> Default for Server<C> {
    fn default() -> Self {
        Self {
            files: BTreeMap::new(),
            copies: 0,
        }
    }
}

impl<C: Clone> Server<C> {
    pub fn new() -> Self {
        Self::default()
    }

    /// The version of the file, `None` when the server has no such file.
    pub fn version(&self, name: &str) -> Option<u64> {
        self.files.get(name).map(|file| file.version)
    }

    pub fn content(&self, name: &str) -> Option<&C> {
        self.files.get(name).map(|file| &file.content)
    }

    pub fn names(&self) -> Vec<String> {
        self.files.keys().cloned().collect()
    }

    /// Uploads the device's file of this name.
    pub fn upload(&mut self, folder: &mut Folder<C>, name: &str) -> Upload {
        let Some(local) = folder.files.get(name) else {
            return Upload::Nothing;
        };
        if !local.unuploaded {
            return Upload::Nothing;
        }
        let content = local.content.clone();
        if local.base == self.version(name) {
            let version = self.version(name).unwrap_or(0) + 1;
            self.files
                .insert(name.to_string(), ServerFile { version, content });
            let local = folder.files.get_mut(name).expect("the file was just read");
            local.base = Some(version);
            local.unuploaded = false;
            return Upload::Accepted;
        }
        self.copies += 1;
        let copy = conflicted_copy_name(name, self.copies);
        self.files.insert(
            copy.clone(),
            ServerFile {
                version: 1,
                content: content.clone(),
            },
        );
        folder.files.remove(name);
        folder.put(&copy, content, Some(1), false);
        Upload::ConflictedCopy(copy)
    }

    /// Brings the server version of this name to the device. Returns whether the folder changed.
    pub fn download(&self, folder: &mut Folder<C>, name: &str) -> bool {
        let Some(file) = self.files.get(name) else {
            return false;
        };
        if let Some(local) = folder.files.get(name)
            && (local.unuploaded || local.base == Some(file.version))
        {
            return false;
        }
        folder.put(name, file.content.clone(), Some(file.version), false);
        true
    }
}

impl<C: Clone> Default for Folder<C> {
    fn default() -> Self {
        Self {
            files: BTreeMap::new(),
            revisions: 0,
        }
    }
}

impl<C: Clone> Folder<C> {
    pub fn new() -> Self {
        Self::default()
    }

    /// The device writes the file: a change to upload.
    pub fn write(&mut self, name: &str, content: C) {
        let base = self.files.get(name).and_then(|file| file.base);
        self.put(name, content, base, true);
    }

    pub fn get(&self, name: &str) -> Option<&LocalFile<C>> {
        self.files.get(name)
    }

    pub fn files(&self) -> impl Iterator<Item = (&String, &LocalFile<C>)> {
        self.files.iter()
    }

    /// The names of the files with a change to upload, in name order.
    pub fn unuploaded(&self) -> Vec<String> {
        self.files
            .iter()
            .filter(|(_, file)| file.unuploaded)
            .map(|(name, _)| name.clone())
            .collect()
    }

    fn put(&mut self, name: &str, content: C, base: Option<u64>, unuploaded: bool) {
        self.revisions += 1;
        let revision = self.revisions;
        self.files.insert(
            name.to_string(),
            LocalFile {
                content,
                base,
                unuploaded,
                revision,
            },
        );
    }
}

/// `P.md` becomes `P (conflicted copy 1).md`: the number goes before the extension of the last
/// part of the path.
pub fn conflicted_copy_name(name: &str, number: u32) -> String {
    let start = name.rfind('/').map_or(0, |slash| slash + 1);
    let dot = name[start..]
        .rfind('.')
        .map(|dot| start + dot)
        .filter(|&dot| dot > start);
    match dot {
        Some(dot) => format!(
            "{} (conflicted copy {number}){}",
            &name[..dot],
            &name[dot..]
        ),
        None => format!("{name} (conflicted copy {number})"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn written(name: &str, content: &str) -> Folder<String> {
        let mut folder = Folder::new();
        folder.write(name, content.to_string());
        folder
    }

    // 下敷きの版がサーバーの版と同じなら、アップロードは受け付けられ、サーバーの版が1つ進む。
    #[test]
    fn an_upload_on_the_server_version_is_accepted() {
        let mut server = Server::new();
        let mut folder = written("P.md", "v1");
        assert_eq!(server.upload(&mut folder, "P.md"), Upload::Accepted);
        folder.write("P.md", "v2".to_string());
        assert_eq!(server.upload(&mut folder, "P.md"), Upload::Accepted);
        assert_eq!(server.version("P.md"), Some(2));
        assert_eq!(server.content("P.md").map(String::as_str), Some("v2"));
        let local = folder.get("P.md").unwrap();
        assert_eq!((local.base, local.unuploaded), (Some(2), false));
    }

    // 下敷きの版がサーバーの版と違えば、中身は競合コピーの名前でサーバーに置かれ、端末のファイルもその名前になる。
    #[test]
    fn an_upload_on_an_old_version_becomes_a_conflicted_copy() {
        let mut server = Server::new();
        let mut first = written("P.md", "a");
        let mut second = written("P.md", "b");
        server.upload(&mut first, "P.md");
        let copy = "P (conflicted copy 1).md".to_string();
        assert_eq!(
            server.upload(&mut second, "P.md"),
            Upload::ConflictedCopy(copy.clone())
        );
        assert_eq!(server.content("P.md").map(String::as_str), Some("a"));
        assert_eq!(server.content(&copy).map(String::as_str), Some("b"));
        assert!(second.get("P.md").is_none());
        let local = second.get(&copy).unwrap();
        assert_eq!((local.base, local.unuploaded), (Some(1), false));
    }

    // 上げる変更の無いファイルは、アップロードしても何も起きない。
    #[test]
    fn a_file_without_a_change_uploads_nothing() {
        let mut server = Server::new();
        let mut folder = written("P.md", "a");
        server.upload(&mut folder, "P.md");
        assert_eq!(server.upload(&mut folder, "P.md"), Upload::Nothing);
        assert_eq!(server.upload(&mut folder, "Q.md"), Upload::Nothing);
        assert_eq!(server.version("P.md"), Some(1));
    }

    // ダウンロードは、端末に上げていない変更が無いときだけ、サーバーの版で置き換える。
    #[test]
    fn a_download_replaces_only_a_file_without_a_change() {
        let mut server = Server::new();
        let mut writer = written("P.md", "a");
        server.upload(&mut writer, "P.md");
        let mut reader = Folder::new();
        assert!(server.download(&mut reader, "P.md"));
        assert!(!server.download(&mut reader, "P.md"));
        reader.write("P.md", "mine".to_string());
        writer.write("P.md", "b".to_string());
        server.upload(&mut writer, "P.md");
        assert!(!server.download(&mut reader, "P.md"));
        assert_eq!(reader.get("P.md").unwrap().content, "mine");
        assert!(!server.download(&mut reader, "missing.md"));
    }

    // ダウンロードしたファイルは、サーバーの版を下敷きにし、上げる変更を持たない。
    #[test]
    fn a_downloaded_file_is_based_on_the_server_version() {
        let mut server = Server::new();
        let mut writer = written("P.md", "a");
        server.upload(&mut writer, "P.md");
        writer.write("P.md", "b".to_string());
        server.upload(&mut writer, "P.md");
        let mut reader = Folder::new();
        server.download(&mut reader, "P.md");
        let local = reader.get("P.md").unwrap();
        assert_eq!(
            (local.content.as_str(), local.base, local.unuploaded),
            ("b", Some(2), false)
        );
        assert!(reader.unuploaded().is_empty());
        assert_eq!(writer.unuploaded(), Vec::<String>::new());
    }

    // ファイルが変わるたびに、そのファイルの改訂の番号が進む。
    #[test]
    fn each_change_of_a_file_raises_its_revision() {
        let mut folder = written("P.md", "a");
        let first = folder.get("P.md").unwrap().revision;
        folder.write("P.md", "b".to_string());
        assert!(folder.get("P.md").unwrap().revision > first);
        assert_eq!(folder.unuploaded(), vec!["P.md".to_string()]);
        assert_eq!(folder.files().count(), 1);
    }

    // 競合コピーの名前は、パスの最後の部分の拡張子の前に番号を入れる。
    #[test]
    fn a_conflicted_copy_name_puts_the_number_before_the_extension() {
        assert_eq!(
            conflicted_copy_name(".peta/sync/P.json", 2),
            ".peta/sync/P (conflicted copy 2).json"
        );
        assert_eq!(
            conflicted_copy_name("a.b/P", 1),
            "a.b/P (conflicted copy 1)"
        );
        assert_eq!(
            conflicted_copy_name(".hidden", 1),
            ".hidden (conflicted copy 1)"
        );
        assert_eq!(
            conflicted_copy_name("dir/.hidden", 1),
            "dir/.hidden (conflicted copy 1)"
        );
    }
}
