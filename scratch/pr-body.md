## 概要

ADR 105 の決定 4 を `journal-core` に入れます。取り込みで負けて消える中身を、`.conflict` のファイルに残します。

- **場合イ**: この端末で変えて、まだファイルに書いていない項目が、届いたファイルに負けて置き換わるとき、取り込む前のこの端末のページを `名前.conflict-local-yyyyMMdd-HHmmss.md` に書きます。
- **場合ウ**: この端末の `deleted_items` の記録が、相手の編集を断るとき、届いたファイルを `名前.conflict-remote-yyyyMMdd-HHmmss.md` に書きます。消したときの項目の日付を `deleted_items` に記録します（スキーマの版 10）。
- **全ケース表のルール**: 「失われた文は、どちらかの端末の `.conflict` のファイルにある」と「何も失っていないのに、自分のページの控えを作らない」を、`tests/it/sync_matrix.rs` に足しました。
- **名前の時刻**: 控えの名前の日時を、`chrono::Local::now()` ではなく、渡された `Clock` から取ります。同じ秒に同じ名前になる控えは、上書きせず、番号を付けます。

Refs #1642

## 土台

`origin/fix/clock-rises-past-the-dates-it-reads`（PR #1667）に `origin/main`（bb9c2db94）をマージした所（ff225462c）から始めました。PR #1667 がマージされるまでは、この PR の差分に PR #1667 の変更も見えます。この PR の変更は、ff225462c のあとの 6 コミットです。

`origin/refactor/journal-core-reads-time-through-clock`（#1668、de3ee4f47）とのマージを、捨てる作業ツリーで試しました。

- 衝突は 2 か所です。`export_service.rs` の `backup_before_overwrite` と、`import_service.rs` の `write_conflict_backup` です。どちらも、こちらの側を取れば解けます（向こうの側は、`#[allow(clippy::disallowed_methods)]` を付けた古い本体です）。
- そう解いたあと、`cargo clippy --all-targets --workspace`（向こうの `clippy.toml` の lint つき）は警告なし、`cargo test -p journal-core` は単体 227 件と結合 418 件が通りました。

## 変えた所

| 所 | 変更 |
|---|---|
| `item_merger.rs` | `plan_merge` が、ファイルの項目を採る枝で `lost_here` を判定する（場合イ）。削除の記録で断る枝で、編集なら `file_lost` を真にする（場合ウ）。`MergeResult::lost_here` は、取り込む前の項目とそのプロパティ（`ItemsBefore`）を持つ |
| `import_service.rs` | `keep_page_before` が、`lost_here` があれば、取り込む前のページを書き出しと同じ形で `conflict-local` に書く。`import_content` と `merge_copy` の両方が呼ぶ。書いたときの結果は `Outcome::Conflict`。`write_conflict_backup` は、どちらの側かを引数で受け取る |
| `export_service.rs` | `serialize_with`（項目とそのプロパティを引数で受け取る書き出し。`serialize_to_outline_markdown` はこれを呼ぶ）。`keep_conflict_copy`（控えを書く 1 つの関数）。`backup_before_overwrite` は時刻を引数で受け取る |
| `path_mapper.rs` | `conflict_time(millis)`（名前に入れる日時） |
| `clock.rs`、`db.rs` | `RisingClock::latest_given` と `Db::latest_given`（時計が返したか従った、いちばん後の日付）。`RisingClock::under_millis` と `Db::device_now_millis`（下の時計の時刻） |
| `item_repository.rs` | `record_deleted_in` が、消したときの項目の日付も記録する。`deletion_in` が `Deletion { date, item_date }` を返す |
| `item_service.rs` | `remove_items` が、`item.modified_date` を `record_deleted_in` に渡す（1 行） |
| `database_initializer.rs` | 移行 `add_item_date_to_deleted_items`（版 10）。`deleted_items.item_modified_date INTEGER`（空を許す） |
| `docs/folder-sync.md`、`docs/folder-sync-journeys.md` | 場合イ、場合ウ、名前の番号を書き足した |
| `journal/scripts/sync-matrix-summary.py` | 全ケース表が出す行を数える道具 |

## `.conflict` の名前を知っている所（決定 4 の一覧）

