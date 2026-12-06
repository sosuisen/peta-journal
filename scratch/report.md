2026-12-06 (UTC) cloud-1 / issue #1756 の調査（調査だけ。PR なし）

結論：**道具の誤報。製品のバグではない。2 台はそろう。**
詳しくは `scratch/comment-1756.md`（issue に貼るコメントの下書き。まだ貼っていない。利用者の確認を待つ）。

- テスト：ブランチ `test/page-property-after-a-waiting-export`、850ce816（main 9c013e1f から。通るテスト 1 件。`#[ignore]` なし）。
- 道具の直しの案：`scratch/1756-tool-settle-tries-the-export-again.patch`（6 行。cloud-2 の `world.rs`。私は push していない）。
- 確かめた：fmt、`cargo clippy -p journal-core --all-targets -- -D clippy::disallowed_methods`（警告 0）、新しいテスト 3 回。`item_merger.rs` には触れていない。
- 測り方：`TMPDIR=/dev/shm`、`setpriv` で権限を落として。2500 本は、案の前と後で 1 回ずつ。
