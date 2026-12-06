//! `ProbeRoot`: the one place through which sync-probe reads, writes, deletes, renames, watches
//! and lists files (ADR 114, decision 3). It only touches `peta-sync-probe/` right under the
//! Dropbox folder, and only the folder of the current run inside it.
//!
//! No other function of sync-probe touches a path of the file system: the agent only hands
//! relative paths of commands to it, and the watcher hands it what the OS reported.

use crate::framing::hash;
pub use crate::wire::{Entry, EntryKind, Mode};
use std::fmt;
use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The folder right under the Dropbox folder that the developer makes (decision 8).
pub const PROBE_FOLDER: &str = "peta-sync-probe";

#[derive(Debug)]
pub enum ProbeError {
    NoDropbox(String),
    NoProbeFolder(String),
    /// A link or a junction where a folder or a file was expected.
    Link(String),
    InsideDropbox(String),
    BadPath(String),
    /// A command that this agent does not take, such as `set_hidden` off Windows.
    Refused(String),
    Io(io::Error),
}

impl fmt::Display for ProbeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ProbeError::NoDropbox(p) => write!(f, "no Dropbox folder at {p}"),
            ProbeError::NoProbeFolder(p) => {
                write!(
                    f,
                    "no folder {PROBE_FOLDER} right under {p}: make it by hand"
                )
            }
            ProbeError::Link(p) => write!(f, "a link or a junction: {p}"),
            ProbeError::InsideDropbox(p) => write!(f, "inside the Dropbox folder: {p}"),
            ProbeError::BadPath(p) => write!(f, "not a path of the current run: {p}"),
            ProbeError::Refused(why) => write!(f, "refused: {why}"),
            ProbeError::Io(e) => write!(f, "{}", describe(e)),
        }
    }
}

impl From<io::Error> for ProbeError {
    fn from(e: io::Error) -> Self {
        ProbeError::Io(e)
    }
}

/// The kind of an error of the file system, without a path, for the records: a path of the
/// records must not tell where the Dropbox folder is (decision 7).
pub fn describe(e: &io::Error) -> String {
    // ERROR_SHARING_VIOLATION and ERROR_LOCK_VIOLATION of Windows
    if cfg!(windows) && matches!(e.raw_os_error(), Some(32) | Some(33)) {
        return "sharing_violation".to_string();
    }
    match e.kind() {
        io::ErrorKind::NotFound => "not_found".to_string(),
        kind => format!("{kind:?}"),
    }
}

/// The id of a run: `run-` and letters, digits or hyphens. Its folder is `peta-sync-probe/<id>`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RunId(String);