| 所 | 変えたか |
|---|---|
| `path_mapper.rs` の `conflict_file_name` | 変えていない（側を引数で受け取る形は PR #1659 で入った）。番号は、日時の文字列に `-2` を付けて渡す |
| `import_service.rs` の `write_conflict_backup` | 変えた。側を引数で受け取り、`keep_conflict_copy` で書く。場合ア、場合ウは `remote`、場合イは `local` |
| `import_service.rs` の頭のコメント | 変えた。`conflict-local` の文を足した |
| `export_service.rs` の `backup_before_overwrite` | 変えた。時刻を `Clock` から取り、`keep_conflict_copy` で書く。側は `remote` のまま |
| `export_service.rs` の `export_page` の `名前.conflict.md` | 変えていない（負けた側の写しではないため） |
| `path_mapper.rs` のテスト `conflict_temp_and_non_markdown_files_are_ignored` | 変えていない（PR #1659 で 2 つの名前の行が入っている）。番号つきの名前も `.conflict` を含むので無視される |
| `tests/common/devices.rs` の `conflicts` | 変えていない |
| `tests/it/item_merge.rs`、`atlas_sync.rs`、`callout_migration.rs`、`plain_atlas.rs` | 変えていない。場合イ、場合ウで控えの数が変わったテストは、1 つもなかった（`cargo test --workspace` が、テストを直さずに通った） |
| `path_mapper.rs` の `is_ignored`、`sync_locked`、`takes_in`、`reconcile_service.rs` | 変えていない |
| `.gitignore`、書き出し、クライアントのコード | 変えていない。`journal-server` の `sync.rs` と `watch.rs`、iOS の `SdkDropbox.swift` は `conflict` という語を含むが、名前を読んではいない（`grep` で確かめた） |
| `docs/folder-sync.md` の 13 行、`docs/folder-sync-journeys.md` の 145 行 | 変えた。場合イ、場合ウ、番号を書き足した |
| ADR 006 の注 | 変えていない（決定 4 と名前の変更は、もう書いてある） |

## 作るときに決めたこと

### 場合イ

- 3 つめの条件「DB の項目の `modified_date` が、`RisingClock` が覚えている日付以前」は、ADR の文のとおり、時計が返したか従った、いちばん後の日付（`latest_given`）と比べます。`latest_followed`（今 + 10 分）ではありません。
- 控えの中身のうち、項目とそのプロパティは、マージのトランザクションの中で読んだ物です。ページのフロントマター（タグとプロパティ）は、マージの直後、取り込みがそれらを置き換える前に読みます。
- 並べ替えだけをした項目が、相手の後の本文の編集に負けるときも、控えを書きます（文は失わないが、並べ替えを失う）。中身が同じ（`same_content`）なら書きません。

### 場合ウ

- 列は `deleted_items.item_modified_date`（`INTEGER`、空を許す）です。移行は、`pragma_table_info` で列がないときだけ `ALTER TABLE ... ADD COLUMN` をします。`started_again_from_version` は表をそのままにして版だけを戻すので、列がもうある DB でも移行が通る必要があります。
- 移行の前に記録した削除（日付が空）は、編集と見分けられないので、今までどおり控えを書きません。
- 日付が同じで中身だけ違う項目（手で書き換えたファイル）は、編集に見えません。控えを書きません。
- メタデータ行に `modified` のない項目は、控えを書きません。項目そのものの日付だけを、編集のしるしにしました。ファイルの日付（`file_modified`）は、ほかの項目を変えても動くので、使うと、何も失っていないときにも控えができるためです。そのかわり、項目に日付を書かない古い版のサーバーの編集は、見落とします。
- 競合コピー（`merge_copy`）でも、同じ判定をします。

### 名前の時刻と、同じ秒

- 時刻は、端末の下の時計（`Db::device_now_millis`）から取ります。日付を付ける `RisingClock` の値ではありません。`RisingClock` は、読んだ日付に従って、端末の時計より先へ行くことがあるためです。名前は人が読む物なので、端末の時計のローカル時刻にしました。
- `Clock` は、`MarkdownExportService` と `MarkdownImportService` がもう持っている `Db` から取りました。コンストラクタは変えていません（#1668 が同じ所を変えているため）。
- **同じ秒に、同じ側の控えがもう 1 つできるとき**:
  - 中身が違えば、前の控えを上書きせず、日時のあとに番号を付けます（`a.conflict-remote-20261204-101500-2.md`、次は `-3`）。
  - 中身が同じなら、もう 1 つは作りません。
  - 今までは、後の控えが前の控えを上書きしていました。全ケース表では、順番あり、書き出しが先、B の時計が進んでいる組の 17 回で、B の控えが 1 つから 2 つに増えました。名前を見て確かめた 1 回（`body/body other-item`）では、2 つとも `conflict-remote` で、2 つめに `-2` が付いていました。
  - `backup_before_overwrite` は、`std::fs::copy` ではなく、読んでから `create_new` で書く形にしました（上書きしないため）。

### 全ケース表

