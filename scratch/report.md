2026-12-06 (UTC) — 走査順の修正: ステップ 2（マトリクス）は悪化なし。ステップ 3（ウォーク）で、ブランチだけで文が失われる事象列を 5 つ見つけたので、ここで止めて報告する。ステップ 4・5 は未着手。

手元の head: 003fa6077（da5f67f25 + main 2ec4320d4 のマージ、衝突なし）。**まだ push していない**。

## 2. マトリクス（8 部、1640 行、main 2ec4320d4 と比較、tmpfs と ext4）

| | tmpfs | ext4 |
|---|---|---|
| main | 8 部通過 | 8 部通過 |
| ブランチ | 8 部通過 | 8 部通過 |

- ブランチの tmpfs と ext4 の差: **0 行**。main は 47 行違う。期待値は変えていない。
- main → ブランチで変わる行（一覧: `scratch/scan-order-matrix-tmpfs.txt`、`scratch/scan-order-matrix-ext4.txt`）:

| 変化 | tmpfs | ext4 | 判定 |
|---|---|---|---|
| `.conflict` が 1 つ減るだけ（最終状態は同じ、損失なし） | 220 | 180 | 同じ（※下のウォークの結果を見ると、手放しで「良い」とは言えない） |
| `delete/delete same-item` 同時: 残っていた conflicted copy 1→0 | 5 | 3 | 良くなった |
| `body/move-to-page`・`move-to-page/body` 同時: ページ a の重複（`y-E, y-E`）が 1 つに | 5 | 0 | 良くなった |
| `move-to-page/body same-item` 順序つき 20 行: 2 台目の編集が断られなくなる（`b[w,y]` → `b[w,y-E2]`） | 20 | 20 | 良くなった |
| 下の 5 行 | 0 | 5 | 形が変わる。損失なし |

- ext4 の 5 行（`body/move-to-page same-item` 同時・written first・Crossed・ahead ×3、`move-to-page/body same-item` 同時・written first・Straight・behind ×2）: main の ext4 では `a[x,y-E,z] | b[w,y]`（項目が 2 つ、lost なし）。ブランチでは `a[x,z] | b[w,y]`、lost `(印, true)`、`.conflict` +1。**確認: #1761 のおかげで、文は `.conflict` に残る**。黙って失われる行は無い。main の tmpfs とは同じ形。
- 新しく破れる規則なし、新しい損失なし。

## 3. ウォーク（道具 9b1a483f7 + main 2ec4320d4 と、道具 + 003fa6077。種 0..2500、plain と jumps、各 2 回。2 回の差なし）

走査の順が変わると、ウォークの道筋そのものが変わる（ウォークは端末の状態から次の事象を選ぶ）。変わった種は plain 217、jumps 236。

| 規則 | plain 前→後 | jumps 前→後 |
|---|---|---|
| `aside:body` | 29 → 36 | 35 → 38 |
| `aside:prop` | 183 → 185 | 208 → 208 |
| `aside:tag` | 15 → 14 | 26 → 24 |
| `aside:add` / `kept:add` | 0 → 0 | 1 → 0 |
| `items:nobody-made` | 136 → 143 | 132 → 135 |
| `items:nobody-made-after-an-ordered-move` | 273 → 250 | 269 → 236 |
| `kept:moveto` | 217 → 184 | 224 → 181 |
| `kept:prop` | 234 → 235 | 249 → 248 |
| `kept:tag` | 141 → 138 | 120 → 117 |
| `alike:pages` / `asked:page-still-here:tag` | 208 → 211 | 177 → 184 |
| `alike:properties` | 1 → 0 | 1 → 0 |
| 何かを破る種 | 816 → 808 | 835 → 814 |

- 種 1604（#1756）: `alike:properties`, `kept:prop` → 何も破らない（plain も jumps も）。道筋が変わっただけかどうかは確かめていない。
- 道具の例（`lists.txt` の 14 本を 4 通りで再生）: ブランチでは tmpfs と ext4 で**全部同じ**。G・H・I・J はブランチでは何も破らない（main: G は tmpfs だけ `items:nobody-made`、H は両方 `items:nobody-made`、I は両方 `items:nobody-made-after-an-ordered-move`,`kept:moveto`、J は両方 `aside:add`,`kept:add`）。A〜F とほかは変化なし。#1759 の `EXAMPLES` の G・H・I・J の期待は、この修正が入ると変える必要がある（道具の通常テストがブランチで落ちるのはこのため）。

