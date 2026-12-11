//! What the download does with the files that the cloud lost. A file that changed in the app
//! and is not uploaded yet stays. An app without a record has no such file.

use std::fs;

use crate::fake::{strings, texts, Fixture};

// クラウドで消えたファイルでも、アプリで変えてまだ上げていないものは消えない。新しいファイルとして上がる。
#[test]
fn a_file_that_changed_here_stays_when_the_cloud_lost_it_and_is_uploaded_as_a_new_file() {
    let sync = Fixture::new();
    sync.download_first(&[("docs/notes.md", "- a"), ("docs/other.md", "- b")]);
    sync.write("docs/notes.md", "- from the phone");
    sync.download_since(
        "c1",
        "c2",
        false,
        vec![
            sync.cloud.gone("docs/Notes.md"),
            sync.cloud.gone("docs/other.md"),
        ],
    );
    sync.upload().unwrap();
    assert_eq!(sync.here(), strings(&["docs/notes.md"]));
    assert_eq!(
        sync.cloud.text("docs/notes.md").as_deref(),
        Some("- from the phone")
    );
}

// クラウドでフォルダーごと消えたときも、その中の、アプリで変えたファイルと作ったファイルは残る。
#[test]
fn the_files_that_changed_here_stay_when_the_cloud_lost_their_folder() {
    let sync = Fixture::new();
    sync.download_first(&[
        ("docs/work/plan.md", "- a"),
        ("docs/work/old.md", "- b"),
        ("docs/work/deep/old.md", "- c"),
    ]);
    sync.write("docs/work/plan.md", "- from the phone");
    sync.write("docs/work/new.md", "- made on the phone");
    sync.download_since("c1", "c2", false, vec![sync.cloud.gone("docs/work")]);
    assert_eq!(
        sync.here(),
        strings(&["docs/work/new.md", "docs/work/plan.md"])
    );
    assert!(!sync.root.join("docs/work/deep").exists());
}

// クラウドが全部を答えたときも、そこにないファイルのうち、アプリで変えたものと作ったものは残る。
#[test]
fn the_files_that_changed_here_stay_when_a_whole_list_lacks_them() {
    let sync = Fixture::new();
    sync.download_first(&[
        ("docs/notes.md", "- a"),
        ("docs/old.md", "- b"),
        ("docs/other.md", "- c"),
    ]);
    sync.write("docs/notes.md", "- from the phone");
    sync.write("docs/new.md", "- made on the phone");
    sync.cloud.gone("docs/notes.md");
    sync.cloud.gone("docs/old.md");
    sync.download_since(
        "c1",
        "c2",
        true,
        vec![sync.cloud.file("docs/other.md", "- c")],
    );
    sync.upload().unwrap();
    assert_eq!(
        sync.here(),
        strings(&["docs/new.md", "docs/notes.md", "docs/other.md"])
    );
    assert_eq!(
        sync.cloud.uploaded(),
        strings(&["docs/new.md", "docs/notes.md"])
    );
}

// 記録のないアプリは、カーソルがあっても、クラウドの全部を尋ねる。
#[test]
fn an_app_without_a_record_asks_for_everything_though_it_has_a_cursor() {
    let mut sync = Fixture::new();
    sync.download_first(&[("docs/notes.md", "- a")]);
    fs::remove_file(sync.record_file()).unwrap();
    sync.open();
    sync.cloud.forget_downloads();
    sync.download().unwrap();
    sync.upload().unwrap();
    assert_eq!(sync.cloud.asked_with(), vec![None, None]);
    assert_eq!(sync.cloud.downloaded(), strings(&[]));
    assert_eq!(sync.cloud.uploaded(), strings(&[]));
}

// 記録のないアプリのファイルは、すべてクラウドの写しである。クラウドにないものは消える。
#[test]
fn an_app_without_a_record_deletes_every_file_that_the_cloud_lacks() {
    let mut sync = Fixture::new();
    sync.download_first(&[("docs/notes.md", "- a"), ("docs/other.md", "- b")]);
    fs::remove_file(sync.record_file()).unwrap();
    sync.open();
    sync.cloud.gone("docs/notes.md");
    let entries = vec![sync.cloud.file("docs/other.md", "- b")];
    sync.cloud.answer(None, entries, "c2", true);
    sync.download().unwrap();
    sync.upload().unwrap();
    assert_eq!(sync.here(), strings(&["docs/other.md"]));
    assert_eq!(sync.cloud.uploaded(), strings(&[]));
}

