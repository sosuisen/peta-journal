## 概要

ADR 105 の決定 1、2、3 を `journal-core` に入れます。決定 4（`.conflict` のファイル）は含みません。

- **決定 1**: 端末は、ほかの端末のデータから読んだ日付を時計に見せます。取り込んだあとにその端末でした変更は、取り込んだ日付より後の日付になります。
- **決定 2**: 下の時計の今 + 10 分より後の日付は無視します。10 分までは上げません。
- **決定 3**: 起動のとき、DB のいちばん後の日付（上限を超える物を除く）から時計を始めます。`items.modified_date` に索引を足します（スキーマの版 9）。
- 全ケース表（ADR 105 の付録、656 通り）を、テストとしてリポジトリに入れます（#1657 の最初の項目）。

Refs #1642
Refs #1657

## 変えた所

| 所 | 変更 |
|---|---|
| `clock.rs` | `RisingClock::sees(date)`、`latest_followed()`、`RISE_LIMIT_MILLIS`（10 分） |
| `db.rs` | `Db::sees`、`Db::latest_followed` |
| `import_service.rs` | `show_dates`。`import_content` と `merge_copy` が、ファイルを解析した直後、`now_millis` の前に呼ぶ |
| `definitions_file.rs` | `put_together` が、相手の版の各定義の `modified` と `deleted` を見せる |
| `property_repository.rs` | `sees`（`Db::sees` へ渡すだけ） |
| `database_initializer.rs` | 移行 `index_item_dates`（版 9）。`initialize` が `latest_date` を読んで時計に見せる |

### 取り込みの道と、時計に見せる所

日付の入ったファイルを解析する所は、次の 3 つだけです（`OutlineMarkdownParser::parse` と `definitions_file::read` の呼び出しを `grep` で確かめました）。

| 道 | 見せる所 | 見せる日付 |
|---|---|---|
| ページのファイル（アトラスのページを含む） | `import_content` | フロントマターの `modified`、各項目の `modified` |
| ページの競合コピー | `merge_copy` | 同じ |
| `settings/properties.json` とその競合コピー（`take_in`、`take_in_copy`） | `put_together` | 各定義の `modified` と `deleted` |

これ以外に、ファイルから日付を取り込む道はありません。ファイルシステムの更新時刻は見せません。

## 作るときに決めたこと

- 移行は `CREATE INDEX IF NOT EXISTS` にしました。テストの道具 `started_again_from_version` は、表をそのままにして版だけを戻します。索引がすでにある DB でも移行が通る必要があります。
- 起動のときの読み取りは `Db::open` ではなく `database_initializer::initialize` に置きました。表ができたあとでないと読めないためです。
- `Device::acts_after` を直しました。今までは、相手の日付との差の分だけ下の時計を進めていました。端末の日付が下の時計より先にあると（取り込んだあとはそうなります）、それでは足りません。下の時計そのものを、相手の日付より後へ進めます。約束（「次の変更は、相手がこれまでに付けたどの日付より後になる」）は変えていません。
- 時計をずらす道具は、テストの道具として残しました。
  - `Device::with_clock_ahead_by(dir, millis)`: 時計が進んだ（負なら遅れた）端末を作る。
  - 環境変数 `JOURNAL_TEST_A_AHEAD_MILLIS`: `two_devices_made` で作るすべての 2 台のテストで、A の時計を進める（負なら B を進める）。指定がなければ何もしません。手で回して「2 台の時計が合っていることに頼るテストがない」ことを確かめる物です。
  - 理由: ADR 105 の効き目を測り直せるようにするためです。遅れている側の時計を戻すのではなく、進んでいる側を進めます。時計を戻すと、その端末の日付は止まったままになり、「時計を戻した端末」という別の場面を測ってしまうためです。

## テスト

### 新しいテスト

