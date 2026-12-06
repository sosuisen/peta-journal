タイトル：fix(client-cloud-sync): keep what the phone has not uploaded as a conflicted copy before a download replaces it

## 何を変えるか

スマートフォン（Android、iOS）で足して、まだ Dropbox に上げていない項目が、次のダウンロードで消える問題（#1740 の (a)(b)(c)）を直す。

- 手元の版がまだ上がっていない（`is_unsent`）ページにクラウドの別の版が届くと、手元の版の**写し**を `<名前> (phone's conflicted copy).md` に作る。2 つ目は `(phone's conflicted copy 2)`。
- 順は、(1) クラウドの版を一時ファイルに書き終える、(2) 手元の版の写しを作る（一時ファイルに書いて fsync し、名前を変えて置く）、(3) クラウドの版を、ページのパスに 1 回の名前の変更で置く（`MarkdownFolder::put_over` → `keep` → `place`）。**ページのファイルがない瞬間はない。**
  - ダウンロードが失敗したとき：写しはできず、手元のファイルはそのまま残る（レビューの B1）。
  - (2) と (3) の間でアプリが止められたとき：ページのファイルは手元の版のまま、同じ内容の写しが残る。写しは待ちになるだけで、次の同期で、同じ内容の写しをもう 1 つ作らずにクラウドの版を置き、写しは取り込まれて消える。
- journal-core は、この名前を Dropbox の競合コピーと同じに扱う（`path_mapper.rs` の `COPY_MARKERS`）。ページの「もう 1 つの版」として取り込み、取り込んだらファイルを消す。**journal-core は変えていない。**
- コピーの名前は、スマートフォンの言語によらず、英語で固定する。名前を付けるのは Dropbox ではなくこのアプリなので、ロケールに従う理由がない（`MarkdownFolder::COPY` のコメントに書いた）。
- 走査がコピーをページのファイルより先に見ると、コピーは待ちになる。置いたコピーが残っているときだけ、スマートフォンは走査をもう 1 回する（`client-shell-embedded/src/lib.rs`）。

### コピーにするもの、しないもの

コピーにするのは、`docs/` と `journals/` の下のページのファイルだけである（`MarkdownFolder::is_set_aside`）。次のものは、今までどおり上書きする。

1. 手元の版と、届く版が同じ内容（ハッシュ）のもの。今あるコードで、ダウンロードの対象から外れる。テストだけ足した。
2. 名前に `.conflict` があるファイル（コアの控え）。控えの競合コピーは、コアが新しいページとして取り込むおそれがある（#1734）。
3. コピーの名前のファイル。コピーのコピーは、もとのページが見つからず、コアがいつまでも待たせる。
4. `docs/` と `journals/` の外の Markdown。コアが取り込まないので、コピーが消えずに残り、毎回 2 回走査することになる。

## ユーザーに見えるもの

- (a)(c)：スマートフォンで足した項目と、PC で足した項目の両方がページに残る。余分なファイルは残らない。
- (b)（同じ項目を両方が編集）：負けた側の文が、今までと同じ `.conflict-remote-…` のファイルに残る。
- **分かっている効果**：PC が項目を消し、スマートフォンが同じページに別の項目を足してまだ上げていないと、**消した項目は戻る**。コピーは自分の項目をすべて持ち込む（コアの `MergeMode::Copy`）。足した項目を失うよりはよい、として受け入れる。今の形をテスト（`today_an_item_deleted_on_the_pc_comes_back_when_the_phone_added_another`）に書いた。

## テスト

