//! `ProbeRoot`: the one place through which sync-probe reads, writes, deletes, renames, watches
//! and lists files (ADR 114, decision 3). It only touches `peta-sync-probe/` right under the
//! Dropbox folder, and only the folder of the current run inside it.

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

    // 先頭が.の名前は、隠れているとみなす。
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
