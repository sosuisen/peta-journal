# fix(journal): ファイルの更新時刻も、時計が読んだ日付にする（#1662 案イ）

Refs #1662

ブランチ：`fix/clock-rises-past-file-times`（`origin/main` fd8f3b2a から）

## 何を変えたか

- `FileSyncStateRepository::upsert_synced` が、`last_synced` を計算する前に `self.db.sees(file_mtime)` を呼ぶ。時計を戻した端末がこのあと付ける日付は、`last_synced` より後になる。上限（今 + 10分）は `RisingClock::sees` のものがそのまま効く。
- `last_synced` をファイルの時刻から計算する所は、`upsert_synced`（呼ぶ所は3つ）だけだった。移行 `add_last_synced` は除く。
- 起動のとき、`database_initializer::latest_date` が `file_sync_state.last_synced` も読む。再起動のあとも効く。
- テストの道具：`Device::receive_with_its_time`、`deliver` が `JOURNAL_TEST_KEEP_FILE_TIMES=1` を見る（ファイルを、書いた端末の更新時刻のまま届ける）。
- ADR 105 への追記は**提案**で、別のコミット（`0751e88a`、`bfba5f37`）にある。受理は開発者が決める。このブランチの追記は、案イだけで正しいことだけを言う（案エの `.conflict-local-` の文は、案エのブランチにある）。追記した表の行は、#1682 の行とは別の行である。

## テスト（`tests/it/clock_set_back.rs`、無視なし）

- 原因2：main で落ち、この変更で通る。再起動の形も足した。
- 原因1：ファイルを書いた端末の時刻のまま届ける形にした（下の「問い」）。変更なしでは5回中5回落ち、変更ありでは30回で0回。
- 原因1の残りの形（`the_file_of_a_device_with_its_clock_set_back_makes_no_backup_when_files_are_dated_at_their_arrival`、`#[ignore = "#1662: …"]`、正しい結果を主張する）：ファイルに届いた時刻が付き、A の書き出しと B の取り込みの間に 30 ms あると、B は `Conflict` を返し、要らない `.conflict-remote-` を作る。中身は失われない。無視を外すと5回中5回落ちる。
- 原因3：受け入れた結果を言う名前に変えた（1日戻して再起動した端末の編集は負け、控えに残る）。
- 30 ms の待ちは1つだけで、#1657 を指すコメントを付けた。待ちは足していない。

## 測定（10回のうち落ちた回数。ほかのビルドで CPU が混んでいる中で測った）

時計を戻した実行（`JOURNAL_TEST_A_BACK_MILLIS`）：

| テスト | 戻し | main | 案イ（届いた時刻） | 案イ（書いた端末の時刻） |
|---|---|---|---|---|
| `item_merge::an_atlas_is_taken_in_item_by_item_as_any_page_is` | 3秒 | 4 | 6 | 0 |
| `…edits_of_different_items_on_two_devices_are_both_kept` | 3秒 | 5 | 0 | 0 |
| `…items_with_the_same_index_end_in_the_order_of_their_ids…` | 3秒 | 5 | 0 | 0 |
| `…an_item_deleted_on_the_other_device…stays_gone…` | 3秒 | 0 | 1 | 0 |
| atlas | 5分 | 3 | 4 | 0 |
| stays_gone | 5分 | 2 | 0 | 0 |
| both_kept | 5分 | 4 | 0 | 0 |
| same_index | 5分 | 1 | 0 | 0 |
| `callout_migration::the_file_of_a_device_that_started_the_new_server_later_changes_no_callout_here` | 1日 | 10 | 9 | 10 |
| atlas | 1日 | 5 | 5 | 6 |
| stays_gone | 1日 | 3 | 3 | 1 |
| both_kept | 1日 | 3 | 5 | 4 |
| same_index | 1日 | 3 | 2 | 2 |

- 1日戻しは上限（10分）の外なので、直らない。これは決めたとおり（原因3と同じ理由）。
- 進めた時計（`JOURNAL_TEST_A_AHEAD_MILLIS` = 50、3000、300000、各5回）：落ちたテストは0件。
- 全ケース表（656通り）：main と比べて、最後の状態は同じ。違った3行はどちらの側も「2台が一致しない」で、main の道具の揺れ（#1711 のブランチで直っている）。#1711 の道具では1640回すべて同じ。
- #1721 の5つのテスト（`origin/test/verify-1662-walk`）：この変更で結果は1つも変わらない。

### atlas の数の再現

上の表の「案イ（届いた時刻）」の atlas は、レビューした端末では再現しなかった（3秒と5分で10回中0回）。このコンテナでは、ほかの負荷がないときにも再現する。

```bash
cd journal
JOURNAL_TEST_A_BACK_MILLIS=3000 cargo test -p journal-core --test it item_merge::
```

ブランチの先頭 `ca54b7af` で、3秒と5分を各10回、合わせて20回のうち7回落ちた（どれも `an_atlas_is_taken_in_item_by_item_as_any_page_is`、うち1回は stays_gone も）。このテストは待ちを入れないので、A がファイルを書いた時刻と B に届いた時刻が同じミリ秒になるかどうかで結果が変わる。端末の速さとファイルシステムによる。待ちを入れて必ず起こす形が、上の無視したテストである。

## 問い：原因1に2つめの変更を入れるか

案イだけで原因1が消えるのは、共有フォルダがファイルを、**書いた端末の更新時刻のまま**届けるときだけ。届いた時刻を付けるフォルダでは、相手の端末の `last_synced` が、書いた端末が見た時刻より後になり、相手の判定（`facts.file_modified <= last_synced`）が手で直したファイルと見る。上の表の「届いた時刻」の列の atlas がそれ。直すには、相手の端末の判定を変える（たとえば、最後に同期した内容の日付と比べる。保存する値が1つ要る）。入れるかどうかを決めてほしい。

## 日付が先に進む最悪の場合

時計が上がるのはファイルの時刻までで、上限は今 + 10分。ファイルの時刻はファイルシステムが付けるもので、上がった時計から来ないので、2台が互いに押し上げ続けることはない。上限を超えた時刻は読まない（テスト `the_clock_follows_the_time_of_a_file_up_to_the_limit_and_no_further`、`a_start_takes_a_last_sync_at_the_limit_and_leaves_out_one_past_it`）。その場合は原因2が残る。

## 検査

- `node scripts/checks.mjs run journal`（fmt、clippy、`cargo test --workspace`、`--no-default-features`、`cargo cov`）：通った。行 95.62%。
- ミューテーション（変えた行）：5個すべて検出。手で入れた3つも落ちた。

## 見つけたこと（この変更の外。直していない）

項目を足したあと、書き出す前に、ページのファイルの更新時刻だけが変わる（中身は同じ）と、足した項目は相手の次のファイルで消える。時計のずれがなくても起きる。取り込みの「自分が書いたファイル」の枝が `upsert_synced` を呼び、`last_synced` が足した項目の日付より後になるからである。このブランチで1回測った（`bodies=["x", "z"]`、`.conflict` なし）。main では測っていない（この枝は main と同じコードである）。

## 確かめていないこと

- **本物の Dropbox が、ファイルの更新時刻を、書いた端末が付けた値のまま届けるかどうかは、誰も確かめていない。** 上の問いの重さはこれで決まる。
- 測定は、このクラウドのコンテナ1台だけ。実機でも、ほかの OS でも走らせていない。
- 「書いた端末の時刻」の1日戻しの1回目には、誤って置いた #1721 のテストファイルが入っていた（そのテスト1件が余分に落ちた。ほかの数には入れていない）。
