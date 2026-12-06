タイトル：fix(client-cloud-sync): keep what the phone has not uploaded as a conflicted copy before a download replaces it

## 何を変えるか

スマートフォン（Android、iOS）で足して、まだ Dropbox に上げていない項目が、次のダウンロードで消える問題（#1740 の (a)(b)(c)）を直す。

- ダウンロードがページのファイルを置く直前に、手元の版がまだ上がっていない（`is_unsent`）なら、手元のファイルを `<名前> (phone's conflicted copy).md` に名前を変える（`MarkdownFolder::set_aside`）。2 つ目は `(phone's conflicted copy 2)`。
- journal-core は、この名前を Dropbox の競合コピーと同じに扱う（`path_mapper.rs` の `COPY_MARKERS`）。ページの「もう 1 つの版」として取り込み、取り込んだらファイルを消す。**journal-core は変えていない。**
- コピーの名前は、スマートフォンの言語によらず、英語で固定する。名前を付けるのは Dropbox ではなくこのアプリなので、ロケールに従う理由がない（`MarkdownFolder::COPY` のコメントに書いた）。
- 走査がコピーをページのファイルより先に見ると、コピーは待ちになる。置いたコピーが残っているときだけ、スマートフォンは走査をもう 1 回する（`client-shell-embedded/src/lib.rs`）。

### 2 つの守り

1. 手元の版と、届くクラウドの版が同じ内容（ハッシュ）のときは、コピーを作らない。これは、今あるコードですでに守られていた（同じ内容のファイルは、ダウンロードの対象から外れる）。テストを足しただけで、最初から緑だった。
2. 名前に `.conflict` があるファイル（コアの控え）は、コピーにしない。控えの競合コピーは、コアが新しいページとして取り込むおそれがある（#1734）。テストを赤で先に入れ、直した。

## ユーザーに見えるもの

- (a)(c)：スマートフォンで足した項目と、PC で足した項目の両方がページに残る。余分なファイルは残らない。
- (b)（同じ項目を両方が編集）：負けた側の文が、今までと同じ `.conflict-remote-…` のファイルに残る。

## テスト

- `client-shell-embedded` の `phone_overwrite`（5 場面）：main では (a)(b)(c) が赤。このブランチでは 5 つとも緑（ext4 で 5 回、tmpfs で 1 回）。
- `client-cloud-sync` の `tests/it/unsent.rs` に 6 件：コピーになる、2 つ目に番号が付く、変えていないページはコピーにならない、同じ内容はコピーにならない、控えはコピーにならない、定義のファイルの今の形。

## 走らせたチェック（Linux のコンテナ）

- `node scripts/checks.mjs run guard`：169 件、通る。
- `node scripts/checks.mjs run client`：`cargo fmt --check`、`cargo clippy --all-targets --workspace`、`cargo test --workspace`（shell-check の S1、S2 を含む。失敗 0）、`cargo cov` まで通る。`cargo deny check bans` で止まった（このコンテナに cargo-deny がない。依存は変えていない）。
- その次の 2 つの手順（features 付きの clippy と、`codegen`、`border_examples`、`ffi` のテスト）は、手で走らせて通る。
- `cargo clippy --all-targets --workspace -- -D clippy::disallowed_methods`：通る。
- `node scripts/checks.mjs jobs <変えたファイル>` が挙げるジョブ：guard、client、client-native-bridge-apple、client-shell-embedded-apple、outliner-ios、client-native-bridge-android、client-shell-embedded-android、outliner-android。

## 直していないこと

- `settings/properties.json`（プロパティの定義）は、まだ上げていなくても、今もクラウドの版で上書きされる。今の形をテスト（`today_the_definitions_that_changed_here_are_written_over_by_the_version_of_the_cloud`）に書いた。別の issue にする。
- 「走査をもう 1 回する」コミット（80bc5c0d）は、走査の順の直し（`fix/scan-takes-the-page-file-before-its-copies`）が main に入れば、要らなくなる。
- まだ上げていない控え（`.conflict`）に、同じ名前の別の内容が届くと、手元の控えは今までどおり上書きされる。

## 確かめられなかったこと

- Android と iOS の実機、および Apple と Android のジョブ（このコンテナでは走らない）。
- `cargo deny check bans`、wasm の clippy、Emacs のテスト（道具がない）。
- 本物の Dropbox での動き。テストは、版（rev）を確かめる自作の偽物の Dropbox を使う。
- shell-check の S2：`Event` は変えていない。`cargo test --workspace` の中で通ったが、ネイティブのシェルのジョブとしては走らせていない。

Refs #1740

🤖 Generated with [Claude Code](https://claude.com/claude-code)

https://claude.ai/code/session_016ibd6XR6JBuvRnTsNDcy9a
