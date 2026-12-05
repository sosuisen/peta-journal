2026-12-05T00:03Z

# 報告：#1696 と #1697（cloud-1）

状態：終わった。push 済み。

- スパイクのブランチ：`spike/failed-save-and-undo`（`origin/test/failed-save-loses-text`から。4コミット、先頭`8fd7a07a`）
- 報告のファイル（このブランチ）：`scratch/issue-1696.md`、`scratch/issue-1697.md`

## 一番大事なこと

- **#1697 の順は、今のシェルでは起きない。** 3つのブリッジ（Web、ネイティブ、Emacs）は、APIの要求を1つずつ、コアが出した順に送る（`policy::InOrder`、ADR 052）。取り消しの`ApplyBatch`は、先に出た`UpdateItem`を追い越せない。
  ハーネスを同じ順（`hold_in_order`）にすると、issue の無視中のテストは、コアを変えずに通る。
  勧め：コアを直さずに閉じ、順のテストとADRの文を足す。
- **#1696** は本物である。勧め：(c)。先に (a)（`save_failed`の1か所で、待ちを倍にしながらかけ直す）、次に (b)（知らせ。手段を先に決める）。

## 頼まれた形と違う所

- #1697 の (a)(b)(c) には、スパイクのコードを書かなかった。防ぐ順が起きないと分かったためである。代わりに、順ごとの結果のテスト（8つの順 × 2つの届き方）を書いた。
- #1696 のスパイクは、(a) と (b) を合わせた1つである。(a) だけ、(b) だけは、分けて書いていない。

## 回したもの（スパイクのブランチ）

- `cd client && cargo test --workspace`：1850件が通り、落ちたもの0件、無視5件。
- `cargo fmt`、`cargo clippy --all-targets --workspace`：新しい警告なし（`items after a test module`は前からある）。
- カバレッジ、ミューテーションテスト、shell-check の全体、e2e は、回していない。

## 開発者が決めること

1. #1696：(a) だけ先に入れるか。待ちの上限（30秒）でよいか。
2. #1696：知らせの手段（`Notice`、view の欄、`Alert`）。
3. #1697：コアを直さずに閉じてよいか。issue のテストの`hold`を`hold_in_order`に替えてよいか（既存のテストの変更）。
4. `PETA_HARNESS_IN_ORDER=1`で落ちる3件を調べるか。
