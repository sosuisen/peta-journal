# 本物のコアと模型のシェル（#1658、ADR 106の決定2）

本物のコア（`PetaApp::update`）を、テストの中の模型のシェルと、偽のサーバーにつなぎます。
コアに届く出来事の順を入れ替えて回し、決まりが成り立つかを確かめます。
小さい筋書きでは、届く順を**すべて**並べます。長い筋書きでは、種から順を選びます。

設計メモは、#1658の2026-12-05のコメントにあります。

## ファイル

| ファイル | 役割 |
|---|---|
| `world.rs` | コア、模型のシェル、偽のサーバーを1つの世界に置く。届けてよい出来事の一覧（`steps`）と、1つを届けること（`deliver`）、決まりの確かめ |
| `driver.rs` | すべての順を並べる（`every_order`）、種で選ぶ（`seeded`、`by_seed`）。破れた決まりを、知っている穴に分ける（`cause`） |
| `reference.rs` | 利用者の手を、正しい小さなアウトライナーに当てた結果。決まり(a)の比べる相手 |
| `mod.rs` | 筋書きとテスト |

## 届けてよい出来事

| 出来事 | 届けてよいとき |
|---|---|
| 利用者の次の手（文字、Enter、先頭でBackspace、上下の矢印、クリック、入力欄の外をクリック、取り消し、項目を下へ移す、最初の行でShift+↑） | 筋書きの手が残っているとき。順に1つずつ |
| シェルが送ったものがコアに届く | 送った順に1つずつ |
| シェルが描く | コアのviewが、前に描いたときから変わったとき |
| 注文の入力欄がキーボードを取る | 古い注文から。その行と、その注文と同じ更新のviewが描かれているとき |
| サーバーが答える、または断る | どの要求からでも（`arrive_in_order`のときは古い要求から）。断るのは、筋書きの`may_fail`にある操作だけ |
| クリックで離れた入力欄の外れが、コアに届く | `late_blur`のとき。そのクリックの`EditRequested`がコアに届いたあと、いつでも |
| タイマーが鳴る | タイマーがあるとき（`timers_at_the_end`のときは、ほかに届けるものがないときだけ） |

公平さのために、トレースが60行を超えたら、描くことが、ほかの出来事より先になります。
描かないシェルは、返されたキーを何度も預け直し、回が終わらないためです。

## 模型のシェル

ADR 104とADR 087のとおりに動きます。

- 編集を移しうるキーを送ってから、その結果を描くまでの間と、最後に描いたviewの`keyRelayHolding`が真の間は、キーを`KeyHeld`で預けます。
  mainには`OutlineView.pressed`がないので、「そのキーがコアに届いたあとの最初の描画」で、預ける間を終えます。
- 入力欄の本文を行の本文で書き換えるのは、行の`told`が、シェルが付けた最後の番号と等しいときだけです。入力欄を開き直すときも同じです。
- 注文の入力欄は、その注文と同じ更新のviewを描いてから、キーボードを取ります（ADR 104の決定3「返したキーを入れる順」）。
  はじめはこれを守らず、古いviewのカーソルや`keyRelayHolding`で返されたキーを入れていました。#1715と、#1636の「項目を下へ、Enter、y」は、そのための誤りでした（2026-12-05に直した）。
- 注文の入力欄がキーボードを取ると、返されたキーを入れ、名前のあるキーは押してから答えます。
  返されたキーは、利用者が打ったのと同じに扱います。名前のあるキーを押したあとは、そのあとのキーをまた預けます（3a）。
- クリックでは、その項目の入力欄がキーボードを取り、`EditRequested`を送り、続けて前の項目の`EditFinished`を送ります。
  `late_blur`のときは、前の項目の`EditFinished`を、あとで別に届けます（stickies-winの`FinishEditingLater`）。
- 入力欄の外をクリックすると、キーボードを持つ入力欄の`EditFinished`を送ります。
- Shift+↑では、`ShiftSelect`を送り、入力欄を閉じます。参照のアウトライナーは選択に移り、そのあとのキーは、クリックまでどこにも入りません。(g)は、最後に編集から出た手（外のクリックか、Shift+↑）のあとに、編集中の項目が残らないことを確かめます。
- 先頭でないBackspaceは、何もしません。参照のアウトライナーも同じです。文字を消すBackspaceは、どちらも知りません。
- `move_blur`のときは、入力欄の行が別の位置に描かれると、その入力欄が外れ、`EditFinished`を送ります。
- 返されたキーは、前の押下の描画がまだなら、もう一度預けます（ADR 104の3aの1つの読み方。トレースの「the shell holds a given-back key again」）。

