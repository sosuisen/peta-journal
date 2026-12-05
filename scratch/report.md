2026-12-05 09:20 UTC — cloud-1：#1721 をマージできる形にした（PRは開いていない）

## ブランチ

| ブランチ | 先頭 | 中身 |
|---|---|---|
| `fix/keep-items-the-other-device-never-saw` | a436e5c4 | 根本修正（`in_file_date`、規則(i)、移行、テスト）。`origin/main` 77c10108 から。案イもスキャンの順も入っていない |
| `fix/scan-takes-the-page-file-before-its-copies` | 66144e95 | スキャンの順だけ。PRなし |
| `docs/adr-110-a-device-remembers-the-items-the-page-file-held` | 8117b2e2 | ADR 110（Proposed） |
| `fix/clock-rises-past-file-times` | bfba5f37 | 案イ。触っていない |
| `fix/keep-items-the-merge-deletes` | 050c79c3 | 案エ。やめた。消していない |

## 書いたもの（`claude/report-cloud-1` の `scratch/`）

- `pr-body-1721.md`：根本修正のPR本文。
- `pr-body-adr-110.md`：ADR 110 のPR本文。
- `scan-order-1721.md`：スキャンの順が変える25行（20行は良くなる、5行は #1683 の形が #1731 の形になる。この5行は #1711 の NOT_KEPT の5行と同じ）。
- `list-d-1721.md`：リストDの決着。
- `design-1721.md`：追記あり。

## 答え

- **根本修正のブランチの下に案イは要るか**：要らない。このブランチは `origin/main` だけから作り、測定はすべて案イなしである。案イは原因1のために別に残る。両方を入れるときは、`upsert_written` にも `self.db.sees(file_mtime)` が要る（PR本文の「マージの注意」）。
- **移行の番号**：`MIGRATIONS` の中の位置だけが決める。#1698 と #1711 の後ろに置き直すだけでよい。テストは数を直接書いていない。
- **リストD**：費用である（別メッセージで報告済み）。テストと ADR 110 に書いた。

## 測ったこと（くわしくは `pr-body-1721.md`）

- `checks.mjs run journal`（fmt、clippy、test --workspace、cov、--no-default-features）：exit 0。行のカバレッジ 95.63%。2a8f1fd6 で。
- 先頭 a436e5c4 で `cargo test -p journal-core`：216 + 409 通る、無視 10。fmt、clippy 通る。
- ミューテーション：39個、検出 33、不成立 5、見逃し 1（テストを足した。全体は走らせ直していない）。
- 全ケース表：このブランチ2回と変更前2回。最終状態は `main` と同じ。違った のべ3行は、変更前の側の「2台が一致しない」の揺れ。消した項目は戻らない。
- M3：はじめての書き出し 22 ms → 26 ms（スパイクで測った数。このブランチでは測り直していない）。

## 測っていない、または理由だけのこと

- M4、M6（指示どおり）。#1731 と #1683 は扱っていない。#1740（スマホ）は直らない（理由からの判断）。
- 66144e95 そのものでのマトリックス（25行は、`main` + 案イ + 並べ替えの木で測った）。
- 本物の Dropbox、スマホ、実際の古いDBでの移行。
- リストDのあと、元のIDへのトランスクルージョンがどうなるか。
- 先頭 a436e5c4 での `checks.mjs` 全体とミューテーション全体（2a8f1fd6 のあとは、テスト2つと文書1行だけを足した）。

## 残っていること

- 案イのブランチの ADR 105 への追記（提案）は、原因2が残る前提の文のままである。レビュー済みのブランチなので触っていない。ADR 110 を受理するなら書き直す。
- ADR 110 の PR本文と根本修正のPR本文は、レビュー待ち。PRは開いていない。