- `clock.rs`（単体、8 件）: 見せた日付より後を返す。戻らない。下の時計が追いつけば下の時計に従う。今 + 10 分ちょうどは覚える。それより後は無視する。無視した日付も、時間がたてば覚える。上限は下の時計から数える。
- `database_initializer.rs`（単体、8 件）: 新しい DB に索引がある。版 8 の DB に索引ができる。いちばん後の日付は索引で探す（`EXPLAIN QUERY PLAN`）。起動のとき、5 つの表のどれにあっても、いちばん後の日付から始める。上限ちょうどは取り、それより後は除く。上限を超える日付があっても、内のいちばん後から始める。
- `tests/it/clocks_apart.rs`（2 台、21 件）: ずれ 3 秒、5 分、10 分 − 1 ミリ秒で、
  - 遅れた端末の、取り込んだあとの編集、削除、定義の削除、定義の追加し直しが残る（届く順 2 通り）。
  - 進んだ端末の削除が、遅れた端末で効く。
  - アトラスのカード、ページの競合コピー、定義の競合コピーでも同じ。
  - ページの日付だけ、項目の日付だけが先でも覚える。
  - 上限を超える日付（11 分、1 日、1 年、手で書いた日付、定義の日付）では、取り込んだ端末の日付が動かない。
  - 1 つのファイルに上限の内と外の日付があれば、内だけを覚える。
  - **限界**: 10 分より大きく遅れた端末の編集は、今までと同じく負ける（`an_edit_by_a_device_more_than_ten_minutes_behind_still_loses`）。
  - 再起動のあとの編集と定義の削除も残る。DB に上限を超える日付があっても、そこから始めない。
  - 1 日、1 年進んだ時計は、3 台目に広がらない。
- `tests/it/sync_matrix.rs`: 全ケース表（下）。

### 全ケース表のテスト（`sync_matrix.rs`）

- 41 組 × 順番あり・同時 × 書き出し済みかどうか × 届く順 2 通り × どちらの時計が進んでいるか × ずれ（3 秒、5 分）= 656 通り。ずれなしの 328 回と合わせて 1640 回動かします。
- **期待は結果の表ではなく、規則で書きました。**
  1. 順番ありの変更は、ずれが上限の内なら、時計が合っているときと同じ結果になる。
  2. どの場合も、2 台は同じ内容になる。
  - 同時の変更は規則 2 だけです（片方は負け、どちらが負けるかは時計で決まるため）。
- ADR 105 が「直らないもの」とした組は、例外の一覧にしました。
  - `NOT_AS_TOGETHER`（6 通り）: ページのタグとプロパティ、別ページへ移した項目。ずれなしの側が後の変更を失う組です。
  - `NOT_ALIKE`（10 の形、ずれごとに 20 通り）: ページの改名・削除と、もう片方のファイル。
  - 一覧にある組が規則を守るようになったら、テストは落ちます。一覧が古くならないようにするためです。
  - **これらの issue はまだ開かれていないので、一覧は ADR 105 の節を指しています。issue ができたら番号に直してください。**
- 時間: 全部で **約 3 分 18 秒**（4 コア）。`cargo test` では回しません。
  - いつも回るのは 14 通り（同じ項目・カード・定義への順番ありの変更、2 台目が 5 分遅れ、相手の別の書き出しが先に届く順）。結合テスト全体は、この機械で約 18 秒から約 24〜26 秒になりました。
  - 全部は `#[ignore]` で、次のコマンドで回します。**CI のどの手順も、これを回しません。** 回す手順を足すかどうかは、開発者の判断が要ります（`scripts/checks.mjs` と `verification.test.mjs` に触れるため）。

    ```bash
    cargo test -p journal-core --test it sync_matrix -- --ignored
    ```

  - `JOURNAL_TEST_MATRIX_SKEWS=540000,660000` でずれを変えられます。上限以上のずれは、動かして出力するだけです。`JOURNAL_TEST_MATRIX_PRINT=1` と `--nocapture` で、1 通り 1 行のタブ区切りを出します（表を作り直すため）。
- 変更前の main にこのテストだけを入れると、8 つの部分がすべて落ちます（確かめました）。
- 決定 4 の規則（負けた文が `.conflict` にある）は、まだ入れていません。決定 4 が入ったら足せます。
- #1657 のために: `Change`、`World::apply`、`Folder`（共有フォルダの真似）、`World::state_of` が土台になります。今は 2 台と 2 つの変更に固定です。

## 測った結果

### 1. 時計をずらして結合テスト全体を回す（各 3 回、落ちた件数）

