2026-12-05T16:20:01Z (UTC)

# 報告: #1657 の枝を main c18918691 に合わせ、列 A〜J を名前を付けた例にした(押していない)

- 枝 `test/sync-as-a-simulation`: 手元の先頭 23393364f(416bad73f = main c18918691 のマージ、23393364f = 例と一覧)。origin は 83402bab6 のまま。**押していない。PR も開いていない。**
- 手元の状態: `scratch/1657-not-pushed-yet.patch`(83402bab6 に main c18918691 をマージした上に当てる 1 コミット)。
- PR の本文の案: `scratch/pr-body-1657.md`(`Refs #1657`。proptest の性質テストなど、issue のチェック項目が残るため)。

## 数

- fmt、clippy --all-targets --workspace: 通った。
- sync_sim: 通常 8 件(4.5〜4.9 秒)、`--ignored` 15 件(232 秒)が通った。
- `cargo test --workspace` と `--no-default-features`(`setpriv` で root の権限を外して): lib 230、it 479(26 ignore)、server 83 + 38、ほか全部通った。

## 許した項目(`EXAMPLES`、決まりは丸ごと比べる)

| 例 | 破れる決まり | 許すもの |
|---|---|---|
| D、I | `items:nobody-made-after-an-ordered-move`、`kept:moveto` | ADR 110 決定 1 と 2、#1683 |
| E、F、G、H | `items:nobody-made` | 同上 |
| J | `aside:add`、`kept:add` | #1662(残っている失敗) |
| 書き出した編集が copy に負ける 6 手 | `aside:body` | #1661 |
| A、B、C、種 343 の 13 手 | なし | – |

9 手と touch の 7 手は、「何も破れない」のテスト 2 件に書き換えた。

## main で変わったこと、見つけたもの

- ページの改名・移動と編集の筋書き 2 つで、`aside:body` が出なくなった(#1744 の後)。一覧から外した。
- 乱歩 2500 + 2500 本: 種ごとの結果は、ca10813e で回したときと全部同じ。新しいものは無い。
- **許していないもの(前の main からある。issue は無い)**: 種 924、1527 の `aside:add`(足した項目を、届いたファイルを取り込む前に編集する)。種 1604 の `alike:properties`、`kept:prop`(プロパティの定義が 2 台で違ったまま。27 手)。`KNOWN_TO_WALKS` から `kept:add` と `aside:add` を外したので、`SIM_SEEDS=0..2500` はこの 3 つの種で落ちる。既定の 0..200 と通常の 8 本は通る。

## 掛かる時間と、回すジョブ

- `scripts/checks.mjs` の `journal` ジョブ(`cargo test --workspace`、`cargo test -p journal-core --no-default-features`、CI ではカバレッジの段も)。1 回の `cargo test` に約 4.5〜4.9 秒が足される。フックで約 10 秒、CI で約 15 秒。
- フックにも CI にも入る(通常のテスト)。`#[ignore]` の 15 件と 2500 本の乱歩は手で回す。
- 検証の設定は何も変えていない。
