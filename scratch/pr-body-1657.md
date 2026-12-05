## 概要

フォルダ同期を、順序を決められるシミュレーションとして回す道具を足します(ADR 106 の決定 2、issue #1657 の第 1 段)。テストだけの PR で、**製品のコードは変えていません**。

- 本物の `JournalCore` を 2 台(3 台も可)、それぞれのフォルダで動かし、共有フォルダ(Dropbox)の模型と、出来事の順を決める駆動の道具でつなぎます。
- 時刻は道具が決めます。端末の時計は止めた時計で、ファイルの時刻も道具が付けます。同じ出来事の列は、日付とファイルまで同じ結果になります(テストで確かめています)。
- 小さい筋書きは**全部の順**を回し、長い筋書きは**種から選んだ順**と**種の乱歩**で回します。失敗すると、種と出来事の列を出し、そのまま再生できます。
- この道具は、#1721 の根の直しがマージされるときの見張りになります。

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

通常の `cargo test` で回るもの(7 件、**約 2.5 秒**。このコンテナ、4 コアで 2.48 秒):

| テスト | 中身 |
|---|---|
| `the_events_of_a_run_read_back_as_they_were_written` | 出来事の文字の形の往復 |
| `the_same_events_give_the_same_twice` | 同じ列は 2 回とも同じ結果(別のひな形でも) |
| `every_order_of_an_edit_and_a_deletion_of_its_page` | 全順序(25 走)。何も破れない |
| `eight_short_walks_break_no_rule_that_is_not_known` | 乱歩 8 本。知られていない決まりを破らない |
| `an_item_added_is_lost_when_two_files_of_the_other_device_follow` | **知られた失敗 #1721**(9 手)。今の動きを書いた。直ると落ちる |
| `an_item_not_written_yet_is_lost_after_the_time_of_its_file_alone_rises` | **知られた失敗 #1721**(7 手、ファイルの時刻だけが後になる)。同上 |
| `a_later_change_of_a_page_property_is_undone_by_a_file_of_the_other_device` | **受け入れた動き**(#1682、ADR 108): ページのプロパティ(タグを含む)の後の変更が元に戻る |

`item_merge.rs`: `an_item_moved_to_another_page_keeps_its_id_when_the_file_of_its_old_page_comes_first` は通ります。`…_new_page_comes_first` は `#[ignore]` の知られた失敗です(項目が新しい id になる。#1683 と同じ枝)。

`-- --ignored` で回るもの(15 件、**約 232 秒**): 全順序 6 件、抽選した 400 順 5 件、省いた順の確かめ 1 件、手で回す入口 3 件。破れると知られている決まりは、筋書きごとの一覧に、issue と一緒に書いてあります。筋書きは、一覧にない決まりを破ったときと、**一覧の決まりを破らなくなったとき**に落ちます。

| 一覧の印 | issue |
|---|---|
| `kept:add` | #1721 |
| `aside:body`(ファイルに書き出したあとで負けた編集が、控えに無い) | #1642。PR #1711(ADR 105 決定 4)は、どのファイルにも無い中身(前の同期のあとで変えた項目)だけを控えに残す。別のページへの移動に負けた編集は #1731 |
| `aside:add`(まだ書き出していない足した項目が、控えなしで消える) | #1721 |
| `kept:prop`、`kept:tag`、`aside:prop`、`aside:tag`、`alike:pages`、`asked:page-still-here:tag` | #1682(受け入れた動き、ADR 108) |
| `items:nobody-made*`、`kept:moveto` | #1683 |
| ページの改名・移動と編集(`pages:*`、`alike:ids` など) | #1684 |

### マージの順で変わること

- **PR #1711 は入りました**(main 4043b6c0e をマージ済み)。変わったのは 1 つです: `every_order_of_an_edit_and_a_deletion_of_one_item`(編集と項目の削除、384 走)が、`aside:body` 34 走から「何も破れない」になり、一覧から外しました。2 台が同じ項目を編集する筋書きの `aside:body` は残ります(578 走のうち 8 走。いちばん短い形は、先の編集をファイルに書き出したあとで、もう 1 台の conflicted copy に負ける 6 手)。乱歩 2500 本では、`aside:body` が 237 本から 102 本(時計の出来事あり: 251 本から 106 本)に減りました。
- **#1721 の直しが入ると**: 上の知られた失敗 2 件が落ちます。期待を「何も破れない」に書き換えます。それが、この道具の役目です。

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
| #1662 の歩行から #1721 | 乱歩で見つけ、9 手に縮めた |
| #1436 | 見つからない(書き出しが 1 手のため) |

## 確かめたこと(クラウドのコンテナ、Linux、4 コア、`origin/main` 4043b6c0e をマージしたあと)

- `cargo fmt --check`、`cargo clippy --all-targets --workspace -- -D warnings`: 通った。
- `cargo test -p journal-core --test it sync_sim`: 7 件、2.48 秒。`-- --ignored`: 15 件が通った(232 秒)。
- `cargo test --workspace` と `--no-default-features`: journal-core の `it` で 454 件が通り、**4 件が落ちた**。落ちたのは main の `writing_files` の 4 件(書けないフォルダを、モード 0o555 で作るテスト)で、このコンテナは root で動くので、フォルダに書けてしまう。この PR のテストではない。ほかのクレートは全部通った。

## 確かめていないこと

- root でない利用者での `cargo test --workspace`(上の 4 件)。Windows と macOS。本物の Dropbox。3 台以上。
- 変異テスト(テストだけの PR のため)。

Refs #1657