## 境

境（`world.rs`の`Bounds`）は、届けてよい出来事を決めます。広い境で見つかる穴は、本物のシェルでは起きないことがあります。

| 定数、欄 | 何を許すか | 本物のシェルで |
|---|---|---|
| `IN_ORDER`（本物の境） | 利用者は自動保存より速く打つ。要求は、コアが出した順にサーバーへ届き、順に答えられる | 起きる。どのシェルも、要求を1本の行列で1つずつ送る（`client_core_api::policy::InOrder`、ADR 052） |
| `ANY_ORDER` | 要求が、どの順でもサーバーへ届く | 起きない。#1697は、この境でだけ見つかる |
| `late_blur`（`LATE_BLUR`） | クリックで離れた入力欄の外れが、あとで届く | stickies-winの`FinishEditingLater` |
| `move_blur` | 行が別の位置に描かれると、その入力欄が外れる | シェルによる |
| `save_last` | 保存（`UpdateItem`）は、ほかに届けるものがないときだけ答える | 起きない。広い境 |
| `redraw_blur` | ほかの行が描き直されると、入力欄が外れる | 誤った穴を出すので、stickies-winの答え（#1658）を待っている |
| `held` | シェルが`KeyHeld`で預けたあと、いつまで預けるか。`Drawn`（既定、今のADR 104）、`Counted`（#1716の案1：そのキーを数えたviewまで。注文で返されたキーは止めない）、`Returned`（#1716の案2：預けたキーが注文で戻るまで） | 今のシェルは`Drawn` |
| `overtaken` | 追い越された注文への答え方。`First`（既定、古い注文から答える）、`Never`（答えない）、`After`（新しい注文のあとに答える） | stickies-winは`First`。KotlinとiOSは、離れる欄の`EditFinished`の直後に答える。Webは、あとで欄がフォーカスを取ったときに答える |

`Never`と`After`では、追い越された注文のキーを、新しい注文の入力欄に入れます。本物のシェルがそうするかは分かりません。そこから出る食い違いは、「model: keys of an overtaken order」として、穴と分けます。

## 確かめる決まり

| 決まり | いつ | 何を |
|---|---|---|
| (a) `Letters` | 落ち着いたとき | コアの項目の本文（並び順）が、参照のアウトライナーと等しい。取り消しを含む筋書きでは比べない |
| (b) `StillHolding` | 落ち着いたとき | コアが何も預かっていない。答えられない注文が残っていない |
| (c) `FocusWithoutEdit` | 落ち着いたとき | キーボードを持つ入力欄の項目を、コアが編集している |
| (d) `OrderWithoutNumber` | `FocusEditor`のたびと、落ち着いたとき | 注文は、その番号がviewに出たあとに来る。落ち着いたとき、番号と注文の数が等しい |
| (e) `ServerDiffers` | 落ち着いたとき | どの項目でも、コアの本文と、偽のサーバーの本文が等しい |
| (f) `LeftOpen` | 落ち着いたとき | キーボードを持つ入力欄の項目のほかに、編集中の項目がない |
| (g) `EditedAfterOutside` | 落ち着いたとき | 利用者の最後の手が入力欄の外のクリックなら、編集中の項目がない |

(c)と(d)は、はじめは出来事のたびに確かめていました。1つの出来事で注文を2つ出すコアや、途中で一度ずれて戻る順を、穴と数えてしまうため、落ち着いたときに改めました（2026-12-05）。

## 回し方

```sh
cd client
cargo test -p client-core --lib stand_in_shell                 # 普段の12件。約5秒
cargo test -p client-core --lib stand_in_shell -- --ignored --skip print_the
# 長い3件。約2分
cargo test -p client-core --lib stand_in_shell::print_the -- --ignored --nocapture
# 筋書きごとの数を出す1件（物差し）。約3分
```

時間は、spica（Ubuntu）のdebugのビルドで、2026-12-10に測ったものです。

普段の12件は、`client`の`cargo test`で、フックでもCIでも回ります。`--ignored`の4件は、手で回します。

`--ignored`の4件は、次のとおりです。

