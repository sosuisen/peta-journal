2026-12-05T13:35:13Z (UTC)

# 報告: test/sync-as-a-simulation に main(#1711 入り)をマージした

- 枝の先頭: 83402bab6(68f6e8785 = main 4043b6c0e のマージ、83402bab6 = 一覧の直し)。**押したのは 2 回**: 止まるときのフックが、コミットしていない変更を押すよう求めたため。PR は開いていない。
- `scratch/pr-body-1657.md` を直した。

## #1711 で一覧が変わったところ

- 変わったのは 1 つ: 編集と項目の削除(384 走)が、`aside:body` 34 走 → 何も破れない。一覧から外した。
- **2 台が同じ項目を編集し、先の編集が負ける形は、まだ控えができない。** 578 走のうち 8 走。いちばん短い 6 手: `d0 body y; d0 write; d1 body y; d1 write; d0 down docs/d/a (d1's conflicted copy 2026-11-05).md; d0 scan`。d0 の編集はファイルに書き出してあり、`item_merger.rs` の決まり(前の同期のあとで変えた項目だけを控えに残す)に当たらない。そのあと d0 が勝った中身でファイルを書き直すので、d0 の編集はどこにも無くなる。
- 乱歩 2500 本: `aside:body` 237 → 102、251 → 106。`aside:prop` 192 → 184、219 → 211。ほかは同じ。main を 2 回回して、揺れは 0 本だった。
- 列 E、F、G、H は、main では `items:nobody-made` だけ(編集は残る)。列 D は `items:nobody-made-after-an-ordered-move` だけ。A、B、C は何も破れない。9 手、touch、種 343 は #1721 のまま。

## 確かめたこと

- fmt、clippy --all-targets --workspace: 通った。
- sync_sim: 通常 7 件、`--ignored` 15 件が通った。
- `cargo test --workspace` と `--no-default-features`: main の `writing_files` の 4 件が落ちる(モード 0o555 のフォルダ。このコンテナは root なので書ける)。ほかは通った(lib 226、it 454、server 83 + 38)。

## 次

- cloud-1 の `fix/keep-items-the-other-device-never-saw`(main とマージしたもの)を待つ。main の種ごとの一覧(2 回分)は取ってある。
