2026-12-05T12:16:59Z (UTC)

# 報告: 複写が戻した項目の id を保つ手当て(ec1a2e53)の確かめ

くわしくは `scratch/spike-1721-walks.md` の「3 回目」。前 = 8156c40c、後 = ec1a2e53。新しい場面は足していない。

- 列 A、B、C、9 手、touch の 7 手、種 343 の 13 手: 前も後も何も破れない。
- **列 D の `kept:moveto` は後で消えた。** 新しい id の項目(`items:nobody-made-after-an-ordered-move`)は残る。
- 編集と削除の順 25 + 384 本: 前後で同じ(`aside:body` 34 本)。
- 2500 + 2500 本: `kept:delete` 0、`rest` 0。`kept:moveto` は 215 → 205、219 → 206。
- **後で失い、前で失わないもの: 編集が 4 列(E、F、G、H)。** いちばん短い E は 7 手: `d0 body w; d1 moveto w a; d1 export; d0 export; d1 up; d0 up; d0 scan`。前は項目が二重になって編集が残る(`items:nobody-made`)。後は項目が id を保って移り、編集が控えなしで負ける(`aside:body`)。undo は使わない。5 回ずつ再生して同じ。
- PR #1711 が入ると控えができるかは確かめられなかった: 2 つの枝を手元で重ねると、`database_initializer.rs` が衝突し、`item_merger.rs` は自動で混ざった結果が組めない。
- 歩行に undo は無い。cloud-1 の形には届かない。

## 止めているもの

- PR #1711 は 630c2a236 を押した(1 回)。マージは開発者。
- #1657 の PR は開いていない。#1711 が入ったら `test/sync-as-a-simulation` を 1 回直す。

## 道具の限り

- 雲の模型: 先に送ったほうが勝ち、後のほうが conflicted copy になる。本物の Dropbox では確かめていない。
- 同じ版を 2 回回すと `aside:body` が違う種が 3〜6 本ある。比べから外し、残りは 1 つずつ再生した。
- 3 台以上、`SIM_PAGES=1` は回していない。