impl RunId {
    pub fn parse(text: &str) -> Result<RunId, ProbeError> {
        let rest = text.strip_prefix("run-").unwrap_or("");
        if rest.is_empty() || !rest.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
            return Err(ProbeError::BadPath(text.to_string()));
        }
        Ok(RunId(text.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The checked `peta-sync-probe/` folder of one device.
#[derive(Debug, Clone)]
pub struct ProbeRoot {
    /// `peta-sync-probe/`, with the links resolved
    root: PathBuf,
    /// The Dropbox folder, with the links resolved
    dropbox: PathBuf,
}

impl ProbeRoot {
    /// Checks the folders before the agent starts (decision 3): the Dropbox folder exists,
    /// `peta-sync-probe/` is a folder right under it, and is neither a link nor a junction.
    /// It never makes `peta-sync-probe/`, so that a wrong `--dropbox` writes nowhere.
    pub fn open(dropbox: &Path) -> Result<ProbeRoot, ProbeError> {
        let shown = dropbox.display().to_string();
        let dropbox = fs::canonicalize(dropbox)
            .ok()
            .filter(|p| p.is_dir())
            .ok_or_else(|| ProbeError::NoDropbox(shown.clone()))?;
        let probe = dropbox.join(PROBE_FOLDER);
        let meta =
            fs::symlink_metadata(&probe).map_err(|_| ProbeError::NoProbeFolder(shown.clone()))?;
        if is_link(&meta) {
            return Err(ProbeError::Link(probe.display().to_string()));
        }
        if !meta.is_dir() {
            return Err(ProbeError::NoProbeFolder(shown));
        }
        let root = fs::canonicalize(&probe)?;
        if root.parent() != Some(dropbox.as_path()) {
            return Err(ProbeError::Link(probe.display().to_string()));
        }
        Ok(ProbeRoot { root, dropbox })
    }

    /// Refuses a folder for the records inside the Dropbox folder, before anything makes it.
    pub fn ensure_outside(&self, path: &Path) -> Result<(), ProbeError> {
        let full = resolved_as_far_as_it_exists(path)?;
        if full.starts_with(&self.dropbox) {
            return Err(ProbeError::InsideDropbox(path.display().to_string()));
        }
        Ok(())
    }

    /// The folder that the watcher watches.
    pub fn watched(&self) -> &Path {
        &self.root
    }

    /// The run and the path inside its folder of a path that the OS reported, or `None` when
    /// it is not in the folder of a run.
    pub fn locate(&self, path: &Path) -> Option<(String, String)> {
        let rest = path.strip_prefix(&self.root).ok()?;
        let mut parts = Vec::new();
        for c in rest.components() {
            match c {
                Component::Normal(name) => parts.push(name.to_string_lossy().into_owned()),
                _ => return None,
            }
        }
        let run = RunId::parse(parts.first()?).ok()?;
        if parts.len() < 2 {
            return None;
        }
        Some((run.0, parts[1..].join("/")))
    }

    /// The path in the file system of a path of a command (decision 3): relative, of plain names
    /// only, and starting with the folder of the current run.
    pub fn resolve(&self, run: &RunId, path: &str) -> Result<PathBuf, ProbeError> {
        let bad = || ProbeError::BadPath(path.to_string());
        let parts: Vec<&str> = path.split('/').collect();
        if parts.len() < 2 || parts[0] != run.as_str() {
            return Err(bad());
        }
        if !parts.iter().all(|part| is_plain_name(part)) {
            return Err(bad());
        }
        Ok(parts.iter().fold(self.root.clone(), |p, part| p.join(part)))
    }

    pub fn write(
        &self,
        run: &RunId,
        path: &str,
        bytes: &[u8],
        mode: Mode,
        mtime: Option<i64>,
    ) -> Result<(), ProbeError> {
        let target = self.resolve(run, path)?;
        self.make_folders(&target)?;
        match mode {
            Mode::Direct => write_file(&target, bytes, mtime),
            Mode::Atomic => {
                let name = target
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let temporary = target.with_file_name(format!(".{name}.tmp"));
                write_file(&temporary, bytes, mtime)?;
                // A rename keeps the mtime, so the content and the mtime arrive in one change
                fs::rename(&temporary, &target)?;
                Ok(())
            }
        }
    }

    pub fn read(&self, run: &RunId, path: &str) -> Result<Vec<u8>, ProbeError> {
        let target = self.resolve(run, path)?;
        self.check_folders(&target)?;
        read_file(&target)
    }

    /// Reads one file of the run as the snapshot does, with its content: the content of a
    /// folder or a link is `None`, and a link is not followed.
    pub fn look(&self, run: &RunId, path: &str) -> Result<(Option<Vec<u8>>, Entry), ProbeError> {
        let target = self.resolve(run, path)?;
        self.check_folders(&target)?;
        let shown = path
            .split_once('/')
            .map_or(path, |(_, rest)| rest)
            .to_string();
        let name = target
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let meta = fs::symlink_metadata(&target)?;
        let hidden = is_hidden(&name, &meta);
        if is_link(&meta) {
            return Ok((None, entry(shown, EntryKind::Link, hidden)));
        }
        if meta.is_dir() {
            return Ok((None, entry(shown, EntryKind::Dir, hidden)));
        }
        let (bytes, meta) = read_with_metadata(&target)?;
        let mut e = entry(shown, EntryKind::File, hidden);
        e.size = Some(bytes.len() as u64);
        e.hash = Some(hash(&bytes));
        e.mtime = mtime_of(&meta);
        Ok((Some(bytes), e))
    }

    /// The hash of the file now, or `None` when there is none.
    pub fn hash_of(&self, run: &RunId, path: &str) -> Result<Option<String>, ProbeError> {
        match self.read(run, path) {
            Ok(bytes) => Ok(Some(hash(&bytes))),
            Err(ProbeError::Io(e)) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    pub fn delete(&self, run: &RunId, path: &str) -> Result<(), ProbeError> {
        let target = self.resolve(run, path)?;
        self.check_folders(&target)?;
        // remove_file removes a link itself, never what it points to
        fs::remove_file(&target)?;
        Ok(())
    }

    pub fn rename(&self, run: &RunId, from: &str, to: &str) -> Result<(), ProbeError> {
        let from = self.resolve(run, from)?;
        let to = self.resolve(run, to)?;
        self.check_folders(&from)?;
        self.make_folders(&to)?;
        fs::rename(&from, &to)?;
        Ok(())
    }

    pub fn set_mtime(&self, run: &RunId, path: &str, mtime: i64) -> Result<(), ProbeError> {
        let target = self.resolve(run, path)?;
        self.check_folders(&target)?;
        let file = open_no_follow(&target, OpenOptions::new().write(true))?;
        file.set_modified(from_ns(mtime))?;
        Ok(())
    }

    /// Gives a folder or a file the hidden attribute of Windows. Only an agent on Windows takes it.
    pub fn set_hidden(&self, run: &RunId, path: &str) -> Result<(), ProbeError> {
        let target = self.resolve(run, path)?;
        self.check_folders(&target)?;
        if is_link(&fs::symlink_metadata(&target)?) {
            return Err(ProbeError::Link(path.to_string()));
        }
        set_hidden_attribute(&target)
    }

    /// The entries of the folder of the run, in the order of their paths. A link is listed as a
    /// link and never followed; no content is kept, only the size and the hash.
    pub fn snapshot(&self, run: &RunId) -> Vec<Entry> {
        let mut entries = Vec::new();
        list(&self.root.join(run.as_str()), "", &mut entries);
        entries
    }

    /// The names of the run folders in `peta-sync-probe/`.
    pub fn runs(&self) -> Vec<String> {
        let mut runs: Vec<String> = fs::read_dir(&self.root)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir() && !t.is_symlink()))
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|name| RunId::parse(name).is_ok())
            .collect();
        runs.sort();
        runs
    }

    /// Removes the folder of a run. A link inside is removed itself, never followed.
    pub fn remove_run(&self, run: &RunId) -> Result<(), ProbeError> {
        let folder = self.root.join(run.as_str());
        if is_link(&fs::symlink_metadata(&folder)?) {
            return Err(ProbeError::Link(run.as_str().to_string()));
        }
        fs::remove_dir_all(&folder)?;
        Ok(())
    }

    /// Refuses when a folder between `peta-sync-probe/` and `target` is a link or a junction.
    fn check_folders(&self, target: &Path) -> Result<(), ProbeError> {
        for folder in self.folders_to(target) {
            match fs::symlink_metadata(&folder) {
                Ok(meta) if is_link(&meta) => return Err(ProbeError::Link(self.shown(&folder))),
                Ok(_) => {}
                Err(_) => break,
            }
        }
        Ok(())
    }

    /// Makes the missing folders between `peta-sync-probe/` and `target`, refusing a link.
    fn make_folders(&self, target: &Path) -> Result<(), ProbeError> {
        for folder in self.folders_to(target) {
            if let Err(e) = fs::create_dir(&folder)
                && e.kind() != io::ErrorKind::AlreadyExists
            {
                return Err(e.into());
            }
            if is_link(&fs::symlink_metadata(&folder)?) {
                return Err(ProbeError::Link(self.shown(&folder)));
            }
        }
        Ok(())
    }

    /// The folders from the folder of the run down to the parent of `target`.
    fn folders_to(&self, target: &Path) -> Vec<PathBuf> {
        let mut folders: Vec<PathBuf> = target
            .ancestors()
            .skip(1)
            .take_while(|p| p.starts_with(&self.root) && *p != self.root)
            .map(Path::to_path_buf)
            .collect();
        folders.reverse();
        folders
    }

    fn shown(&self, path: &Path) -> String {
        path.strip_prefix(&self.root)
            .unwrap_or(path)
            .display()
            .to_string()
    }
}

/// A name of a path of a command: not empty, not `.` or `..`, no separator, and a `:` only on
/// Linux, where the scene of premise 9 makes a name that Windows cannot use. Elsewhere `:` names
/// an alternate data stream or a drive.
fn is_plain_name(part: &str) -> bool {
    let mut components = Path::new(part).components();
    !part.is_empty()
        && !part.contains(['\\', '\0'])
        && (cfg!(target_os = "linux") || !part.contains(':'))
        && matches!(components.next(), Some(Component::Normal(_)))
        && components.next().is_none()
        && part != "."
        && part != ".."
}

/// `path` with its longest existing ancestor resolved; the rest must be plain names.
fn resolved_as_far_as_it_exists(path: &Path) -> Result<PathBuf, ProbeError> {
    let path = std::path::absolute(path)?;
    let mut rest = Vec::new();
    for ancestor in path.ancestors() {
        if let Ok(existing) = fs::canonicalize(ancestor) {
            return Ok(rest
                .iter()
                .rev()
                .fold(existing, |p: PathBuf, name| p.join(name)));
        }
        match ancestor.file_name() {
            Some(name) => rest.push(name.to_os_string()),
            None => break,
        }
    }
    Err(ProbeError::BadPath(path.display().to_string()))
}

/// Whether the entry is a symbolic link or a junction. On Windows, `is_symlink` is true for
/// every reparse point that names another path, junctions with them. The reparse points of the
/// files of the cloud do not name a path, and stay ordinary files and folders.
fn is_link(meta: &Metadata) -> bool {
    meta.file_type().is_symlink()
}

/// Opens the last part of the path without following a link (decision 3), so that nothing can
/// put a link there between the check and the open.
fn open_no_follow(path: &Path, options: &mut OpenOptions) -> Result<File, ProbeError> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_FLAG_OPEN_REPARSE_POINT: opens a link itself, which the check below refuses
        options.custom_flags(0x0020_0000);
    }
    let file = options.open(path).map_err(|e| {
        if cfg!(unix) && e.raw_os_error() == Some(libc_eloop()) {
            ProbeError::Link(
                path.file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
            )
        } else {
            ProbeError::Io(e)
        }
    })?;
    if is_link(&file.metadata()?) {
        return Err(ProbeError::Link(
            path.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
        ));
    }
    Ok(file)
}