- `long_scenarios_in_seeded_orders_find_no_hole_beyond_the_known_ones`：項目3つ、手5つの筋書き6つを、3つの境で、種1〜1500で回す。
- `no_item_stays_edited_after_a_click_outside_in_any_order`：入力欄の外をクリックする筋書きの、すべての順（約1万2千通り）。
- `an_undo_while_the_save_of_the_item_left_is_on_its_way_leaves_the_server_with_the_shown_text_in_any_order`：保存が届く前の取り消しの、すべての順（約1万1千通り）。普段の回は、同じ筋書きを種200で回す。
- `print_the_holes_of_every_scenario`：筋書きごとに、何通りのうち何通りで決まりが破れたかを、穴ごとと決まりごとに数えて出す。直す前と後を、同じ測り方で比べるための物差しである（下の「物差し」）。
  - 出力の1行は「`SCENARIO 名前 | orders N（すべての順）か seeds N（種1〜N） | 時間 | broken in M of N | 穴 in K (first at 最初の回), ... | rules: 決まり K, ...`」です。
    - `broken in M of N`：N通りのうち、決まりが1つ以上破れたのがM通り。
    - `穴 in K (first at i)`：その穴に分けた破れが出たのがK通りで、最初はi回目。1つの回が、2つ以上の穴に数えられることがある。
    - `rules: 決まり K`：その決まり（`world.rs`の`Broken`）が破れたのがK通り。1つの回で同じ決まりが何度破れても、1と数える。
    - すべての順を2万まで並べても終わらない筋書きは、`orders 20000 (did not end)`と出す。
  - 続けて、穴ごとに最初の回のトレースを出します。
  - すべての順が2万を超えて終わらない筋書きは、同じ筋書きを種3000でも回し、「`seeds 3000 (orders did not end)`」の行を足します。
  - 環境変数`SIS_ONLY`に、`|`で区切った言葉を渡すと、名前にその言葉を含む筋書きだけを回します（例：`SIS_ONLY="Enter x, click|move Enter"`）。
  - 環境変数`SIS_OVERTAKEN=all`で、`overtaken`の3つの答え方を順に回し、「`MODE First`」などの行で区切ります。
  - `SIS_OVERTAKEN`に`never`、`after`、`drop`、`letters`を渡すと、その答え方だけで回します。`drop`は#1702の「捨てる」（今のstickies-winと、#1633のあとのSwift）、`letters`は「文字だけ回す」です。`never`と`after`は「全部回す」です。
  - 環境変数`SIS_HELD`に`counted`か`returned`を渡すと、`held`をその形にします。
  - 環境変数`SIS_SEEDS`に数を渡すと、種で回す筋書きを、少なくともその数の種で回します。
  - 環境変数`SIS_LONG`があると、長い筋書き6つを、本物の境と種1500（`SIS_SEEDS`があればその数）で足します。

直しのブランチを測るときは、そのブランチにこのブランチを取り込んだ使い捨てのブランチを作り、最後の1件を回します。

落ちたテストは、決まりごとに、最初に破れた回のトレースと、選んだ番号の列（`picks`）を出します。
種で選んだ回は、`by_seed(&case, seed)`で、同じ回を回し直せます。

## 穴の分け方

破れた決まりは、トレースの印で、知っている穴に分けます（`driver.rs`の`cause`）。

