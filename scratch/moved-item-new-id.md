2026-12-05T05:26:01Z (UTC) cloud-2

# 候補 1: 別のページへ移しただけの項目が、受け取った端末で新しい id になる

## テスト(駆動の道具を使わない、今ある 2 台の道具だけ)

`journal/journal-core/tests/it/item_merge.rs`(ブランチ `test/sync-as-a-simulation`、`1433d930d`):

- `an_item_moved_to_another_page_keeps_its_id_when_the_file_of_its_old_page_comes_first`: 通る。
- `an_item_moved_to_another_page_keeps_its_id_when_the_file_of_its_new_page_comes_first`: `#[ignore]`、知られた失敗。

```bash
cargo test -p journal-core --test it an_item_moved_to_another_page_keeps -- --include-ignored
```

手順: A と B がページ a(項目 x、y)と other を持つ。A が y を other へ移し、両方のファイルを書く。B は other.md、a.md の順に取り込む。同時の変更は無い。時計も合っている。

```text
left:  [(…E50T857, "y")]   B の other にある項目
right: [(…5SKWQPQ, "y")]   A が移した項目の id
```

## ユーザーに見えること(使い捨てのテストで確かめた。そのテストは残していない)

1. B が other.md を取り込んだ直後: other に y(新しい id)、a に y(元の id)。**一時的に y が 2 つ**ある。
2. B が a.md を取り込んだあと: a の y(元の id)は消える。本文は失わない。y は other に新しい id で 1 つ残る。
3. **y を transclusion していた項目は、transclusion でなくなる。** `transclude_item_id` が空になり、本文の写し("y")だけが残る(`database_initializer.rs:383` の `ON DELETE SET NULL`)。以後、y を編集しても、その項目は変わらない。知らせは出ない。`.conflict` もできない。
4. B が書き戻すと、A は B の other.md を取り込み(`Imported`)、**A でも y が新しい id になり、A の transclusion も切れる**。2 台は同じ状態で止まる。つまり、移した本人の端末でも切れる。

確かめていないこと:

- 項目のプロパティ: ファイルに書いてあるので、新しい id の項目にも付くと考える(考えた)。
- 項目への id のリンク、backlink: 項目の id を持つ列は `items.transclude_item_id`(`database_initializer.rs:383`)と、項目のプロパティの表(`:388-391`、`ON DELETE CASCADE`)だけを見つけた。ページへのリンクは名前で持つので、影響しないと考える。クライアント側(開いている項目の選択、MCP が返した id を覚えている外の道具)は見ていない。
- アトラスの項目が `id` プロパティで項目を指す場合(定義の一覧に `id:item` がある)。見ていない。

## 原因

`journal/journal-core/src/infrastructure/export/item_merger.rs:327-343`(`read_file_items`):

```rust
if !seen.contains(candidate)
    && !by_id.contains_key(candidate)
    && ItemRepository::find_by_id_in(tx, candidate)?.is_some()
{
    // Belongs to another page (copy-pasted between files): don't steal it
    id = None;
    of_another_page = true;
}
```

ファイルの項目の id が、DB ではほかのページにあると、「ファイルの間で手で写した行」と見て、新しい id を付ける。移した先のファイルが、元のページのファイルより先に来ると、移した項目もこの形になる。元のページのファイルが先なら、y は先に a から消える(DB に無い)ので、同じ id で入る。

本物で起きる順(考えた。確かめていない): フォルダ全体の scan は `read_dir` の順。シミュレーションでは b から a への移動で起き、a から b では起きなかった。監視がファイルごとに知らせる場合は、Dropbox が届ける順による。

## いちばん小さい直し方(案。実装していない)

**ファイルの項目の日付が、DB の同じ id の項目の日付より後なら、新しい id を付けずに、その項目をこのページへ移す。**

- 移動は項目の日付を進める(上のテストで、移した y の `modified` は移した時刻だった)。手で写した行は、元と同じ日付を持つ。だから、日付で見分けられる。
- 変える所: 上の `if` に「`pi.modified`(無ければファイルの日付)が DB の項目の `modified_date` 以下」という条件を足す。後なら id をそのまま使い、取り込みで `page_id` を変える(今の upsert が `page_id` を書き換えるかは、見ていない)。
- そのあと元のページのファイルが来ると、y は DB では other にあるので、a では何もしない。
- #1683 の推奨(項目の日付で比べる案 A)と同じ考え方である。同じ PR で直せると考える。#1683 の直しがこの順も直すかは、確かめていない。

気になる所:

- 手で行を写して、`modified` を書き換えた、または消した場合は、元の項目が移ってしまう(元のページから消える)。`modified` が無い行は、今の通り新しい id にするのが安全と考える。
- 同じ項目を 2 台が別々のページへ同時に移した場合。日付が後のほうが勝つ形になる(考えた)。

## 出会う見込み(考えた。測っていない)

2 台で使い、項目をページの間で移す人は、読む順が合わない向きの移動のたびに出会う。困るのは、その項目を transclusion しているとき、または id を外で覚えているときだけである。そうでなければ、見た目は変わらない。
