# feat(journal): マージが消す、この端末だけの項目を控えに残す（#1662 案エ）

Refs #1662

ブランチ：`fix/keep-items-the-merge-deletes`。#1711（`feat/keep-the-losing-content-in-conflict-files`）に案イ（`fix/clock-rises-past-file-times`）をマージした上にある。**#1711 と案イのあとにマージする。**

## 何を変えたか

- `plan_merge`（`item_merger.rs`）：DB にだけある項目を「相手が消した」として消す枝で、次のときにページを `lost_here` にする。ADR 105 決定4の仕組み（`keep_page_before`）が、消す前のページを `.conflict-local-…` に書く。
- `MergeMode::ItemByItem` に `synced_at` を足した。`import_service.rs` が、そのページの `file_sync_state.synced_at` の最大を渡す。
- `docs/folder-sync.md` に1行。
- ADR 105 の「決定4が覆わないもの」の文（「場合イの条件には決して当たらない」）は、この変更と合わない。直した文を**提案**としてコミット `050c79c3` に入れた。

## 控えを書く条件（正確に）

項目が DB にだけあり、項目ごとのマージがそれを消すとき（`item_merger.rs` の `plan_merge`）：

```rust
lost_here |= old.modified_date > synced_at && old.modified_date <= facts.latest_given;
```

- `synced_at`：そのページの `file_sync_state.synced_at` のうち、いちばん後のもの（`import_service.rs` で渡す）。この端末がそのページのファイルを最後に書くか取り込むかしたときに、この端末の時計が付けた日付。
- `latest_given`：この端末の時計が今までに付けた、または追った、いちばん新しい日付。

| 場面 | 控え | 確かめ方 |
|---|---|---|
| ここで足して、まだ書き出していない項目 | `.conflict-local-` に残る | テスト（`clock_set_back::the_item_that_a_device_set_back_by_a_day_added_and_the_merge_deletes_stays_in_a_local_copy`） |
| ここで書き出した項目を、相手が本当に消した | なし | テスト（`lost_content::an_item_that_this_device_wrote_out_and_the_other_one_deleted_leaves_no_copy`） |
| 相手から取り込んだ項目を、相手が消した | なし | テスト（`lost_content::an_item_that_the_other_device_deleted_and_this_one_did_not_change_leaves_no_copy`） |
| 上限の先の日付の項目 | なし | テスト（`lost_content::an_item_dated_past_the_limit_by_the_other_device_leaves_no_copy_when_it_deletes_it`） |
| 日付が `synced_at` と等しい項目 | なし | ユニットテスト（`item_merger::tests::an_item_the_merge_deletes_is_lost_here_only_when_this_device_dated_it_after_its_last_sync`） |
| 競合コピーから取り戻した項目（#1721） | **なし。失われる** | 測った（下） |
| 足したあと、書き出す前に、ファイルの更新時刻だけが変わった（中身は同じ） | **なし。失われる** | 測った（1回。`bodies=["x", "z"]`、`.conflict` なし。案イのブランチでも同じ） |

### 開発者の言葉より狭い

開発者の言葉は「DB にだけある項目をマージが消す前に、写しを残す」だった。この規則はそれより**狭い**。残すのは「この端末が最後の同期のあとに日付を付けた項目」だけである。

狭くした理由：広い規則では、相手が本当に消した項目（上の表の2行目と3行目）でも、毎回 `.conflict-local-` ができる。ふつうの削除のたびに控えが増える。

狭い規則の前提は「日付が `synced_at` 以下の項目は、どれかのファイルにある」である。この前提は、表の下の2行で破れる。

- #1721：`merge_copy` は、項目を古い日付のまま戻し、コピーのファイルを消し、`upsert_synced` を呼ばない。
- 更新時刻だけの変化：取り込みの「自分が書いたファイル」の枝が `upsert_synced` を呼び、`synced_at` と `last_synced` だけが上がる。

広い規則にするか、狭い規則のまま前提の破れを別に直すかは、開発者が選ぶ。

## #1711 の表との関係

- 全ケース表（1640回）：#1711 と比べて、最後の状態、控えの数、失われた文、`conflict-local` の数は、すべて同じ。
- この場面は、#1711 の「どこにも残らない」15回のどれでもない（表は、時計を1日戻した端末を作らない）。

## #1721 のテスト（`origin/test/verify-1662-walk`。このブランチには入れていない）

いったん持ってきたが、取り外した（失うことを主張するテストは、バグを決まりにしてしまう）。結果だけを書く。各3回以上、main、main + 案イ、#1711、#1711 + 案イ、このブランチで同じだった。

| テスト | このコンテナでの結果 |
|---|---|
| `as_reported_with_kept_file_times` | 2台とも項目を失う。文は A の `a.conflict-remote-….md` にだけある（前と同じ）。案エは何も足さない。 |
| `as_reported_with_times_of_arrival` | 同じ。 |
| `b_adds_first` | 跡なく失う。案エは何も書かない。 |
| `b_takes_the_copy_first` | 項目は2台に残る。 |
| `a_exports_before_the_second_file` | **このコンテナでは落ちる**（2台とも失う）。コンテナが再起動したあとも、5回中5回。main でも前に3回中3回。レビューした端末では5回中5回通るので、環境による。原因は調べていない。 |

### #1721 の根本の直しの案（提案だけ。ブランチには入れていない）

試したもの：`ItemMerger::merge` で、競合コピーから入る、DB にない項目に、古い日付ではなく時計の今を付ける（1行）。

```rust
None if matches!(mode, MergeMode::Copy { .. }) => now,
```

- 5つのテスト：5つとも、項目が2台に残った（`b_adds_first` は控えも2つ）。
- ほかのテスト：`cargo test -p journal-core` は、上の3つ（失うことを主張するもの）のほかは通った。
- **全ケース表：1640回のうち25回で、最後の状態が変わった。25回とも、片方の端末が消した項目が戻る。** 内訳：`body/delete other-item` 5、`delete/body other-item` 5、`body/delete same-item` 3、`delete/body same-item` 2、`delete/move same-item` 2、`move/delete same-item` 3、atlas の `body/delete same-card` 3、`delete/body same-card` 2（どれも同時）。`other-item` の10回は、だれも争っていない削除が取り消される。おそらく、新しい日付がこの端末の削除の時刻に勝つからである（コードを読んで考えた。確かめていない）。
- だから、この1行はそのままでは勧めない。削除との比べは古い日付で済ませ、入れると決めた項目にだけ新しい日付を付ける形か、`merge_copy` が同期を記録する形が要る。どちらも試していない。

## 検査

- `node scripts/checks.mjs run journal`：通った。行 95.69%。
- ミューテーション（変えた行）：11個のうち検出8、ビルド不能2、取り逃し1（`> synced_at` を `>=` に）だった。`plan_merge` のユニットテストを足し、手でこの変異を入れて落ちることを確かめた。`cargo mutants` は走らせ直していない。

## 確かめていないこと

- **本物の Dropbox が、ファイルの更新時刻を、書いた端末が付けた値のまま届けるかどうかは、誰も確かめていない。**
- #1711 のブランチは、このコンテナでは、この変更なしでも、全ケース表が `NOT_KEPT` の5行で落ちる。レビューした端末では通るので、このコンテナのことである（`move-to-page/body same-item` 2行、`body/move-to-page same-item` 3行。「失われた文がないのに `NOT_KEPT` にある」）。原因は調べていない。上の「同じ」は、その5行も含めて同じという意味。
- 測定は、このクラウドのコンテナ1台だけ。
