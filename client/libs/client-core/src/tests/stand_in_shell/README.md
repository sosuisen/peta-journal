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
cargo test -p client-core --lib stand_in_shell                 # 普段の10件。約2秒（polaris、debug）
cargo test -p client-core --lib stand_in_shell -- --ignored --skip print_the
# 長い2件。約1分
cargo test -p client-core --lib stand_in_shell::print_the -- --ignored --nocapture
# 筋書きごとの穴を出す1件。約1分半
```

普段の10件は、`client`の`cargo test`で、フックでもCIでも回ります。`--ignored`の3件は、手で回します。

`--ignored`の4件は、次のとおりです。

- `long_scenarios_in_seeded_orders_find_no_hole_beyond_the_known_ones`：項目3つ、手5つの筋書き6つを、3つの境で、種1〜1500で回す。約1分。
- `no_item_stays_edited_after_a_click_outside_in_any_order`：入力欄の外をクリックする筋書きの、すべての順。数秒。
- `print_the_holes_of_every_scenario`：筋書きごとに、見つかった穴と、最初の回と、並べた数と時間を出す。直しのブランチを測るのに使う。約1分半。
  - 出力の1行は「`SCENARIO 名前 | orders N（すべての順）か seeds N（種1〜N） | 時間 | 穴 at 最初の回, ...`」です。続けて、穴ごとに最初の回のトレースを出します。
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
| #1695 | (c) |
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

## 知っている穴（2026-12-05のmain）

普段のテストは、mainで見つかる穴を、`cause`の名前で並べています（`every_order_finds`の`known`、`assert_eq!(found.causes(), [...])`）。
テストの上の日本語のコメントの「mainでは#Nで落ちる」が、同じ一覧です。

- 一覧は「今のmainで、この筋書きはこの穴で決まりを破る」という意味です。テストが通るのは、穴が一覧どおりであるときです。
- 穴を直すと、そのテストが落ちます。落ちた出力の`left`が今見つかった穴、`right`が一覧です。直した穴を、一覧とコメントから外してください。
- 新しい穴が出ると、`left`にその名前が増えます。続けて、その穴の最初の回のトレースが出ます。
- 穴の名前が「new:」で始まるものは、issueのない候補です。

| テスト | 境 | mainの穴 |
|---|---|---|
| `letters_typed_after_enter_go_into_the_new_item_in_any_order` | 本物 | #1610 |
| `letters_typed_after_an_arrow_from_a_typed_item_go_into_the_item_below_in_any_order` | 本物 | #1610、#1670 |
| `an_item_clicked_again_before_its_save_returns_stays_edited_in_any_order` | 本物 | #1695、new: a late view moves the field（#1714） |
| `the_text_of_an_item_left_is_kept_when_its_save_is_refused_in_any_order` | 本物 | #1696 |
| `an_undo_while_the_save_of_the_item_left_is_on_its_way_leaves_the_server_with_the_shown_text` | 広い（`ANY_ORDER`） | #1695、#1697、(f) |
| `enter_and_a_letter_typed_while_an_item_moves_go_into_a_new_item_in_seeded_orders` | 本物 | #1610、#1636 |
| `no_item_stays_edited_after_a_click_outside_in_seeded_orders` | 本物 | new: a late view moves the field（#1714） |

筋書きごとの穴は、`print_the_holes_of_every_scenario`で見られます。

#1607は、行から消えて戻る項目（畳む、ページを移る）を、まだ手に入れていないので表せません。
#1700は、(d)を落ち着いたときに改めてから、mainでは見つからなくなりました。

## 決定的であること

同じ種で2回回し、同じ回になることを、普段のテストで確かめています（`the_same_seed_gives_the_same_run`、`every_order_twice_gives_the_same_orders_and_holes`）。
コアの`ClientId::new`は種のないUUIDですが、SSEの自分の変更を見分けるのにだけ使われ、要求には載りません。
そのため、コアには手を入れていません。
