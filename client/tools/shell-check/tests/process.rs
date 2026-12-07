//! Runs the program on a small repository in a temporary folder.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use tempfile::TempDir;

const APP_RS: &str = "pub enum Event {\n    Start,\n    PasteText {\n        text: String,\n    },\n    PageLoaded,\n}\n";

const CORE_TOML: &str = "[s2.excluded]\nPageLoaded = \"answer: the doc page\"\n";

const SHELL_TOML: &str =
    "[s2]\nlanguage = \"swift\"\nsources = [\"app/Sources\"]\n\n[s2.excluded]\n";

/// A repository with the core and one Swift shell, and the rules of the shell as `shell`. It is
/// a folder of its own under the temporary folder, and is removed when the value is dropped, at
/// the end of the test.
fn repository(name: &str, swift: &str, shell_toml: &str) -> TempDir {
    let dir = temporary_folder(&format!("shell-check-{name}-"));
    let root = dir.path();
    write(&root.join("client/libs/client-core/src/app.rs"), APP_RS);
    write(&root.join("app/Sources/Shell/Shell.swift"), swift);
    write(
        &root.join("app/Sources/Shell/Border.swift"),
        "func send(_ event: Event) {}\n",
    );
    write(&root.join("app/Sources/notes.txt"), ".pasteText");
    write(&root.join("rules/core.toml"), CORE_TOML);
    write(&root.join("rules/shell.toml"), shell_toml);
    dir
}

fn temporary_folder(prefix: &str) -> TempDir {
    tempfile::Builder::new().prefix(prefix).tempdir().unwrap()
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn shell_check(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_shell-check"))
        .args(args)
        .output()
        .unwrap()
}

fn run_s2(root: &Path) -> Output {
    shell_check(&[
        "s2",
        "shell",
        "--root",
        root.to_str().unwrap(),
        "--rules",
        root.join("rules").to_str().unwrap(),
    ])
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).unwrap()
}

// シェルのソースに出てこない種類が出力され、終了コードは1である。サブフォルダのソースも読まれ、拡張子の違うファイルは読まれない。
#[test]
fn prints_the_missing_kinds_and_exits_with_1() {
    let root = repository("missing", "send(.start)\n", SHELL_TOML);
    let output = run_s2(root.path());
    assert_eq!(stdout(&output), "missing: PasteText\n");
    assert_eq!(output.status.code(), Some(1));
}

// どの種類も出てくるか除外されていれば、何も出力されず、終了コードは0である。
#[test]
fn prints_nothing_and_exits_with_0_when_every_kind_is_named_or_excluded() {
    let root = repository(
        "clean",
        "send(.start)\nsend(.pasteText(text: t))\n",
        SHELL_TOML,
    );
    let output = run_s2(root.path());
    assert_eq!(stdout(&output), "");
    assert_eq!(output.status.code(), Some(0));
}

// ルールの`skipped`に書いたフォルダのソースは読まれない。生成物やテストの手助けが種類の名前を書いていても、シェルが扱ったことにはならない。
#[test]
fn does_not_read_a_skipped_folder() {
    let rules = SHELL_TOML.replace(
        "sources = [\"app/Sources\"]",
        "sources = [\"app/Sources\"]\nskipped = [\"app/Sources/Generated\"]",
    );
    let root = repository("skipped", "send(.start)\n", &rules);
    write(
        &root.path().join("app/Sources/Generated/Event.swift"),
        "case .pasteText(let text):\n",
    );
    let output = run_s2(root.path());
    assert_eq!(stdout(&output), "missing: PasteText\n");
    assert_eq!(output.status.code(), Some(1));
}

// コメントの中だけにある種類は、シェルが扱ったことにならず、出力される。
#[test]
fn prints_a_kind_named_only_in_a_comment() {
    let root = repository(
        "comment",
        "send(.start)\n// send(.pasteText(text: t))\n/* send(.pasteText(text: t)) */\n",
        SHELL_TOML,
    );
    let output = run_s2(root.path());
    assert_eq!(stdout(&output), "missing: PasteText\n");
    assert_eq!(output.status.code(), Some(1));
}