- `client-shell-embedded` の `phone_overwrite`（8 件）：main では (a)(b)(c) が赤。このブランチでは 8 件とも緑（ext4 で 2 回、tmpfs で 1 回）。
  - 写しを作ったところでアプリが止まり、起動時の `sync()` をしても、ページの ID が変わらず、足した項目が残る。次の同期で両方の項目が残り、写しは残らない（赤で先に入れた。2 つの半分を分けて呼ぶ `keep_copy` を使う）。
  - (a)(a')：コピーも控えも、手元にも偽物の Dropbox にも残らないことを確かめる。
  - (b)：`markdown/docs/` の下の `a.conflict-remote-…` のファイルそのものを確かめる（検索の索引のファイルは数えない）。
  - ダウンロードの失敗のあと、起動時の `sync()` をしても、ページの ID が変わらない（B1。赤で先に入れた）。
  - PC で消した項目が戻る、今の形。
- `client-cloud-sync` の `tests/it/unsent.rs` に 11 件：写しのあとで止まってもページは残り、次のダウンロードは 2 つ目の写しを作らない、コピーになる、2 つ目に番号が付く、日誌のページもコピーになる、ダウンロードが失敗したらもとの名前のまま残る、変えていないページ・同じ内容・控え・コピー・ページのフォルダーの外はコピーにならない、定義のファイルの今の形。

### 「走査をもう 1 回する」を固めるテストはない

コピーとページのファイルのどちらを先に見るかは、`read_dir` の順（ファイルシステム）で決まる。再走査を止めると、このコンテナの ext4 では `phone_overwrite` の 6 件が赤になり、tmpfs では 7 件とも緑になる（測った）。順を決めるには journal-core の走査に継ぎ目が要るので、安くは作れない。走査の順の直し（`fix/scan-takes-the-page-file-before-its-copies`）が main に入れば、この再走査は要らなくなる。

## 走らせたチェック（Linux のコンテナ）

- `node scripts/checks.mjs run guard`：169 件、通る。
- `node scripts/checks.mjs run client`：`cargo fmt --check`、`cargo clippy --all-targets --workspace`、`cargo test --workspace`（shell-check の S1、S2 を含む。失敗 0）、`cargo cov` まで通る（行のカバレッジ：`download.rs` 99.11%、`folder.rs` 98.92%、全体 97.33%）。`cargo deny check bans` で止まった（このコンテナに cargo-deny がない。依存は変えていない）。
- その次の 2 つの手順（features 付きの clippy と、`codegen`、`border_examples`、`ffi` のテスト）は、手で走らせて通る。
- `cargo clippy --all-targets --workspace -- -D clippy::disallowed_methods`：通る。
- `node scripts/checks.mjs jobs <変えたファイル>` が挙げるジョブ：guard、client、client-native-bridge-apple、client-shell-embedded-apple、outliner-ios、client-native-bridge-android、client-shell-embedded-android、outliner-android。

## 直していないこと

- `settings/properties.json`（プロパティの定義）は、まだ上げていなくても、今もクラウドの版で上書きされる。今の形をテスト（`today_the_definitions_that_changed_here_are_written_over_by_the_version_of_the_cloud`）に書いた。別の issue にする。
- 「走査をもう 1 回する」コミット（80bc5c0d）は、走査の順の直し（`fix/scan-takes-the-page-file-before-its-copies`）が main に入れば、要らなくなる。
- まだ上げていない控え（`.conflict`）やコピーに、同じ名前の別の内容が届くと、手元のものは今までどおり上書きされる。
- スマートフォンだけで使う場合、取り込まれないまま Dropbox に上がったコピーは、PC のコアが消すまで Dropbox に残る（アップロードは削除をしない）。まれ。
- 写しを作ったところで止まり、次の同期の前にスマートフォンで同じページをさらに変えると、写しは 2 つになる（古い版と新しい版）。どちらも取り込まれて消える見込みだが、テストはない。

## 確かめられなかったこと

- Android と iOS の実機、および Apple と Android のジョブ（このコンテナでは走らない）。
- `cargo deny check bans`、wasm の clippy、Emacs のテスト（道具がない）。
- 本物の Dropbox での動き。テストは、版（rev）を確かめる自作の偽物の Dropbox を使う。
- shell-check の S2：`Event` は変えていない。`cargo test --workspace` の中で通ったが、ネイティブのシェルのジョブとしては走らせていない。

Refs #1740

🤖 Generated with [Claude Code](https://claude.com/claude-code)

https://claude.ai/code/session_016ibd6XR6JBuvRnTsNDcy9a
