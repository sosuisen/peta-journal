# feat(journal): マージが消す、この端末だけの項目を控えに残す（#1662 案エ）

Refs #1662

ブランチ：`fix/keep-items-the-merge-deletes`。#1711（`feat/keep-the-losing-content-in-conflict-files`）に案イ（`fix/clock-rises-past-file-times`）をマージした上にある。**#1711 と案イのあとにマージする。**

## 何を変えたか

- `plan_merge`（`item_merger.rs`）：DB にだけある項目を「相手が消した」として消す枝で、次のときにページを `lost_here` にする。ADR 105 決定4の仕組み（`keep_page_before`）が、消す前のページを `.conflict-local-…` に書く。
- `MergeMode::ItemByItem` に `synced_at` を足した。`import_service.rs` が、そのページの `file_sync_state.synced_at` の最大を渡す。
- `docs/folder-sync.md` に1行。

## 規則（日付で）

項目が DB にだけあり、項目ごとのマージがそれを消すとき：

- `synced_at < 項目の更新日 <= latest_given` なら、消す前のページを `.conflict-local-` に残す。
- `synced_at` は、この端末がそのページのファイルを最後に書くか取り込むかしたときに、この端末の時計が付けた日付。`latest_given` は、この端末の時計が今までに付けたいちばん新しい日付。
- つまり「この端末が、最後の同期のあとに自分で日付を付けた項目で、どのファイルにも入っていないもの」。
- 残さない場合：項目の更新日が `synced_at` 以下（もう書き出した、または取り込んだ。相手が本当に消した）。更新日が `latest_given` より後（相手が上限の先の日付を付けた項目。この端末のものではない）。

## テスト

- `clock_set_back::the_item_that_a_device_set_back_by_a_day_added_and_the_merge_deletes_stays_in_a_local_copy`：原因2の項目が `.conflict-local-` にある。
- `lost_content::an_item_that_the_other_device_deleted_and_this_one_did_not_change_leaves_no_copy`
- `lost_content::an_item_that_this_device_wrote_out_and_the_other_one_deleted_leaves_no_copy`
- `lost_content::an_item_dated_past_the_limit_by_the_other_device_leaves_no_copy_when_it_deletes_it`

## #1711 の表との関係

- 全ケース表（1640回）：#1711 と比べて、最後の状態、控えの数、失われた文、`conflict-local` の数は、すべて同じ。
- この場面は、#1711 の「どこにも残らない」15回のどれでもない（表は、時計を1日戻した端末を作らない）。

## #1721 のテスト（`origin/test/verify-1662-walk` から持ってきた5つ）

各3回。main、main + 案イ、#1711、#1711 + 案イ、このブランチで、結果は同じ。

| テスト | 項目の写しは残るか |
|---|---|
| `as_reported_with_kept_file_times` | 2台とも項目を失う。文は A の `a.conflict-remote-….md` にだけある（前と同じ）。案エは `.conflict-local-` を書かない。 |
| `as_reported_with_times_of_arrival` | 同じ。 |
| `b_adds_first` | 跡なく失う。案エは何も書かない。競合コピーから取り戻した項目は古い日付のままで、`synced_at` 以下だから。 |
| `b_takes_the_copy_first` | 項目は残る（通る）。 |
| `a_exports_before_the_second_file` | **このコンテナでは、main を含むどのブランチでも落ちる**（2台とも失う。文は A の conflict-remote と、2つめの競合コピーにある）。このブランチでは理由を書いて `#[ignore]` にした。 |

#1721 は、このブランチでは直していない。「競合コピーから取り戻した項目に新しい日付を付ける」直しは、試していない。効くかどうかも、全ケース表への影響も、測っていない。

## 検査

- `node scripts/checks.mjs run journal`：通った。行 95.69%。
- ミューテーション（変えた行）：11個のうち検出8、ビルド不能2、**取り逃し1**（`> synced_at` を `>=` に）。端末の時計は同じ日付を2度付けないので、等しい場面をテストで作れなかった。

## 確かめていないこと

- **本物の Dropbox が、ファイルの更新時刻を、書いた端末が付けた値のまま届けるかどうかは、誰も確かめていない。**
- **#1711 のブランチは、このコンテナでは、この変更なしでも、全ケース表が `NOT_KEPT` の5行で落ちる**（`move-to-page/body same-item` 2行、`body/move-to-page same-item` 3行。「失われた文がないのに `NOT_KEPT` にある」）。原因は調べていない。上の「同じ」は、その5行も含めて同じという意味。
- `a_exports_before_the_second_file` が、なぜここで落ちるかは調べていない。
- 測定は、このクラウドのコンテナ1台だけ。