// 1つのファイルが閉じずに終わったブロックコメントは、ほかのファイルのソースを隠さない。
#[test]
fn a_block_comment_left_open_hides_no_other_file() {
    let root = repository("open-comment", "send(.start) /* left open\n", SHELL_TOML);
    write(
        &root.path().join("app/Sources/Shell/Paste.swift"),
        "send(.pasteText(text: t)) /* left open\n",
    );
    let output = run_s2(root.path());
    assert_eq!(stdout(&output), "");
    assert_eq!(output.status.code(), Some(0));
}

// `Event`に無い名前が除外リストにあれば、出力される。
#[test]
fn prints_an_exclusion_that_is_no_kind_of_event() {
    let rules = format!("{SHELL_TOML}Removed = \"gone\"\nPasteText = \"no paste\"\n");
    let root = repository("unknown", "send(.start)\n", &rules);
    let output = run_s2(root.path());
    assert_eq!(stdout(&output), "unknown exclusion: Removed\n");
    assert_eq!(output.status.code(), Some(1));
}

// ルールが指すソースのフォルダが無ければ、動かずに終了コード2で終わる。
#[test]
fn exits_with_2_when_a_source_folder_is_not_there() {
    let rules = SHELL_TOML.replace("app/Sources", "app/Missing");
    let root = repository("no-folder", "", &rules);
    let output = run_s2(root.path());
    assert_eq!(output.status.code(), Some(2));
}

// ルールのファイルがTOMLとして読めなければ、動かずに終了コード2で終わる。
#[test]
fn exits_with_2_when_the_rules_are_no_toml() {
    let root = repository("bad-toml", "", "[s2\n");
    let output = run_s2(root.path());
    assert_eq!(output.status.code(), Some(2));
}

// コアの`app.rs`に`pub enum Event`が無ければ、動かずに終了コード2で終わる。
#[test]
fn exits_with_2_when_the_core_has_no_event() {
    let root = repository("no-event", "", SHELL_TOML);
    write(
        &root.path().join("client/libs/client-core/src/app.rs"),
        "pub enum Route {\n}\n",
    );
    let output = run_s2(root.path());
    assert_eq!(output.status.code(), Some(2));
}

