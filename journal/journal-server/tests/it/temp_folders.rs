//! What the tests leave in the temporary folder of the machine: nothing (#1407). The folders of
//! the servers that the tests share stayed after every run, and filled the temporary folder.

use std::process::Command;

use crate::common::start;

/// A test of each kind of server: the one that every test shares, the one of the frontend tests,
/// and one that a test starts for itself.
const TESTS: [&str; 3] = [
    "routes::an_answer_to_a_question_that_no_one_waits_for_is_not_found",
    "frontend::a_file_of_the_frontend_folder_is_served_at_its_path",
    "throwaway::a_throw_away_server_keeps_its_pages_under_its_folder_whatever_the_config_file_says",
];

// テストのプロセスは、普通に終わると、一時フォルダーに何も残さない。テストが共有するサーバーのフォルダーも消える。Windowsでも同じである。
#[test]
fn a_run_of_the_tests_leaves_nothing_in_the_temporary_folder() {
    // The run has a temporary folder of its own: other runs on the machine leave folders with
    // the same names in the shared one
    let tmp = tempfile::tempdir().unwrap();

    // TMPDIR names the temporary folder on Linux and macOS, TMP and TEMP on Windows
    let output = Command::new(std::env::current_exe().unwrap())
        .arg("--exact")
        .args(TESTS)
        .env("TMPDIR", tmp.path())
        .env("TMP", tmp.path())
        .env("TEMP", tmp.path())
        .output()
        .unwrap();

    let printed = String::from_utf8_lossy(&output.stdout);
    assert!(printed.contains("test result: ok. 3 passed"), "{printed}");
    let left: Vec<_> = std::fs::read_dir(tmp.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert!(left.is_empty(), "{left:?}");
}

// テストが自分で起こしたサーバーは、テストが手放すと止まり、そのフォルダーが消える。動いたままのサーバーは、検索の索引を書き込んで、フォルダーの削除を失敗させた。
#[tokio::test]
async fn a_server_of_a_test_stops_when_the_test_lets_it_go() {
    let server = start(|_| {});
    let health = format!("{}/api/health", server.base_url);
    let root = server.root.clone();
    // A client of its own: no connection is kept from one request to the next
    let ask = || reqwest::Client::new().get(&health).send();
    assert_eq!(ask().await.unwrap().status(), 200);

    drop(server);

    assert!(ask().await.is_err());
    assert!(!root.exists());
}