| ずれ | 変更前（main 9a6f868bb） | 変更後 |
|---|---|---|
| A が 3 ms 進み | 2 / 2 / 2 | 0 / 0 / 0 |
| A が 5 ms 進み | 7 / 10 / 6 | 0 / 0 / 0 |
| A が 50 ms 進み | 19 / 19 / 19 | 0 / 0 / 0 |
| A が 3 秒進み | 19 / 19 / 19 | 0 / 0 / 0 |
| A が 5 分進み | 19 / 19 / 19 | 0 / 0 / 0 |
| B が 3 ms、5 ms、50 ms、3 秒、5 分進み | すべて 0 | すべて 0 |

- 50 ms 以上で落ちる 19 件は、3 つのずれで同じ 19 件です。変更後は 19 件とも通ります。名前は下にあります。
- 「B が進み」が変更前も 0 件なのは、道具の形によります。A の時計を戻す形だと、変更前で 7〜8 件、変更後でも 4〜5 件が落ちました。A の日付が止まり、A の次のファイルが B には「手で書き換えたファイル」に見えるためです。これは「時計を戻した端末」の場面で、ADR 105 の範囲の外です。
- 変更後の数は、`acts_after` を直したあとの数です。直す前は、同時の変更のテスト 9〜10 件が、A が 50 ms 以上進みで落ちました（テストの道具が約束を守れなかったため）。

<details><summary>19 件の名前</summary>

- `definitions_sync::a_definition_deleted_on_another_device_goes_when_no_value_holds_it`
- `definitions_sync::a_definition_deleted_on_another_device_stays_provisional_while_a_value_holds_it`
- `definitions_sync::a_value_the_user_writes_to_a_key_deleted_on_another_device_is_refused_and_the_deletion_stays`
- `definitions_sync::a_value_the_user_writes_to_a_provisional_key_leaves_it_provisional_and_deleted`
- `item_merge::a_copy_brings_its_later_edit_and_leaves_the_later_edit_here`
- `item_merge::a_copy_of_an_atlas_is_taken_in_as_the_copy_of_any_page_is`
- `item_merge::an_atlas_is_taken_in_item_by_item_as_any_page_is`
- `item_merge::an_item_deleted_after_the_file_was_written_does_not_come_back`
- `item_merge::an_item_deleted_here_does_not_come_back_from_a_copy`
- `item_merge::an_item_deleted_on_the_other_device_goes`
- `item_merge::an_item_deleted_on_the_other_device_goes_when_the_file_is_dated_before_its_items`
- `item_merge::an_item_deleted_on_the_other_device_while_this_one_was_off_goes_when_it_starts`
- `item_merge::an_item_deleted_on_the_other_device_while_this_one_was_off_stays_gone_after_an_edit_before_the_first_scan`
- `item_merge::an_item_made_after_the_last_sync_comes_in_from_an_older_file`
- `item_merge::an_item_moved_after_the_file_was_written_keeps_its_place_on_both_devices`
- `item_merge::an_item_not_in_the_copy_stays_even_when_it_was_written_to_a_file`
- `item_merge::an_item_only_in_a_newer_file_is_added`
- `item_merge::edits_of_different_items_on_two_devices_are_both_kept`
- `item_merge::the_scan_takes_in_a_copy_found_in_the_folder`

</details>

### 2. 全ケース表（656 通り、ずれ 3 秒と 5 分）

| 組 | ADR の期待 | 測った結果 |
|---|---|---|
| 順番あり、2 台目が遅れ、今は後の変更が負ける | 53 通りが直る | **53 通りとも、ずれなしと同じ** |
| 順番あり、ずれなしの側が失う | 6 通りは変わらない | 6 通りとも変わらない |
| 同時、勝つ側が入れ替わる | 72 通りは変わらない | 72 通りとも変わらない |
| ずれなしでも 2 台が一致しない | 20 通りは変わらない | 20 通りとも変わらない |

- 1640 回すべてで、2 台の最後の内容は、ADR の表を作った試作の結果と同じでした。
- **ADR の表と違う行**: 内容が違う行はありません。`.conflict` の数だけが違う実行が 7 回ありました（どれも「書き出し済み」で、B の `.conflict` が 1 個か 2 個か）。組は「本文 → 本文（別の項目）」「並べ替え → 本文（同じ項目）」「アトラス: 本文 → 本文（別のカード）」です。元の調査で、3 秒と 5 分の間で `.conflict` の数だけが違った行と同じ種類です。`.conflict` の名前は秒までなので、同じ秒に 2 つ書くと 1 つになります。回すたびに変わる数だと考えます（推測。原因は追っていません）。
- 表にない気づき: 同時にタグを変える組で、片方の端末に「消えたファイル」の確認待ちが 1 つ残ります（消えたタグのページのファイル）。変更前も同じです。2 台の内容は同じなので、規則 2 では比べていません。出力の列には残しています。

