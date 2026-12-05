2026-12-05 (UTC) cloud-1 / PR #1720 pushed

- ブランチ `test/sync-matrix-answers-and-keeps`：先頭 b2ac6fa1（push 済み、force なし。利用者が確認した）。PR は下書きのまま。本文は `scratch/pr-body-1720.md` の内容に更新した。
- コミット：6c6e5334（main 72af29b5 のマージ）、b7fe89ac（Red：テスト4件が落ちる）、b2ac6fa1（Green）。変わるファイルは `sync_matrix.rs` だけ。
- 反映：検査の条件として書いた（`lost_and_deleted_by_answer`）。答えがページを消す直前に、そのページの項目が持っていた文だけを、失われた文から外す。例外の一覧も、`second_is_of_the_text_of_first` も変えていない。
- 代わりの期待：そういう行では、2台が同じ、どちらにもページ無し、`.conflict` 無し。
- 測定（このコンテナー）：fmt 通る。`cargo clippy --all-targets --workspace -- -D clippy::disallowed_methods` 通る。`cargo test -p journal-core --test it` 481 通過、無視 10。行列 6/8（落ちるのは part_3、part_4 の5行で、main と同じコンテナーだけの行）。新しい条件が当たるのは、ちょうど20行（一時の出力で数えた。コミットしていない）。
- 確かめていない：「戻す」の答え、スマホ（決定に含まない）、本物のDropboxの編集と削除の衝突、spica と CI の行列。
