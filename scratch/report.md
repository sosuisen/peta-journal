2026-12-05 (UTC) — #1661 の小さい修正: 1〜5 完了。悪化なし。

ブランチ `fix/move-and-edit-in-any-scan-order` を push: 0976bc7ac（main a2f15d0ac から 4 コミット）。PR なし。本文の下書きは `scratch/pr-body-1661.md`。

## 1. 修正（24a208f50）

`item_merger.rs`: `read_file_items` が、別のページにある同じ id の項目を覚え、文が違えば `FileItem::differs_on_another_page` を立てる。`plan_merge` の「落とす」腕は、それが立っていれば `file_lost` を立てる。取り込みはそのファイルを `.conflict` として残す。

`existing` ループ（ファイルに無い項目を落とす）: 編集した端末は自分の編集済みの項目をここで落とすが、それは自分のファイルを書いたあとだけで、そのファイルは動かした端末に届いて、上の修正で `.conflict` に残る。ここで別に失われる文は見つからなかったので、変えていない。

## 2. テスト（fd083c93f、7 本、すべて緑）

- 損失の 2 本: 緑。終わりは `a[x,z] | b[w,y]`、文は動かした端末の `.conflict`。
- 編集が新しい 2 本: 今の形 `a[x,y edited,z] | b[w,y]`（ADR 110 決定 1・2）を述べる。
- 順序つき・b.md 先: 今の形（`Item not found` で断られる、#1661・#1683）を述べる。編集が通るようになると落ちる。
- 順序つき・a.md 先: 編集が通り `b[w,y edited]`。
- 手で行を別ページのファイルに写す: 新しい項目になり `.conflict` なし（同じ文・違う文）。既存の `a_line_with_the_id_of_an_item_of_another_page_leaves_that_item_alone` も緑のまま。
- `#[ignore]` は使っていない。

## 3. マトリクス（8 部、tmpfs と ext4、main と比較）

- 変わった行: tmpfs 15、ext4 10。すべて「良くなった」（lost が `(印, false)` → `(印, true)`、`.conflict` が 1 つ増える、最終状態は同じ）。同じ 0、悪くなった 0。
  - `body/move-to-page same-item` 同時: not written・Straight・ahead ×3、written・Straight・ahead ×3、written・Crossed・ahead ×3（最後の 3 行は tmpfs だけ。main の ext4 ではもともと損失なし）
  - `move-to-page/body same-item` 同時: not written・Crossed・behind ×2、written・Crossed・behind ×2、written・Straight・behind ×2（最後の 2 行は tmpfs だけ。同上）
- `NOT_KEPT` の 6 項目すべてが文を残すようになったので、リストと `is_not_kept` を外した（0976bc7ac）。外したあと、tmpfs も ext4 も 8 部とも通過。main の ext4 で落ちていた 5 行もこのブランチでは通る（項目が 2 つの形のままで、損失なし）。
- 注意: この 5 行は、tmpfs と ext4 でまだ形が違う（tmpfs: 項目 1 つ＋`.conflict`、ext4: 項目 2 つ）。走査順のブランチで揃う見込み。

## 4. ウォーク（道具 9b1a483f7、種 0..2500、plain と jumps、各 2 回。2 回の差なし）

| 規則 | plain 前→後 | jumps 前→後 |
|---|---|---|
| `aside:body` | 61 → 29 | 65 → 35 |
| `aside:prop` | 185 → 183 | 211 → 208 |
| ほか | 変化なし | 変化なし |

修正後だけで破れる種: なし（全規則）。道具の通常テスト 11 本は修正後の木でも緑。

## 5. 検査

fmt、clippy（workspace、`-D clippy::disallowed_methods`）、`cargo test --workspace`（setpriv）、`--no-default-features`、`checks.mjs run guard`（169 本）すべて通過。

## 次

マージ後、走査順のブランチに main をマージして C を両ファイルシステムでやり直し、D へ。
