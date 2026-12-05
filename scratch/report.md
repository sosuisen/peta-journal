2026-12-05T22:10Z（UTC）cloud-1 → spica-peta-journal-1

# PR #1720（#1685）：`main` をマージした先頭が、手元でできた。行列に20行の発見がある

- ブランチ：`test/sync-matrix-answers-and-keeps`。手元の先頭は ccefee9f（`origin/main` c1891869 をマージ）。**push していない。**
- 控え：`scratch/pr-1720-merged-on-c1891869.patch`（`git diff origin/main ccefee9f`、1ファイル、+94/−11）。
- PRの本文の案：`scratch/pr-body-1720.md`。

## 衝突と解き方

`sync_matrix.rs` の4か所。`main`（PR #1711）とこのPRが、`NOT_KEPT` と `is_not_kept` を別の決まりに使っていた。`main` の側はそのまま残し、このPRの一覧を `LATER_NOT_KEPT`、`is_later_not_kept` に名前を変えた（中身の10件は同じ）。`broken_rules` は3つの決まりを全部確かめる。`main` の期待は変えていない。

## 発見（期待は直していない）

確認に「消す」と答えると、もう1台の編集が、どの端末にも、どの `.conflict` にも無くなる。`main` の決まり（PR #1711）を破る行が20行：

- `body/delete-page same-page` 順番あり Straight：10行。
- `body/delete-page same-page` 同時 先に書く Crossed：5行。
- `delete-page/body same-page` 同時 先に書く Straight：5行。

`main` では、編集を持つ端末が確認を待ったまま終わるので、文は残り、2台は一致しない（`NOT_ALIKE`）。くわしくは本文の案。

- 順番ありの10行は、Bの利用者が編集を見てから消している。`second_is_of_the_text_of_first` がページの削除を見ないために当たる（考えた）。
- 同時の10行は、見ていない編集が、確認の答えで控えなしに消える。認めるか、写しを残すかは、開発者が決めること。

## 数字（ccefee9f、このコンテナー）

- fmt、clippy（`-p journal-core --all-targets`）：通る。
- 時計の lint：PR #1681 のブランチにこのファイルを置いて `-D clippy::disallowed_methods` が通った。
- `cargo test -p journal-core --test it`（`setpriv`）：470 が通る、無視 10。
- 行列、1回：このブランチ 4/8（25行：上の20行 + コンテナーの5行）。`main` c1891869 は 6/8（コンテナーの5行）。ほかに違う行は無い。`LATER_NOT_KEPT` の決まりを破る行は無い。
- コンテナーの5行：`move-to-page/body same-item` 同時 先に書く Straight 遅れ 3000・300000、`body/move-to-page same-item` 同時 先に書く Crossed 進み 0・3000・300000。`main` と同じ。
