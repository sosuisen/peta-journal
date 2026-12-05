2026-12-05T05:26:01Z (UTC)

# 報告: 候補 1、候補 5、決定 4 のブランチでの結果

- `scratch/moved-item-new-id.md`: 候補 1。今ある 2 台の道具でテストにした(`test/sync-as-a-simulation` `1433d930d`、`item_merge.rs`、1 件は `#[ignore]` の知られた失敗)。id が変わると transclusion が黙って切れる。書き戻しで、移した本人の端末でも切れる。原因 `item_merger.rs:327-343`。直し方の案あり(実装していない)。
- `scratch/tag-page-left.md`: 候補 5 の終わりの状態と、受け入れるか直すかの 2 案。
- `scratch/1662-walk.md` の追記: 決定 4 のブランチ(PR #1711)でも、9 手・種 343・候補 6 は変わらない。イとエのブランチは origin にまだ無い。
- 候補 4 は「本物の Dropbox の名前は確かめていない」のまま。
- テストのコメントの ADR 107 を ADR 108 に変えた。
