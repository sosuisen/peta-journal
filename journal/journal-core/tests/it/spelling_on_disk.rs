//! A file of a page renamed on disk to another spelling of the same name: another case, or
//! letters composed or apart (#1658). A file system that takes the two spellings for one name
//! finds the file under both: APFS on a Mac takes both, APFS on an iPhone the letters, NTFS
//! the case. ext4 tells both apart.
//!
//! The CI runs these tests on Linux only, where the old spelling is gone after the rename: the
//! branch for a file found under both spellings is checked on a Mac only. It is not tried on
//! Windows yet, where the spelling the disk holds comes from the final path of the handle.

use std::path::Path;

use journal_core::infrastructure::export::import_service::Outcome;

use crate::common::devices::Device;
use crate::common::pages::by_the_client;
use crate::common::WAIT;

/// Whether the file system of the folder takes the two names for one. A file of the first
/// name is made in a folder of its own, and looked for under the second.
fn takes_for_one_name(dir: &Path, first: &str, second: &str) -> bool {
    let names = dir.join("names");
    std::fs::create_dir_all(&names).unwrap();
    std::fs::write(names.join(first), "").unwrap();
    let one = names.join(second).exists();
    std::fs::remove_dir_all(&names).unwrap();
    one
}

/// The doc pages in the folder `d/`, but its index, as "id name"
fn pages_in_d(device: &Device) -> Vec<String> {
    let mut found: Vec<String> = device
        .core
        .pages
        .find_all()
        .unwrap()
        .into_iter()
        .filter(|p| p.page_type == "doc" && p.dir_path == "d/" && p.name != "index")
        .map(|p| format!("{} {}", p.id, p.name))
        .collect();
    found.sort();
    found
}

/// The scans of the folder, the second after the wait for the copies is over
fn scan_past_the_wait(device: &Device) {
    device.scan();
    device.clock.advance(WAIT.as_millis() as i64 + 1);
    device.scan();
}

// ファイルの名前の大文字と小文字だけが変わっても、待ちが過ぎたあとの走査で、ページは1つのままで、新しい名前になり、idは変わらない。区別しないファイルシステムでは、前の名前でも同じファイルが見えるので、写しと見て2つ目のページを作っていた（#1658）。
#[test]
fn a_file_renamed_only_in_case_stays_one_page_under_the_new_name() {
    let dir = tempfile::tempdir().unwrap();
    let device = Device::new(dir.path());
    let id = device.doc("notes");
    device.export();
    let one = takes_for_one_name(dir.path(), "notes.md", "Notes.md");

    std::fs::rename(
        device.root.join("docs/d/notes.md"),
        device.root.join("docs/d/Notes.md"),
    )
    .unwrap();
    // 区別しないファイルシステム（Mac、Windows）では、前の名前でも同じファイルが見える。直した枝に入るのは、このときである。区別するファイルシステム（ext4）では見えず、前からの「動いた」の枝を通る
    assert_eq!(device.root.join("docs/d/notes.md").exists(), one);
    scan_past_the_wait(&device);

    assert_eq!(pages_in_d(&device), vec![format!("{id} Notes")]);
    assert!(device.file("docs/d/Notes.md").contains(id.as_str()));
}

// ファイルの名前の大文字と小文字だけが変わると、1回の走査で動いたものとして取り込まれ、記録は新しい名前だけにあり、そのあとページを書き出しても、ファイルは新しい名前で残る。前の名前の記録が残ると、書き出しが、前の名前のファイルとして、区別しないファイルシステムでは同じファイルを消していた。
#[test]
fn a_page_whose_file_was_renamed_only_in_case_is_written_under_the_new_name_only() {
    let dir = tempfile::tempdir().unwrap();
    let device = Device::new(dir.path());
    let id = device.doc("notes");
    device.export();
    std::fs::rename(
        device.root.join("docs/d/notes.md"),
        device.root.join("docs/d/Notes.md"),
    )
    .unwrap();
    // The page is taken in as moved at once: no copy waits
    device.scan();
    let records = &device.core.file_sync_state;
    assert!(records.find_by_path("docs/d/notes.md").unwrap().is_none());
    assert!(records.find_by_path("docs/d/Notes.md").unwrap().is_some());

    device.edit(&id, "after the rename");

    assert!(device.file("docs/d/Notes.md").contains("after the rename"));
    assert!(device.missing().is_empty());
}