- 「失われた文」は、変更が項目かカードに書いた文で、最後にどちらの端末も持っていない物です。順番ありの組で、2 つめの端末の人が 1 つめの文を取り込んでから、その項目を書き換えたか消したときは、失われた文に数えません（見たうえで変えたため）。
- ルールは、上限（10 分）の内のずれで当てます。上限を超えるずれは、回して印刷するだけです（下の「見つけたこと」）。
- 例外の一覧 `NOT_KEPT` を足しました（6 組、#1661 を指す）。一覧にあるのにルールを守る組も失敗にするので、一覧は古くなりません。
- 道具の直し: `Folder::bring` が、相手のファイルを上書きしたあと、そのファイルの更新時刻を 5 ミリ秒進めます。ファイルシステムの同じ刻みの中で、同じ大きさのファイルに上書きすると、走査が「自分が書いたファイル」と取り違えて取り込まないことがあったためです（1640 回のうち 1 回、2 台が違う結果で終わった）。

## テスト

### 新しいテスト

- `tests/it/lost_content.rs`（2 台、19 件）
  - 場合イ（8 件）: 書いていない編集が負けると `conflict-local` に残る。中身は、取り込む前のページの書き出しと同じ。相手の編集を取り込むだけなら何もできない。同じ中身にしたときは何もできない。一度書き出した編集が負けるときは `conflict-local` はできない。1 回の取り込みで両方の控えができる。競合コピーでも残る。上限を超える日付の項目が置き換わっても何もできない（条件 3）。
  - 場合ウ（8 件）: 断った編集は `conflict-remote` に残り、相手の端末でも項目は消える。消す前のままの項目なら何もできない。取り込んでから消した編集がまた届いても何もできない。日付を記録していない削除、項目に日付のないファイルは、何もできない。競合コピーでも残る。場合アと場合ウが両方起きても控えは 1 つ。消したあとの編集は項目を戻し、何もできない。
  - 名前（3 件）: 名前の日時は、端末に渡した時計の時刻（時計を 1 年進めて確かめる）。同じ秒に 2 つのファイルが負けると 2 つとも残る。書き出しが上書きするときの控えも、渡した時計の時刻を持つ。
- `export_service.rs`（単体、5 件）: 控えは、側と渡した時刻の入った名前でできる。同じ秒の 2 つめ、3 つめに番号が付き、前の控えは残る。同じ中身は 2 つ作らない。秒か側が違えば番号は付かない。書けないときは失敗を返す。
- `database_initializer.rs`（単体、3 件）: 新しい DB に列がある。版 9 の DB に列ができ、前の記録は残って日付は空。列がもうある DB でも移行は通り、記録した日付は残る。
- `clock.rs`（単体、2 件）、`path_mapper.rs`（単体、1 件）。
- `tests/it/sync_matrix.rs`: ルール 2 つ（上）。

既存のテストは、1 つだけ変えました。`a_database_at_version_8_gets_the_index_on_the_dates_of_the_items` の、移行のあとの版の期待を `9` から `MIGRATIONS.len()` にしました（版 10 が足されたため。ほかのテストと同じ書き方）。消したテスト、弱めたテストはありません。

### 測った数

全ケース表（656 通り。ずれなしの 328 回と合わせて 1640 回）。「前」は ff225462c（この PR の前）で、同じ `sync_matrix.rs` を回した数です。

| ずれ | 測ったもの | 前 | 後 |
|---|---|---|---|
| 0、3 秒、5 分（1640 回） | 失われた文 | 115 | 115 |
| | そのうち、`.conflict` に残る | 45 | 100 |
| | そのうち、どこにも残らない | 70 | 15 |
| | `.conflict` のファイルの数 | 387 | 508 |
| | 自分のページの控えがあり、文を失っていない回 | 0 | 5 |
| 11 分（656 回） | 失われた文のうち、`.conflict` に残る | 71 のうち 32 | 71 のうち 64 |
| | 自分のページの控えがあり、文を失っていない回 | 0 | 68 |
| 2 時間（656 回） | 失われた文のうち、`.conflict` に残る | 126 のうち 74 | 126 のうち 104 |
| | 自分のページの控えがあり、文を失っていない回 | 0 | 2 |

- 2 台の最後の状態は、前と後で、1640 回のすべてで同じです（決定 4 は、勝ち負けを変えない）。
- 上限の内で残らない 15 回は、すべて `NOT_KEPT` の組です（下の「見つけたこと」の 1）。
- 上限の内の「文を失っていない 5 回」は、並べ替えを失った回です（`move/body same-item` と `body/move same-item` の同時）。

回し方（`journal` で）:

```bash
JOURNAL_TEST_MATRIX_PRINT=1 cargo test -p journal-core --test it sync_matrix -- --ignored --nocapture | python3 -I scripts/sync-matrix-summary.py
```

```bash
JOURNAL_TEST_MATRIX_SKEWS=660000,7200000 JOURNAL_TEST_MATRIX_PRINT=1 cargo test -p journal-core --test it sync_matrix -- --ignored --nocapture | python3 -I scripts/sync-matrix-summary.py
```