| 名前 | 印、決まり |
|---|---|
| #1610 | (a)。預かっていないコアに`KeyHeld`が届き、注文も出ない |
| #1613 | (a)。コアが預かったキーより、注文で返したキーが少ない |
| #1636 | (a)、(b)、(e)。注文が名前のあるキーを返した |
| #1670 | (a)、(c)、(f)。文字が、利用者のいない項目の入力欄に入った |
| #1737 | (c)、(f)。取り消しを含む回（トレースに`user: Undo`がある）の(c)と(f)で、上の名前に当たらないもの。2026-12-10のmainで、筋書きごとに最初に出た回のトレースは、#1737の形（取り消しのあとに届いた保存の答えで、待っていた下への移動が効き、編集が下の項目へ移る）だった。ほかの回は1つずつは見ていない。#1737を直したあとに、取り消しを含む別の形が出ても、この名前になる。2026-12-10までは#1695と呼んでいた（#1695は#1699で直り、閉じた） |
| (c) the core does not edit the item of the field | (c)。上のどれでもない |
| #1696 | (e)。サーバーが保存を断った |
| #1697 | (e)。取り消しを含む |
| #1700 | (d) |
| #1704 | #1670の印と、名前のあるキーを返した注文の両方 |
| #1716 | (a)。預かっていないコアに届いたキーが、注文で返った。そのあとに打ったキーが、欄に直接入って追い越した |
| L6: keys held over a selection pull the edit back | (a)、(c)、(f)、(g)。Shift+↑で選択に移ったあとも、預かったキーが項目へ返り、編集へ引き戻す（PR #1706の見直しのL6） |
| 中1: a stale answer sends the edit back | どの決まりでも。追い越された古い注文の答えで、コアが、新しい注文の項目でない前の項目へ、編集を戻す（#1646の見直しの中1。#1706で直る） |
| 3a: held keys go to the item clicked | (a)。預かったキーが、`EditFinished`で、クリックした項目へ返った。ADR 104の3aの設計どおりで、穴ではない。参照のアウトライナーは時刻を知らないので、打った項目に置く |
| model: keys of an overtaken order | (a)。`overtaken`が`Never`か`After`で、追い越された注文のキーを新しい入力欄に入れた。模型の決めごとによる |
| new: a late view moves the field | 利用者が出た項目へ、遅れたviewか注文が入力欄を戻す |
| new: an order puts the cursor back | (a)。キーボードを持つ入力欄への新しい注文が、打った文字の前へカーソルを戻す。#1715は模型の誤りだった。直したあとは見つかっていない |
| new: saves overtake | (e)。どの印もない |
| model: a given-back key held again | (a)。返されたキーを、シェルがもう一度預けた。模型の読み方による |
| (f) an item left stays edited | (f)。上のどれでもない |
| (g) an item stays edited after a click outside | (g)。遅れた注文がない |

## 知っている穴（2026-12-10のmain、c990a6de7）

普段のテストは、mainで見つかる穴を、`cause`の名前で並べています（`every_order_finds`の`known`、`assert_eq!(found.causes(), [...])`）。
テストの上の日本語のコメントの「mainでは#Nで落ちる」が、同じ一覧です。

- 一覧は「今のmainで、この筋書きはこの穴で決まりを破る」という意味です。テストが通るのは、穴が一覧どおりであるときです。
- 穴を直すと、そのテストが落ちます。落ちた出力の`left`が今見つかった穴、`right`が一覧です。直した穴を、一覧とコメントから外してください。
- 新しい穴が出ると、`left`にその名前が増えます。続けて、その穴の最初の回のトレースが出ます。
- 穴の名前が「new:」で始まるものは、issueのない候補です。

| テスト | 境 | mainの穴 |
|---|---|---|
| `letters_typed_after_enter_go_into_the_new_item_in_any_order` | 本物 | なし（#1610の形は出ない） |
| `letters_typed_after_an_arrow_from_a_typed_item_go_into_the_item_below_in_any_order` | 本物 | なし（ADR 120の4つ目のPRで、#1670の形は出ない） |
| `an_item_clicked_again_before_its_save_returns_stays_edited_in_any_order` | 本物 | なし（#1699で直った） |
| `the_text_of_an_item_left_is_kept_when_its_save_is_refused_in_any_order` | 本物 | #1696、#1696: a refused save leaves its item awaiting |
| `an_undo_while_the_save_of_the_item_left_is_on_its_way_leaves_the_server_with_the_shown_text_in_seeded_orders`（種200）と`..._in_any_order`（`--ignored`） | 広い（`ANY_ORDER`） | #1697（#1737は、ADR 120の4つ目のPRで出ない） |
| `enter_and_a_letter_typed_while_an_item_moves_go_into_a_new_item_in_seeded_orders` | 本物 | なし（#1610と#1636の形は出ない） |
| `no_item_stays_edited_after_a_click_outside_in_seeded_orders`と`..._in_any_order`（`--ignored`） | 本物 | new: a late view moves the field（#1714） |

#1607は、行から消えて戻る項目（畳む、ページを移る）を、まだ手に入れていないので表せません。
#1700は、(d)を落ち着いたときに改めてから、mainでは見つからなくなりました。

## 物差し（直す前の値）

client-coreの穴を根本で直すとき、直す前と後を、同じ測り方で比べるための値です。
`print_the_holes_of_every_scenario`を、環境変数なし（`overtaken`は`First`、`held`は`Drawn`）で回した結果です。
「通り」は、すべての順（`orders`）か、種1〜N（`seeds`）の回の数です。