// 読めない記録（ADR 054より前のAndroidのPropertiesの形式）は、記録がないものとして扱う。アプリで変えたファイルも、クラウドの版で上書きされる。
#[test]
fn a_record_that_cannot_be_read_counts_as_no_record() {
    let mut sync = Fixture::new();
    sync.download_first(&[("docs/notes.md", "- a")]);
    fs::write(
        sync.record_file(),
        "docs/notes.md=rev\\:1|hash|docs/notes.md\n",
    )
    .unwrap();
    sync.open();
    sync.write("docs/notes.md", "- from the phone");
    sync.download().unwrap();
    sync.upload().unwrap();
    assert_eq!(sync.cloud.asked_with(), vec![None, None]);
    assert_eq!(
        fs::read_to_string(sync.root.join("docs/notes.md")).unwrap(),
        "- a"
    );
    assert_eq!(sync.cloud.uploaded(), strings(&[]));
}

// アプリで変えてまだ上げていないページに、クラウドの別の版が届くと、アプリの版は上書きされず、競合コピーの名前で残る。コアがそれを、ページのもう1つの版として取り込む（#1740）。
#[test]
fn a_page_that_changed_here_stays_as_a_conflicted_copy_when_the_cloud_has_another_version() {
    let sync = Fixture::new();
    sync.download_first(&[("docs/notes.md", "- a")]);
    sync.write("docs/notes.md", "- from the phone");
    let theirs = sync.cloud.file("docs/notes.md", "- from the other device");
    sync.download_since("c1", "c2", false, vec![theirs]);
    assert_eq!(
        sync.here(),
        strings(&["docs/notes (phone's conflicted copy).md", "docs/notes.md"])
    );
    let text = |name: &str| fs::read_to_string(sync.root.join("docs").join(name)).unwrap();
    assert_eq!(text("notes.md"), "- from the other device");
    assert_eq!(
        text("notes (phone's conflicted copy).md"),
        "- from the phone"
    );
}

// その名前のコピーがまだ残っているときは、番号の付いた名前で残る。前のコピーは上書きされない。
#[test]
fn a_second_copy_of_a_page_gets_a_number_and_the_first_stays() {
    let sync = Fixture::new();
    sync.download_first(&[("docs/notes.md", "- a")]);
    sync.write("docs/notes.md", "- first from the phone");
    let theirs = sync.cloud.file("docs/notes.md", "- b");
    sync.download_since("c1", "c2", false, vec![theirs]);
    sync.write("docs/notes.md", "- second from the phone");
    let theirs = sync.cloud.file("docs/notes.md", "- c");
    sync.download_since("c2", "c3", false, vec![theirs]);
    let text = |name: &str| fs::read_to_string(sync.root.join("docs").join(name)).unwrap();
    assert_eq!(
        text("notes (phone's conflicted copy).md"),
        "- first from the phone"
    );
    assert_eq!(
        text("notes (phone's conflicted copy 2).md"),
        "- second from the phone"
    );
    assert_eq!(text("notes.md"), "- c");
}

// アプリの版と、届くクラウドの版が同じ内容のときは、コピーを作らない。同じ内容のコピーは、コアが取り込まずに待たせ、クラウドに上がってしまう。
#[test]
fn a_page_that_changed_here_to_what_the_cloud_now_has_leaves_no_copy() {
    let sync = Fixture::new();
    sync.download_first(&[("docs/notes.md", "- a")]);
    sync.write("docs/notes.md", "- the same on both");
    let theirs = sync.cloud.file("docs/notes.md", "- the same on both");
    sync.download_since("c1", "c2", false, vec![theirs]);
    assert_eq!(sync.here(), strings(&["docs/notes.md"]));
    assert_eq!(
        fs::read_to_string(sync.root.join("docs/notes.md")).unwrap(),
        "- the same on both"
    );
}

// 控え（名前に `.conflict` があるファイル）は、まだ上げていなくても、コピーにしない。控えの競合コピーは、コアが新しいページとして取り込むおそれがある（#1734）。
#[test]
fn a_conflict_backup_that_changed_here_is_replaced_and_leaves_no_copy() {
    let sync = Fixture::new();
    let backup = "docs/notes.conflict-3fa9c2-remote-20260102-030405.md";
    sync.download_first(&[(backup, "- a")]);
    sync.write(backup, "- from the phone");
    let theirs = sync.cloud.file(backup, "- from the other device");
    sync.download_since("c1", "c2", false, vec![theirs]);
    assert_eq!(sync.here(), strings(&[backup]));
    assert_eq!(
        fs::read_to_string(sync.root.join(backup)).unwrap(),
        "- from the other device"
    );
}