// ファイルの名前が合成の形（NFC）から分けた形（NFD）に変わっても、ページは1つのままで、名前もidも変わらない。コアは名前をNFCにそろえるためである。
#[test]
fn a_file_renamed_to_letters_apart_stays_the_same_page() {
    let composed = "\u{30d6}";
    let apart = "\u{30d5}\u{3099}";
    let dir = tempfile::tempdir().unwrap();
    let device = Device::new(dir.path());
    let id = device.doc(composed);
    device.export();
    let composed_file = device.root.join(format!("docs/d/{composed}.md"));
    let apart_file = device.root.join(format!("docs/d/{apart}.md"));
    if !takes_for_one_name(
        dir.path(),
        &format!("{composed}.md"),
        &format!("{apart}.md"),
    ) {
        // 合成の形を区別するファイルシステム（ext4、NTFS）では、コアは名前をNFCにそろえてから開くので、NFDの名前のファイルを読めない（この直しの前から）。この場合は、2つの名前を同じと見るファイルシステム（APFS）でだけ確かめられる。綴りの比べ方そのものは、path_mapperの単体テストが、どのファイルシステムでも確かめる
        return;
    }

    std::fs::rename(&composed_file, &apart_file).unwrap();
    scan_past_the_wait(&device);

    assert_eq!(pages_in_d(&device), vec![format!("{id} {composed}")]);
    assert_eq!(
        device.sync(&format!("docs/d/{composed}.md")),
        Outcome::Unchanged
    );
    assert!(device.missing().is_empty());
}

// ファイルの名前の大文字と小文字だけが変わり、新しい名前で取り込まれたあと、前の名前でも取り込みを頼まれても（watcherは変更の前と後の両方のパスを渡す）、写しの待ちが過ぎたあとでも、ページは新しい名前のまま1つで、記録も1つである。
#[test]
fn a_file_renamed_only_in_case_stays_under_the_new_name_when_the_old_name_is_synced_after_it() {
    let dir = tempfile::tempdir().unwrap();
    let device = Device::new(dir.path());
    let id = device.doc("notes");
    device.export();
    std::fs::rename(
        device.root.join("docs/d/notes.md"),
        device.root.join("docs/d/Notes.md"),
    )
    .unwrap();

    device.sync("docs/d/Notes.md");
    device.sync("docs/d/notes.md");
    // Again after the wait for the copies is over: the old path is no copy either
    device.clock.advance(WAIT.as_millis() as i64 + 1);
    device.sync("docs/d/notes.md");

    assert_eq!(pages_in_d(&device), vec![format!("{id} Notes")]);
    let records = device.core.file_sync_state.find_by_page_id(&id).unwrap();
    let paths: Vec<_> = records.into_iter().map(|r| r.rel_path).collect();
    assert_eq!(paths, ["docs/d/Notes.md"]);
}

// 競合コピーの名前の大文字と小文字だけが変わったあと、前の名前で取り込みを頼まれても、取り込まず、新しい名前の競合コピーは消えずに残る。区別しないファイルシステムでは、前の名前でも同じファイルが見えるので、取り込んで消していた。
#[test]
fn a_conflicted_copy_renamed_only_in_case_is_not_taken_in_under_the_old_name() {
    let dir = tempfile::tempdir().unwrap();
    let device = Device::new(dir.path());
    device.doc("notes");
    let old = "docs/d/notes (PC's conflicted copy 2026-12-11).md";
    let new = "docs/d/notes (pc's conflicted copy 2026-12-11).md";
    std::fs::write(device.root.join(old), device.file("docs/d/notes.md")).unwrap();
    std::fs::rename(device.root.join(old), device.root.join(new)).unwrap();

    assert_eq!(device.sync(old), Outcome::Ignored);
    assert!(device.root.join(new).is_file());
}

// アプリでページの名前の大文字と小文字だけを変えても、書き出し、走査、新しい名前と前の名前の取り込み（写しの待ちが過ぎたあとも）、もう一度の書き出しのどのあとも、ページは新しい名前のまま1つで、ファイルは1つ、中身は残り、消えたファイルの印は付かない。書き出しは前の名前のファイルを消してから書くので、watcherは前の名前も渡す。
#[test]
fn a_page_renamed_only_in_case_in_the_app_stays_one_page_with_one_file() {
    let dir = tempfile::tempdir().unwrap();
    let device = Device::new(dir.path());
    let id = device.doc("notes");
    device.edit(&id, "kept");
    device.export();

    device
        .core
        .journal
        .update_page(
            id.as_str(),
            Some("Notes"),
            Some("d/"),
            false,
            &by_the_client(),
        )
        .unwrap();
    device.export();
    device.scan();
    device.sync("docs/d/Notes.md");
    device.sync("docs/d/notes.md");
    device.clock.advance(WAIT.as_millis() as i64 + 1);
    device.sync("docs/d/notes.md");
    device.scan();
    device.export();

    assert_eq!(pages_in_d(&device), vec![format!("{id} Notes")]);
    let mut names: Vec<String> = std::fs::read_dir(device.root.join("docs/d"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, ["Notes.md", "index.md"]);
    assert!(device.on_disk("docs/d/Notes.md").contains("kept"));
    assert!(device
        .core
        .file_sync_state
        .find_missing()
        .unwrap()
        .is_empty());
}