### 3. 上限（10 分）の前後

全ケース表を、ずれを変えて回しました。「ずれなしと違う」通りの数です（順番あり、2 台目が遅れ、164 通り中）。

| ずれ | 変更前 | 変更後 |
|---|---|---|
| 5 分 | 53 | 0 |
| 9 分 | 測っていない | 0 |
| 11 分 | 53 | 53（656 通りすべてで変更前と同じ内容） |
| 2 時間 | 93 | 93（656 通りすべてで変更前と同じ内容） |

- 9 分は直ります。11 分と 2 時間は、今と全く同じに負けます。
- 2 時間で 93 通りに増えるのは、変更前からです。ずれが、始めのデータを作ってから変更までの時間（20 分）より大きいので、別の項目への変更も、進んだ端末が 2 時間以内に付けた日付に負けます。
- 1 日、1 年進んだ時計と 3 台目: B の日付も、B のファイルを読んだ C の日付も動きません（テスト `a_clock_far_ahead_does_not_spread_to_the_devices_that_read_its_files`）。B と C の時計は初めから動かないので、A の時計を直したあとに戻るのを待つ必要もありません。
- 上限の内の日付で進んだ分は、下の時計がその日付を過ぎれば、下の時計に戻ります（単体テスト）。

### 4. 起動のときの読み取りと、索引の費用

Python の sqlite、この機械、`items` の表は本物と同じ列と索引。裏でほかの測定が動いていたので、目安の数です。

| 項目の数 | 読み取り（索引なし） | 読み取り（索引あり） | 1 回の編集（索引なし） | 1 回の編集（索引あり） | ファイル（なし → あり） |
|---|---|---|---|---|---|
| 1 万 | 1.1 ms | 0.06 ms | 23 µs | 26 µs | 2.1 → 2.2 MB |
| 10 万 | 7.8 ms | 0.23 ms | 28 µs | 37 µs | 20.8 → 22.4 MB |
| 100 万 | 76.5 ms | 0.20 ms | 42 µs | 39 µs | 209.8 → 226.4 MB |

- 読み取りは `SELECT MAX(modified_date) FROM items WHERE modified_date <= ?` の中央値（5 回、毎回つなぎ直し）です。
- 編集は、1 項目の本文と日付を 1 トランザクションで書き換える時間（2000 回の平均）です。索引の分の差は 0〜9 µs で、測定のゆれの内です。
- まとめて 100 万項目を入れる時間は、5.2 秒から 10.4 秒になりました（索引が 1 つ増える分）。
- 測っていない物: 上限を超える日付の項目が多い DB（その分だけ索引を読み進めます）。`deleted_items` には日付の索引がないので、全部を読みます。

## 確認

| 確認 | 結果 |
|---|---|
| `cargo fmt --check`（`journal/`） | 通過 |
| `cargo clippy --all-targets --workspace`（`journal/`） | 警告なし |
| `cargo test --workspace`（`journal/`） | 全部通過（journal-core: 単体 210、結合 394、無視 8） |
| `cargo test -p journal-core --no-default-features` | 通過（単体 194、結合 376、無視 8） |
| `cargo cov` | 行 95.60%（下限 90%） |
| cargo-mutants（変更した行、`scripts/mutants-parallel.py --jobs 2`、12 個ずつ） | 24 個: 検出 22、見逃し 0、時間切れ 0、ビルドできない 2 |
| `cargo test --workspace`（`client/`） | 全部通過 |

- フック（`verify-before-pr.mjs`）は、このセッションでは回していません（Emacs がないため）。

## 残っていること

- 決定 4（`.conflict-local-`、場合ウ、`deleted_items` の列）。
- `sync_matrix.rs` の例外の一覧を、issue の番号に直すこと。
- 全ケース表を CI で回すかどうか。
- 上限を超える日付を見たときに知らせること（ADR 105 が別の issue にするとした物）。
- `docs/folder-sync*.md` は直していません。時計の決まりを書く所があれば、別に直します。