// 引数が足りなければ、使い方を出して終了コード2で終わる。
#[test]
fn exits_with_2_and_prints_the_usage_without_a_shell() {
    let output = shell_check(&["s2"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8(output.stderr)
        .unwrap()
        .starts_with("usage:"));
}

// 知らないチェックの名前には、終了コード2で終わる。
#[test]
fn exits_with_2_for_an_unknown_check() {
    let output = shell_check(&["s9", "shell"]);
    assert_eq!(output.status.code(), Some(2));
}

// 知らないオプションや、値の無いオプションには、終了コード2で終わる。
#[test]
fn exits_with_2_for_a_wrong_option() {
    assert_eq!(
        shell_check(&["s2", "shell", "--depth", "1"]).status.code(),
        Some(2)
    );
    assert_eq!(
        shell_check(&["s2", "shell", "--root"]).status.code(),
        Some(2)
    );
}

// commonは、共通のテストで見つけたものを1行ずつ出力し、終了コードは1である。何もなければ、何も出力せず0で終わる。
#[test]
fn common_prints_what_it_found_and_exits_with_1() {
    let core = format!("{CORE_TOML}\n[common.list-changes]\nexamples = \"list-changes.json\"\n");
    let missing = repository("common-missing", "send(.start)\n", SHELL_TOML);
    write(&missing.path().join("rules/core.toml"), &core);
    let pending = repository(
        "common-pending",
        "send(.start)\n",
        &format!("{SHELL_TOML}\n[common.list-changes]\npending = 1208\n"),
    );
    write(&pending.path().join("rules/core.toml"), &core);

    let run = |root: &Path| {
        shell_check(&[
            "common",
            "shell",
            "--root",
            root.to_str().unwrap(),
            "--rules",
            root.join("rules").to_str().unwrap(),
        ])
    };
    let found = run(missing.path());
    let clean = run(pending.path());

    assert_eq!(
        stdout(&found),
        "list-changes: the shell has no test, no pending issue and no reason\n"
    );
    assert_eq!(found.status.code(), Some(1));
    assert_eq!(stdout(&clean), "");
    assert_eq!(clean.status.code(), Some(0));
}

/// The rules of the Swift shell, whose screen tests under `app/Tests` may wait on time twice in
/// `Screen.swift`.
fn waits_toml() -> String {
    format!(
        "{SHELL_TOML}\n[waits]\ntests = [\"app/Tests\"]\n\n[[waits.allowed]]\n\
         reason = \"a pause after each input\"\nwaits = {{ \"app/Tests/Screen.swift\" = 2 }}\n"
    )
}

/// Makes the folder a git repository, as the real one is: `waits` asks git which files it ignores.
fn git_init(root: &Path) {
    let done = Command::new("git")
        .args(["init", "-q"])
        .current_dir(root)
        .status()
        .unwrap();
    assert!(done.success());
}

fn run_waits(root: &Path) -> Output {
    shell_check(&[
        "waits",
        "shell",
        "--root",
        root.to_str().unwrap(),
        "--rules",
        root.join("rules").to_str().unwrap(),
    ])
}

// waitsは、画面のテストで許された数より多い時間の待ちをファイルごとに出力し、終了コードは1である。サブフォルダのテストも読まれる。
#[test]
fn waits_prints_a_file_with_a_new_time_wait_and_exits_with_1() {
    let root = repository("waits-more", "send(.start)\n", &waits_toml());
    git_init(root.path());
    let wait = "try await Task.sleep(nanoseconds: 1)\n";
    write(&root.path().join("app/Tests/Screen.swift"), &wait.repeat(2));
    write(&root.path().join("app/Tests/Sub/New.swift"), wait);

    let output = run_waits(root.path());

    assert_eq!(
        stdout(&output),
        "new time wait: app/Tests/Sub/New.swift: 1 waits, 0 allowed\n"
    );
    assert_eq!(output.status.code(), Some(1));
}

// waitsは、許された待ちだけなら何も出力せず0で終わる。
#[test]
fn waits_prints_nothing_and_exits_with_0_when_every_wait_is_allowed() {
    let root = repository("waits-clean", "send(.start)\n", &waits_toml());
    git_init(root.path());
    let wait = "usleep(100)\n";
    write(&root.path().join("app/Tests/Screen.swift"), &wait.repeat(2));
    write(&root.path().join("app/Tests/Plain.swift"), "waitFor(x)\n");

    let output = run_waits(root.path());

    assert_eq!(stdout(&output), "");
    assert_eq!(output.status.code(), Some(0));
}

// waitsは、gitが無視するファイルを数えない。e2eのnode_modulesのように、テストのフォルダの中に入れた依存物の待ちは、シェルの画面のテストではない。
#[test]
fn waits_counts_no_file_that_git_ignores() {
    let root = repository("waits-ignored", "send(.start)\n", &waits_toml());
    let wait = "try await Task.sleep(nanoseconds: 1)\n";
    write(&root.path().join("app/Tests/Screen.swift"), &wait.repeat(2));
    write(
        &root.path().join(".gitignore"),
        "node_modules/\n*.generated.swift\n",
    );
    write(
        &root.path().join("app/Tests/node_modules/lib/Lib.swift"),
        wait,
    );
    write(&root.path().join("app/Tests/Made.generated.swift"), wait);
    git_init(root.path());

    let output = run_waits(root.path());

    assert_eq!(stdout(&output), "");
    assert_eq!(output.status.code(), Some(0));
}

// gitのリポジトリの外では、waitsはどのファイルを無視するかを知らず、終了コード2で終わる。
#[test]
fn waits_exits_with_2_outside_a_git_repository() {
    let root = repository("waits-no-git", "send(.start)\n", &waits_toml());
    write(
        &root.path().join("app/Tests/Screen.swift"),
        "usleep(1)\nusleep(1)\n",
    );

    let output = run_waits(root.path());

    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("git ls-files"));
}