// ダウンロードが失敗したときは、アプリの版はもとの名前のまま残り、コピーはできない。ページのファイルがなくなると、次の起動でコアがページを消してしまう（#1740）。
#[test]
fn a_page_that_changed_here_keeps_its_name_when_the_download_fails() {
    let sync = Fixture::new();
    sync.download_first(&[("docs/notes.md", "- a")]);
    sync.write("docs/notes.md", "- from the phone");
    let theirs = sync.cloud.file("docs/notes.md", "- from the other device");
    sync.cloud.answer(Some("c1"), vec![theirs], "c2", false);
    sync.cloud.break_at(Some("docs/notes.md"));
    assert!(sync.download().is_err());
    assert_eq!(sync.here(), strings(&["docs/notes.md"]));
    assert_eq!(
        fs::read_to_string(sync.root.join("docs/notes.md")).unwrap(),
        "- from the phone"
    );
}

// コピーを作ったところでアプリが止まっても、ページのファイルはアプリの版のまま残る。次のダウンロードは、同じ内容のコピーをもう1つ作らない。
#[test]
fn a_stop_after_the_copy_leaves_the_page_and_the_next_download_makes_no_second_copy() {
    let sync = Fixture::new();
    sync.download_first(&[("docs/notes.md", "- a")]);
    sync.write("docs/notes.md", "- from the phone");
    sync.local.folder.keep_copy("docs/notes.md").unwrap();
    let both = [
        (
            "docs/notes (phone's conflicted copy).md",
            "- from the phone",
        ),
        ("docs/notes.md", "- from the phone"),
    ];
    assert_eq!(sync.texts(), texts(&both));
    let theirs = sync.cloud.file("docs/notes.md", "- from the other device");
    sync.download_since("c1", "c2", false, vec![theirs]);
    let both = [
        (
            "docs/notes (phone's conflicted copy).md",
            "- from the phone",
        ),
        ("docs/notes.md", "- from the other device"),
    ];
    assert_eq!(sync.texts(), texts(&both));
}

// コピーの名前のファイルは、まだ上げていなくても、もう一度コピーにしない。コピーのコピーは、もとのページが見つからず、コアがいつまでも待たせる。
#[test]
fn a_copy_that_changed_here_is_replaced_and_gets_no_copy_of_its_own() {
    let sync = Fixture::new();
    let copy = "docs/notes (phone's conflicted copy).md";
    sync.download_first(&[(copy, "- a")]);
    sync.write(copy, "- from the phone");
    let theirs = sync.cloud.file(copy, "- from the other device");
    sync.download_since("c1", "c2", false, vec![theirs]);
    assert_eq!(sync.here(), strings(&[copy]));
}

// ページのフォルダー（docs と journals）の外の Markdown は、コピーにしない。コアが取り込まないので、コピーは消えずに残ってしまう。
#[test]
fn a_markdown_file_outside_the_folders_of_the_pages_gets_no_copy() {
    let sync = Fixture::new();
    sync.download_first(&[("readme.md", "- a"), ("other/notes.md", "- a")]);
    sync.write("readme.md", "- from the phone");
    sync.write("other/notes.md", "- from the phone");
    let theirs = vec![
        sync.cloud.file("readme.md", "- b"),
        sync.cloud.file("other/notes.md", "- b"),
    ];
    sync.download_since("c1", "c2", false, theirs);
    assert_eq!(sync.here(), strings(&["other/notes.md", "readme.md"]));
}

// 日誌のページも、ドキュメントと同じくコピーになる。
#[test]
fn a_journal_page_that_changed_here_stays_as_a_conflicted_copy() {
    let sync = Fixture::new();
    sync.download_first(&[("Journals/2026-01-02.md", "- a")]);
    sync.write("Journals/2026-01-02.md", "- from the phone");
    let theirs = sync.cloud.file("Journals/2026-01-02.md", "- b");
    sync.download_since("c1", "c2", false, vec![theirs]);
    assert_eq!(
        sync.here(),
        strings(&[
            "Journals/2026-01-02 (phone's conflicted copy).md",
            "Journals/2026-01-02.md"
        ])
    );
}

// アプリで変えていないページは、今までどおりクラウドの版で置きかわり、コピーは残らない。
#[test]
fn a_page_that_did_not_change_here_is_replaced_and_leaves_no_copy() {
    let sync = Fixture::new();
    sync.download_first(&[("docs/notes.md", "- a")]);
    let theirs = sync.cloud.file("docs/notes.md", "- from the other device");
    sync.download_since("c1", "c2", false, vec![theirs]);
    assert_eq!(sync.here(), strings(&["docs/notes.md"]));
}

// 今の形：プロパティの定義のファイルは、アプリで変えてまだ上げていなくても、クラウドの版で上書きされる。コピーは残らない。
#[test]
fn today_the_definitions_that_changed_here_are_written_over_by_the_version_of_the_cloud() {
    let sync = Fixture::new();
    sync.download_first(&[("settings/properties.json", "{\"a\":1}")]);
    sync.write("settings/properties.json", "{\"from\":\"the phone\"}");
    let theirs = sync.cloud.file("settings/properties.json", "{\"b\":2}");
    sync.download_since("c1", "c2", false, vec![theirs]);
    assert_eq!(sync.here(), strings(&["settings/properties.json"]));
    assert_eq!(
        fs::read_to_string(sync.root.join("settings/properties.json")).unwrap(),
        "{\"b\":2}"
    );
}

