//! The settings of the program, as its arguments give them.

use crate::runtime::Settings;
use std::time::Duration;

fn settings(arguments: &[&str]) -> Result<Settings, String> {
    Settings::from_args(arguments.iter().map(ToString::to_string))
}

// 引数がなければ、いつものサーバーと5秒になる。
#[test]
fn no_argument_gives_the_default_server_and_five_seconds() {
    let settings = settings(&[]).unwrap();

    assert_eq!(settings.server, "http://localhost:8087");
    assert_eq!(settings.shutdown_limit, Duration::from_secs(5));
}

// サーバーだけを渡すと、終わるまでの時間は5秒のまま。
#[test]
fn the_server_alone_keeps_five_seconds() {
    let settings = settings(&["http://example.test:1"]).unwrap();

    assert_eq!(settings.server, "http://example.test:1");
    assert_eq!(settings.shutdown_limit, Duration::from_secs(5));
}

// 2つ目の引数は、終わるまでの時間をミリ秒で決める。
#[test]
fn the_second_argument_sets_the_limit_in_milliseconds() {
    let settings = settings(&["http://example.test:1", "500"]).unwrap();

    assert_eq!(settings.shutdown_limit, Duration::from_millis(500));
}

// 数でない時間は、その値を挙げて断る。
#[test]
fn a_limit_that_is_not_a_number_is_refused_by_name() {
    let error = settings(&["http://example.test:1", "soon"]).unwrap_err();

    assert!(error.contains("soon"), "{error}");
}
