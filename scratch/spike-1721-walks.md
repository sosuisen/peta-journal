2026-12-05T07:36:59Z (UTC) cloud-2

# spike `spike/1721-items-known-in-the-file` を #1657 の道具で回した結果

- 後: `7121248ba`(spike の先頭)。前: `830960ab3`(spike の直しの直前のコミット)。
- 道具: `test/sync-as-a-simulation` の `tests/it/sync_sim/` を両方に写して回した(写しは残していない)。端末は待つ設定。時計は、書いていなければ合っている。
- 再生: `SIM_EVENTS="<列>" SIM_PRINT=1 TMPDIR=/dev/shm cargo test -p journal-core --test it sync_sim::the_events_given -- --ignored --nocapture`

## 結論

1. **元の消え方は直る。** 9 手(#1721)、`touch` の 7 手、種 343 の 13 手(時計を 5 分戻す)は、後では何も破らない。
2. **消した項目が戻る例は、見つからなかった。** 削除の列と全順序、5000 本の歩行のどれにも `kept:delete` は出ない。
3. **しかし、前は残っていた足した項目が、後では消える列が 2 つある(後戻り)。** 時計は合っている。12 手。項目は両方の端末から消え、控えにも無い(`aside:add` と `kept:add`)。下の「後戻り」。
4. 2 台が食い違ったまま止まる回(`alike:*`)の数は、前後で同じ。

## 決まった列

| 列 | 前 | 後 |
|---|---|---|
| 9 手(#1721): `d0 add a 2; d1 body y; d1 write; d0 write; d0 scan; d1 body x; d1 write; d0 down docs/d/a.md; d0 scan` | `kept:add` | 破れない |
| 同じ。conflicted copy を、ページのファイルより**先**に取り込む(`d0 scan` の代わりに `d0 take <copy>; d0 take docs/d/a.md`) | `kept:add` | 破れない |
| 同じ。copy を**後**に取り込む | `kept:add` | 破れない |
| `touch` の 7 手: `d0 add a 2; d0 touch docs/d/a.md; d0 scan; d1 body y; d1 write; d0 down docs/d/a.md; d0 scan` | `aside:add`、`kept:add` | 破れない |
| 種 343 の 13 手(`d0 clock -300000; …`) | `aside:add`、`kept:add` | 破れない |
| 候補 2(足す 対 同じページへの移動、12 手) | `aside:add`、`kept:add`、移動の 2 つ | 足した項目は残る。移動の 2 つ(`items:nobody-made-after-an-ordered-move`、`kept:moveto`)だけ残る |
| 候補 6(`d1 body x; d0 moveto x b`) | `aside:body` | 同じ(別の道) |
| 順番のある削除: `d0 delete y; d0 write; d1 down docs/d/a.md; d1 scan; d1 body x; d1 write; d0 down docs/d/a.md; d0 scan` | 破れない | 同じ |
| 削除 対 別の項目の編集、相手のファイルが 2 回: `d0 delete y; d1 body x; d1 write; d0 write; d0 scan; d1 body z; d1 write; d0 down docs/d/a.md; d0 scan` | 破れない | 同じ |
| 削除 対 同じ項目の編集: `d0 delete y; d1 body y; d1 write; d0 write; d0 scan` | 破れない | 同じ |
| 全順序 `d0 body y; d1 delete y`(384 走) | `aside:body` 34 走 | 同じ |
| 全順序 `d0 body y; d1 deletepage a`(25 走) | 破れない | 同じ |

scan の順について: 道具の `scan` は製品の走査をそのまま呼ぶので、順は `read_dir` 任せで、道具は決めていない。順を決めるには `take <ファイル>` を使う。上の 2 行は、それで両方の順を試した。

## 後戻り: 前は残り、後は消える(2 列)

```text
A: d1 first x; d1 export; d0 add a 2; d1 up; d1 body x; d1 export; d0 export; d0 up; d0 take docs/d/a.md; d1 up; d0 down docs/d/a.md; d0 scan
B: d1 delete y; d1 export; d1 up; d0 add a 2; d0 export; d1 tag a; d0 up; d1 export; d0 take docs/d/a.md; d1 up; d0 down docs/d/a.md; d0 scan
```

| 列 | 前(`830960ab3`) | 後(`7121248ba`) |
|---|---|---|
| A | 破れない | `aside:add`、`kept:add` |
| B | 破れない | `aside:add`、`kept:add` |

- A は、種 343 の 13 手から時計の出来事を除いたものである。時計を戻した形は直り、時計が合った形が壊れた。歩行では、種 343(`SIM_JUMPS=1`)と種 2300 が、後でも `kept:add` を出す。
- 流れ(A。言葉で):
  1. d1 が x を動かして書き出し、先に送る。
  2. d0 が項目を足して書き出す。d0 のファイルは、d1 のほうが先だったので conflicted copy になる。
  3. d0 が d1 の 1 つめのファイルを取り込む。足した項目は残る(d1 の変更より後に足したから)。
  4. d1 が x を編集して、2 つめのファイルを送る。d0 に届く。
  5. d0 が取り込む。**足した項目が消える。**
- 考えた原因(値は出していない): spike は、端末が自分のファイルに項目を書いたときに「ファイルが持っていた」と覚える(`export_service.rs` の `mark_in_file`)。しかし、そのファイルは conflicted copy になり、相手は見ていない。相手の次のファイルに項目が無いのは「相手が消した」からではない。前の式は、項目の日付が前回の同期より後だったので残した。後の式(`was_in_file`)は消す。
- つまり、「この端末がファイルに書いた」は、「相手がそれを見た」を意味しない。覚えるべきなのは「相手のファイルが、その項目を持っていた」こと(= 取り込んだファイルにあった)か、または「自分の書いたファイルが、そのまま相手に届いた」ことである、と考える。書き出しのときの印だけを外した場合に、消した項目が戻らないかは、確かめていない。

## 種の歩行(各 2500 本、40 手。1 回 345〜353 秒)

| 破れた決まり | 時計の出来事なし 前 → 後 | 時計と再起動あり(`SIM_JUMPS=1`) 前 → 後 |
|---|---|---|
| `kept:add`(足した項目が消える) | 3 → 1 | 4 → 1 |
| `aside:add`(控えにも無い) | 4 → 3 | 4 → 3 |
| `kept:body` | 1 → 0 | 0 → 0 |
| `kept:delete`(消した項目が戻る) | 0 → 0 | 0 → 0 |
| `rest`(止まらない) | 0 → 0 | 0 → 0 |
| `alike:pages` | 209 → 209 | 177 → 177 |
| `alike:properties` | 1 → 1 | 1 → 1 |
| `items:nobody-made` | 136 → 138 | 130 → 134 |
| `items:nobody-made-after-an-ordered-move` | 266 → 271 | 264 → 266 |
| `kept:moveto` | 215 → 216 | 220 → 220 |
| `kept:prop`、`aside:prop`(#1682) | 233 → 234、192 → 193 | 250 → 250、219 → 219 |
| そのほか(`aside:body`、`aside:tag`、`kept:tag`、`asked:page-still-here:tag`、`kept-past-the-limit:*`) | 同じ | 同じ |

- 後に残る `kept:add`: 種 2300(上の列 B)と種 343(列 A)。
- 後に残る `aside:add` のもう 1 つ: 種 924。7 手 `d0 add a 1; d0 export; d0 up; d1 down docs/d/a.md; d1 add a 1; d1 scan; d1 body new1`。前後で同じ。別の形(足した項目を、届いたファイルを取り込む前に編集する)で、まだ調べていない。
- `items:nobody-made` などが少し増えた分(2〜5 本)が、どの種かは、今、種ごとの一覧を出して比べている。分かったら、ここに書き足す。

## 道具の限り

- 雲の模型: 先に送ったほうが勝ち、後のほうが conflicted copy になる。本物の Dropbox では確かめていない。列 A と B は、この前提の上にある。
- 3 台以上は回していない。ページの改名・移動・削除を含む歩行(`SIM_PAGES=1`)は回していない。
