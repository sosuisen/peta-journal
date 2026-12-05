# fix(journal): 相手の端末が見ていない項目を、取り込みで消さない（#1721）

Closes #1721

Refs #1662, #1731, #1683, #1740

ブランチ：`fix/keep-items-the-other-device-never-saw`（`origin/main` 4043b6c0 をマージ済み）。決まりは ADR 110。

## 何を直すか

ページのファイルに無く、DBだけにある項目を、取り込みは「相手の端末が消した」とみなして消すことがある。
判断は日付だけだった：項目の `modified_date` が `last_synced` 以下で、ファイルの日付以下なら消す。
しかし、相手の端末がその項目を一度も見ていないなら、相手は項目を消せない。日付だけでは、次の3つを見分けられず、項目が控えなしで失われた。

1. **この端末が足した項目を、ファイルに書く前に、相手のファイルが2つ続けて来る**（#1721 の形）。1つめの取り込みが `last_synced` を上げ、2つめが項目を消す。
2. **この端末が書いたファイルが、相手に届く前に置き換わった**（アップロードが負けて、競合コピーになった）。項目はファイルに書いたが、相手はそのファイルを見ていない。
3. **時計を戻した端末で足した項目**（#1662 の原因2）。項目の日付が `last_synced` より前になる。

`tests/it/items_the_other_device_never_saw.rs` のはじめの5つと、`tests/it/clock_set_back.rs` が、これらの形を歩く。

## 決まり（ADR 110、設計メモの (i)）

- 列 `items.in_file_date` を足した。ページのファイルが最後にその項目を持っていたときの、項目の `modified_date` である。無ければ NULL。
- `in_file_date` を書く所：
  - 書き出し：`FileSyncStateRepository::upsert_written` が、ファイルの記録と同じトランザクションで書く。値が変わる行だけを書く。中身が変わらず書き出しを省くときも書く。
  - 取り込み：`ItemMerger::merge` が、ページのファイルから来た項目に、マージと同じトランザクションで書く。競合コピー（`MergeMode::Copy`）と、手で編集されて日付を付け直した項目には書かない。
- DBだけにある項目を消すのは、`in_file_date` が今の `modified_date` と等しく、**かつ**、これまでの日付の規則も「消す」と言うときだけである。

  | `in_file_date` == 今の `modified_date` | これまでの日付の規則 | 前 | この変更 |
  |---|---|---|---|
  | はい | 消す | 消す | 消す |
  | はい | 残す | 残す | 残す |
  | いいえ | 消す | 消す | **残す** |
  | いいえ | 残す | 残す | 残す |

- 1回の取り込みの判断では、この変更が消す場合は、前が消す場合の部分集合である。残す項目が増えるので、その先の取り込みの結果は変わりうる（下の「費用」）。

## 見分けられないこと

- 端末は、「競合コピーが戻した項目」と「相手が見ていない項目」を見分けられない。どちらも `in_file_date` が NULL である。
- 端末は、「自分が書いたファイルが相手に届いたか」を知らない。そのため、`in_file_date` が等しいだけでは消さず、日付の規則も見る。

## 費用（開発者が 2026-12-05 に決めた。ADR 110 の「開発者が決めること」）

相手が別のページへ動かした項目を、競合コピーが元のページへ戻すと、その項目は残る（列D、`tests/it/moved_item_and_copies.rs` が固定する）。

1. **重複**：元のページに、同じ本文の項目が、前より1つ多く残る。本文は失われず、移動先にも項目がある。→ 認める。
2. **元のIDとトランスクルージョン**：動かした項目の元のIDが2台とも無くなり、その項目をトランスクルージョンしていた項目が、2台とも本文だけの項目になる（前は、動かした端末に残った）。→ 今は (a) の状態（ADR 107 の (d) を理由に認める）。元のIDを残す手立ては、後の別のPRにする。
   - 手立ては、ブランチ `fix/keep-the-id-of-an-item-the-copy-brought-back`（99c0c6e2）で止めてある。この変更が `main` に入ってから、`main` の上で続ける。
   - 入れる条件：シミュレーションの列D〜Hと 2500 + 2500 本で、この変更と比べて新しい `aside:body`（編集が、どの端末にも控えにも無い）が出ないこと。