#[cfg(unix)]
fn libc_eloop() -> i32 {
    libc::ELOOP
}

#[cfg(not(unix))]
fn libc_eloop() -> i32 {
    -1
}

fn write_file(path: &Path, bytes: &[u8], mtime: Option<i64>) -> Result<(), ProbeError> {
    let mut file = open_no_follow(
        path,
        OpenOptions::new().write(true).create(true).truncate(true),
    )?;
    file.write_all(bytes)?;
    if let Some(mtime) = mtime {
        file.set_modified(from_ns(mtime))?;
    }
    Ok(())
}

fn read_file(path: &Path) -> Result<Vec<u8>, ProbeError> {
    read_with_metadata(path).map(|(bytes, _)| bytes)
}

/// The content of a file and the metadata of the same open handle.
fn read_with_metadata(path: &Path) -> Result<(Vec<u8>, Metadata), ProbeError> {
    let mut file = open_no_follow(path, OpenOptions::new().read(true))?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    Ok((bytes, file.metadata()?))
}

#[cfg(windows)]
fn set_hidden_attribute(target: &Path) -> Result<(), ProbeError> {
    let status = std::process::Command::new("attrib")
        .arg("+h")
        .arg(target)
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(ProbeError::Refused(format!("attrib failed: {status}")))
    }
}

