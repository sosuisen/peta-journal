2026-12-05T18:10:56Z (UTC)

# 報告: 根の直しの前後を直した道具で比べ直した。#1657 の枝は PR を開ける状態

- 枝 `test/sync-as-a-simulation` = b80f48366(main 72af29b54 をマージ、時計の lint の直し入り)。押してある。**PR は開いていない**(このセッションでは開かない取り決め)。
- PR の本文の案: `scratch/pr-body-1657.md`。

## 根の直し(PR #1744)の前後、直した道具で(くわしくは `scratch/spike-1721-walks.md` の「5 回目」)

- 前 = 00966080f、後 = c18918691。2500 + 2500 本を 2 回ずつ。揺れは 0 本。
- **後だけで `kept:*`、`rest`、`alike:*` が破れる種**: `kept:*` が 2 つ、ほかは無い。
  - 2231: 例 I(9 手)。移動が戻り、項目が二重になる。文は残る。ADR 110 の代わり 1。
  - 1488: 違いではない。歩行が別の道を通るだけで、同じ 40 手を前後の版で再生すると、判定は同じ(両方向で確かめた)。
- 例 A〜J、9 手、touch、種 343、6 手: 直す前の道具のときと同じ判定。
- `kept:add` 3 → 0、4 → 1(例 J)。`kept:moveto` 217 → 217、225 → 224。`kept:prop` 233 → 234(種 1488)、249 → 249。
- 2 つめの直しで新しく見えた種(728、782、1607、462、1518、1782)は、根の直しの前も同じ形で破れる。
- `--ignored` の筋書き 15 件: 前でも後でも通る。
- **結論: 「新しく失うものは無い」は、直した道具でも成り立つ。**

## 確かめ(b80f48366)

- `node scripts/checks.mjs run journal`: 通った(fmt、clippy `-D clippy::disallowed_methods`、test --workspace: lib 234、it 488、26 ignore、server 83 + 38、cov、--no-default-features)。`setpriv` で root の権限を外して回した。
- `node scripts/checks.mjs run guard`: 168 件が通った。
- sync_sim: 通常 11 件(約 5 秒)、`--ignored` 15 件(約 225 秒)。