### 修正後だけで破れる種を、同じ事象列で確かめた（損失の規則のみ、56 件）

方法: ブランチでその種の最短の事象列を出し、同じ事象列を main（tmpfs と ext4）で再生する。結果は `scratch/scan-order-walk-checks.txt`。

- 43 件: main でも同じ規則を破る（道筋が変わっただけ。既知の形）。
- 6 件: `items:nobody-made` が main の tmpfs か ext4 の片方でだけ破れる（main でも順によって起きる形）。
- **5 つの事象列（7 件）: ブランチだけで `aside:body`。main は tmpfs でも ext4 でも何も破らない。**

```
584 (plain, jumps)  d0 body z; d0 export; d0 up; d1 body y; d1 export; d1 up; d0 first y; d1 scan
678 (plain)         d0 body x; d0 export; d0 up; d1 body y; d1 export; d0 first y; d1 up; d1 scan
1991 (plain, jumps) d0 body x; d1 body z; d0 export; d0 up; d1 export; d1 up; d0 body z; d1 scan
952 (jumps)         d1 tag a; d1 clock 8000; d0 add a 1; d1 export; d1 up; d0 export; d0 up; d1 body z; d1 export; d0 scan; d0 body z; d1 up; d0 down docs/d/a.md
1126 (jumps)        d1 add b 1; d1 export; d1 up; d0 down docs/d/b.md; d0 take docs/d/b.md; d0 moveto x b; d0 export; d1 body new1; d1 export; d0 body new1; d0 up; d1 up; d1 scan
```

### 584 を `SIM_PRINT=1` で見た（ほかの 4 つは事象列を読んだだけで、同じ形と見ている。未確認）

- d1 の編集（y）はクラウドで負けて conflicted copy になる。d0 はそのあと同じ項目を動かす（後の日付）。
- main: d1 の走査はコピーを先に見て待たせる（自分が書いた版と同じ）。コピーは残り、d0 に届き、d0 が取り込むとき d0 の後の変更が勝って、コピーの版が `.conflict` に残る。
- ブランチ: d1 の走査は a.md を先に、コピーをすぐ後に取り込む。コピーは d1 の中で合流して消える。d1 は a.md を書き直し、それが d0 に届くと、d0 の後の変更が勝つが、`.conflict` は残らない（書き出し済みの編集が負ける #1661 の穴: `stamp > last_synced` でない）。
- つまり、**損失の原因は既知の #1661 の穴（道具の例「two edits, the first written」と同じ）だが、main では conflicted copy が長く残ることが、たまたまその文を守っていた**。並べ替えは、コピーをすぐ合流させるので、その守りが無くなる。
- 前の報告で「効果 1（コピーをページの後に）は良いだけ」と書いたのは、マトリクスだけを見た結論で、誤りだった。マトリクスで「`.conflict` が 1 つ減る」220 行は、その行では何も失われないが、相手に後の変更があるウォークでは、その `.conflict` が文を守る唯一のものになることがある。

## 判断が要る

- このまま入れると、同じ結果がどのファイルシステムでも出るようになり、マトリクスは 30 行良くなるが、上の形の損失（#1661 の穴）に届く道が増える（`aside:body` plain 29→36、jumps 35→38）。
- 先に #1661 の穴（書き出し済みの編集が後の変更に負けたとき `.conflict` を残す）を直せば、この 5 つは消えるはず（未確認）。

## していないこと

- ステップ 4（fmt は通過済み。clippy、workspace テスト、test-hooks、guard、継ぎ目が既定のビルドに無いことの確認）とステップ 5（本文の下書き）。
- 修正後だけで破れる残りの規則（`kept:*`、`aside:prop`、`alike:pages` など 292 件）の同じ事象列での確認。
