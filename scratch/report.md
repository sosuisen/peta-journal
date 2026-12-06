2026-12-06 03:49 UTC

# PR #1767 のレビューへの対応（cloud-1）

## 状態

- ブランチ `fix/phone-keeps-what-it-has-not-uploaded`、先頭 50e2ddff（8f150304 の上に 2 コミット、force push なし）。push した（ユーザーの許可あり）。
- PR 本文の下書きを更新した：`scratch/pr-body-1740.md`。

## コミット

- 17349f26 test：赤（B1 の 2 件、コピーのコピー、ページのフォルダーの外）と、今の形（PC で消した項目が戻る）、(a) と (b) の確かめの強化
- 50e2ddff fix：名前を変えるのを `place` の中（書き終えたあと）に移した。コピーにするのは `docs/` と `journals/` のページだけ

## 項目ごと

- B1：直した。赤で先に入れた 2 件（`a_page_that_changed_here_keeps_its_name_when_the_download_fails`、`a_page_keeps_its_ids_when_the_download_over_an_unsent_version_fails`）が緑。`set_aside` は消し、`put_over(path, aside, write)` にした。
- 2（コピーのコピー）、3（docs/ と journals/ だけ）：赤 → 緑。
- 4：(b) は `markdown/docs/a.conflict-remote-…` そのものを見る。
- 5：(a)(a') で、手元と偽物の Dropbox に、コピーも控えもないことを見る。
- 6：今の形のテストを足し、本文に「分かっている効果」として書いた。
- 7：**決まったテストは作れなかった。** 再走査を止めると、このコンテナの ext4 では phone_overwrite の 6 件が赤、tmpfs では 7 件とも緑（測った）。レビューの機械で緑だったのは、順の違いと見る。順を決めるには journal-core の走査に継ぎ目が要る。本文に書いた。

## チェック

- 測った：client-cloud-sync 99 件、client-shell-embedded 64 件、guard 169 件、client ジョブは fmt、clippy、`cargo test --workspace`（失敗 0）、cov まで。features 付きの clippy とテスト、`-D clippy::disallowed_methods` も通る。
- 走らせていない：`cargo deny check bans`、wasm の clippy、Emacs、Apple と Android のジョブ、実機。
- 残る窓：2 つの名前の変更の間でアプリが止められた場合（本文に書いた。テストはない）。
- 途中でディスクがいっぱいになり、journal のビルドのキャッシュ（p2target）を消した。journal のコードは変えていない。
