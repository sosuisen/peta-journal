# test(journal-core): answer the delete question and check a later change is kept in the sync matrix

Refs #1685

ブランチ：`test/sync-matrix-answers-and-keeps`。`origin/main`（PR #1757、PR #1758 を含む）をマージ済みで、先頭は ca120e54 である。
作者のマシン（polaris）が止まっているので、cloud-1 がマージと、下の決定の反映を引き継いだ。

## 概要

端末間の同期の行列のテスト（`journal/journal-core/tests/it/sync_matrix.rs`）を直す。変わるファイルは、この1つだけである。journal のコードは変えない。

## 変えたこと（元のPRのまま）

- 消えたページのファイルの確認に、「消す」と答えてから2台を比べる（`answer_delete`）。サーバーが利用者の代わりに答える形（`pending_submit`）と同じである。タグのページのファイルは、確認のまま残す。
  - ページの削除の4件が `NOT_ALIKE` から外れる。確認に答えれば、2台は一致する。
- 「あとの変更が残る」決まりを足した。順番のある組では、時計のずれがなくても、組の2つめの変更（Bの変更）の印が、終わりの両方の端末に残ることを確かめる（`mark_of`）。同時の組には当てない（ADR 006）。
  - 今、Bの変更が失われる組は、一覧に、理由と一緒に並べた（#1682、#1684）。一覧に載った組が決まりを守るようになったときも、テストが落ちる。

## `main` とのマージ

衝突は `sync_matrix.rs` の4か所である。

- `main`（PR #1711）と、このPRが、同じ名前 `NOT_KEPT`、`is_not_kept` を、別の決まりに使っていた。
  - `main` の `NOT_KEPT`（文が失われ、`.conflict` のファイルにも無い組）は、そのまま残した。
  - このPRの一覧は、`LATER_NOT_KEPT`、`is_later_not_kept` に名前を変えた。中身の10件は変えていない。
- 先頭のコメントは、両方の決まりを書いた。
- `broken_rules` は、このPRの決まり、`main` の2つの決まりの順に、3つとも確かめる。
- `main` の期待（`NOT_AS_TOGETHER`、`NOT_KEPT`、`MOVE_AND_TEXT`、ADR 108 を指すコメント）は、変えていない。
- 消したり弱めたりしたテストは無い。`NOT_ALIKE` から削除の4件を外すのは、このPRの目的である（確認に答えると、2台が一致する）。

## 見つかったこと：ページの削除に「消す」と答えると、もう1台の編集が、控えなしで消える（20行）

確認に「消す」と答えるようにすると、行列（1640行）のうち20行で、`main` の決まり「失われた文は、どちらかの端末の `.conflict` のファイルにある」（ADR 105 の決定4、PR #1711）が破れた。

| 組 | 行 | `main` の終わり | このブランチの終わり |
|---|---|---|---|
| `body/delete-page same-page`、順番あり、Straight | 10行（先に書く・書かない × ずれ 0、3000 進み・遅れ、300000 進み・遅れ） | A：`a[x,y-E1,z]`（確認を待つ）、B：ページなし。2台は一致しない（`NOT_ALIKE` の2件） | 2台ともページなし。`y-E1` は、どの `.conflict` にも無い |
| `body/delete-page same-page`、同時、先に書く、Crossed | 5行 | 同上（`NOT_ALIKE`） | 2台ともページなし。`y-E1` は、どの `.conflict` にも無い |
| `delete-page/body same-page`、同時、先に書く、Straight | 5行 | A：ページなし、B：`a[x,y-E2,z]`（確認を待つ）（`NOT_ALIKE`） | 2台ともページなし。`y-E2` は、どの `.conflict` にも無い |

- 尋ねるのは、編集を持つ側の端末である。削除した側は、自分で消したので、尋ねない。
- `main` では、その端末が確認を待ったまま終わるので、文は残る。「消す」と答えると、ページが消え、文はどの端末にも、どの `.conflict` にも無くなる。

## 開発者の決定：答えで消したページは、控えを残さない

開発者は、「消す」と答えたときに控えを残さない、と決めた。これは利用者が命じた削除であり、同期が失ったデータではない。理由は2つである。

1. 利用者は、ファイルの名前を見て、編集を持つ自分の端末で「消す」と答える。その意図は強い。
2. `.conflict` のファイルは、ただの写しではなく、あとで利用者に判断を求める衝突の跡である。利用者が消すと決めたページがファイルとして残ると、利用者は戸惑う。

この決定は ADR 111（"A Page Deleted by the Answer of the User Leaves No Copy"）にある（PR #1757、マージ済み）。確認ページの注意書きも足された（PR #1758、マージ済み）。

## 決定の反映（b7fe89ac、b2ac6fa1）

- 決まり「失われた文は `.conflict` にある」は、**その行で、確認への答えが消したページの文**を数えない。
  - 例外の一覧に20件を足す形ではない。`second_is_of_the_text_of_first` も広げていない。検査の条件として書いた（`lost_and_deleted_by_answer`）。
  - 数えないのは、答えがページを消す直前に、そのページの項目が持っていた文だけである。`answer_delete` が、消す直前の項目の文を返す。
  - 項目の文がまるごと同じときだけ外す。その文を含むだけの別の項目では外さない（`a_text_that_is_only_a_part_of_an_item_of_the_page_deleted_by_the_answer_is_a_lost_text`）。