「前」の数は、ff225462c の作業ツリーに、この PR の `tests/it/sync_matrix.rs` と `scripts/sync-matrix-summary.py` を写して、同じコマンドで出します（新しいルールのテストは落ちますが、行は出ます）。

そのほか:

| 測ったもの | 結果 |
|---|---|
| `cargo test --workspace`（`journal`） | 通った。`journal-core` は単体 223 件、結合 413 件（8 件は `--ignored`） |
| `cargo test -p journal-core --no-default-features` | 通った（207 件、395 件） |
| `cargo test --workspace`（`client`） | 通った |
| `cargo fmt --check`、`cargo clippy --all-targets --workspace` | 警告なし |
| 全ケース表（`--ignored` の 8 件） | 通った（4 コアで約 3 分）。ずれ 11 分と 2 時間でも通った |
| 結合テストの全体、`JOURNAL_TEST_A_AHEAD_MILLIS` = 3、50、3000、300000、-3000、-300000 | どれも 0 件が落ちた（413 件が通った） |
| `lost_content` の 19 件を 25 回 | 0 回が落ちた |
| `cargo cov` | 行 95.66% |
| 変異テスト（この PR が `journal-core/src` で変えた行、4 つに分けて各 18 個以下） | 70 個: 61 個を捕まえた、見逃し 0、タイムアウト 2、コンパイルできない物 7 |

変異テストのタイムアウト 2 個は、どちらも `keep_conflict_copy` の繰り返しが終わらなくなる変異です（番号の `+=` を `*=` にする、`AlreadyExists` の判定をいつも真にする）。回し方:

```bash
git diff --relative ff225462c HEAD -- journal-core/src > /tmp/pr.diff
```

```bash
python3 -I scripts/mutants-parallel.py --in-diff /tmp/pr.diff --jobs 4 --tmp /dev/shm
```

## 見つけたこと（開発者の判断が要る）

1. **別のページへの移動と、同時の編集（上限の内、15 回）**。
   片方の端末が項目を編集し、もう片方が同じ項目を別のページへ動かし、移動の日付が後のとき、編集の文は、どの `.conflict` にも残りません。
   動かした端末は、元のページのファイルにあるその項目を「別のページの項目」として断ります（`plan_merge` の `of_another_page` の枝）。編集した端末は、書き出したあと、その項目を「相手が消した」とみなして消します。
   ADR 105 の決定 4 は「届いたファイルの項目を断る所は 1 か所」と書いていますが、ここも断る所です。場合イにも場合ウにも当たりません。
   1 つの組で手順を追って確かめました（測った）。`NOT_KEPT` に入れ、#1661 を指しています。#1661 の本文には、まだこの形は書かれていません。
2. **上限を超えるずれで、何も失っていないのに `conflict-local` ができる（11 分で 656 回のうち 68 回）**。
   遅れた端末は、進んだ端末の項目を、日付を無視して取り込みます。その端末の `last_synced` は、項目の日付より前になります。ここまでは ADR が書いているとおりで、条件 3 が控えを止めます（テスト `an_item_dated_past_the_limit_by_the_other_device_leaves_no_copy_when_replaced`）。
   しかし、遅れた端末の時計がその日付を過ぎると、条件 3 は効かなくなります。そのあとで相手がその項目を変えたファイルが届くと、この端末で変えていない項目なのに、控えができます。
   1 つの組（`body/body other-item`、順番あり、B が 11 分遅れ）で、控えの中身と日付を見て確かめました（測った）。2 時間のずれで少ないのは、表の中で時計がその日付を過ぎないためです（考えた）。
   決定 4 の条件を変えることになるので、直していません。案は、「ページが書き出しのキューにある」を条件に足すことです（考えただけで、試していない）。
3. **上限を超えるずれで、場合ウが編集を見落とす（2 時間で 14 回）**。
   ADR が「見落とす」と書いている場合（編集した端末が、項目の日付を無視していた）です。`delete/body same-item` と `atlas delete/body same-card` で起きました。

## 確かめていないこと

- 本物の Dropbox。控えのファイルが相手の端末のフォルダに届くかは、表でも測っていません。
- Windows と macOS。名前に入れるローカル時刻、`create_new` での書き込み、ファイルの更新時刻の刻みは、Linux でだけ確かめました。
- `journal-server` のファイルの見張り（`watch.rs`）を通る道。テストは `sync_file` を直接呼びます。
- 版 9 の本物の DB（消した項目の記録がたくさんある物）での移行の時間。列を足すだけなので速いと考えますが、測っていません。
- PR の hook（Emacs が要る）は、このセッションでは回せません。