直しのブランチを測るときは、そのブランチで同じコマンドを回し、`SCENARIO`の行を比べます。

```sh
cd client
cargo test -p client-core --lib stand_in_shell::print_the -- --ignored --nocapture | grep '^SCENARIO'
```

値は、2026-12-23に、mainの3602a990eをADR 120の4つ目のPR（出口の動作、保存の番号、矢印ですぐに編集を移す）のブランチへ取り込んだコードで、31の筋書きを測り直したものです。
このコードは、Read と Select で届いた`KeyHeld`のキーを、最後に編集した項目が今のページにあればその項目へ返します（#1867）。#1858（ADR 120の1つ目のPR）は、このキーを捨てる形にしていました。#1867がその形を戻したので、3つの筋書き（`x Enter, click a, y, move blur`、`Enter ShiftUp x`、`Enter ShiftUp x, click a, y z`）の値は、捨てる形で測った値ではなくなりました。
ADR 120の4つ目のPR（出口の動作、保存の番号、矢印ですぐに編集を移す）で変わった7つの筋書き（`x Down y`、`x Down, refused`、`x Down undo`、`x Down undo, in order`、`Enter ShiftUp x, click a, y z`、`Enter y, click b, z`、`Enter x, click b, y`）も、入れ替えました。`x Down undo`は、矢印のあとに保存の答えを待たなくなったので、すべての順の数が減りました。`x Down, refused`の「#1696: a refused save leaves its item awaiting」は、断られた項目が、クリックで出たときと同じく、保存待ちのまま残る形です（ADR 120の決定5と10。失敗の扱いは#1696で決める）。
同じPRで、保存待ちのまま選択のキー（Undo、移動、削除）を押す3つの筋書き（`x ShiftUp undo`、`x ShiftUp move`、`x ShiftUp delete`）を足しました（決定10の測定）。キーを捨てる形で測ったときは、順の数と破れた回が、278と170、268と108、228と108でした。キーを返す形（#1867）では、返ったキーが編集へ引き戻すので、順の数も破れた回も増えました。