#[cfg(not(windows))]
fn set_hidden_attribute(_target: &Path) -> Result<(), ProbeError> {
    Err(ProbeError::Refused(
        "set_hidden is for Windows only".to_string(),
    ))
}

fn list(folder: &Path, prefix: &str, entries: &mut Vec<Entry>) {
    let mut children: Vec<_> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .collect();
    children.sort_by_key(|c| c.file_name());
    for child in children {
        let name = child.file_name().to_string_lossy().into_owned();
        let path = format!("{prefix}{name}");
        let Ok(meta) = fs::symlink_metadata(child.path()) else {
            continue;
        };
        let hidden = is_hidden(&name, &meta);
        if is_link(&meta) {
            entries.push(entry(path, EntryKind::Link, hidden));
        } else if meta.is_dir() {
            entries.push(entry(path.clone(), EntryKind::Dir, hidden));
            list(&child.path(), &format!("{path}/"), entries);
        } else {
            entries.push(file_entry(&child.path(), path, hidden));
        }
    }
}

fn entry(path: String, kind: EntryKind, hidden: bool) -> Entry {
    Entry {
        path,
        kind,
        size: None,
        hash: None,
        mtime: None,
        hidden,
        error: None,
    }
}

fn file_entry(full: &Path, path: String, hidden: bool) -> Entry {
    let mut e = entry(path, EntryKind::File, hidden);
    match read_with_metadata(full) {
        Ok((bytes, meta)) => {
            e.size = Some(bytes.len() as u64);
            e.hash = Some(hash(&bytes));
            e.mtime = mtime_of(&meta);
        }
        Err(ProbeError::Io(err)) => e.error = Some(describe(&err)),
        Err(err) => e.error = Some(err.to_string()),
    }
    e
}

