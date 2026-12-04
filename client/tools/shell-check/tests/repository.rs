//! Runs the checks on this repository, for every shell that has rules in `rules/`. This makes
//! `cargo test` fail on the machine of the developer and in CI when a shell does not go through
//! the core (ADR 064).

use std::fs;
use std::path::{Path, PathBuf};

/// The rules that are no shell of their own: they hold for every shell.
const CORE: &str = "core";

fn manifest() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// The shells that have rules: the names of the files in `rules/`, without `core.toml`.
fn shells(rules: &Path) -> Vec<String> {
    names_of_rules(rules)
}

/// The names of the TOML files in `folder`, without `core.toml`.
fn names_of_rules(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "toml"))
        .filter_map(|path| Some(path.file_stem()?.to_str()?.to_string()))
        .filter(|name| name != CORE)
        .collect();
    names.sort();
    names
}

// ルールのあるどのシェルでも、S2は何も見つけない。見つけたら、シェルでその種類を扱うか、そのシェルのルールの除外の一覧に理由を書く。
#[test]
fn s2_finds_nothing_in_any_shell_with_rules() {
    let root = manifest().join("../../..");
    let rules = manifest().join("rules");
    let shells = shells(&rules);
    assert!(
        !shells.is_empty(),
        "no rules of a shell in {}",
        rules.display()
    );

    let mut found = Vec::new();
    for shell in &shells {
        let report = shell_check::run_s2(&root, &rules, shell).unwrap();
        found.extend(
            report
                .missing
                .iter()
                .map(|k| format!("{shell}: missing: {k}")),
        );
        found.extend(
            report
                .unknown_exclusions
                .iter()
                .map(|k| format!("{shell}: unknown exclusion: {k}")),
        );
    }

    assert!(
        found.is_empty(),
        "S2 found kinds of `Event` (ADR 064):\n{}\n\
         Name a missing kind in the shell, or exclude it in rules/<shell>.toml with its reason. \
         Remove an unknown exclusion. See client/tools/shell-check/README.md.",
        found.join("\n")
    );
}

// ルールのあるどのシェルも、共通のテストをすべて備えるか、pendingかexcludedに書いている（ADR 089）。
#[test]
fn every_shell_with_rules_has_the_common_tests() {
    let root = manifest().join("../../..");
    let rules = manifest().join("rules");

    let mut found = Vec::new();
    for shell in shells(&rules) {
        let problems = shell_check::run_common(&root, &rules, &shell).unwrap();
        found.extend(problems.iter().map(|p| format!("{shell}: {p}")));
    }

    assert!(
        found.is_empty(),
        "A shell does not have a common test (ADR 089):\n{}\n\
         Write the test, or in rules/<shell>.toml give the issue that writes it as `pending`, \
         or the reason the shell needs none as `excluded`. See client/tools/shell-check/README.md.",
        found.join("\n")
    );
}

// ルールのあるどの境界でも、S1は何も見つけない。見つけたら、コアに任せる形に直すか、その境界のルールに理由を書く（ADR 064）。
#[test]
fn s1_finds_nothing_in_any_boundary_with_rules() {
    let root = manifest().join("../../..");
    let rules = manifest().join("rules");
    let boundaries = names_of_rules(&rules.join("s1"));
    assert!(
        !boundaries.is_empty(),
        "no rules of a boundary in {}",
        rules.join("s1").display()
    );

    let mut found = Vec::new();
    for boundary in &boundaries {
        let report = shell_check::run_s1(&root, &rules, boundary).unwrap();
        found.extend(
            report
                .outside
                .iter()
                .map(|p| format!("{boundary}: outside: {p}")),
        );
        found.extend(
            report
                .unused
                .iter()
                .map(|p| format!("{boundary}: unused: {p}")),
        );
    }

    assert!(
        found.is_empty(),
        "S1 found paths of the core (ADR 064):\n{}\n\
         Leave a judgement to the core, or name the path in rules/s1/<boundary>.toml with its \
         reason, as allowed or as a candidate. Remove an unused entry. \
         See client/tools/shell-check/README.md.",
        found.join("\n")
    );
}

/// The shells that have screen tests, whose rules say which time waits these may hold. The
/// Emacs shell drives Emacs, not a screen of its own, and has no `[waits]` yet.
const SHELLS_WITH_SCREEN_TESTS: [&str; 5] = [
    "outliner-android",
    "outliner-ios",
    "outliner-react",
    "stickies-mac",
    "stickies-win",
];

// 画面のテストのあるどのシェルでも、時間の待ちはルールの許す一覧のとおりである。新しい待ちが入れば、このテストが落ちる（issue 1602）。
#[test]
fn the_screen_tests_of_every_shell_wait_on_time_only_where_the_rules_allow() {
    let root = manifest().join("../../..");
    let rules = manifest().join("rules");

    let mut found = Vec::new();
    for shell in SHELLS_WITH_SCREEN_TESTS {
        let problems = shell_check::run_waits(&root, &rules, shell).unwrap();
        found.extend(problems.iter().map(|p| format!("{shell}: {p}")));
    }

    assert!(
        found.is_empty(),
        "A screen test waits on time where the rules do not say so (issue 1602):\n{}\n\
         Wait until the screen is in the state the test expects, not for a time. When a file \
         has fewer waits than allowed, lower its count in [waits] of rules/<shell>.toml. \
         See client/tools/shell-check/README.md.",
        found.join("\n")
    );
}

/// Copies the files under `from` to `to`.
fn copy_folder(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let target = to.join(path.file_name().unwrap());
        if path.is_dir() {
            copy_folder(&path, &target);
        } else {
            fs::copy(&path, &target).unwrap();
        }
    }
}

/// A judgement that a route of journal-server would make with the domain of the core, outside
/// `journal_core::journal`: it reads the items of a page itself. `Page` is a candidate of the
/// rules of journal-server, the rest is not in them.
const A_JUDGEMENT_IN_A_ROUTE: &str = "//! A route that reads the items of a page itself.\n\
use journal_core::domain::model::{Item, Page};\n\
\n\
pub fn items(page: &Page) -> Vec<Item> {\n\
    journal_core::domain::outline::items_of(page)\n\
}\n";

// 今のjournal-serverのpresentation/に、journal_core::journalを通らずにコアのdomainを使うコードを足すと、S1はルールにない道だけを出す（ADR 064）。
#[test]
fn s1_finds_the_paths_of_the_core_outside_the_rules_of_journal_server() {
    // Removed when it is dropped, at the end of the test, passed or failed
    let folder = tempfile::Builder::new()
        .prefix("shell-check-s1-route-")
        .tempdir()
        .unwrap();
    let root = folder.path();
    let sources = "journal/journal-server/src/presentation";
    copy_folder(
        &manifest().join("../../..").join(sources),
        &root.join(sources),
    );
    fs::write(root.join(sources).join("items.rs"), A_JUDGEMENT_IN_A_ROUTE).unwrap();

    let report = shell_check::run_s1(root, &manifest().join("rules"), "journal-server").unwrap();

    assert_eq!(
        report.outside,
        [
            "journal_core::domain::model::Item",
            "journal_core::domain::outline::items_of",
        ]
    );
    assert!(report.unused.is_empty());
}
