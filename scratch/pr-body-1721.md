# fix(journal): 相手の端末が見ていない項目を、取り込みで消さない（#1721）

Refs #1721

ブランチ：`fix/keep-items-the-other-device-never-saw`（`origin/main` 77c10108 から）

## 何が起きていたか

- ページのファイルに無く、DBだけにある項目を、取り込みは「相手の端末が消した」とみなして消すことがある。
- 判断は日付だけで行っていた：項目の `modified` が `last_synced` 以下で、ファイルの日付以下なら消す。
- しかし、この端末がその項目を一度もファイルに書いていない、または、書いたファイルが相手に届く前に置き換わった場合、相手はその項目を消せない。日付だけでは、この場合を見分けられない。
- `tests/it/items_the_other_device_never_saw.rs` のはじめの5つのテストが、この形を歩く。`main` で落ちるのは3つである（レビューした端末。このコンテナーでは4つ：`…when_this_device_exports_before_the_second_file` は、走査がファイルを取る順によって落ちる）。`…when_the_other_device_takes_the_copy_first` は `main` でも通る。5つとも正しい結果を主張するので残した。

## 何を変えたか

- 列 `items.in_file_date` を足した。ページのファイルが最後にその項目を持っていたときの、項目の `modified_date` である。
- `in_file_date` を書く所：
  - 書き出し：`FileSyncStateRepository::upsert_written` が、ファイルの記録と同じトランザクションで付ける。値が変わる行だけを書く（`ItemRepository::not_in_file_yet` が読み、`mark_in_file_in` が `in_file_date IS NOT ?1` の行だけを更新する）。
  - 取り込み：`ItemMerger::merge` が、ページのファイルから来た項目に付ける。競合コピー（`MergeMode::Copy`）と、手で編集されて日付を付け直した項目には付けない。
- 規則（`plan_merge`、設計メモの (i)）：DBだけにある項目を消すのは、`in_file_date`が今の `modified_date` と等しく、**かつ**、これまでの日付の規則も「消す」と言うときだけである。

  | `in_file_date` == 今の `modified_date` | これまでの日付の規則 | `main` | この変更 |
  |---|---|---|---|
  | はい | 消す | 消す | 消す |
  | はい | 残す | 残す | 残す |
  | いいえ | 消す | 消す | **残す** |
  | いいえ | 残す | 残す | 残す |

  この変更が消す場合は、`main` が消す場合の部分集合である。`in_file_date`は、残す方にしか働かない。
  ただし、これは1回の判断についての話である。残す項目が増えるので、その先の取り込みの結果は `main` と変わりうる（下の「この変更の費用」）。
- 古いDB：移行 `add_in_file_dates` が、`modified_date` がそのページの `last_synced`（`file_sync_state` の最大）以下の項目に`in_file_date` を書く。移行の直後は、`main` と同じふるまいになる。
- `docs/folder-sync-future.md` の規則の一覧に、1行足した。

## この変更の費用（開発者が 2026-12-05 に決めた。ADR 110 の「開発者が決めること」）

- 端末は、競合コピーが戻した項目を、相手が見ていない項目と見分けられない。どちらも、ページのファイルにあったことがない（`in_file_date` が NULL）。
- そのため、相手が別のページへ動かした項目も、競合コピーが元のページへ戻したなら、残る（列D）。
- ユーザーが見る結果（`tests/it/moved_item_and_copies.rs` が固定する）：
  - 本文は失われない。移動先のページには項目が1つある。
  - 元のページには、同じ本文の項目が2つ残る（`main` では1つ）。
  - 動かした項目の元のIDは、2台とも無くなる。`main` では、動かした端末に元のIDが残る。
  - その項目をトランスクルージョンしていた項目は、2台とも本文だけの項目になる。`main` では、動かした端末にトランスクルージョンが残る（もう1台では `main` でも外れる）。
