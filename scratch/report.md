2026-12-05 (UTC) cloud-1 / PR #1720 review fixes pushed

- ブランチ `test/sync-matrix-answers-and-keeps`：先頭 73537a06（push 済み、force なし。利用者が確認した）。下書きのまま。本文は `scratch/pr-body-1720.md` に更新した。
- コミット：99aeec95（main のマージ、#1757 と #1758 を含む）、95d2fa97（Red：4件が落ちる）、295d0998（Green）、73537a06（パターンの書き方だけ）。変わるファイルは `sync_matrix.rs` だけ。
- 1. `mark_of` を `later_kept` に置きかえた。項目の削除（x、y、z、w）、ページの中の移動、別のページへの移動、定義、ページの削除も見る。見ないのは、カードの削除、Aが足した項目の削除、Bができなかった変更。先頭のコメントもそう書いた。
- `LATER_NOT_KEPT` に足した4件（10 → 14）：
  - `body/move-to-page same-item`、先に書かない、Bが進みなら残る（#1683、ADR 110 の決定1、2）
  - `body/move-to-page same-item`、先に書く、同上
  - `body/delete-page same-page`、先に書かない、ずれに関係なく残らない
  - `body/delete-page same-page`、先に書く、同上
- 新しく見つかったこと：順番あり Crossed で、Bが消したページが戻る（10行。2台とも `a[x,y-E1,z-EU]`）。Aの別の項目の編集のファイルがあとから届き、Bが新しいページとして取り込む。`docs/folder-sync-journeys.md` ジャーニー2 ステップ10の「編集を優先する」に当たると読んで、理由と一緒に一覧に入れた。開発者の判断が要るかは、管理側で見てほしい。
- 2. 答えで外す文は、項目の文とまるごと同じときだけ（`answered.contains(text)`）。単体テストあり。
- 3. `LATER_NOT_KEPT` のコメントを ADR 108 に直した。
- 測定（このコンテナー、295d0998）：fmt 通る。clippy `-D clippy::disallowed_methods` 通る（73537a06 でも）。`--test it` 485 通過、無視 10。行列 6/8、落ちるのは main と同じ5行だけ。73537a06 では行列を走らせ直していない（`cargo test` の分 11件は通る）。
