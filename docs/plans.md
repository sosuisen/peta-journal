2026-11-23 ギア5速：テストもコードもAIが書く。人間は仕様書やADRを作成するだけで、コードレビューはしない
2026-10-31 ギア5速：テストもコードもAIが書く。人間は仕様書やADRを作成するだけで、コードレビューはしない

# plans

## #1409 ページ自身の日付の行の型をcoreが決める

- [ ] core: `created`と`modified`の行の`value_type`は、定義がなくても`datetime`である
- [ ] outliner-emacs: `datetime_keys`は`value_type`だけを読む（`removable`を見ない）