- 代わりに、そういう行には、次を求める：2台は同じになる、どちらにもそのページは無い、どちらにも `.conflict` のファイルは無い。あとで控えを残すようにしたり、消さなくなったりすると、テストが落ちる。
- 狭さを確かめるテスト（`cargo test` で毎回走る）：
  - `a_text_that_went_with_a_page_deleted_by_the_answer_is_not_a_lost_text`
  - `a_text_gone_that_the_page_deleted_by_the_answer_did_not_hold_is_a_lost_text`：答えで消えたページに無かった文は、今までどおり失われた文になる。
  - `a_lost_text_in_no_conflict_file_breaks_the_rule_when_no_answer_deleted_its_page`
  - `a_page_with_an_edit_the_other_device_never_saw_goes_whole_by_the_answer_and_leaves_no_copy`：20行のうち3つの形を実際に走らせ、上の期待を確かめる。
  - `a_page_deleted_by_the_answer_that_stays_or_leaves_a_copy_breaks_the_rule`

## 「あとの変更が残る」決まりを、移動、削除、定義にも当てた（95d2fa97、295d0998、73537a06）

レビューで、先頭のコメントは「Bの変更は両方の端末に残る」と言うのに、`mark_of` が項目の削除、移動、定義、ページの削除を見ていない、と分かった。`mark_of` を `later_kept` に置きかえ、端末の状態から次を見る。

| Bの変更 | 残ったと数える条件 |
|---|---|
| 文、タグ、プロパティ、名前 | 今までどおり、印が状態にある |
| 項目の削除（x、y、z、w） | 項目が、どのページにも無い |
| ページの中の移動 | 項目が、ページの先頭（または末尾）にある |
| 別のページへの移動 | 項目が、移った先のページにあり、元のページに無い |
| 定義、定義の削除 | 定義が、Bの残したとおりである |
| ページの削除 | ページが無い |

見ていないもの：カードの削除、Aが足した項目の削除、Bができなかった変更。

これで見つかり、`LATER_NOT_KEPT` に理由と一緒に足した行（一覧は10件から14件になった）：

- `body/move-to-page same-item`、順番あり、Crossed、先に書く・書かない：**Bの移動が戻り、項目が両方のページに残る**（2台とも `a[x,y-E1,z-EU] | b[w,y-E1]`）。時計のずれなし、Bが遅れのときに起きる。Bが進みのときは、移動が残る。理由は #1683（ADR 110 の決定1、2）。今までは、行列がこれを通していた。
- `body/delete-page same-page`、順番あり、Crossed、先に書く・書かない：**Bが消したページが戻る**（2台とも `a[x,y-E1,z-EU]`）。時計のずれに関係なく起きる（10行）。Aの別の項目の編集のファイルがあとから届き、Bが新しいページとして取り込むためである。`docs/folder-sync-journeys.md` のジャーニー2、ステップ10が「消したい」と「まだ使いたい」が衝突したときは編集を優先する、としている動きである。**これはレビューの指摘に無かった行で、検査を広げて見つかった。**
  - **開発者は、2026-12-06 にこれを認めた。** Bは、Aの編集が届く前にページを消した。ジャーニー2のステップ10は編集を残す。失われるものは無く、利用者はもう一度消せる。一覧のコメントに、そう書いた（ca120e54、コメントだけのコミット）。

項目の削除、ページの中の移動、定義では、破れる行は無かった。

`LATER_NOT_KEPT` のコメントは、タグとプロパティの6件の理由を ADR 108 に直した（#1682 は、認めるとして閉じられた）。

b7fe89ac と 95d2fa97 は、テストだけを先に入れたコミットで、それぞれ4件が落ちる（Red）。

## 測定（cloud-1 のコンテナー）

- `cargo fmt --check`：通る。
- `cargo clippy --all-targets --workspace -- -D clippy::disallowed_methods`：通る。
- `cargo test -p journal-core --test it`（`setpriv` で権限を落として）：485 が通る。無視 10（295d0998 で測った）。
- 行列（`sync_matrix -- --include-ignored`、1640行）：8つのうち6つが通る。落ちるのは `the_whole_table_part_3`、`_4` の5行で、`main` と同じである（295d0998 で測った。73537a06 は、パターンの書き方だけを変えたコミットで、行列は走らせ直していない。`cargo test` で走る分は通る）。
  - **このコンテナーだけで落ちる5行**（走査がファイルを取る順のため。spica では 8/8 と聞いた）：`move-to-page/body same-item` 同時 先に書く Straight 遅れ 3000・300000、`body/move-to-page same-item` 同時 先に書く Crossed 進み 0・3000・300000。メッセージは「`NOT_KEPT` にあるのに、文が失われていない」。
  - ADR 111 の条件が当たる行は、ちょうど20行である（b2ac6fa1 で、一時的な出力を足して数えた。その出力はコミットしていない）。

## #1685 のチェックボックス

1. 行列のテストで、確認に答えてから比べる：**した**（「消す」と答える）。
2. `NOT_ALIKE` から、削除の4件を外す：**した**。
3. 削除の2件のテスト（`page_sync_not_alike.rs`）をどこに置くか：**決めていない**。

3つめが残るので、`Closes` ではなく `Refs #1685` と書いた。

## 確かめていないこと

- 確認に「戻す」（Write selected back）と答えた場合の行列。
- スマホのアプリ。アプリは尋ねずに消す（ADR 030、ADR 031）。**今回の決定は、これを含まない。**
- 本物のDropboxが、編集と削除がぶつかったときに、行列のフォルダー（`bring`）と同じように、編集済みのファイルを消すか。
- spica と CI での行列（走査の順が違う）。

🤖 Generated with [Claude Code](https://claude.com/claude-code)

https://claude.ai/code/session_016ibd6XR6JBuvRnTsNDcy9a
