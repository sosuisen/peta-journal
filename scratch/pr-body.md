タイトル: `refactor(journal-core): read the time only through the injected Clock`

## 何を変えたか

`journal-core` が今の時刻を直接読んでいた所を、外から受け取った `Clock` から読む形にした。テストが時計を決められる。ADR 106 の Confidence Level に挙げた所で、#1657 の前提である。

- **`begin` と `end`**(`item_service.rs`): `now_in_seconds()`(`chrono::Utc::now()`)をやめ、`ItemService` が受け取った `Clock` の時刻を秒まで書く。
  - 使うのは端末の時計(`CoreHost.clock`)である。行に日付をつける時計(`Db` の `RisingClock`)は使わない。その時計は端末より最大 10 分進むことがあり(ADR 105)、あとで端末の時計に戻ると、`begin` から `end` までの時間が狂うからである。
- **待ち**(`export_service.rs` の `overwrite_wait`、`import_service.rs` の `copy_wait`): `Instant::now` をやめ、新しい型 `clock::Wait` で測る。
- **lint**: `journal/clippy.toml` の `disallowed-methods` に `chrono::Utc::now`、`chrono::Local::now`、`std::time::SystemTime::now`、`std::time::Instant::now` を入れた。許す所には、理由つきの `#[allow(clippy::disallowed_methods, reason = "…")]` を書いた。

## 待ちの設計

`Wait` は、時計(`Arc<dyn Clock>`)と待つ時間(`Duration`)の組である。`now()` が待ちの始まりの時刻を返し、`is_over(since)` が、その時計で待つ時間が過ぎたかを答える。2 つのサービスは、今まで `Duration` を受け取っていた引数で `Wait` を受け取る。

- 小さい: 新しい trait も、新しい時計もない。サービスの引数の数も変わらない(`export_service` は 7 個のままで、clippy の `too_many_arguments` を許す必要がない)。
- テストは `SteppedClock` を進めるだけで、待ちを終わらせられる。実際の 5 分を待たない。
- 弱い所: `Instant` と違い、システムの時計は戻ったり飛んだりする。時計が戻ると待ちは長くなり、進むと短くなる。待ちが短くなっても、上書きの前に `.conflict` の写しを作るので、中身は失わない。

## lint が落ちるようにした所(検証を強めた)

`cargo clippy` は、`disallowed_methods` を警告として出すだけで、終了コードは 0 である。CI の journal の段は `cargo clippy --all-targets --workspace` で、`-D warnings` がないので、`clippy.toml` だけでは何も止まらない。

そこで `scripts/checks.mjs` の journal の clippy の段を `cargo clippy --all-targets --workspace -- -D clippy::disallowed_methods` にした。`scripts/verification.test.mjs` には、この段と `clippy.toml` の 4 つのメソッドを確かめるテストを 1 つ足し、今あるテストの期待するコマンドを新しいコマンドに直した(弱めていない)。

確かめたこと: `item_service.rs` にわざと `chrono::Utc::now()` を入れると、今までのコマンドは終了コード 0、新しいコマンドは `error: use of a disallowed method` で 101 になった。違反は消した。

`[workspace.lints]` で deny にする案は、やめた。cargo が、継承しないクレート(ワークスペースの外の `atlas` も)に `missing_lints_inheritance` の警告を出すからである。

## 時計を直接読む所の一覧

`journal-core` と `journal-server` で `Utc::now`、`Local::now`、`SystemTime::now`、`Instant::now` を探した。`hmtid` は、lint が同じワークスペースで見つけた。

