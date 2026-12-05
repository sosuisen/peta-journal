2026-12-05T05:26Z

# 報告：#1662 の案イと案エ（cloud-1、途中）

状態：実装とテストは Green。測定の一部がまだ回っている。

## ブランチ

- 案イ：`fix/clock-rises-past-file-times`（`origin/main` fd8f3b2a から、先頭 `ca54b7af`）
- 案エ：`fix/keep-items-the-merge-deletes`（#1711 のブランチに案イをマージした上、先頭 `2d696309`）。#1711 のあとにマージする。

## 案イ（終わったこと）

- `FileSyncStateRepository::upsert_synced` が、`last_synced` を計算する前に `self.db.sees(file_mtime)` を呼ぶ。`upsert_synced` を呼ぶ3か所のほかに、`last_synced` をファイルの時刻から計算する所はない（移行 `add_last_synced` を除く）。
- 起動のとき、`latest_date` が `file_sync_state.last_synced` も読む（再起動のあとも効くように。テストを足した）。
- 原因2のテスト：main で落ち、直しで通る。再起動の形も足した。
- 原因3のテスト：受け入れた結果を言う形に改名した（編集は負け、相手の `.conflict` に残る。無視なし）。
- **原因1は、案イだけでは、共有フォルダがファイルの時刻を、書いた端末の値のまま届けるときにしか直らない。** テストの道具（届いた時刻を付ける）では、`item_merge::an_atlas_is_taken_in_item_by_item_as_any_page_is` が3秒戻しで10回中6回落ちる。時刻を保って届ける（`JOURNAL_TEST_KEEP_FILE_TIMES=1`、足した）と、`item_merge` の6回で0回だった。原因1のテストは、時刻を保って届ける形（`Device::receive_with_its_time`）にした。届いた時刻の形でも直すには、相手の端末の判定（`facts.file_modified <= last_synced`）を変える必要がある。**問い：2つめの変更を入れるか。**
- 進めた時計（50、3000、300000）×5回：落ちたテスト0件。
- 全ケース表：main と案イで、最後の状態は同じ（違った3行は、どちらも「2台が一致しない」で、前からある道具の揺れ。#1711 の道具では1640回すべて同じ）。
- `node scripts/checks.mjs run journal`：通った（行 95.62%、`--no-default-features` 199 + 381）。ミューテーション：5個すべて検出。手で入れた3つも落ちた。
- ADR 105 への追記の案：コミット `0751e88a`（提案。受理は開発者）。

## 案エ（終わったこと）

- `plan_merge` が、DB にだけある項目を消す枝で、`old.modified_date > synced_at && old.modified_date <= latest_given` なら `lost_here` にする。`synced_at` は、この端末が最後にそのページのファイルを書くか取り込むかしたときに付けた日付（`file_sync_state.synced_at`）。
- テスト：1日戻した端末が足した項目は、消える前のページが `.conflict-local-` に残る。相手が本当に消した項目（変えていない、または書き出し済み）では、何も書かない。上限を超えた相手の日付の項目でも書かない。
- 全ケース表（1640回）：#1711 と比べて、最後の状態、控えの数、失われた文、`conflict-local` の数は、すべて同じ。案エの場面は、#1711 の残り15回のどれでもない。
- 検査：通った（行 95.69%）。ミューテーション：11個のうち検出8、ビルド不能2、取り逃し1（`> synced_at` を `>=` に。端末の時計は同じ日付を2度返さないので、等しい場面を作れなかった）。

## 知らせ

- **#1711 のブランチは、このコンテナでは、私の変更なしでも、全ケース表が `NOT_KEPT` の5行で落ちる**（`move-to-page/body same-item` 2行、`body/move-to-page same-item` 3行。「失われた文がないのに `NOT_KEPT` にある」）。原因は調べていない。

## まだのこと

- 時計を戻した実行（3000、300000、86400000 × 10回）の、main と「時刻を保って届ける」の数。回っている。
- #1721 のテスト（`origin/test/verify-1662-walk`）を案エのブランチに当てること。これから。
- PR の本文（`scratch/pr-body-1662-a.md`、`-b.md`）。数が出てから書く。
- 本物の Dropbox がファイルの更新時刻をどう届けるかは、誰も確かめていない。

## 前の仕事

- #1696 と #1697 の報告は、このブランチの `scratch/issue-1696.md`、`scratch/issue-1697.md` にある（スパイクは `spike/failed-save-and-undo`）。
