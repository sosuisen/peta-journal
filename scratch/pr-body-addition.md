<!-- PR #1711 の本文に足す節の案(cloud-2、2026-12-05)。レビュー https://github.com/sosuisen/peta-journal/pull/1711#issuecomment-7433927270 への直し。 -->

## レビューのあとの直し(dfdc25875..6d1e1e3a1)

| レビューの番号 | 直し | コミット |
|---|---|---|
| 1、2 | 控えを、マージのトランザクションの中で、ページを変える前に書く。書けなければ `Err` を返し、何も取り込まない。ファイルは次の走査でもう一度試す | 379351b5a |
| 6 | `keep_conflict_copy` で `write_all` が失敗したら、途中までのファイルを消す | dfdc25875 |
| 7 | 足りなかったテスト 2 件(項目のプロパティだけの編集が負ける、並べ替えだけの項目が後の本文の編集に負ける) | 426bffbb7 |
| 8、5 | 全ケース表が列の名前の行(`H`)を出し、`sync-matrix-summary.py` は列を名前で読む。`Folder::bring` のコメントに、道具の前提と走査の飛ばし方、#1733 を書いた | d68d533f6 |
| – | `origin/main`(ea414a216)をマージ。`journal/` の変更は無い | 6d1e1e3a1 |

### 控えを書く場所(作者が決めたこと)

- **トランザクションの中、最初の書き込みの前**にした(`item_merger.rs` の `merge` が、呼び出し側の `keep` を呼ぶ)。
  - 理由 1: 何を失うかの判定(`plan_merge`)と、コミットの間に、ほかの書き込みがページを変えられない(`immediate` のトランザクションが書き込みの鍵を持つ)。トランザクションの前に書くと、判定をもう一度することになるか、判定と取り込みの間が空く。
  - 理由 2: 控えを書けなければ、まだ何も変えていないので、そのままやめられる。
- 場合ア、ウ(`conflict-remote`)も、同じ所(`import_service.rs` の `keep_what_loses`)に寄せた。`write_conflict_backup` を呼ぶ所は、ここだけになった。
- **控えを書いたあと、コミットの前に止まった場合**: 何も失っていないのに控えが 1 つ残る。害はない(逆の順では、中身を失う)。次の取り込みは同じ判定をして、もう 1 つ控えを書く(同じ秒で同じ中身なら、1 つのまま)。この場合のテストは無い。`merge` のコメントに書いた。
- 控えを書けない間は、そのファイルの取り込みは `Outcome::Error` になり、走査のたびにもう一度試す。相手の編集は、控えを書けるようになるまで入らない。

### 足したテスト(`tests/it/lost_content.rs`、19 件 → 23 件)

- `a_file_is_not_taken_in_while_the_local_copy_cannot_be_written`
- `a_file_is_not_taken_in_while_the_remote_copy_cannot_be_written`
  - 控えの名前の所にフォルダを置く。取り込みは `Error`、DB の項目はそのまま。フォルダを除いて走査すると、控えを書いて取り込む。
  - 直す前は、2 件とも `Conflict` を返して落ちた(確かめた)。
- `an_edit_of_the_properties_of_an_item_alone_that_loses_is_kept_as_a_local_copy`
- `an_item_moved_within_its_page_that_loses_to_a_later_edit_is_kept_as_a_local_copy`
  - この 2 件は、コードを変えなくても通った(今の動きを書いたテスト)。

### 測ったこと(クラウドのコンテナ、Linux、6d1e1e3a1)

| コマンド | 結果 |
|---|---|
| `cargo fmt --check`、`cargo clippy --all-targets --workspace` | 通った |
| `cargo test --workspace` | 通った(journal-core の単体 223、結合 417、無視 8) |
| `cargo test --workspace --no-default-features` | 通った |
| 全ケース表 1 回(`JOURNAL_TEST_MATRIX_PRINT=1 … sync_matrix -- --ignored --nocapture`) | 8 件が通った(212 秒、4 コア)。`R` の行 1640、`H` の行 1 |
| その出力を `python3 -I scripts/sync-matrix-summary.py` に通した | 失われた文 115、`.conflict` に残る 100、残らない 15、`.conflict` のファイル 508、何も失っていないのに `conflict-local` がある回 5。**直しの前と同じ** |
| `cargo mutants -p journal-core --in-place --in-diff <ae12eee25..HEAD の src の差分>` | 11 個: 捕まえた 8、作れない 3、逃した 0 |

### 確かめていないこと

- `write_all` が失敗したときに途中のファイルを消すこと(レビューの 6)。ディスクがいっぱいの場面を作れず、テストは無い。
- 控えとコミットの間で止まる場合(上に書いた通り、コードの順からの考え)。
- `cargo cov`、ずれ 11 分と 2 時間の全ケース表、Windows と macOS。

## マージの注意

- **同じ秒の番号(`-2`)**: ADR 105 への追記は、開発者が YES と答えた。追記は cloud-1 の ADR 105 の変更に入る。この PR では ADR を書かない。
- **移行の版の番号**: PR #1698(head 901566c9d)も、版 10 の移行(`raise_levels_below_one`)を足す。あとからマージするほうが 11 に動かす。
  - **この PR があとなら**: `add_item_date_to_deleted_items` を版 11 にする(`MIGRATIONS` で `raise_levels_below_one` の後)。doc の「Version 10」、`item_repository.rs` の `Deletion::item_date` の doc「before schema version 10」を 11 に。テスト `a_database_at_version_9_gets_the_column_for_the_date_of_a_deleted_item` は `set_version(&conn, 10)` と `11` にする。
  - **#1698 があとなら**: `raise_levels_below_one` を版 11 にし、そのテストの `set_version(&conn, 9)` と `assert_eq!(…, 10)` を `10` と `11` にする。このとき、テストの道具 `set_version`(`database_initializer.rs:984`)は `version >= 2` で `item_modified_date` の列を落とすので、`set_version(10)` でも列が落ち、版 10 なのに列のない DB ができて、版 11 の移行は列を足さない。条件を `(2..10).contains(&version)` にする必要がある。
