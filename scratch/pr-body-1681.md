# refactor(journal-core): read the time only through the injected Clock

Closes #1668

Refs #1657

ブランチ：`refactor/journal-core-reads-time-through-clock`。先頭は 75ddc957 である（`origin/main` c1891869 をマージ済み）。

## 開発者の了解が要ること（検証のファイルを変える）

このPRは、`scripts/checks.mjs` と `scripts/verification.test.mjs` を変える。検証を強める変更で、弱める所は無い。

- journal のジョブの clippy の段のコマンド：
  - 前：`cargo clippy --all-targets --workspace`
  - 後：`cargo clippy --all-targets --workspace -- -D clippy::disallowed_methods`
- 理由：clippy は、`journal/clippy.toml` の `disallowed-methods` を警告として出すだけで、終了コードは 0 である。`clippy.toml` だけでは何も止まらない。
- `checks.mjs` の `rust(args, coverage, lints)`：3つめの引数 `lints` を足した。`main` の形（各段の `does` の印、PR #1741 の `changed`）はそのままである。`lints` を渡すのは journal だけで、`client` と `atlas` のコマンドは前と同じである。
- `verification.test.mjs` が今固定すること：
  - journal のジョブの clippy の段が、ちょうど上の「後」のコマンド1つであること。
  - `journal/clippy.toml` の `disallowed-methods` の配列が持つ `path` の**集合**が、ちょうど次の5つであること：`chrono::Local::now`、`chrono::Utc::now`、`std::time::Instant::now`、`std::time::SystemTime::now`、`tokio::time::Instant::now`。ガードは、ファイルをデータとして読む（コメントの行を除き、`disallowed-methods` の配列だけから `path` を集める）。
  - ガード自身のテスト：(a) コメントにした行、(b) 名前を変えたキー、(c) 消した行、配列のあとの別の設定の `path`。レビューの指摘（文字列を含むかだけを見ていたので、(a) と (b) を見逃した）への対応で、Red のコミット 60d594ed で (a) と (b) が落ちることを確かめた。本物の `journal/clippy.toml` でも、(a) と (b) を入れるとガードが落ちることを確かめた。
  - journal のクレートの `src` の下に、lint を全体で許す属性（`#![allow(… disallowed_methods …)]`）が無いこと。
  - 今あるテスト `the hook keeps the format, the lint and the tests of the rust jobs, …`：journal の clippy の段の期待するコマンド1行を、「後」に変えた。ほかは変えていない。
- ガードが見ないもの：
  - `now` を呼ばずに時計を読むメソッド（たとえば `SystemTime::elapsed`）。lint の一覧に無い。
  - `src` の外（`tests`、`examples`）の、全体を許す属性。ベンチマークの2つ（`examples`）は、全体で許している。
  - 1か所ずつの `#[allow]` の数と理由。レビューが読む。
- `node scripts/checks.mjs run guard`：exit 0。168件が通る。

## 何を変えたか

`journal-core` が今の時刻を直接読んでいた所を、外から受け取った `Clock` から読む形にした。テストが時計を決められる。ADR 106 の Confidence Level に挙げた所で、#1657 の前提である。

- **`begin` と `end`**（`item_service.rs`）：`now_in_seconds()`（`chrono::Utc::now()`）をやめ、`ItemService` が受け取った `Clock` の時刻を秒まで書く。使うのは端末の時計（`CoreHost.clock`）である。行に日付を付ける時計（`Db` の `RisingClock`）は使わない。
- **待ち**（`export_service.rs` の `overwrite_wait`、`import_service.rs` の `copy_wait`）：`Instant::now` をやめ、新しい型 `clock::Wait` で測る。
  - 時計が待ちの始まりより前に戻ったら、`Wait::is_over` は始まりを今に動かし、数え直す。時計が1時間戻っても、待ちは1時間にならない。
  - 時計が先へ飛ぶと、待ちは短くなる。これは直していない（下の「利用者にとって変わること」）。
- **lint**：`journal/clippy.toml` の `disallowed-methods` に5つのメソッドを入れた（上の5つ）。許す所には、理由つきの `#[allow(clippy::disallowed_methods, reason = "…")]` を書いた。