// ルールに[waits]がないシェルや、ないフォルダを名指すルールでは、waitsは終了コード2で終わる。
#[test]
fn waits_exits_with_2_without_waits_in_the_rules_or_the_folder_of_the_tests() {
    let no_waits = repository("waits-none", "send(.start)\n", SHELL_TOML);
    let no_folder = repository("waits-no-folder", "send(.start)\n", &waits_toml());

    let none = run_waits(no_waits.path());
    let missing = run_waits(no_folder.path());

    assert_eq!(none.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&none.stderr).contains("has no [waits]"));
    assert_eq!(missing.status.code(), Some(2));
}

const S1_CORE_TOML: &str = "[client_core]\n\"client_core::Event\" = \"the events of the shell\"\n";

const S1_BRIDGE_TOML: &str = "core = \"client_core\"\nsources = [\"bridge/src\"]\n\n\
    [allowed]\n\"client_core::view\" = \"what the shell draws\"\n\n\
    [candidate]\n\"client_core::util::utf16\" = \"the shell counts in UTF-16\"\n";

/// A repository with a boundary into the core, `bridge`, whose `lib.rs` is `code`, and the rules
/// of S1. It is removed as that of [`repository`] is.
fn s1_repository(name: &str, code: &str, bridge_toml: &str) -> TempDir {
    let dir = temporary_folder(&format!("shell-check-s1-{name}-"));
    let root = dir.path();
    write(&root.join("bridge/src/lib.rs"), code);
    write(&root.join("rules/s1/core.toml"), S1_CORE_TOML);
    write(&root.join("rules/s1/bridge.toml"), bridge_toml);
    dir
}

fn run_s1(root: &Path) -> Output {
    shell_check(&[
        "s1",
        "bridge",
        "--root",
        root.to_str().unwrap(),
        "--rules",
        root.join("rules").to_str().unwrap(),
    ])
}

// s1は、許可リストの外の道と、使われない項目を1行ずつ出力し、終了コードは1である。コメントの中の道は数えない。
#[test]
fn s1_prints_the_paths_outside_and_the_unused_entries_and_exits_with_1() {
    let root = s1_repository(
        "found",
        "use client_core::{Event, view::Row};\n\
         // client_core::util::utf16::chars_of_utf16\n\
         fn f() { client_core::util::date::today(); }\n",
        S1_BRIDGE_TOML,
    );
    let output = run_s1(root.path());
    assert_eq!(
        stdout(&output),
        "outside: client_core::util::date::today\nunused: client_core::util::utf16\n"
    );
    assert_eq!(output.status.code(), Some(1));
}

// s1は、`#[cfg(test)]`の付いたモジュールのファイルとフォルダーを読まない。何も見つけなければ、何も出力せず0で終わる。
#[test]
fn s1_reads_no_test_module_and_exits_with_0_when_it_finds_nothing() {
    let root = s1_repository(
        "clean",
        "use client_core::view::Row;\n\
         fn f() { client_core::util::utf16::chars_of_utf16(); }\n\
         #[cfg(test)]\nmod tests;\n",
        S1_BRIDGE_TOML,
    );
    write(
        &root.path().join("bridge/src/tests.rs"),
        "use client_core::testing::plain_item;\nmod more;\n",
    );
    write(
        &root.path().join("bridge/src/tests/more.rs"),
        "use client_core::Model;\n",
    );
    let output = run_s1(root.path());
    assert_eq!(stdout(&output), "");
    assert_eq!(output.status.code(), Some(0));
}

// s1は、境界のルールが無いとき、共通の一覧にその境界のコアが無いとき、ソースのフォルダーが無いときは、動かずに終了コード2で終わる。
#[test]
fn s1_exits_with_2_without_its_rules_its_core_or_its_sources() {
    let no_rules = s1_repository("no-rules", "", S1_BRIDGE_TOML);
    fs::remove_file(no_rules.path().join("rules/s1/bridge.toml")).unwrap();
    let no_core = s1_repository(
        "no-core",
        "",
        &S1_BRIDGE_TOML.replace("core = \"client_core\"", "core = \"journal_core\""),
    );
    let no_sources = s1_repository(
        "no-sources",
        "",
        &S1_BRIDGE_TOML.replace("bridge/src", "bridge/missing"),
    );
    for root in [no_rules, no_core, no_sources] {
        assert_eq!(
            run_s1(root.path()).status.code(),
            Some(2),
            "{}",
            root.path().display()
        );
    }
}
