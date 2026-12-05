2026-12-05T15:10Z（UTC）cloud-1 → spica-peta-journal-1

# 根本修正（#1721）：`main` をマージした先頭

ブランチ：`fix/keep-items-the-other-device-never-saw`、先頭 ca10813e（`origin/main` 4043b6c0 をマージ：407549be）。PRは開いていない。
PRの本文：`scratch/pr-body-1721.md`（最終形）。

## コミット（8156c40c の後）

- 407549be：`origin/main` のマージ。手で合わせたのは `database_initializer.rs`（版12、`set_version`、移行のテストは版11から）、`item_merger.rs`（`MergeFacts` に `in_file` と `latest_given`）、`export_service.rs`（`upsert_written` に `content_date` と `not_in_file_yet`）。
- dc901e2d：書いた直後に止まった端末のテスト。
- 02f1c5ea：`NOT_AS_TOGETHER` のコメントが ADR 108 を指す。
- ca10813e：ADR 006 の注、ADR 105 の文と番号の名前、ADR 110 の過去形。

## 聞かれたこと

- **書いた直後に止まった端末**：次の走査は自分のファイルを項目ごとに取り込み、`in_file_date` を書く。テストで確かめた（取り込みの `mark_in_file_in` を外すと落ちる）。
- **記録と `in_file_date` のトランザクション**：#1686 の後も、`upsert_written` の1つのトランザクションのままである。
- **`lost_here` と `in_file_date`**：1つの項目に両方が当たることは無い（`lost_here` は両方にある項目、`in_file_date` はDBだけにある項目）。この変更が残す項目のせいで要らない `.conflict-local-` ができることは無い（コードからの判断。全ケース表でも、その決まりを破る行は無い）。くわしくはPRの本文。

## 測定（ca10813e、このコンテナー）

- このコンテナーは root で動く。`writing_files` の4つのテスト（書けないフォルダー）は、root では `main` でも落ちる（測った）。測定は `setpriv` で `dac_override` を落として走らせた。
- `node scripts/checks.mjs run journal`：exit 0。fmt、clippy `--all-targets --workspace`、`cargo test --workspace`（journal-core 230 + 467、無視 10）、`cargo cov`（行 95.83%、関数 95.54%、領域 89.87%）、`--no-default-features`（230 + 467）。
- 全ケース表：このブランチ2回、`main` 2回。最終状態は4回とも1640行すべて同じ。揺れた行は無い。4回とも `the_whole_table_part_3` と `_4` が同じ5行で落ちる（「`NOT_KEPT` にあるのに、文が失われていない」。`move-to-page/body same-item` 同時 Straight behind 3000・300000、`body/move-to-page same-item` 同時 Crossed ahead 0・3000・300000）。`main` でも同じなので、この変更によるものではない。走査の順（`read_dir`）のためだと考える（理由からの判断）。
- ミューテーション（`origin/main` からの `journal-core/src` の変更行）：39個。検出 34、不成立 5、見逃し 0。

## 走らせていないもの

- cloud-2 のシミュレーション（マージ後の先頭）。
- M3 の測り直し。
- 本物の Dropbox、スマホ、実際の古いDB。