3. **更新の直後の最初の取り込み**：移行は、日付から `in_file_date` を推し量る。更新の前に上の形の途中にあったページでは、項目がまだ1回消えうる。→ 認める。
4. **スマホ（#1740）**：直らない。この変更は、取り込みが項目を消す判断だけを変える。ファイルを上書きする経路は変えていない（理由からの判断で、走らせていない）。→ 別に直す。

「ファイルに従って消したことを覚える」案は、試して捨てた（ADR 110 の Alternatives 8）。

## PR #1711 の `lost_here` と `in_file_date` の関係

- `lost_here`（#1711）は、**DBとファイルの両方にある項目**で、ファイルが勝つときの条件である：DBの項目の `modified_date` が `last_synced` より後で、`latest_given` 以下で、中身が違う。このとき、取り込む前のページを `.conflict-local-` に書く。
- `in_file_date`（この変更）は、**DBだけにある項目**を、消すか残すかの条件である。
- 1つの項目に、両方が当たることは無い。`plan_merge` で、`lost_here` はファイルの項目のループだけが立て、この変更はDBだけにある項目のループだけを変えた。
- **この変更が残す項目のせいで、要らない `.conflict-local-` ができることは無い**（コードからの判断）。残す項目は `lost_here` を立てない。全ケース表の決まり「端末が自分のページの写しを残したのに、何も失われていない」を破る行も、出ていない（下の測定）。
- 同じ取り込みで、別の項目が `lost_here` を立てれば、`.conflict-local-` は、取り込む前のページ全体を持つ。この変更が残す項目も、その中に入る。これは要らない写しではない。
- この変更が消す項目（`in_file_date` が等しく、`last_synced` 以前）は、端末の知るかぎりページのファイルにあった。「まだどのファイルにも無い変更」（場合イ）には当たらない（ADR 105 の「決定4が覆わないもの」の文を、この形に書き換えた）。
- 残る穴（前からある。この変更は広げていない）：`lost_here` は `last_synced` で「まだ書いていない」を判断する。時計を戻した端末で編集した項目は、日付が `last_synced` 以前なので、ファイルに負けても写しができない。`lost_here` に `in_file_date` を使えば見分けられるが、この変更には入れていない。

## 移行

- `add_in_file_dates` は **版12** である（`raise_levels_below_one` = 10、`add_item_date_to_deleted_items` = 11 の後）。
- 列を足し、`modified_date` がそのページの `last_synced`（`file_sync_state` の最大）以下の項目に、`in_file_date` を書く。移行の直後の取り込みは、前と同じふるまいになる。
- 列がすでにあれば、何もしない。
- テストの `set_version` は、版12より前へ戻すとき、`in_file_date` の列を落とす。

## `main` とのマージ（407549be）で手で合わせた所

- `database_initializer.rs`：`MIGRATIONS` の順、版12、`set_version`、移行のテスト（版11のDBから始める）。
- `item_merger.rs`：`MergeFacts` は `in_file` と `latest_given` の両方を持つ。`plan_merge` の、DBだけにある項目のループに (i) を置いた。`lost_here` と `keep` は `main` のままである。`in_file_date` を書く行は、`keep` の後、マージのトランザクションの中にある。
- `export_service.rs`：`upsert_written` に、`main` の `content_date` と、`not_in_file_yet` の結果を渡す。#1686 の `mark_writing` の後、`AfterWrite` の段の後である。記録と `in_file_date` は、同じトランザクションのままである。
- **書いた直後に止まった端末**（#1686 の「書いている」の記録が残る）：次の走査は、自分のファイルを項目ごとに取り込み、`in_file_date` を書く。テスト `writing_files::an_item_of_a_file_written_right_before_the_device_stopped_goes_when_the_other_device_deletes_it` を足した。取り込みの `mark_in_file_in` を外すと落ちることを確かめた。

## 文書