/// The mtime of an entry, in nanoseconds since the Unix epoch.
pub fn mtime_of(meta: &Metadata) -> Option<i64> {
    meta.modified().ok().map(to_ns)
}

pub fn to_ns(time: SystemTime) -> i64 {
    match time.duration_since(UNIX_EPOCH) {
        Ok(d) => d.as_nanos() as i64,
        Err(e) => -(e.duration().as_nanos() as i64),
    }
}

pub fn from_ns(ns: i64) -> SystemTime {
    if ns >= 0 {
        UNIX_EPOCH + Duration::from_nanos(ns as u64)
    } else {
        UNIX_EPOCH - Duration::from_nanos(ns.unsigned_abs())
    }
}

/// Whether the entry is hidden on this device: on Windows by the hidden attribute only, as
/// Windows does not hide a name for its leading dot; elsewhere by the leading dot, or on macOS
/// by the hidden flag too.
fn is_hidden(name: &str, meta: &Metadata) -> bool {
    (!cfg!(windows) && name.starts_with('.')) || hidden_by_the_os(meta)
}

#[cfg(windows)]
fn hidden_by_the_os(meta: &Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    meta.file_attributes() & 0x2 != 0
}

#[cfg(target_os = "macos")]
fn hidden_by_the_os(meta: &Metadata) -> bool {
    use std::os::macos::fs::MetadataExt;
    meta.st_flags() & 0x8000 != 0
}