| 場所 | 呼び出し | 決めたこと |
|---|---|---|
| `journal-core/src/application/item_service.rs` `now_in_seconds` | `Utc::now` | **ここで直した**。`Clock` から読む |
| `journal-core/src/infrastructure/export/export_service.rs` `export_page` | `Instant::now` | **ここで直した**。`Wait` |
| `journal-core/src/infrastructure/export/import_service.rs` `import_content`(`copy_wait`、2 か所) | `Instant::now` | **ここで直した**。`Wait` |
| `journal-core/src/clock.rs` `SystemClock::now_millis` | `Utc::now` | 許す。本物の時計の実装 |
| `journal-core/src/infrastructure/export/import_service.rs` `write_conflict_backup` | `Local::now` | 許す。#1642 がこの関数を変えるので、そちらで直す |
| `journal-core/src/infrastructure/export/export_service.rs` `backup_before_overwrite` | `Local::now` | 許す。同じく #1642 |
| `journal-core/src/infrastructure/export/import_service.rs` `import_content` の `started` | `Instant::now` | 許す。ログの 1 行のための計時だけ |
| `journal-core/src/infrastructure/export/reconcile_service.rs` `do_scan`(2 か所) | `Instant::now` | 許す。ログのための計時だけ |
| `journal-core/src/infrastructure/search.rs` `commit` | `Instant::now` | 許す。ログのための計時だけ |
| `journal-core/src/application/extension_runtime/quickjs.rs` `run`(2 か所)、`confirm_fn` | `Instant::now` | 許す。拡張の時間の上限は本物の時間である。終わらないスクリプトを止めるもので、テストの時計では止められない |
| `journal-core/src/application/extension_runtime/quickjs.rs` のテスト(2 か所) | `Instant::now` | 許す。かかった時間を見るテスト |
| `journal-core/src/application/confirm_service.rs` のテスト | `Instant::now` | 許す。かかった時間を見るテスト |
| `journal-core/tests/common/mod.rs` `wait_for` | `Instant::now` | 許す。別のスレッドを待つテストの上限 |
| `journal-core/tests/it/item_merge.rs` | `SystemTime::now` | 許す。ファイルの時刻はファイルシステムの時刻で、`Clock` のものではない |
| `journal-core/examples/commit_bench.rs`、`journal-server/examples/save_bench.rs` | `Instant::now` | 許す(ファイルごと)。ベンチマーク |
| `journal-server/src/infrastructure/log_file.rs` `appender` | `Utc::now` | 許す。本物のサーバーのログのファイル名の日付。`LogFile::open` は日付を関数で受け取り、テストは自分のを渡す |
| `journal-server/tests/it/asset_names.rs` | `Utc::now` | 許す。ファイルシステムが日付をつけたファイルと比べる |
| `journal-server/tests/it/watch.rs`(`Dir::drop`、`eventually`) | `Instant::now` | 許す。本物の時間で待つテストの上限 |
| `journal-server/tests/mcp/main.rs` `nanos` | `Utc::now` | 許す。回ごとに違う名前を作るための数 |
| `hmtid/src/lib.rs` `Generator::generate` | `SystemTime::now` | 許す。時計を持たない呼び手のための入口。`journal-core` は `generate_at` に `Clock` の時刻を渡す。今の呼び手は `journal-core` のテスト 2 つだけ。なくすかどうかは別の issue |
| `journal-server/tests/common/mod.rs` `event_with` | `tokio::time::Instant::now` | lint の外(issue の 4 つに入っていない)。テストの上限。そのまま |

## テスト

- `tasks.rs`: 止めた時計を渡すと、`begin` と `end` がその時計の時刻(秒まで)になる。
- `atlas_sync.rs`: 止めた時計で、待ちの 1 ミリ秒前までは、複製されたファイルは待ち、まだ取り込んでいないファイルは上書きされない。待ちの時間ちょうどで、取り込まれ、上書きされる(2 つ)。
- `clock.rs`: `Wait` のテスト 3 つ(ちょうどで終わる。時計が戻ると終わらない。0 の待ちはすぐ終わる)。
- 今あるテストは、消しても弱めてもいない。

## 検査

- `journal/`: `cargo fmt --check`、`cargo clippy --all-targets --workspace -- -D clippy::disallowed_methods`、`cargo test --workspace`、`cargo test -p journal-core --no-default-features`、`cargo cov`(行 95.68%)
- `client/`: `cargo test --workspace`
- `node --test scripts/*.test.mjs`: 141 成功
- ミューテーションテスト(変更した行、`scripts/mutants-parallel.py --in-diff`): 17 個のうち 14 個を捕まえた。見逃し 0、タイムアウト 0、ビルドできないもの 3

## 土台

`origin/fix/clock-rises-past-the-dates-it-reads`(PR #1667)に `origin/main` をマージした所から作った。#1667 が先に入る前提である。

Refs #1668
Refs #1657
