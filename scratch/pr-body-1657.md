## 概要

フォルダ同期を、順序を決められるシミュレーションとして回す道具を足します(ADR 106 の決定 2、issue #1657 の第 1 段)。テストだけの PR で、**製品のコードは変えていません**。

- 本物の `JournalCore` を 2 台(3 台も可)、それぞれのフォルダで動かし、共有フォルダ(Dropbox)の模型と、出来事の順を決める駆動の道具でつなぎます。
- 時刻は道具が決めます。端末の時計は止めた時計で、ファイルの時刻も道具が付けます。同じ出来事の列は、日付とファイルまで同じ結果になります(テストで確かめています)。
- 小さい筋書きは**全部の順**を回し、長い筋書きは**種から選んだ順**と**種の乱歩**で回します。失敗すると、種と出来事の列を出し、そのまま再生できます。
- この道具は、#1721 の根の直し(PR #1744)がマージされる前の確かめに使いました。見つけた出来事の列は、名前を付けた例として残します。

## 足したもの

| ファイル | 中身 |
|---|---|
| `journal/journal-core/tests/it/sync_sim/events.rs` | 出来事と、その文字の形(`d0 body y`、`d1 down docs/d/a.md` など) |
| `…/sync_sim/cloud.rs` | 共有フォルダの模型 |
| `…/sync_sim/world.rs` | 1 回の実行の端末と時刻。出来事を当てる |
| `…/sync_sim/check.rs` | 落ち着いたあとの決まり |
| `…/sync_sim/drive.rs` | 全順序、抽選した順、乱歩、再生、縮める |
| `…/sync_sim/mod.rs` | 筋書きとテスト。先頭に、回し方と限りを書いた |
| `…/tests/it/item_merge.rs` | 駆動の道具を使わない 2 台のテスト 2 件(別のページへ移した項目の id) |

### 決まり(落ち着いたあとで確かめる)

- `alike`: 全部の端末が同じ中身を持つ。
- `kept`: 出会う変更を全部見てからした変更は残る(順番のある後の変更は消えない。消した項目は戻らない)。
- `aside`: 見ないままの変更に負けた中身は、`.conflict` か conflicted copy にある。
- `rest`: 書き戻しが止まる。
- `pages`、`items`: 1 つのパスに id は 1 つ。誰も作っていないページ、項目が無い。
- `asked`: 誰も消していないページのファイルについて、尋ねない。

「順番がある」は、端末が見せていたもので決めます。変更をしたとき、その端末が前の変更の結果を見せていた(または自分でした)なら、前の変更を見ています。

### 共有フォルダの模型の前提(本物の Dropbox では確かめていません)

- 先に送った端末が勝ち、後の端末のファイルは conflicted copy になる。
- ファイルは 1 つずつ、どの順でも届く。古い版が新しい版の後に届くことはない。
- ファイルの時刻は、書いた端末の時刻(受け取った端末の時刻にする切り替えあり)。

## テストと、知られた失敗

通常の `cargo test` で回るもの(11 件、**約 5 秒**。このコンテナ、4 コアで 4.5〜5.1 秒):

| テスト | 中身 |
|---|---|
| `the_events_of_a_run_read_back_as_they_were_written` | 出来事の文字の形の往復 |
| `the_same_events_give_the_same_twice` | 同じ列は 2 回とも同じ結果(別のひな形でも) |
| `every_order_of_an_edit_and_a_deletion_of_its_page` | 全順序(25 走)。何も破れない |
| `eight_short_walks_break_no_rule_that_is_not_known` | 乱歩 8 本。知られていない決まりを破らない |
| `an_item_added_stays_when_two_files_of_the_other_device_follow` | #1721 の 9 手。何も破れない(直しの前は `kept:add`) |
| `an_item_not_written_yet_stays_after_the_time_of_its_file_alone_rises` | #1721 の 7 手(ファイルの時刻だけが後になる)。何も破れない |
| `a_later_change_of_a_page_property_is_undone_by_a_file_of_the_other_device` | **受け入れた動き**(#1682、ADR 108) |
| `each_example_breaks_the_rules_written_of_it_and_no_other` | 名前を付けた例 12 個(下の表)。約 3.2 秒 |
| `a_change_the_tool_refused_does_not_hide_what_a_later_change_saw` | 道具そのもののテスト。道具が断った変更は、変更に数えない(#1755 の誤報) |
| `an_edit_has_seen_the_edit_it_wrote_over_whoever_edited_the_item_before` | 同上。同じ項目の編集は、本文で見分ける |
| `a_deletion_two_devices_made_apart_is_seen_by_neither` | 同上(逆の向き)。互いを見ずにした同じ削除は、どちらも「見た」にならない |

### 名前を付けた例(`EXAMPLES`)

乱歩が見つけて縮めた出来事の列です。例ごとに、今の main で破れる決まりを**全部**書き、破れる例には、それを許す決定か issue の名前を書きます。決まりは丸ごと比べるので、破れる決まりが 1 つ増えても、減っても、無くなっても、テストは落ちます(許した項目が、直ったあとに残ることはありません)。破れる例に名前が無いとき、破れない例に名前があるときも落ちます。

| 例 | 破れる決まり | 許すもの |
|---|---|---|
| A、B、C(#1721 の最初の試作が壊した 3 列) | なし | – |
| 種 343 の 13 手 | なし | – |
| D(14 手)、I(9 手): 別のページへの移動が、もう 1 台のファイルで戻る | `items:nobody-made-after-an-ordered-move`、`kept:moveto` | ADR 110 の決定 1 と 2、#1683: 項目が二重になる。文は無くならない |
| E、F、G、H: 編集と、同じ項目の別のページへの移動 | `items:nobody-made` | 同上 |
| J(22 手): 端末の時計を 8 秒以上戻したあとで足した項目が、控えなしで消える | `aside:add`、`kept:add` | #1662: 残っている失敗 |
| ファイルに書き出した編集が、conflicted copy に負ける(6 手) | `aside:body` | #1661 |

`item_merge.rs`: `an_item_moved_to_another_page_keeps_its_id_when_the_file_of_its_old_page_comes_first` は通ります。`…_new_page_comes_first` は `#[ignore]` の知られた失敗です(項目が新しい id になる。#1683 と同じ枝)。

`-- --ignored` で回るもの(15 件、**約 232 秒**): 全順序 6 件、抽選した 400 順 5 件、省いた順の確かめ 1 件、手で回す入口 3 件。破れると知られている決まりは、筋書きごとの一覧に、issue と一緒に書いてあります。筋書きは、一覧にない決まりを破ったときと、**一覧の決まりを破らなくなったとき**に落ちます。

| 一覧の印 | issue |
|---|---|
| `aside:body`(ファイルに書き出したあとで負けた編集が、控えに無い) | #1661。別のページへの移動に負けた編集は #1731 |
| `kept:prop`、`kept:tag`、`aside:prop`、`aside:tag`、`alike:pages`、`asked:page-still-here:tag` | #1682(受け入れた動き、ADR 108) |
| `items:nobody-made*`、`kept:moveto` | #1683、ADR 110 |
| ページの改名・移動と編集(`pages:*`、`alike:ids` など) | #1684 |

乱歩(`KNOWN_TO_WALKS`)は、`kept:add` と `aside:add` を**許しません**。

### この PR では許していない、main に残るもの(乱歩 2500 本で 1 つの種)

既定の `SIM_SEEDS=0..200` と、通常の 8 本の乱歩には出ません。`SIM_SEEDS=0..2500` で回すと、次の種で落ちます。

| 種 | 破れる決まり | 中身 |
|---|---|---|
| 1604 | `alike:properties`、`kept:prop` | プロパティの定義(`settings/properties.json`)が、2 台で違ったまま落ち着く(縮めて 27 手)。#1756 |

### 道具の誤報を 2 つ見つけて、直しました

「変更をしたとき、その端末は前の変更を見ていたか」の決め方に、誤りが 2 つありました。どちらも `sync_sim/world.rs` の同じ場所(`World::change`)です。

1. **道具が断った変更を、「同じ変更が 2 回された」に数えていた。** 2 人が互いを見ずに同じ変更をしたときは、誰が見たかを決めない、という決まりが、断られた変更にも当たっていました。そのため、取り込んだ項目をそのあとで編集しただけの列(7 手)が、「足した文が控えなしで消えた」(`aside:add`)と出ました。issue #1755 はこの誤報で、閉じました。
2. **同じ項目の編集を、本文が違っても「同じ変更」に数えていた。** 編集、項目を足す、改名、タグ、プロパティは、変更ごとに違う印の付いた文を書くので、端末が持つ中身で見分けられます。「2 回された」に数えるのは、印を残さない変更(削除、別のページへの移動、ページの移動・削除・作成、定義)だけにしました。

確かめたこと:

- 直しの前と後で、同じ 2500 + 2500 本を回して比べた。1 つめで `aside:add` が消えた種は 924、1527(時計の出来事なし)、924、1209(あり)。`aside:body` が消えた 5 つ(144、1915 / 1750、1868、1915)を 1 つずつ縮めて読んだ。1915 と 1750 は、断られた変更(まだ無い項目の編集)が入っていて、それを除くと、直す前の道具でも何も破れない(1 つめの形)。**144 と 1868 は、断られた変更が無く、1 つめの形に当てはまらなかった。** そこから 2 つめの誤りを見つけた。どちらの列も、最初の編集を除くと、直す前の道具でも何も破れない。144 の終わりの姿では、負けた編集は `.conflict` にあり、「無い」と言われた文は、それを見たあとの編集で置き換わっただけだった。
- 2 つめの直しで、乱歩の `aside:body` は 97 本から 61 本(時計あり: 100 本から 65 本)、`aside:tag` は 3 本ずつ減った。隠れていた `kept:moveto`(2 本と 5 本)と `kept:prop`(1 本)が出た。**新しい種類の決まりは破れていない。** 誤りは、誤報を出すだけでなく、「見た」を少なく数えることで `kept` の失敗を隠す向きにも働いていた。
- 名前を付けた例 12 個、筋書きの一覧は、どれも変わらない(筋書きの中の走数だけが変わった: 時計を戻す筋書きの `aside:body` は 45 走から 7 走)。
- 道具そのもののテスト 3 件を足した。直す前の版では、1 件めと 2 件めが落ちる。3 件めは、決まりを丸ごと外すと落ちる。
- **#1721 の根の直し(PR #1744)の前後を、直した道具で比べ直した**(前 = 00966080f、後 = c18918691、同じ 2500 + 2500 本、2 回ずつ、揺れは 0 本)。前後で違う種は 14 本と 13 本で、直す前の道具で比べたときと同じ種だった。後だけで `kept:*` が破れるのは 2 つ: 種 2231(例 I。移動が戻り、項目が二重になる。文は残る。ADR 110 の代わり)と、種 1488(歩行が別の道を通るだけで、同じ出来事の列を前後の版で再生すると判定は同じ。違いではない)。後だけで `rest`、`alike:*` が破れる種は無い。`kept:add` は 3 → 0 と 4 → 1(残る 1 本は例 J)、`kept:moveto` は 217 → 217 と 225 → 224。2 つめの直しで新しく見えた `kept:moveto`、`kept:prop` の種(728、782、1607、462、1518、1782)は、根の直しの前も同じ形で破れる。

### main が進んで変わったこと

- **PR #1711**(負けた中身を控えに残す): 編集と項目の削除(384 走)が、`aside:body` 34 走から「何も破れない」になりました。
- **PR #1744**(#1721 の根の直し、ADR 110): 9 手と 7 手の知られた失敗 2 件が「何も破れない」になり、テストの名前と期待を書き換えました。乱歩 2500 本の `kept:add` は 3 本から 0 本です。ページの改名・移動と編集の筋書き 2 つは、一覧から `aside:body` を外しました(直す前の道具では、#1744 の前に出て、後に出ませんでした。直した道具では、前でも後でも出ません)。列 D と I は、`kept:moveto` が加わりました(ADR 110 の受け入れた代わり)。

## どのジョブが回すか、いくら掛かるか

- 回すのは `scripts/checks.mjs` の **`journal` ジョブ**です。その `cargo test --workspace` と `cargo test -p journal-core --no-default-features` が、通常の 11 件を回します。CI では、カバレッジの段(`cargo cov`)も、もう 1 回回します。
- 足される時間は、1 回の `cargo test` につき**約 5 秒**です(`it` 全体は、このコンテナで 21〜23 秒)。フック(PR を作る前)では 2 回で約 10 秒、CI では 3 回で約 15 秒です。
- **フックにも CI にも入れます**(通常のテストなので、何も設定しなくても入ります)。`#[ignore]` の 15 件(約 4 分)と 2500 本の乱歩(約 3.5 分ずつ)は、どちらにも入れません。手で回します。
- 時計の lint(PR #1681、`journal/clippy.toml`): 道具がシステムの時計を読むのは 1 か所(`drive.rs` の `stopwatch`、回した時間を報告に書くため。どの実行もそれを読まない)で、そこに理由を付けた `#[allow(clippy::disallowed_methods)]` を付けました。
- **検証の設定は、何も緩めていません。** `scripts/checks.mjs`、フック、CI の定義、カバレッジの下限、clippy の設定は変えていません。変えたのは `journal/journal-core/tests/it/` の下だけです。テストを消したり、弱めたりもしていません。

## 回し方

```bash
cargo test -p journal-core --test it sync_sim
```

```bash
cargo test -p journal-core --test it sync_sim -- --ignored
```

```bash
SIM_SEEDS=0..600 cargo test -p journal-core --test it sync_sim::walks_of_seeds -- --ignored --nocapture
```

```bash
SIM_SEED=343 SIM_KIND=kept:add SIM_JUMPS=1 cargo test -p journal-core --test it sync_sim::the_shortest_events_of_a_seed -- --ignored --nocapture
```

```bash
SIM_EVENTS="d0 add a 2; d1 body y; d1 write; d0 write; d0 scan; d1 body x; d1 write; d0 down docs/d/a.md; d0 scan" SIM_PRINT=1 cargo test -p journal-core --test it sync_sim::the_events_given -- --ignored --nocapture
```

環境変数: `SIM_SEEDS`、`SIM_STEPS`、`SIM_SKEWS`(台数もこれで決まる)、`SIM_PAGES`、`SIM_JUMPS`、`SIM_NO_WAITS`、`SIM_RECEIVER_TIME`、`SIM_SEED` と `SIM_KIND`、`SIM_EVENTS`、`SIM_PRINT`、`SIM_LIST`。`TMPDIR=/dev/shm` にすると速くなります。

## 限り

- 全順序は、2 台、変更 2 つまで。書き出しと送信は 1 手(`write`)。入れ替えても同じになる順は 1 回だけ回します(`World::apart`)。省いても終わり方が変わらないことは、`the_orders_left_out_give_no_other_end` で確かめています。
- 変更 3 つの筋書きは、400 の順を種から選びます。乱歩は 40 手、毎秒約 5 本(600 本で約 49 秒)。
- 書き出しは 1 手です。書き出しの途中(#1436、PR #1686)は、見られません。
- 端末の待ち時間は、システムの時計で測られているので、手として刻めません。筋書きは待たない端末、乱歩は待つ端末で回します。
- 走査がファイルを読む順は、製品の走査のまま(`read_dir`)です。順を決めるには `take <ファイル>` を使います。
- `touch`(中身は同じで、ファイルの時刻だけが後になる)は、筋書きに書いたときだけ起きます。

## 検証で分かったこと(順を教えずに、既にある問題を見つけ直せるか)

| issue | 結果 |
|---|---|
| #1642(#1667 の前の main) | 全順序で見つけた(232 走、16〜19 秒、11 手)。直しのあとは出ない |
| #1682 | 全順序(7 手)と種 |
| #1683 | 抽選した 400 順のうち 297 |
| #1684 | 抽選した順と乱歩(2 手に縮めた) |
| #1662 の歩行から #1721 | 乱歩で見つけ、9 手に縮めた。直しの試作 3 つと、マージの前の枝を、同じ 2500 + 2500 本で比べた |
| #1436 | 見つからない(書き出しが 1 手のため) |

## 確かめたこと(クラウドのコンテナ、Linux、4 コア、`origin/main` 72af29b54 をマージしたあと)

- `node scripts/checks.mjs run journal`(fmt、`cargo clippy --all-targets --workspace -- -D clippy::disallowed_methods`、`cargo test --workspace`、`cargo cov`、`--no-default-features`)と `run guard`(168 件): 通った。`cargo clippy --all-targets --workspace -- -D warnings` も通った。
- `cargo test -p journal-core --test it sync_sim`: 11 件が通った。`-- --ignored`: 15 件が通った(221 秒)。
- `cargo test --workspace` と `--no-default-features`: 全部通った(journal-core の lib 234、`it` 488、26 件は ignore。journal-server 83 + 38)。このコンテナは root で動くので、`setpriv --bounding-set=-dac_override,-dac_read_search` を付けて回した。付けないと、main の `writing_files` の 4 件(書けないフォルダを作るテスト)が落ちる。
- 乱歩 2500 本(時計の出来事なし)と 2500 本(`SIM_JUMPS=1`): 道具を直す前は、種ごとの結果が PR #1744 の枝で回したときと全部同じ。直したあとの違いは、上の「道具の誤報」に書いた。

## 確かめていないこと

- issue #1657 のチェック項目のうち、この PR がするのは、数え上げと種の道具、検査、回す数と時間です。**proptest の性質テスト(`item_merger.rs`、`page_matcher.rs`)と、ADR 062 の届く順 2 つは、していません。** そのため `Refs` にしています。
- Windows と macOS。本物の Dropbox。3 台以上。ページの改名・移動・削除を含む乱歩(`SIM_PAGES=1`)。
- 変異テスト(テストだけの PR のため)。
- 種 1604(#1756)の原因。
- 2 つめの直しで `aside:body` が消えた種(36 本と 35 本)のうち、1 つずつ読んだのは 144 と 1868 だけ。
- 前に #1721 の確かめで報告した「種ごとの違い」は、直す前の道具で、前と後を同じ道具で比べたもの。例 A〜J の判定は、直したあとも同じ。

Refs #1657