- 開発者の決定：
  1. 列Dの重複：認める。
  2. 元のIDとトランスクルージョンが失われること：元のIDを残す手立てを、このPRの後の、別のPRで入れる。それまでは (a)（ADR 107 の (d) を理由に認める）の状態である。このPRは、手立てを待たずにマージしてよい。
     - 手立ては、ブランチ `fix/keep-the-id-of-an-item-the-copy-brought-back`（99c0c6e2）で止めてある。PR #1711 が `main` に入ってから、その上で続ける。
     - 入れる条件：シミュレーションの列D〜Hと 2500 + 2500 本で、このPRと比べて新しい `aside:body`（編集が、どの端末にも控えにも無い）が出ないこと。
     - 今わかっていること：項目を取る条件は4つ（`in_file_date` が NULL、ファイルの日付が後、競合コピーではない、DBの項目とファイルの項目が同じ内容）。列E、F、Hの形（この端末の編集を競合コピーが戻した項目）は、4つめの条件で取らなくなった。列Gは、IDが残った後で2台が同じ項目を編集する形で、`main` でも編集が控えなしで負ける。PR #1711 が控えを作ることを、そこで確かめる。
  3. 更新の直後の最初の取り込みで、項目がまだ1回消えうること：認める。
  4. スマホ（#1740）：別に直す。
- このPRだけがマージされている間は、上の「ユーザーが見る結果」のとおりになる。
- 「ファイルに従って消したことを覚える」案は、試して捨てた。#1721 の形も同じ道を通るので、テストが9つ落ち、列Dでは移動の結果が失われた。
- くわしくは `scratch/list-d-1721.md` と、ADR 110 の Consequences。

## 入れていないもの

- スキャンの順序（ページのファイルを競合コピーより先に取る）は、別のブランチ `fix/scan-takes-the-page-file-before-its-copies` にある。マトリックスの25行を変えるためである（`scratch/scan-order-1721.md`）。
- #1662 の案イ（`fix/clock-rises-past-file-times`）は、このブランチの下に要らない。このブランチは `origin/main` だけから作り、下の測定はすべて案イなしで行った。
- #1662 の案エ（`fix/keep-items-the-merge-deletes`）はやめる。原因2は、この変更が直す。
- #1731（移動と編集で、編集が失われる）と #1683（項目が両方のページに残る）は、扱っていない。
- #1740（スマホが、まだ送っていないローカルのファイルを上書きする）は、**直らない**。この変更は、取り込みが項目を消す判断だけを変える。ファイルを上書きする経路は変えていない。これは理由からの判断で、走らせていない。

## コミット

1. `cdc7ce46`、`fc9a2f79`：テストの道具（`set_clock_back`、`a_back_millis`、`clock_set_back.rs`）。
2. `723b3b4f`：Red。5つの walk のテスト、列AとBを両方のコピーの順で（4つ）、時刻だけ変わったファイルの場合、時計を戻した場合。
3. `2a8f1fd6`：Green。
4. `28e66644`：`docs/folder-sync-future.md`。
5. `de5af7ed`：見逃したミュータント（`ItemRepository::mark_in_file`）へのテスト。
6. `a436e5c4`：費用を固定するテスト（下の「この変更の費用」）。
7. `8156c40c`：列Cのテスト、列Dにトランスクルージョン、テストの名前と日本語のコメント行、試作の`in_file_date`字の削除、ファイル名の変更。

## テスト

- `items_the_other_device_never_saw.rs`（前の名前は `verify_1662_walk.rs`）のはじめの5つ：正しい結果（項目が両方の端末にある）を主張する。`main` で落ちるのは3つ（上）。この変更で5つとも通る。
- 列C（`an_item_edited_stays_when_its_file_lost_and_two_files_of_the_device_that_deleted_it_follow`）：`in_file_date` だけで決める最初の案で落ち、この変更で通る（ブランチの上で規則を書き換えて確かめた）。`main` でも通る。届くファイルが書いた端末の時刻を保つ場合（Dropbox）の形である。
- 列A、B（`an_item_whose_file_never_reached_the_other_device_stays_…`、4つ）：`in_file_date`だけで決める最初の案が壊した形である。この変更で通る。
- `an_item_added_before_only_the_time_of_the_file_changed_stays_when_the_next_file_comes`：中身が同じで時刻だけ変わったファイル。
- `clock_set_back.rs`：原因2（3秒戻し、再起動）と、1日戻して足した項目。原因1と原因3のテストは `#[ignore]` のままである（案イの範囲）。
- `file_sync_state.rs` の単体テスト：記録と`in_file_date`が同じトランザクションであること、`in_file_date` が書けなければ記録も付かないこと、値が同じ値は書き直さないこと。
- `database_initializer.rs`：バージョン9のDBが、`last_synced` 以下の項目に`in_file_date` を持って始まること。
- `item_merge::an_item_not_known_to_be_in_the_file_is_known_after_an_export_that_changes_nothing`：中身の変わらない書き出しも`in_file_date` を書く。付かないと、相手が消した項目がこの端末に残る。
- `moved_item_and_copies.rs`：列D（費用）。本文、移動先、重複の数、元のIDが2台とも無いこと、トランスクルージョンが2台とも外れることを固定する。
- 消したり弱めたりした既存のテストは無い。

