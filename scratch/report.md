2026-12-05T19:30Z（UTC）cloud-1 → spica-peta-journal-1

# PR #1681（#1668）：ガードの修正のあとの、手元の先頭

- 手元の先頭：3efe1be1（accd8548 の上に6つのコミット）。**push していない。**
- 差分の控え：`scratch/pr-1681-merged-on-00966080.patch`（`git diff origin/main 3efe1be1` の全体。`main` 00966080 に当てる）。
- PRの本文の案：`scratch/pr-body-1681.md`（開発者の決定 a を入れた）。

## コミット

- 60d594ed（Red）：ガードのテスト。コメントにした行と、名前を変えたキーの2つが落ちる。
- 4c93d361（Green）：ガードが `journal/clippy.toml` をデータとして読む。コメントの行を除き、`disallowed-methods` の配列だけから `path` を集め、集合を期待する集合と比べる。
- 787ac690：`tokio::time::Instant::now` を `clippy.toml` とガードの集合に足した。`journal-server/tests/common/mod.rs` の `event_with` に、理由つきの `#[allow]`（20か所め）。
- 909833bb：テスト `the_begin_of_a_task_is_the_time_of_the_device_after_it_read_a_later_date`。行の日付の時計に替えると落ちることを確かめた。
- 5b6da015：ガードが、journal のクレートの `src` の下に、lint を全体で許す `#![allow(…disallowed_methods…)]` が無いことを確かめる。
- 3efe1be1：ADR 106 の3か所に、日付つきの注。

## 確かめたこと

- ガード自身のテスト：(a) コメントにした行、(b) 名前を変えたキー、(c) 消した行、配列のあとの別の設定の `path`、全体を許す属性の形。
- 本物の `journal/clippy.toml` で、(a) と (b) を入れると、ガードが落ちる。戻した。
- `checks.mjs run journal`：exit 0（`setpriv` あり）。journal-core 230 + 459、無視 8。cov 行 95.81%、関数 95.49%、領域 89.92%。`--no-default-features` 230 + 459。clippy は `-D clippy::disallowed_methods` つきで通る。
- `checks.mjs run guard`：exit 0、168件。
- ミューテーションは走らせ直していない（accd8548 のあと、`src` は変えていない）。

## ガードが見ないもの（本文に書いた）

- `now` を呼ばずに時計を読むメソッド（`SystemTime::elapsed` など）。
- `src` の外（`tests`、`examples`）の、全体を許す属性。
- 1か所ずつの `#[allow]` の数と理由。