| 筋書き | 境 | 回 | 破れた回 | 穴（その穴が出た回） | 決まり（その決まりが破れた回） |
|---|---|---|---|---|---|
| letters only | 本物 | すべての順 33 | 0 | — | — |
| x Enter y | 本物 | すべての順 482 | 0 | — | — |
| x Down y | 本物 | すべての順 732 | 0 | — | — |
| x click b, a | 本物 | すべての順 1118 | 0 | — | — |
| x click b, a, outside | 本物 | すべての順 12233 | 9953 | new: a late view moves the field 9953（最初は1回目） | FocusWithoutEdit 6390, EditedAfterOutside 3563 |
| x Down, refused | 本物 | すべての順 20 | 10 | #1696 10（最初は2回目）, #1696: a refused save leaves its item awaiting 10（最初は2回目） | ServerDiffers 10, LeftOpen 10 |
| x Down undo | 広い | すべての順 7960 | 1814 | #1697 1814（最初は2回目） | ServerDiffers 1814 |
| x Down undo, in order | 本物 | すべての順 6146 | 0 | — | — |
| move Enter y | 本物 | 種 100 | 0 | — | — |
| move undo y | 本物 | 種 20 | 0 | — | — |
| x click b, outside | 本物 | すべての順 492 | 327 | new: a late view moves the field 327（最初は1回目） | FocusWithoutEdit 327 |
| x click b, y, click a, outside | 本物 | 種 3000 | 2699 | new: a late view moves the field 2699（最初は1回目） | FocusWithoutEdit 2211, EditedAfterOutside 488 |
| x click b, a, outside, late blur | 本物 | 種 3000 | 2539 | new: a late view moves the field 2539（最初は2回目） | FocusWithoutEdit 2291, EditedAfterOutside 248 |
| x click b, a, move, outside, late blur | 本物 | 種 3000 | 2930 | new: a late view moves the field 2930（最初は1回目） | Letters 334, FocusWithoutEdit 1684, EditedAfterOutside 1126 |
| x click b, a, move, outside, late blur, move blur | 本物 | 種 3000 | 2937 | new: a late view moves the field 2937（最初は1回目） | Letters 334, FocusWithoutEdit 1682, EditedAfterOutside 1135 |
| x click b, a, move, outside, any order, late blur, move blur | 広い | 種 5000 | 4876 | new: a late view moves the field 4876（最初は2回目） | Letters 549, FocusWithoutEdit 2685, EditedAfterOutside 1992 |
| x click b, a, move, outside, save last, late blur, move blur | 広い | 種 3000 | 2902 | new: a late view moves the field 2902（最初は2回目） | Letters 354, FocusWithoutEdit 1572, EditedAfterOutside 1214 |
| x click b, y, save last, late blur, move blur | 広い | 種 3000 | 0 | — | — |
| x click b, y, save last, late blur, redraw blur | 広い（redraw_blurは誤った穴を出す） | 種 3000 | 333 | new: a late view moves the field 333（最初は12回目） | Letters 333 |
| x click b, y, any order, late blur, move blur | 広い | 種 3000 | 0 | — | — |
| x Enter, click a, y, move blur | 本物 | 種 3000 | 2758 | (c) the core does not edit the item of the field 185（最初は45回目）, click in hold: keys after the click follow the move 2573（最初は2回目） | Letters 2573, FocusWithoutEdit 1556, LeftOpen 16 |
| Enter ShiftUp x | 本物 | 種 300 | 288 | #1716 17（最初は39回目）, L6: keys held over a selection pull the edit back 288（最初は1回目） | Letters 288, FocusWithoutEdit 288 |
| Enter ShiftUp x, click a, y z | 本物 | 種 1000 | 993 | #1613 107（最初は2回目）, #1636 30（最初は18回目）, #1716 33（最初は11回目）, L6: keys held over a selection pull the edit back 868（最初は1回目）, click in hold: keys after the click follow the move 39（最初は39回目）, new: a late view moves the field 1（最初は652回目） | Letters 991, FocusWithoutEdit 804, LeftOpen 33 |
| Enter Enter y | 本物 | 種 1000 | 11 | #1716 11（最初は323回目） | Letters 11 |
| Enter y, click b, z | 本物 | 種 1000 | 775 | 3a: held keys go to the item clicked 78（最初は1回目）, click in hold: keys after the click follow the move 697（最初は2回目） | Letters 762, FocusWithoutEdit 534, LeftOpen 534 |
| Enter x, click b, y | 本物 | 種 300 | 237 | 3a: held keys go to the item clicked 28（最初は1回目）, click in hold: keys after the click follow the move 209（最初は2回目） | Letters 235, FocusWithoutEdit 154, LeftOpen 154 |
| Enter Up x | 本物 | 種 300 | 280 | #1704 280（最初は1回目） | Letters 280, FocusWithoutEdit 280, LeftOpen 280 |
| Enter, Backspace at start, y | 本物 | 種 300 | 0 | — | — |
| x ShiftUp undo | 本物 | すべての順 6146 | 6146 | L6: keys held over a selection pull the edit back 6146（最初は1回目） | EditedAfterOutside 6146 |
| x ShiftUp move | 本物 | すべての順 15790 | 15630 | L6: keys held over a selection pull the edit back 15630（最初は1回目） | FocusWithoutEdit 15630 |
| x ShiftUp delete | 本物 | すべての順 410 | 290 | #1716 290（最初は1回目）, L6: keys held over a selection pull the edit back 290（最初は1回目） | Letters 290, FocusWithoutEdit 290 |

- 1つの回が、2つ以上の穴や決まりに数えられることがあります。そのため、穴ごとの回を足しても、破れた回にはなりません。
- 「3a: held keys go to the item clicked」は、ADR 104の3aの設計どおりで、穴ではありません。参照のアウトライナーが時刻を知らないために数えられます。
- 「new: a late view moves the field」は#1714、「click in hold」は#1704のレビューで見つかった形です。「#1636」の名前は、注文が名前のあるキーを返した印で分けたもので、#1636（outliner-react）は閉じています。
- 境の「本物」には、`late_blur`と`move_blur`を含みます。どちらも、サーバーの順ではなく、シェルが外れを送る時期の境です。

## 決定的であること

同じ種で2回回し、同じ回になることを、普段のテストで確かめています（`the_same_seed_gives_the_same_run`、`every_order_twice_gives_the_same_orders_and_holes`）。
コアの`ClientId::new`は種のないUUIDですが、SSEの自分の変更を見分けるのにだけ使われ、要求には載りません。
そのため、コアには手を入れていません。