- ADR 006：「片方にだけある項目」に、ADR 110 の注を足した。
- ADR 105：「決定4が覆わないもの」の文を書き換えた。決定4の名前に、番号（`-2`、`-3`…）の文を足した（実装は #1711）。
- ADR 110：「開発者が決めること」の最初の文を過去形にした。
- `docs/folder-sync-future.md`：規則の一覧に1行。
- `sync_matrix.rs`：`NOT_AS_TOGETHER` のコメントが、ページのプロパティの4つの項目について ADR 108 を指す。項目は変えていない。

## テスト

- `items_the_other_device_never_saw.rs`：はじめの5つ（形1）、列C、列AとB（形2、4つ）、時刻だけ変わったファイル。
- `clock_set_back.rs`：形3（3秒戻し、再起動）と、1日戻して足した項目。原因1と原因3のテストは `#[ignore]` のままである。
- `file_sync_state.rs` の単体テスト：記録と `in_file_date` が同じトランザクションであること、`in_file_date` が書けなければ記録も付かないこと、同じ値は書き直さないこと。
- `database_initializer.rs`：版11のDBが、`last_synced` 以下の項目に `in_file_date` を持って始まること。
- `item_merge::an_item_not_known_to_be_in_the_file_is_known_after_an_export_that_changes_nothing`。
- `moved_item_and_copies.rs`：列D（費用）。
- `writing_files.rs`：上の、書いた直後に止まった端末。
- 消したり弱めたりした既存のテストは無い。

## 測定（マージ後の先頭 ca10813e、このコンテナー）

- このコンテナーは root で動く。root では、`writing_files` の4つのテスト（書けないフォルダーを使う）が、`main` でも落ちる（測った）。下の測定は、`setpriv --bounding-set=-dac_override,-dac_read_search` で権限を落として走らせた。
- `node scripts/checks.mjs run journal`：exit 0。中身は `cargo fmt --check`、`cargo clippy --all-targets --workspace`、`cargo test --workspace`（journal-core：単体 230、結合 467、無視 10）、`cargo cov --summary-only`（行 95.83%、関数 95.54%、領域 89.87%）、`cargo test -p journal-core --no-default-features`（230 + 467）。
- 全ケース表（`sync_matrix -- --ignored`、1640行）を、このブランチで2回、`main`（4043b6c0）で2回：
  - 最終状態は、4回とも、1640行すべて同じである。この変更が最終状態を変えた行は無い。
  - 揺れた行は、今回は無い。
  - 4回とも、8つのテストのうち `the_whole_table_part_3` と `_4` が、同じ5行で落ちる：`move-to-page/body same-item`（同時、Straight、behind、3000 と 300000）と `body/move-to-page same-item`（同時、Crossed、ahead、0、3000、300000）。メッセージは「`NOT_KEPT` にあるのに、文が失われていない」である。`main` でも同じなので、この変更によるものではない。走査がファイルを取る順（`read_dir`）がこのコンテナーで違うためだと考える（`scratch/scan-order-1721.md` の5行と同じ行）。
  - 「端末が自分のページの写しを残したのに、何も失われていない」を破る行は無い。
- ミューテーション（`cargo mutants --in-place --in-diff`、`origin/main` からの `journal-core/src` の変更行）：39個。検出 34、不成立 5、見逃し 0。
- M3（1000項目のページの書き出し）は、スパイクで測った（22 ms → 26 ms、16 ms → 17 ms）。マージ後は測り直していない。

## 入れていないもの

- 元のIDを残す手立て（上の費用2）。
- 走査の順序（`fix/scan-takes-the-page-file-before-its-copies`）。全ケース表の25行を変える。
- #1662 の原因1（`fix/clock-rises-past-file-times`）。この変更の下に要らない。
- #1731、#1683、#1740 は、直していない。

## 確かめていないこと

- 本物の Dropbox。競合コピーの名前と、置かれる順と時刻は、テストの道具のものである。
- スマホ（リモートフォルダー同期）。
- 実際の古いDBでの移行。テストは、今のスキーマから列を落として作ったDBを使う。
- cloud-2 のシミュレーションは、マージ後の先頭では、私は走らせていない。
