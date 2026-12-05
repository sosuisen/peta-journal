2026-12-05T17:08:25Z (UTC)

# 報告: #1755 は道具の誤報だった。時計の lint(#1681)への備え

## #1755(種 924、1527 の `aside:add`)

- **製品の問題ではない。`sync_sim` の検査の誤りによる誤報。** くわしくは `scratch/comment-1755.md`(issue へのコメントの案。GitHub へは書いていない)。
- 「無い」と言われたのは、足したときの文。それは、取り込んだあとの編集(`d1 body new1`)で置き換わっただけ。
- 原因: 道具が断った変更(`d1 add a 1`)を「同じ変更が 2 回された」に数えていた。`world.rs` の 2 行を直した。
- 直したあと: 7 手は何も破れない。2500 + 2500 本で変わったのは、`aside:add` の 924、1527、1209 と、`aside:body` の 144、1915、1750、1868 が消えたことだけ。例 A〜J、通常 8 件、`--ignored` 15 件は同じ。

## #1681(時計の lint)

- `tests/it/sync_sim/` で時計を直に読むのは `drive.rs` の 2 か所(`Instant::now`、回した時間を報告に書くため)。1 つの関数 `stopwatch` にまとめ、理由を付けた `#[allow(clippy::disallowed_methods)]` を 1 か所に付ける直しを用意した: `scratch/1657-ready-for-1681.patch`(枝には入れていない)。
- PR #1681 の `clippy.toml` を `CLIPPY_CONF_DIR` で当てて確かめた: 直しのあと、`sync_sim/` に指摘は無い。
- `item_merge.rs` の `SystemTime::now` は main のもので、#1681 が直している。

## 枝

- `test/sync-as-a-simulation`: 23393364f の上に、#1755 の直しのコミットが 1 つ。