## 測定（このコンテナーで、ブランチの先頭で測った）

- `node scripts/checks.mjs run journal`（2a8f1fd6 で）：exit 0。中身は `cargo fmt --check`、`cargo clippy --all-targets --workspace`、`cargo test --workspace`、`cargo cov --summary-only`（行 95.63%、関数 95.45%、領域 89.54%）、`cargo test -p journal-core --no-default-features`。
- 先頭 8156c40c（2a8f1fd6 のあとはテストと文書だけ）で `cargo test -p journal-core`：単体 216、結合 410 が通る。無視 10。`cargo fmt --check` と `cargo clippy -p journal-core --all-targets` も通る。`checks.mjs` の全体は、先頭では走らせ直していない。
- ミューテーション（`cargo mutants --in-place --in-diff`、`journal-core/src` の変更行、2a8f1fd6 で）：39個。検出 33、不成立 5、見逃し 1。見逃しは `ItemRepository::mark_in_file -> Ok(())` で、de5af7ed のテストを足した。そのテストは、書き出しの呼び出しを外すと落ちることを確かめた。ミューテーション全体は走らせ直していない。
- 全ケース表（`sync_matrix -- --ignored`、1640行）を、このブランチ（2a8f1fd6）で2回、変更前（723b3b4f、`src` は `main` と同じ）で2回：
  - このブランチの2回は、最終状態が1640行すべて同じ。8つのテストが2回とも通る。
  - 変更前と比べて違ったのは、のべ3行（`atlas body/body same-card`、`body/body same-item`、`prop/prop other-key`。どれも concurrent/behind/Straight）。どれも、変更前の片方の回が「2台が一致しない」で終わった行で、変更前のもう片方の回は、このブランチと同じ状態で終わっている。`main` の道具の揺れである（変更前は `the_whole_table_part_0`、`_7` が落ちる）。
  - 消した項目が戻った行は無い（最終状態が `main` と同じため）。
- M3（1000項目のページの書き出し、1回ずつの時間。スパイク 477f2a32 と `main` 側で測った。このブランチでは測り直していない）：はじめての書き出し 22 ms → 26 ms。1項目を編集したあと 16 ms → 17 ms。変更なし 16 ms → 17 ms。
- 列A、B、C、D（cloud-2 のシミュレーション）：A、B、C は壊れない（スパイクで確認）。D は上の費用のとおり。
- M4 と M6 は走らせていない（指示どおり）。

## マージの注意

- **移行の番号**：`main` はバージョン9である。このブランチの `add_in_file_dates` は、`MIGRATIONS` の最後に置いたので10になる。PR #1698 と #1711 も10を取る。先にマージされた方の後ろに、`add_in_file_dates` を置き直すだけでよい。番号は `MIGRATIONS` の中の位置だけが決める。テストは `MIGRATIONS.len()` と位置の検索を使い、数を直接は書いていない。移行は、列がすでにあれば何もしない。
- **案イと合わせるとき**：両方が `file_sync_state.rs` と `tests/it/clock_set_back.rs` を触る。案イが先に入ったら、`upsert_written` にも `self.db.sees(file_mtime)` が要る（スパイク 477f2a32 は、この形で全テストが通った）。
- 案イの ADR 105 への追記（提案）は、原因2が残る前提の文を持つ。ADR 110 を受理するなら、書き直す必要がある。
- ADR は別のブランチ `docs/adr-110-a-device-remembers-the-items-the-page-file-held` にある（Proposed）。

## 確かめていないこと

- 本物の Dropbox。競合コピーの名前と、置かれる順と時刻は、テストの道具のものである。
- スマホ（リモートフォルダー同期）。
- 実際の古いDBでの移行。テストは、今のスキーマから列を落として作ったバージョン9のDBを使う。
- 移行の直後の1回めの取り込みは `main` と同じなので、移行の前に起きていた #1721 の形は、移行の後の1回は起こりうる。
