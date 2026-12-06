2026-12-06 (UTC) — PR #1761 のレビュー指摘 2 件への対応。push 済み: 00ebbe1ca（0976bc7ac の上に 4 コミット、force なし）。本文の下書き `scratch/pr-body-1661.md` を更新。

## 指摘 1: 何も失われないのに `.conflict`

- 赤テストで再現（c8639112e）: `an_item_edited_after_its_move_leaves_no_backup_when_the_other_device_edits_another_item`（両方の順）。
- 提案の `stamp > last_synced` は試したが採らなかった: 動かした端末が動かしたあとに書き出すと `last_synced` が進み、相手の前の日付の編集が再び黙って失われる（テスト `…_also_after_the_move_was_written` が赤。マトリクスの written first の行にあたる）。
- 採った条件（6fcd229a9）: 文が違い、かつファイルの項目の日付が、この端末の `in_file_date`（ファイルが最後にその項目を持っていたときの日付）と違うとき。書き出し前は「相手が触ったか」を正確に見分ける。
- **残る形**: 動かした端末が、文を変えて書き出したあとは `in_file_date` が進むので見分けられない。失わないほうに倒し、何も失われなくても `.conflict` が 1 つ残る。今の形としてテストに書いた（51cd6d374）。レビュアーの手順は書き出し前なので 0 個になる。書き出しを挟むと 1 個残る。直すには、項目がページを出たときの日付を覚える必要がある（スキーマの変更、#1683 と一緒）。これでよいかは判断をお願いします。

## 指摘 2: 「同じ文なら `.conflict` なし」を押さえる

- `a_move_to_another_page_alone_leaves_no_backup_when_the_other_device_edits_another_item`（c8639112e）と、書き出し済みの版 `a_move_to_another_page_that_was_written_leaves_no_backup_for_the_same_text`（00ebbe1ca）。
- マトリクスに「何も失われない行の `.conflict` で落ちる」規則は入れていない: main では走査の順のために、そういう行が多い（走査順の修正で 215 行が減る）ので、今入れると main で落ちる。本文に書いた。

## 変異（`it` 全体で実行。`writing_files` の 4 本は root のための既知の失敗で、数えていない）

| 変異 | 落とすテスト |
|---|---|
| `file_lost` を立てない | 文が残る 3 本＋書き出したあとの今の形 |
| 逆にする | 上＋残さないテスト 2 本＋`lost_content` 4 本＋`item_merge` 1 本 |
| いつも立てる（:407 相当） | 「動かしただけ」「動かしてから文を変えた」 |
| 文が違えばいつも（日付を見ない＝前の版） | 「動かしてから文を変えた」 |
| 日付だけ（文を比べない） | 最初は生き残った → 「動かしただけで書き出し済み」を足して落ちる |

## マトリクス（8 部、tmpfs と ext4）

- 両方とも 8 部通過。前の head 0976bc7ac との差は 0 行（両方）。
- main との差: tmpfs 15 行、ext4 10 行、すべて「良くなった」。`.conflict` の数は変わった行だけで増える（tmpfs: 10 行で +1、5 行で 2 台に +1 ずつ。ext4: 10 行で +1）。ほかの行は main と同じ数。

## 検査

fmt、clippy（workspace、`-D clippy::disallowed_methods`）、`cargo test --workspace`（`it` は 488 本）、`--no-default-features`、guard（169 本）通過。

## していないこと

- ウォークは測り直していない（数字は 0976bc7ac のもの。本文にそう書いた）。必要なら言ってください。
- `docs/folder-sync.md` は変えていない。
- 本文: `Closes #1731`、`Refs #1661`。#1731 の 2 つ目のチェック（#1721 の設計に入れる）は、この PR ではしていないので外したままにした。
