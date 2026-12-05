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
- 種ごとの前後の違いは、下の「種ごとの比べ」に書いた。

## 種ごとの比べ(`SIM_LIST=1`、同じ 2500 本をもう一度回した)

破れた決まりが前後で違う種は、時計の出来事なしで 21 本、ありで 17 本だった。

| | 時計の出来事なし | 時計と再起動あり |
|---|---|---|
| 足した項目が消えなくなった(`kept:add`、`aside:add` が消えた) | 549、1005、2248 | 629、1497、2248 |
| **足した項目が新しく消える** | 2300(列 B) | – |
| **負けた編集が新しく控えに無い**(`aside:body` が増えた) | 730、1131、1344、2003 | 651、1131、2208 |
| `aside:body` が消えた | 182、1985、2129(`kept:body` も) | 1510、1975、1985 |
| `aside:prop`、`kept:prop` が増えた | 1488 | – |
| 項目が新しい id になる回が増えた(`items:nobody-made*`、`kept:moveto`) | 806、883、1781、2021、2082、2231、2261、2284 | 186、1126、1394、1508、2021、2082、2284 |
| `kept:moveto` が消えた | 1233 | 720 |

- 種 343(時計あり)は、前も後も `kept:add` なので、この表に出ない。縮めた 13 手は直るが、40 手の歩行は、後では列 A の形で消える。
- **列 C(後戻り、編集)**: 種 1131 を縮めた 12 手。前は何も破れず、後は `aside:body`(負けた編集が、どの端末にも控えにも無い)。

```text
C: d0 delete y; d0 export; d0 up; d1 body y; d1 export; d1 up; d0 body x; d1 scan; d0 export; d0 up; d1 down docs/d/a.md; d1 scan
```

  d0 が y を消し、d1 が同時に y を編集する。後では、d1 の編集が、控えなしで消える。列 A、B と同じ元(自分が書き出したことを「ファイルが持っていた」と覚える)と考える(考えた。値は出していない)。