// Dropboxが作った競合コピー（英語と日本語）も、アプリで変えてまだ上げていなくても、もう一度コピーにしない。コアはこれをコピーとして扱うので、そのコピーはもとのページが見つからず、いつまでも待たされる。
#[test]
fn a_copy_that_dropbox_made_and_that_changed_here_gets_no_copy_of_its_own() {
    let sync = Fixture::new();
    let english = "docs/notes (Someone's Conflicted Copy 2026-12-01).md";
    let japanese = "docs/notes (Someone の競合コピー 2026-12-01).md";
    sync.download_first(&[(english, "- a"), (japanese, "- a")]);
    sync.write(english, "- from the phone");
    sync.write(japanese, "- from the phone");
    let theirs = vec![
        sync.cloud.file(english, "- b"),
        sync.cloud.file(japanese, "- b"),
    ];
    sync.download_since("c1", "c2", false, theirs);
    assert_eq!(sync.texts(), texts(&[(english, "- b"), (japanese, "- b")]));
}

// クラウドのページの名前が、手元の名前と大文字小文字だけ違うときも、アプリの版は競合コピーとして手元の名前で残り、クラウドの版が、大文字小文字を区別するファイルシステムでは、クラウドの名前で置かれる。
#[test]
fn a_page_that_changed_here_stays_as_a_copy_when_the_cloud_spells_it_in_another_case() {
    let sync = Fixture::new();
    sync.download_first(&[("docs/notes.md", "- a")]);
    sync.write("docs/notes.md", "- from the phone");
    let theirs = sync.cloud.file("docs/Notes.md", "- b");
    sync.download_since("c1", "c2", false, vec![theirs]);
    // 大文字小文字を区別しないファイルシステム（Mac の既定の APFS、シミュレーター）では、クラウドの版は、ファイルシステムが持つ前の綴りのまま置かれる（手元の綴りを変えると、コアが別のページと見るため。#1658）。区別するファイルシステム（ext4、実機の iPhone）では、クラウドの名前で置かれる。Windows では、`is_same_file` が同じファイルと見ない（inode を比べるのは unix だけ）ので、前のファイルを消してから置き、区別しない NTFS でもクラウドの名前で置かれる。
    let page = if cfg!(unix) && sync.takes_for_one_name("notes.md", "Notes.md") {
        "docs/notes.md"
    } else {
        "docs/Notes.md"
    };
    assert_eq!(
        sync.texts(),
        texts(&[
            (page, "- b"),
            (
                "docs/notes (phone's conflicted copy).md",
                "- from the phone"
            ),
        ])
    );
}

// クラウドのページの名前が、手元の名前と文字の合成の形（NFC と NFD）だけ違うときも、アプリの版は競合コピーとして残り、クラウドの版が、合成の形を区別するファイルシステムでは、クラウドの名前で置かれる。
#[test]
fn a_page_that_changed_here_stays_as_a_copy_when_the_cloud_composes_its_letters() {
    let apart = "docs/\u{30d5}\u{3099}\u{30ed}\u{30af}\u{3099}.md";
    let composed = "docs/\u{30d6}\u{30ed}\u{30b0}.md";
    let copy = "docs/\u{30d5}\u{3099}\u{30ed}\u{30af}\u{3099} (phone's conflicted copy).md";
    let sync = Fixture::new();
    sync.download_first(&[(apart, "- a")]);
    sync.write(apart, "- from the phone");
    let theirs = sync.cloud.file(composed, "- b");
    sync.download_since("c1", "c2", false, vec![theirs]);
    // 合成の形だけが違う名前を 1 つと見るファイルシステム（APFS。実機の iPhone も Mac も）では、クラウドの版は、ファイルシステムが持つ前の形（NFD）のまま置かれる。コアは名前を NFC にそろえるので、ページは変わらない。別の名前と見るファイルシステム（ext4）では、クラウドの名前で置かれる。Windows では、`is_same_file` が同じファイルと見ない（inode を比べるのは unix だけ）ので、前のファイルを消してから置き、クラウドの名前で置かれる。
    let page = if cfg!(unix) && sync.takes_for_one_name("\u{30d5}\u{3099}.md", "\u{30d6}.md") {
        apart
    } else {
        composed
    };
    assert_eq!(
        sync.texts(),
        texts(&[(page, "- b"), (copy, "- from the phone")])
    );
}