#[cfg(not(any(windows, target_os = "macos")))]
fn hidden_by_the_os(_meta: &Metadata) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    // A Dropbox folder of a test: a temp folder with `peta-sync-probe/` in it
    fn dropbox() -> TempDir {
        let dir = TempDir::new().unwrap();
        fs::create_dir(dir.path().join(PROBE_FOLDER)).unwrap();
        dir
    }

    fn run() -> RunId {
        RunId::parse("run-20261207-abc").unwrap()
    }

    fn opened(dir: &TempDir) -> ProbeRoot {
        let root = ProbeRoot::open(dir.path()).unwrap();
        fs::create_dir(dir.path().join(PROBE_FOLDER).join(run().as_str())).unwrap();
        root
    }

    // 渡したDropboxのフォルダーが無ければ、起動しない。
    #[test]
    fn refuses_a_missing_dropbox_folder() {
        let dir = TempDir::new().unwrap();
        assert!(matches!(
            ProbeRoot::open(&dir.path().join("nowhere")),
            Err(ProbeError::NoDropbox(_))
        ));
    }

    // peta-sync-probeのフォルダーが無ければ起動せず、自分では作らない。
    #[test]
    fn refuses_a_dropbox_folder_without_the_probe_folder_and_does_not_make_it() {
        let dir = TempDir::new().unwrap();
        assert!(matches!(
            ProbeRoot::open(dir.path()),
            Err(ProbeError::NoProbeFolder(_))
        ));
        assert!(!dir.path().join(PROBE_FOLDER).exists());
    }

    // peta-sync-probeがシンボリックリンクなら、起動しない。
    #[cfg(unix)]
    #[test]
    fn refuses_a_probe_folder_that_is_a_link() {
        let dir = TempDir::new().unwrap();
        let elsewhere = TempDir::new().unwrap();
        std::os::unix::fs::symlink(elsewhere.path(), dir.path().join(PROBE_FOLDER)).unwrap();
        assert!(matches!(
            ProbeRoot::open(dir.path()),
            Err(ProbeError::Link(_))
        ));
    }

    // 記録のフォルダーがDropboxのフォルダーの中なら断り、外なら受ける。まだ無いフォルダーでも同じである。
    #[test]
    fn refuses_a_log_folder_inside_the_dropbox_folder() {
        let dir = dropbox();
        let root = ProbeRoot::open(dir.path()).unwrap();
        assert!(matches!(
            root.ensure_outside(&dir.path().join("logs")),
            Err(ProbeError::InsideDropbox(_))
        ));
        assert!(matches!(
            root.ensure_outside(dir.path()),
            Err(ProbeError::InsideDropbox(_))
        ));
        assert!(!dir.path().join("logs").exists());
        let outside = TempDir::new().unwrap();
        root.ensure_outside(&outside.path().join("new").join("logs"))
            .unwrap();
    }

    // 回のidは、run-のあとに英数字とハイフンだけを持つ。
    #[test]
    fn a_run_id_is_run_and_letters_digits_or_hyphens() {
        assert!(RunId::parse("run-20261207-0a1b").is_ok());
        for bad in [
            "run-", "run-a/b", "run-..", "Run-1", "x-1", "run-a b", "run-a.b",
        ] {
            assert!(RunId::parse(bad).is_err(), "{bad}");
        }
    }

    // 命令のパスは、今の回のフォルダーの下のふつうの名前だけを受け、絶対パス、..、ほかの回、バックスラッシュを断る。
    #[test]
    fn a_command_path_is_a_plain_relative_path_under_the_current_run() {
        let dir = dropbox();
        let root = opened(&dir);
        let current = run();
        assert!(root.resolve(&current, "run-20261207-abc/a.txt").is_ok());
        assert!(
            root.resolve(&current, "run-20261207-abc/.peta/sync/p.json")
                .is_ok()
        );
        for bad in [
            "/etc/passwd",
            "run-20261207-abc/../x",
            "run-20261207-abc/./a.txt",
            "run-other/a.txt",
            "a.txt",
            "run-20261207-abc",
            "run-20261207-abc/",
            "",
            "run-20261207-abc/a\\b",
            "run-20261207-abc//a",
        ] {
            assert!(
                matches!(root.resolve(&current, bad), Err(ProbeError::BadPath(_))),
                "{bad}"
            );
        }
    }

    // :を含む名前は、Linuxでだけ受ける（前提9の場面）。ほかのOSでは、代替データストリームになるので断る。
    #[test]
    fn a_colon_is_taken_only_on_linux() {
        let dir = dropbox();
        let root = opened(&dir);
        let result = root.resolve(&run(), "run-20261207-abc/a:b.txt");
        assert_eq!(result.is_ok(), cfg!(target_os = "linux"));
    }

    // directで書くと、ファイルがその中身になる。
    #[test]
    fn writes_directly() {
        let dir = dropbox();
        let root = opened(&dir);
        root.write(&run(), "run-20261207-abc/a.txt", b"one", Mode::Direct, None)
            .unwrap();
        assert_eq!(root.read(&run(), "run-20261207-abc/a.txt").unwrap(), b"one");
    }

    // atomicで書くと、一時ファイルを残さず、渡したmtimeが付き、足りないフォルダーを作る。
    #[test]
    fn writes_atomically_with_the_given_mtime_and_leaves_no_temporary_file() {
        let dir = dropbox();
        let root = opened(&dir);
        let mtime = 978_307_200_123_456_789;
        root.write(
            &run(),
            "run-20261207-abc/.peta/sync/p.json",
            b"two",
            Mode::Atomic,
            Some(mtime),
        )
        .unwrap();
        let entries = root.snapshot(&run());
        let file = entries
            .iter()
            .find(|e| e.path == ".peta/sync/p.json")
            .unwrap();
        assert_eq!(
            file.hash.as_deref(),
            Some(crate::framing::hash(b"two").as_str())
        );
        assert_eq!(file.mtime, Some(mtime));
        assert!(!entries.iter().any(|e| e.path.ends_with(".tmp")));
    }

    // 消す、改名する、mtimeを付け直すことができ、今のハッシュを返す。
    #[test]
    fn deletes_renames_sets_mtime_and_tells_the_current_hash() {
        let dir = dropbox();
        let root = opened(&dir);
        let r = run();
        root.write(&r, "run-20261207-abc/a.txt", b"one", Mode::Direct, None)
            .unwrap();
        assert_eq!(
            root.hash_of(&r, "run-20261207-abc/a.txt").unwrap(),
            Some(crate::framing::hash(b"one"))
        );
        root.set_mtime(&r, "run-20261207-abc/a.txt", 1_000_000_000_000_000_000)
            .unwrap();
        root.rename(&r, "run-20261207-abc/a.txt", "run-20261207-abc/b.txt")
            .unwrap();
        assert_eq!(root.hash_of(&r, "run-20261207-abc/a.txt").unwrap(), None);
        let entries = root.snapshot(&r);
        assert_eq!(
            entries.iter().find(|e| e.path == "b.txt").unwrap().mtime,
            Some(1_000_000_000_000_000_000)
        );
        root.delete(&r, "run-20261207-abc/b.txt").unwrap();
        assert!(root.snapshot(&r).is_empty());
    }

    // 途中のフォルダーがリンクなら、書かず、リンクの先も変えない。
    #[cfg(unix)]
    #[test]
    fn refuses_to_write_through_a_linked_folder() {
        let dir = dropbox();
        let root = opened(&dir);
        let elsewhere = TempDir::new().unwrap();
        let run_dir = dir.path().join(PROBE_FOLDER).join(run().as_str());
        std::os::unix::fs::symlink(elsewhere.path(), run_dir.join("sub")).unwrap();
        let result = root.write(
            &run(),
            "run-20261207-abc/sub/a.txt",
            b"x",
            Mode::Direct,
            None,
        );
        assert!(matches!(result, Err(ProbeError::Link(_))));
        assert!(!elsewhere.path().join("a.txt").exists());
    }

    // 最後の部分がリンクなら、たどらずに断り、リンクの先を書き換えない。
    #[cfg(unix)]
    #[test]
    fn refuses_to_write_or_read_through_a_linked_file() {
        let dir = dropbox();
        let root = opened(&dir);
        let elsewhere = TempDir::new().unwrap();
        let target = elsewhere.path().join("target.txt");
        fs::write(&target, "keep").unwrap();
        let run_dir = dir.path().join(PROBE_FOLDER).join(run().as_str());
        std::os::unix::fs::symlink(&target, run_dir.join("a.txt")).unwrap();
        assert!(
            root.write(&run(), "run-20261207-abc/a.txt", b"x", Mode::Direct, None)
                .is_err()
        );
        assert!(root.read(&run(), "run-20261207-abc/a.txt").is_err());
        assert_eq!(fs::read_to_string(&target).unwrap(), "keep");
    }

    // snapshotは、ファイルとフォルダーを並べ、リンクは名前と「リンク」だけを記録して、先を読まない。
    #[cfg(unix)]
    #[test]
    fn a_snapshot_lists_files_and_folders_and_does_not_follow_links() {
        let dir = dropbox();
        let root = opened(&dir);
        let elsewhere = TempDir::new().unwrap();
        fs::write(elsewhere.path().join("secret.txt"), "x").unwrap();
        root.write(
            &run(),
            "run-20261207-abc/d/a.txt",
            b"abc",
            Mode::Direct,
            None,
        )
        .unwrap();
        let run_dir = dir.path().join(PROBE_FOLDER).join(run().as_str());
        std::os::unix::fs::symlink(elsewhere.path(), run_dir.join("link")).unwrap();
        let entries = root.snapshot(&run());
        let kinds: Vec<(&str, EntryKind)> =
            entries.iter().map(|e| (e.path.as_str(), e.kind)).collect();
        assert_eq!(
            kinds,
            vec![
                ("d", EntryKind::Dir),
                ("d/a.txt", EntryKind::File),
                ("link", EntryKind::Link)
            ]
        );
        let file = &entries[1];
        assert_eq!(file.size, Some(3));
        assert!(entries[2].hash.is_none());
    }

    // WindowsのほかのOSでは、先頭が.の名前は、隠れているとみなす。
    #[cfg(not(windows))]
    #[test]
    fn a_name_that_starts_with_a_dot_is_hidden() {
        let dir = dropbox();
        let root = opened(&dir);
        root.write(
            &run(),
            "run-20261207-abc/.peta/sync/p.json",
            b"x",
            Mode::Direct,
            None,
        )
        .unwrap();
        let entries = root.snapshot(&run());
        assert!(entries.iter().find(|e| e.path == ".peta").unwrap().hidden);
    }

    // 残っている回のフォルダーを並べ、回のフォルダーだけを、中のリンクの先をたどらずに消す。
    #[cfg(unix)]
    #[test]
    fn lists_and_removes_run_folders_without_following_links() {
        let dir = dropbox();
        let root = opened(&dir);
        let elsewhere = TempDir::new().unwrap();
        fs::write(elsewhere.path().join("keep.txt"), "x").unwrap();
        let probe = dir.path().join(PROBE_FOLDER);
        fs::create_dir(probe.join("notes")).unwrap();
        std::os::unix::fs::symlink(elsewhere.path(), probe.join(run().as_str()).join("link"))
            .unwrap();
        assert_eq!(root.runs(), vec![run().as_str().to_string()]);
        root.remove_run(&run()).unwrap();
        assert!(root.runs().is_empty());
        assert!(probe.join("notes").exists());
        assert!(elsewhere.path().join("keep.txt").exists());
    }

    // 絶対パスを、回のidと、回のフォルダーからの相対パスに直す。peta-sync-probeの外のパスは直さない。
    #[test]
    fn locates_an_absolute_path_inside_a_run() {
        let dir = dropbox();
        let root = opened(&dir);
        let inside = dir
            .path()
            .join(PROBE_FOLDER)
            .join(run().as_str())
            .join("d")
            .join("a.txt");
        let located = root.locate(&root.watched().join(run().as_str()).join("d").join("a.txt"));
        assert_eq!(
            located,
            Some((run().as_str().to_string(), "d/a.txt".to_string()))
        );
        assert_eq!(root.locate(&inside.with_file_name("..").join("..")), None);
        assert_eq!(root.locate(dir.path()), None);
    }
}