- 種 730 を縮めた列(`d0 delete y; d0 export; d0 body z; d0 up; d1 body z; d1 export; d1 body z; d1 up`)は、前でも後でも `aside:body` だった。歩行の全体では後だけに出るが、縮めた列は後戻りを示さない。
- ほかの種は縮めていない(探すのはここで止める、という指示のため)。「新しい id になる回が増えた」15 本は、前は消えていた項目が後では残り、そのあと移動の既知の形(#1683、候補 1)に入ったものかもしれない(考えた。確かめていない)。
- 再生: `SIM_SEED=<種> SIM_KIND=<決まり> cargo test -p journal-core --test it sync_sim::the_shortest_events_of_a_seed -- --ignored --nocapture`(時計ありは `SIM_JUMPS=1` を付ける)。

## 道具の限り

- 雲の模型: 先に送ったほうが勝ち、後のほうが conflicted copy になる。本物の Dropbox では確かめていない。列 A と B は、この前提の上にある。
- 3 台以上は回していない。ページの改名・移動・削除を含む歩行(`SIM_PAGES=1`)は回していない。

---

# 2 回目のスパイク: 477f2a32b(決まり (i)、走査の順)

2026-12-05。前 = `830960ab3`、後 = `477f2a32b`。同じ `sync_sim`(`test/sync-as-a-simulation` の eda1d4303)を両方に置いて回した。新しい場面は足していない。

## 決まった列(前で壊れていたものと、1 回目のスパイクの後戻り)

| 列 | 後(477f2a32b) |
|---|---|
| A(12 手、足した項目) | 何も破れない |
| B(12 手、足した項目) | 何も破れない |
| C(12 手、編集) | 何も破れない |
| 9 手(#1721) | 何も破れない |
| touch の 7 手 | 何も破れない |
| 種 343 の 13 手 | 何も破れない |

- 普通のテスト 7 本のうち、既知の失敗 2 本(`an_item_added_is_lost_when_two_files_of_the_other_device_follow`、`an_item_not_written_yet_is_lost_after_the_time_of_its_file_alone_rises`)が「何も破れない」で落ちる。直ったしるしである。ほかの 5 本は通る。
- 編集と削除の順の全部: ページの削除 25 本は何も破れない。項目の削除 134 本(ほかに、離れた出来事を入れ替えるだけの 20 通りは省かれる)は、`aside:body` が 41 本で、`kept:delete` も `rest` も無い。頼まれた数は 384 + 25 だが、今回この試験が回したのは、ずれ [0, 0] の 134 + 25 である。384 との違いは確かめていない。

## 2500 + 2500 本の歩行

- **消した項目が戻る(`kept:delete`)**: 0 本。
- **落ち着かない(`rest`)**: 0 本。
- **足した項目が消える(`kept:add`)**: 前は 3 本(時計なし)と 4 本(時計あり)、後は 0 本と 0 本。
- `aside:add` だけが残る種 924 は、前も後も同じ(別の形、上に書いた 7 手)。

### 種ごとの比べは、3 つに分けて読む必要があった

前と後をそのまま比べると、違う種は 264 本(時計なし)と 280 本(時計あり)ある。1 回目のスパイクでは 21 本と 17 本だった。分けて測った。

1. **走査の順のコミット(de0a5cead)だけ**を前に載せた中間点を作り、同じ種を回した。前 → 中間点で違う種は 263 本と 273 本。差のほとんどは、走査の順が変わったことによる(ページのファイルを conflicted copy より先に取り込む)。数は、失う側と失わなくなる側の両方にある(時計なし: 失うようになった 78 本、失わなくなった 107 本)。種類は、どれも既知のもの(`aside:body`、`aside:prop`/`kept:prop`、`kept:moveto`、`kept:tag`、`items:nobody-made*`、`alike:pages`)。
2. **同じ版を 2 回回すと、結果が違う種がある。** 後で 7 本と 2 本、中間点で 5 本と 6 本。違うのは `aside:body` と `aside:prop` だけ(控えがあるかどうかの判定)。歩行は全部の芯で並べて回すので、時刻の重なり方が回ごとに変わるためと考える(考えた。確かめていない)。**1 回目の報告の「`aside:body` が増えた/消えた」の種にも、この揺れが混じっている可能性がある。** 列 C は 1 つずつ再生して確かめたので、揺れではない。
3. 揺れる種を除くと、**中間点 → 後(決まり (i) と、書いたファイルのしるし)で違う種は 3 本と 5 本**だけ。

| | 時計の出来事なし | 時計と再起動あり |
|---|---|---|
| 足した項目が消えなくなった | 2248 | 629、2248 |
| `aside:body` が消えた | 182、1985 | 1985 |
| `kept:moveto` が消えた | – | 720 |
| **`kept:moveto` が新しく出る** | – | **17** |

## 後で失い、前で失わないもの: 1 つ(列 D、移動)

種 17(時計あり)を、「後では `kept:moveto`、中間点では失うものなし」という条件で縮めた 14 手。時計の出来事は要らない。5 回ずつ再生して、毎回同じだった。

```text
D: d0 moveto x b; d0 export; d1 body z; d1 export; d0 up; d1 up; d0 down docs/d/a (d1's conflicted copy 2026-11-05).md; d1 take docs/d/a.md; d1 export; d0 take docs/d/a (d1's conflicted copy 2026-11-05).md; d0 export; d1 take docs/d/a (d1's conflicted copy 2026-11-05).md; d0 up; d1 up
```

| | 破れた決まり |
|---|---|
| 前(830960ab3) | `items:nobody-made-after-an-ordered-move` |
| 中間点(前 + de0a5cead) | `items:nobody-made-after-an-ordered-move` |
| 後(477f2a32b) | `items:nobody-made-after-an-ordered-move`、**`kept:moveto`** |

- 後では、d0 が x をページ b へ移したことが、d0 の上で無くなる(`change 1 (d0 moveto x b) had seen all it meets and is lost on d0`)。前と中間点では、移動は残る。
- 3 つの版とも、x が新しい id になる(`items:nobody-made-after-an-ordered-move`、候補 1 と同じ種類)。後は、その上に移動そのものが戻る。
- 種 17 の 40 手の歩行そのものは、前でも `kept:moveto` を出す。後戻りと言えるのは、縮めた 14 手についてである。
- なぜ後だけで戻るかは、調べていない(探すのを止めているため)。

## まとめ(聞かれた 4 つ)

- **後で失い、前で失わない**: 列 A、B、C は直った。歩行からは **列 D が 1 つ**(移動が戻る。足した項目でも編集でもない)。`aside:*` の種の違いは、同じ版を 2 回回しても出る揺れの中にあり、後戻りとは言えない。
- **直った種**: 2248(両方)、629(時計あり)。`kept:add` は 5000 本で 0 本。ほかに 182、1985、720。
- **消した項目が戻る**: 無い。
- **落ち着かない回**: 無い。

## 再生

- 中間点: `git worktree add --detach <dir> 830960ab3` の上で `git cherry-pick -n de0a5cead`。
- 種ごとの一覧: `SIM_LIST=1 SIM_SEEDS=0..2500 [SIM_JUMPS=1] cargo test -p journal-core --test it sync_sim::walks_of_seeds -- --ignored --nocapture`。
- 列: `SIM_EVENTS="<列>" TMPDIR=/dev/shm cargo test -p journal-core --test it sync_sim::the_events_given -- --ignored --nocapture`。

---

# 3 回目: 複写が戻した項目の id を保つ手当て(ec1a2e53)

2026-12-05。前 = `8156c40c`、後 = `ec1a2e53`(`fix/keep-the-id-of-an-item-the-copy-brought-back`)。同じ `sync_sim`(eda1d4303)。新しい場面は足していない。歩行は、版ごとに 2 回ずつ回し、2 回で結果が違う種(揺れ)は比べから外した。残った違いは、1 つずつ再生して確かめた。

## 決まった列

| 列 | 前(8156c40c) | 後(ec1a2e53) |
|---|---|---|
| A、B、C、9 手、touch の 7 手、種 343 の 13 手 | 何も破れない | 何も破れない |
| D(14 手) | `items:nobody-made-after-an-ordered-move`、`kept:moveto` | `items:nobody-made-after-an-ordered-move` |

- **列 D の `kept:moveto` は、後で消える。** `items:nobody-made-after-an-ordered-move`(新しい id の項目ができる)は、後にも残る。
- 編集と削除の順: ページの削除 25 本は何も破れない。項目の削除 384 本は、前も後も `aside:body` 34 本で同じ。`kept:delete`、`rest` は無い。(2 回目の報告の「134 本、41 本」は 477f2a32b での数で、この版では 384 本に戻っている。)

## 2500 + 2500 本

- **消した項目が戻る(`kept:delete`)**: 0 本(前も後も)。
- **落ち着かない(`rest`)**: 0 本(前も後も)。
- `kept:add`: 時計なし 0 本、時計あり 1 本(前も後も同じ種)。
- `kept:moveto`: 215 → 205(時計なし)、219 → 206(時計あり)。
- 揺れ(同じ版の 2 回で違う種): 前 6 本と 5 本、後 3 本と 6 本。どれも `aside:body` だけ。

### 揺れを除いて前後で違う種

| | 時計の出来事なし | 時計と再起動あり |
|---|---|---|
| `kept:moveto` が消えた(移動が残るようになった) | 413、475、969、1104、1239、1419、1754、1932、2128、2362 | 354、413、475、570、812、1152、1239、1394、2030、2128、2261、2265、2439 |
| そのうち、新しい id の項目も出なくなった | 475、969、1104、1239 | 475、812、1239、2265、2439、2030 |
| `aside:body` が消えた | 2285 | – |
| `items:nobody-made` が消えた(ほかは同じ) | – | 1332 |
| **`aside:body` が新しく出る(負けた編集が、どの端末にも控えにも無い)** | **392、459、616** | **392、2382** |

種 1645(時計あり)は、後の 1 回だけ `aside:body`。1 つずつ再生すると前でも出るので、違いではない。

## 後で失い、前で失わないもの: 編集(列 E、F、G、H)

4 つの種を、「後では `aside:body`、前では `aside:body` なし」で縮めた。5 回ずつ再生して、毎回同じ。前では、どれも `items:nobody-made`(項目が新しい id で二重になり、編集の文は残る)だけ。後では、編集の文が、どの端末にも控えにも無い。

```text
E(種 392、7 手):  d0 body w; d1 moveto w a; d1 export; d0 export; d1 up; d0 up; d0 scan
F(種 616、8 手):  d0 add b 1; d0 export; d1 body w; d0 up; d1 export; d1 up; d1 take docs/d/b.md; d0 moveto w a
G(種 459、15 手): d1 moveto y b; d0 body x; d1 export; d0 export; d1 up; d0 up; d0 take docs/d/a.md; d0 down docs/d/b.md; d0 scan; d0 first y; d0 export; d1 body y; d0 up; d0 body y; d1 down docs/d/b.md
H(種 2382、時計あり、17 手): d0 body z; d0 export; d1 body y; d1 export; d0 up; d1 up; d0 moveto x b; d1 body x; d1 take docs/d/a.md; d0 export; d0 up; d0 clock 300000; d0 last y; d1 export; d0 last x; d1 up; d1 take docs/d/a.md
```

| 列 | 前 | 後 | 後で無くなる変更 |
|---|---|---|---|
| E | `items:nobody-made` | `aside:body` | `d0 body w` |
| F | `items:nobody-made` | `aside:body` | `d1 body w` |
| G | `items:nobody-made` | `aside:body` | `d1 body y` |
| H | `items:nobody-made` | `aside:body` | `d1 body x` |

- 形はどれも同じ: 片方の端末が項目を編集し、もう片方が同じ項目を別のページへ移す。前は、項目が二重になって編集が残った。後は、項目が id を保って移り、編集が控えなしで負ける。
- E は undo を使わない。cloud-1 が見つけた「undo で作り直した項目」の形とは別で、ふつうの編集と移動だけで起きる。
- **PR #1711(負けた内容を控えに残す)が入ると控えができるかは、確かめられなかった。** ec1a2e53 に #1711 の枝を手元で重ねてみたが、`database_initializer.rs` が衝突し(どちらも版 11 の移行を足す)、それを解いても `item_merger.rs` が自動で混ざった結果は組めなかった(`unclosed delimiter`)。押していないし、残してもいない。#1711 が先に入るなら、この枝の側で `item_merger.rs` を手で合わせる必要がある。

## undo

歩行に undo の出来事は無い(`sync_sim` に undo は無い)。cloud-1 の見つけた形には届かない。出来事は足していない。

## まとめ(聞かれたこと)

- **後で失い、前で失わない**: **ある。編集が 4 列(E、F、G、H)。** 文、項目、移動で新しく失うものは無い。
- **列 D の `kept:moveto`**: 後で消えた。
- **消した項目が戻る**: 無い。**落ち着かない回**: 無い。
- **違う種**: 上の表。移動が残るようになった種は 10 本と 13 本。

---

# 4 回目(最後の確かめ): 根の直し ca10813e を main 4043b6c0 と比べる

2026-12-05。前 = main `4043b6c0e`(#1711、#1686、#1698 入り)、後 = `fix/keep-items-the-other-device-never-saw` = `ca10813e2`(main 入り)。`sync_sim` は 83402bab6 のもの。新しい場面は足していない。歩行は版ごとに 2 回。今回は、前も後も、2 回の結果が全部同じだった(揺れ 0 本)。違いは 1 つずつ再生して確かめた。

## 決まった列

| 列 | 前(main) | 後(ca10813e) |
|---|---|---|
| A、B、C | 何も破れない | 何も破れない |
| D(14 手) | `items:nobody-made-after-an-ordered-move` | `items:nobody-made-after-an-ordered-move`、`kept:moveto` |
| E、F、G、H | `items:nobody-made` | `items:nobody-made`(編集は残る) |
| 9 手 | `kept:add` | **何も破れない** |
| touch の 7 手 | `aside:add`、`kept:add` | **何も破れない** |
| 種 343 の 13 手 | `aside:add`、`kept:add` | **何も破れない** |
| 2 つの編集、先のほうは書き出し済み(6 手) | `aside:body` | `aside:body`(同じ。#1661) |

- 列 D は、聞いていたとおり(`kept:moveto` が加わる。ADR 110 の受け入れた代わり)。
- 通常のテスト 7 件のうち、#1721 の知られた失敗 2 件が「何も破れない」で落ちる(直ったしるし)。
- 編集と削除の順: ページの削除 25 走、項目の削除 384 走とも、前も後も何も破れない。

## 2500 + 2500 本

| 決まり | 時計なし 前 → 後 | 時計あり 前 → 後 |
|---|---|---|
| `kept:add` | 3 → **0** | 4 → **1**(種 343) |
| `aside:add` | 4 → 2(種 924、1527) | 4 → 3(種 343、924、1209) |
| `aside:body` | 102 → 99 | 106 → 103 |
| `kept:body` | 1 → 0 | – |
| `kept:moveto` | 215 → 215 | 220 → 219 |
| `items:nobody-made` | 136 → 138 | 130 → 134 |
| `items:nobody-made-after-an-ordered-move` | 266 → 271 | 264 → 266 |
| `aside:prop` / `kept:prop` | 184 → 185 / 232 → 233 | 211 → 211 / 249 → 249 |
| `kept:delete`(消した項目が戻る) | 0 → 0 | 0 → 0 |
| `rest`(落ち着かない) | 0 → 0 | 0 → 0 |

ほかの決まり(`aside:tag`、`kept:tag`、`alike:*`、`asked:*`、`kept-past-the-limit:*`)は同じ数。

### 前後で違う種(15 本と 13 本)

| | 時計の出来事なし | 時計と再起動あり |
|---|---|---|
| 足した項目が消えなくなった | 549、1005、2248 | 629、1497、2248 |
| `aside:body` が消えた | 182、1985、2129(`kept:body` も) | 815、1427、1985 |
| `kept:moveto` が消えた | 1233 | 720 |
| 新しい id の項目が増えた(`items:nobody-made*` だけ) | 806、883、1781、2021、2261、2284 | 186、1126、1394、1508、2021、2284 |
| **移動が戻り、項目が二重になる** | **2231**(列 I) | – |
| `aside:prop`、`kept:prop` が出る | 1488(1 つずつ再生すると前でも出る。違いではない) | – |

## 後で失い、前で失わないもの

**文、編集、項目で、新しく失うものは無い。** 移動が 1 つ(列 I)。列 D と同じ種類である。

```text
I(種 2231、9 手): d1 add a 1; d1 export; d0 body x; d1 first new1; d0 export; d0 moveto x b; d1 up; d0 up; d0 take docs/d/a.md
```

| | 破れた決まり |
|---|---|
| 前(main) | 何も破れない |
| 後(ca10813e) | `items:nobody-made-after-an-ordered-move`、`kept:moveto` |

- 後では、d0 が x をページ b へ移したことが d0 の上で戻り(`change 4 (d0 moveto x b) had seen all it meets and is lost on d0`)、x の文は新しい id の項目として a に残る(`no user added the item … "x-m2m" of docs/d/a.md on d0`)。文は無くならない。
- 5 回ずつ再生して、毎回同じ。列 D と違い、前では何も破れなかった。conflicted copy の取り込みは要らない(`d0 take docs/d/a.md` だけ)。

## 後にも残る、足した項目が消える形(前も後も同じ。後戻りではない)

- **種 343(時計あり)の 40 手の歩行は、後でも `aside:add`、`kept:add`。** 後の版で縮めた 22 手(これ以上は縮まなかった):

```text
J: d0 body y; d0 export; d1 first x; d1 export; d1 up; d0 up; d0 take docs/d/a.md; d0 take docs/d/a (d0's conflicted copy 2026-11-05).md; d1 down docs/d/a (d0's conflicted copy 2026-11-05).md; d1 scan; d0 clock -300000; d1 export; d0 add a 2; d1 up; d1 body x; d1 export; d0 export; d0 up; d0 take docs/d/a.md; d1 up; d0 down docs/d/a.md; d0 scan
```

  前も後も `aside:add`、`kept:add`(3 回ずつ同じ)。`d0 clock -300000`(d0 の時計を 5 分戻す)を除くと、前も後も何も破れない。戻す幅を変えると、後では 8 秒で破れ、3 秒と 1 秒では破れない。時計を戻した端末が、戻したあとで足した項目である。原因は調べていない。
- `aside:add` だけの種 924、1527、1209 は、前も後も同じ(足した項目を、届いたファイルを取り込む前に編集する形。前に報告した 7 手)。

## まとめ(聞かれたこと)

- **後で失い、前で失わない**: 文、編集、項目は無い。移動は列 I(と、聞いていた列 D)。
- **`kept:add` / `aside:add`**: 3 / 4 → 0 / 2(時計なし)、4 / 4 → 1 / 3(時計あり)。9 手、touch、種 343 の 13 手は直った。**残るのは、時計を 8 秒以上戻した端末の形(列 J、種 343)** と、前からある `aside:add` の別の形(924、1527、1209)。
- **消した項目が戻る**: 無い。**落ち着かない回**: 無い。
- **列 D**: 聞いていたとおり、`kept:moveto` が加わる。

## 回し方の注意

- `cargo test --workspace` は回していない(駆動の道具のテストの入口だけを回した)。このコンテナは root で動くので、main の `writing_files` の 4 件は、ここでは落ちる。

---

# 5 回目: 根の直し(PR #1744)の前後を、直した道具で比べ直した

2026-12-05。前 = `c18918691^1` = `00966080f`(根の直しの前の main)、後 = `c18918691`(PR #1744 のマージ)。`sync_sim` は b80f48366 のもの(「見た」の決め方の誤り 2 つを直したあと)。4 回目の確かめは、直す前の道具でしたものである。誤りは「見た」を少なく数えたので、`kept:*` の失敗を隠していたかもしれない。それを確かめた。歩行は版ごとに 2 回で、2 回の結果は全部同じだった。

## 決まった列(直した道具)

| 列 | 前 | 後 |
|---|---|---|
| A、B、C | 何も破れない | 何も破れない |
| D | `items:nobody-made-after-an-ordered-move` | 同じ + `kept:moveto` |
| E、F、G、H | `items:nobody-made` | `items:nobody-made` |
| I | 何も破れない | `items:nobody-made-after-an-ordered-move`、`kept:moveto` |
| J | `aside:add`、`kept:add` | `aside:add`、`kept:add` |
| 9 手 | `kept:add` | 何も破れない |
| touch の 7 手、種 343 の 13 手 | `aside:add`、`kept:add` | 何も破れない |
| 6 手(書き出した編集が負ける) | `aside:body` | `aside:body` |

4 回目と同じ判定である。

## 筋書き(`--ignored` の 15 件)

前でも後でも、15 件とも通る(破れる決まりの種類は、前後で同じ)。

## 2500 + 2500 本(直した道具)

| 決まり | 時計なし 前 → 後 | 時計あり 前 → 後 |
|---|---|---|
| `kept:add` | 3 → 0 | 4 → 1 |
| `aside:add` | 2 → 0 | 2 → 1 |
| `kept:body` | 1 → 0 | – |
| `kept:moveto` | 217 → 217 | 225 → 224 |
| `kept:prop` | 233 → 234 | 249 → 249 |
| `kept:tag` | 141 → 141 | 120 → 120 |
| `kept-past-the-limit:*` | – | 3 / 5 / 4 → 同じ |
| `alike:pages` / `alike:properties` | 208 / 1 → 同じ | 177 / 1 → 同じ |
| `rest`、`kept:delete` | 0 → 0 | 0 → 0 |
| `aside:body` | 63 → 61 | 68 → 65 |
| `aside:prop` / `aside:tag` | 184 → 185 / 15 → 15 | 211 → 211 / 26 → 26 |
| `items:nobody-made` | 134 → 136 | 127 → 131 |
| `items:nobody-made-after-an-ordered-move` | 268 → 273 | 267 → 269 |

### 前後で違う種(14 本と 13 本。4 回目と同じ種)

- 足した項目が消えなくなった: 549、1005、2248 / 629、1497、2248。
- `aside:body` が消えた: 1985、2129(`kept:body` も) / 815、1427、1985。`kept:moveto` が消えた: 1233 / 720。
- 新しい id の項目が増えただけ: 806、883、1781、2021、2261、2284 / 186、1126、1394、1508、2021、2284。
- **後だけで `kept:*` が破れる種は 2 つ(どちらも時計なし)**:
  - **2231**(`kept:moveto`、`items:nobody-made-after-an-ordered-move`): 列 I。直した道具で縮め直しても同じ 9 手で、前は何も破れず、後は移動が戻り、x の文(`x-m2m`)は新しい id の項目として a に残る。**ADR 110 の代わり 1(二重になる。文は残る)**。5 回ずつ再生して同じ。
  - **1488**(`aside:prop`、`kept:prop`): **違いではない。** 歩行が、26 手めから別の道を通る(乱歩は、端末の状態で次の出来事を選ぶ)。後の歩行の 40 手を前の版で再生すると、同じく `aside:prop`、`kept:prop`。前の歩行の 40 手を後の版で再生すると、同じく何も破れない。同じ出来事の列なら、前後で判定は同じである。破れる形は #1682(受け入れた動き)。
- 後だけで `rest`、`alike:*` が破れる種: 無い。

### 2 つめの直しで新しく見えた種は、根の直しの前も同じか

| 種 | 前 | 後 |
|---|---|---|
| 728(時計なし) | `aside:prop`、`kept:prop` | 同じ |
| 782、1607(時計なし・あり) | `items:nobody-made-after-an-ordered-move`、`kept:moveto` | 同じ |
| 462、1518(時計あり) | `items:nobody-made-after-an-ordered-move`、`kept:moveto` | 同じ |
| 1782(時計あり) | `aside:prop`、`items:nobody-made-after-an-ordered-move`、`kept:moveto`、`kept:prop` | 同じ |

どれも、根の直しの前から同じである。根の直しで新しく出たものではないので、縮めていない。

## まとめ

- **「main が持っていたもので、根の直しのあとに新しく失うものは無い」は、直した道具でも成り立つ。** 後だけで `kept:*`、`rest`、`alike:*` が破れるのは、列 I(種 2231)だけで、ADR 110 の代わり 1 である。列 D も同じ。
- 直す前の道具が隠していた `kept:*` は、根の直しの前後で同じ種に、同じ形で出る。
