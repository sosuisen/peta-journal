2026-12-06 03:54 UTC

# PR #1767：名前の変更の間の窓を閉じた（cloud-1）

## 状態

- ブランチ `fix/phone-keeps-what-it-has-not-uploaded`、先頭 2a09b1a4（50e2ddff の上に 2 コミット、force push なし）。push した（ユーザーの許可あり）。
- PR 本文の下書きを更新した（窓の行を消した）：`scratch/pr-body-1740.md`。

## コミット

- a89035ac test：2 つの半分を分ける継ぎ目 `MarkdownFolder::keep_copy` を足し（中身はまだ名前の変更）、その間で止まる場面のテストを入れた。赤（起動時の sync のあと、ページがない）。
- 2a09b1a4 fix：名前を変えずに写しを作る（一時ファイルに書いて fsync、名前を変えて置く）。同じ内容の写しがすでにあれば作らない。ページのパスと同じつづりなら、古いファイルを消さずに、1 回の名前の変更で置き換える。

## 確かめたこと（測った）

- 止まった場面：起動時の sync のあとページの id は同じ、足した項目は残る。次の同期で id は同じ、項目は one / two / X from the phone / from the pc、Dropbox にも両方、写しも控えも残らない。
- 同じ内容の写しの取り込みは、害がなかった（上の場面で、写しは待ち → 次の同期で取り込まれて消えた）。
- client-cloud-sync 100 件、client-shell-embedded 65 件（ext4 で 2 回、tmpfs で 1 回）、guard 169 件、client ジョブは fmt、clippy、`cargo test --workspace`（失敗 0）、cov まで。features 付きの clippy とテスト、`-D clippy::disallowed_methods` も通る。

## 伝えること

- main にもあった小さな窓も閉じた：`place` は、古いファイルを消してから新しいものを置いていた。同じつづりのときは、消さずに置き換えるようにした。つづりが違うとき（クラウドで名前の大文字と小文字が変わったとき）は、今までどおり消してから置く。
- テストのない残り：写しのあとで止まり、次の同期の前にスマートフォンで同じページをさらに変えた場合（写しが 2 つになる）。本文に書いた。
- 走らせていない：`cargo deny check bans`、wasm の clippy、Emacs、Apple と Android のジョブ、実機。電源が切れた場合の fsync の効き目は、確かめていない。
