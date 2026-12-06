2026-12-06 03:33 UTC

# #1740 案 a' を PR 用に仕上げた（cloud-1）

## 状態

- ブランチ `fix/phone-keeps-what-it-has-not-uploaded`、先頭 8f150304（main 9c013e1f から 7 コミット、client のみ）。push した（ユーザーの許可あり）。
- PR 本文の下書き：`scratch/pr-body-1740.md`（タイトルは 1 行目）。PR は作っていない。

## 足したコミット

- 721960e1 test：同じ内容ならコピーを作らない（守り 1）
- 8d98a179 test：控えがコピーになってしまう（守り 2、赤）
- 8f150304 fix：控えはコピーにしない（緑）。`COPY` に Why-not のコメント

## 伝えること

- **守り 1 は、赤にならなかった。** 同じ内容のファイルは、今あるコードでダウンロードの対象から外れる（`download.rs` の `missing`）ので、コピーは作られない。テストだけを足した。前回の報告の「残る見込み」は、誤りだった。
- 守り 2 の代わりに失うもの：まだ上げていない控えに、同じ名前の別の内容が届くと、手元の控えは上書きされる（今までと同じ）。

## チェック

- 測った：client-cloud-sync 95 件、client-shell-embedded 62 件、guard 169 件、client ジョブは fmt、clippy、`cargo test --workspace`（失敗 0）、cov まで。その後の features 付きの clippy とテストは手で通した。
- 走らせていない：`cargo deny check bans`（道具がない）、wasm の clippy、Emacs、Apple と Android のジョブ、実機。
- shell-check S2：`Event` は変えていない。`cargo test --workspace` の中の S2 のテストは通った。