## 利用者にとって変わること（開発者が 2026-12-06 に決めた：a）

待ち（`overwrite_wait`、`copy_wait`。既定は300秒）は、単調な時計（`Instant`）ではなく、端末の時計で測る。`Clock` に単調な読みは足さない。

- 端末の時計が先へ飛ぶと、待ちはすぐ終わる。上書きは、その前に写しを残す。複製したファイルの取り込みは、早く来ることがある（`main` で300秒たったあとと同じ）。
- 端末の時計が戻ると、待ちは数え直す。長さは、多くても「それまで待った時間 + 300秒」である。

## `main` とのマージ（accd8548）

衝突は2つのファイルである。

- `export_service.rs`：
  - 構造体の `waiting`：`main` の側（`FileGate`、`Step`、テストのフック）を取り、型だけをこのPRの `BTreeMap<Hmtid, i64>` にした（`Instant` をやめたため）。
  - `backup_before_overwrite`：`main` の側（PR #1711、#1709。時刻は `Db::device_now_millis` から受け取り、写しのパスを返す）を取った。このPRが足していた `#[allow]` と `chrono::Local::now()` の行は無くなった。
- `import_service.rs` の `write_conflict_backup`：`main` の側を取った。同じく `#[allow]` は無くなった。
- `#1642 changes this function` と書いた `#[allow]` は、1つも残っていない。`chrono::Local::now` を呼ぶ所は、`journal` の下に無い。
- PR #1686 の待ち（`read_stable`、ゲート）と PR #1709 の改名の枝：新しく時計を直接読む所は無い。`cargo clippy --all-targets --workspace -- -D clippy::disallowed_methods` が、マージ後に何も直さずに通った。`overwrite_wait` と `copy_wait` の読みは、このPRの `Wait` の形に自動で混ざり、読んで確かめた（`export_service.rs:328-332`、`import_service.rs:386-387`）。

`main` c1891869（PR #1744 を含む）のマージ（33f86697）は、衝突が無かった。PR #1744 が足したテストの1か所（`clock_set_back.rs:146`）が lint に当たり、CI の journal のジョブが落ちた。そのテストは、端末の時計を戻したあと、ファイルに本物の今の時刻を付ける。意味を変えないために、その文に理由つきの `#[allow]` を付けた（75ddc957）。

## #1668 のチェックボックス

1. `item_service.rs` の `now_in_seconds()` を `Clock` から読む：**このPRで済んだ**。`journal/journal-core/src/application/item_service.rs:178`（`clock`）、`:183`（`in_seconds`）、`:1083`、`:1087`。
2. `overwrite_wait` と `copy_wait` をテストから決められる形にする：**このPRで済んだ**。`journal/journal-core/src/clock.rs:26`（`Wait`）、`export_service.rs:328-332`、`import_service.rs:386-387`。
3. 直接読む所を `journal-core` と `journal-server` で調べ、一覧にする：**このPRで済んだ**。下の一覧（21か所）。
4. lint で止め、許す所は理由を書く：**このPRで済んだ**。`journal/clippy.toml`、`scripts/checks.mjs` の journal のジョブ。
5. `.conflict` のファイル名の `chrono::Local::now()`：**`main` で、PR #1711 が済ませた**。`export_service.rs:551`（`backup_before_overwrite`）、`:562`（`keep_conflict_copy`）、`import_service.rs:603`（`device_now_millis`）、`path_mapper.rs:159`（`conflict_time`）。

5つとも済んだので、`Closes #1668` と書いた。

## 時計を直接読む所の一覧（`#[allow(clippy::disallowed_methods)]`、21か所）

