2026-12-06 03:20 UTC

# #1740 本体のバグ：直し方の比較と試作（cloud-1）

## 状態

- ブランチ `fix/phone-keeps-what-it-has-not-uploaded`（main 9c013e1f から、4 コミット、先頭 80bc5c0d）。**まだ push していない**（ユーザーの許可を待つ）。PR は作っていない。
- #1740 へのコメントの下書き：`scratch/comment-1740.md`。**まだ投稿していない**（ユーザーの許可を待つ）。

## コミット

1. 3cc6ac9e test(client-shell-embedded)：赤いテスト（ddbc54eb の cherry-pick、5 場面）
2. 2f74343b fix(client-cloud-sync)：まだ上げていないページを、競合コピーとして横に置く
3. 3bda9d00 test(client-cloud-sync)：置くもの、置かないもの、今も上書きされるもの（4 件）
4. 80bc5c0d fix(client-shell-embedded)：置いたコピーが待ちのとき、走査をもう 1 回する

## 前回の報告から変わったこと

前回は「走査の順の直し（`fix/scan-takes-the-page-file-before-its-copies`）がないと (a)(c) は 1 回で収まらない」と書いた。コミット 4 で、このブランチだけで 5 場面すべてが通るようになった。コアは変えていない。走査の順の直しが main に入れば、コミット 4 は要らなくなる。

## 比較とすすめる案

`scratch/comment-1740.md` に書いた。すすめるのは案 a'（Dropbox 風の競合コピー）。

## 測ったこと / 考えただけのこと

- 測った：main での赤（(a)(b)(c) が落ちる）、試作での 5 場面（ext4 5 回、tmpfs 1 回）、`client-shell-embedded` 62 件、`client-cloud-sync` 93 件、fmt、clippy。
- 考えただけ：案 a と案 b の大きさと結果、同じ内容のコピーが残る件、`.conflict` のファイルが置かれる件（#1734）。
- 動かしていない：journal 側のテスト（journal のコードは変えていない）、Android と iOS の実機。