| 場所 | 読むもの | 許す理由 |
|---|---|---|
| `journal-core/src/clock.rs:59` `SystemClock::now_millis` | `Utc::now` | 本物の時計。システムの時刻を読む、ただ1つの所 |
| `journal-core/src/application/extension_runtime/quickjs.rs:105` `run`、`:230` `confirm_fn` | `Instant::now` | 拡張の時間の上限は本物の時間である。終わらないスクリプトを止めるので、テストの時計では止められない |
| `journal-core/src/infrastructure/search.rs:219` `commit` | `Instant::now` | ログの行のための計時だけ |
| `journal-core/src/infrastructure/export/import_service.rs:364` | `Instant::now` | ログの行のための計時だけ |
| `journal-core/src/infrastructure/export/reconcile_service.rs:127` `do_scan` | `Instant::now` | ログの行のための計時だけ |
| `journal-server/src/infrastructure/log_file.rs:27` `appender` | `Utc::now` | 本物のサーバーのログのファイル名の日付。`LogFile::open` は日付を関数で受け取り、テストは自分の関数を渡す |
| `hmtid/src/lib.rs:324` `Generator::generate` | `SystemTime::now` | 時計を持たない呼び手のための入口。`journal-core` は `generate_at` に `Clock` の時刻を渡す |
| `journal-core/src/application/confirm_service.rs:160`、`quickjs.rs:648`、`:674`（単体テスト） | `Instant::now` | 呼び出しにかかる時間を、本物の時間で確かめるテスト |
| `journal-core/tests/common/mod.rs:228`、`journal-server/tests/it/watch.rs:44`、`:272` | `Instant::now` | 別のスレッドやOSを待つテストの、本物の時間の上限 |
| `journal-server/tests/common/mod.rs` `event_with` | `tokio::time::Instant::now` | イベントの流れを待つテストの、本物の時間の上限 |
| `journal-core/tests/it/clock_set_back.rs:146` | `SystemTime::now` | ファイルシステムそのものの時刻。端末の時計を戻しても動かない（PR #1744 のテスト。`main` c1891869 をマージしたあと、lint が見つけた） |
| `journal-core/tests/it/item_merge.rs:463` | `SystemTime::now` | ファイルの時刻は、ファイルシステムの時刻である |
| `journal-server/tests/it/asset_names.rs:60` | `Utc::now` | ファイルシステムが日付を付けるファイルと比べる |
| `journal-server/tests/mcp/main.rs:575` `nanos` | `SystemTime::now` | 回ごとに違う名前を作る数 |
| `journal-core/examples/commit_bench.rs:3`、`journal-server/examples/save_bench.rs:3` | `Instant::now` | ベンチマーク |

行に書く日付に関わる所は、この中に無い。

## 開発者に確かめていただきたいこと

- **`begin` と `end` を端末の時計から取ること。** `RisingClock` は端末の時計より最大10分先へ進む（ADR 105）ので、使うと `begin` から `end` までの時間が狂う。本番では振る舞いは変わらない（前もシステムの時計だった）。テスト `the_begin_of_a_task_is_the_time_of_the_device_after_it_read_a_later_date` が固定する（行の日付の時計に替えると落ちることを確かめた）。
- 待ちの時計は、上のとおり決まった。

## 文書

- ADR 106：古くなった3か所（`begin` と `end` が `Utc::now` を直接読む、待ちが `Instant::now`、`clippy.toml` はない）に、日付つきの注を足した。元の文は変えていない。

## 測定（75ddc957、このコンテナー）

- このコンテナーは root で動く。書けないフォルダーを使う `writing_files` の4つのテストは、root では `main` でも落ちるので、`setpriv --bounding-set=-dac_override,-dac_read_search` で走らせた。
- `node scripts/checks.mjs run journal`：exit 0。`cargo fmt --check`、`cargo clippy --all-targets --workspace -- -D clippy::disallowed_methods`、`cargo test --workspace`（journal-core：単体 234、結合 476、無視 10）、`cargo cov --summary-only`（行 95.85%）、`cargo test -p journal-core --no-default-features`（234 + 476）。
- `node scripts/checks.mjs run guard`：exit 0、168件。
- ミューテーション（`journal-core/src` の変更行、accd8548 で）：20個。検出 17、不成立 3、見逃し 0。そのあと `src` は変えていない。
- lint が止めること（accd8548 で）：`item_service.rs` にわざと `chrono::Utc::now()` を入れた。前のコマンドは終了コード 0、後のコマンドは `error: use of a disallowed method` で 101。違反は消した。

## 確かめていないこと

- 時計が先へ飛んだときの、複製の待ち。
- Windows と macOS での clippy（CI が走らせる）。
- シェルのジョブ（journal のPRで CI が走らせる）。
