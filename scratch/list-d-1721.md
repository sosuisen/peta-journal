# リストD（移動した項目を競合コピーが戻す）の決着

2026-12-05 UTC。測った木：`main` = `origin/test/sync-as-a-simulation` eda1d430（`origin/main` 77c10108 + シミュレーション）、規則(i) = `fix/keep-items-the-other-device-never-saw` de5af7ed + シミュレーションのファイル。どちらも案イなし。

## 結論

- **本文は失われない。移動も取り消されない**（x はページbに残る）。
- 規則(i)では、ページaに本文 x の項目が `main` より1つ多く残る（`main` 1つ、(i) 2つ）。ページbの x は新しいIDになる。
- これは印の付け忘れではない。「疑わしければ残す」の費用である。端末は、競合コピーが戻した項目を、相手が見ていない項目（#1721 の5つの並び）と見分けられない。
- 規則は変えていない。D をテストとして足し（結果を固定）、ADR 110 に費用として書いた。

## 素の2台テスト（`moved_item_and_copies.rs`）の印字

`main`：

```
B took A's a.md:       a=[y, z-B]
A took copy 1:         a=[E544:x, y, z-B]            b=[w, E540:x]
B took copy 1:         a=[E540:x, y, z-B]            b=[w]
B took A's a.md again: a=[E544:x, y, z-B]            b=[w]
B took A's b.md:       a=[E544:x, y, z-B]            b=[w, E540:x]
END A, B:              a=[E544:x, y, z-B]            b=[w, E540:x]
```

規則(i)：

```
B took A's a.md:       a=[y, z-B]
A took copy 1:         a=[482S:x, y, z-B]            b=[w, 482N:x]
B took copy 1:         a=[482N:x, y, z-B]            b=[w]
B took A's a.md again: a=[482N:x, 482S:x, y, z-B]    b=[w]
B took A's b.md:       a=[482N:x, 482S:x, y, z-B]    b=[w, 4BFH:x]
END A, B:              a=[4FQZ:x, 482S:x, y, z-B]    b=[w, 4BFH:x]
```

（E540、482N が元の x。ほかの x は取り込みが付けた新しいID。）

## どの分岐か

1. 「B took copy 1」：競合コピー（B自身の負けたファイル）が、B が直前に A のファイルに従って消した x を、**元のIDで**ページaに戻す。`main` も同じ。これは今の決まりで、既存のテスト `item_merge::an_item_only_in_the_version_that_lost_comes_back_from_the_copy_on_both` が求める。`MergeMode::Copy` は印を付けないので、この x の `in_file_date` は NULL である。
2. 「B took A's a.md again」：x はDBだけにある。`plan_merge` の `not_written_yet`：
   - `main`：`modified_date`（古い）≤ `last_synced` なので消す。
   - 規則(i)：`was_in_file` が偽（印が NULL）なので残す。印字：`DBONLY id=H6J7 body="x" date=…04007 mark=None last_synced=…13016 file_mod=…13013 is_copy=false -> keep=true`。
3. 「B took A's b.md」：x のIDがページaにあるので、`read_file_items` の「別のページの項目は取らない」（#1683 の形）で、ページbの x は新しいIDになる。`main` では、2. で x が消えているので、元のIDのままページbに入る。

`main` が 2. で x を消すのは、日付が古いという偶然による。同じ偶然が、#1721 の5つの並びで項目を失わせる。

## 「印を運ぶ・消す」で直せるか

直せない、と判断した。試したこと：

- 取り込みがファイルに従って項目を消すとき、`deleted_items` に記録する（1行）。競合コピーは、記録のある項目を戻さなくなる。
- 結果：リストDでは、ページbに x が入らなくなった（a=[0AWP:x, y, z-B]、b=[w]）。**移動の結果が失われる**。本文 x は、ページaの重複（新しいID）にだけ残る。`journal-core` の結合テストは9つ落ちた：`verify_1662_walk` の5つ、`item_merge::an_item_only_in_the_version_that_lost_comes_back_from_the_copy_on_both`、`item_merge::a_copy_of_the_file_written_here_waits_until_that_file_is_replaced`、シミュレーションの2つ。
- 理由：5つの並びでも、端末は、相手のファイルに従って項目を消したあとで、競合コピーからその項目を戻す。D と同じ道である。この実験は捨てた（コミットしていない）。

`move_items_in` が日付を進める点（レビューの指摘）は、D では効いていない。D で残るのは、動かした端末Aの項目ではなく、端末Bで競合コピーが戻した項目である。

## 「規則(i)は main が残したものを失わない」は正しいか

- 判断ごとには正しい：(i) が消すのは、`main` が消す場合の部分集合である。
- 最終状態では、言い直しが要る：(i) は残す項目が増えるので、その先の取り込みが変わる。D では、本文は失われないが、重複が1つ増え、ページbの x のIDが変わる。
- PR本文と ADR 110 は、この言い方にした。

## シミュレーションでの確認（このコンテナー、各3回、毎回同じ）

| 木 | 結果 |
|---|---|
| `main` | `items:nobody-made…`、`kept:moveto` |
| `main` + スキャンの順 | `items:nobody-made…` |
| 規則(i) | `items:nobody-made…`、`kept:moveto` |
| 規則(i) + スキャンの順 | `items:nobody-made…`、`kept:moveto` |

このコンテナーの `main`（スキャンの順なし）は、cloud-2 の「前」と違い、`kept:moveto` も出す。`read_dir` の順がここでは違うためである（競合コピーを先に取る）。

## 確かめていないこと

- 元のIDへのトランスクルージョンやリンクが、D のあとでどうなるか。
- 本物の Dropbox が、負けた端末に自分の競合コピーを届ける時機。

## 置いた所

- テスト：`fix/keep-items-the-other-device-never-saw` a436e5c4、`tests/it/moved_item_and_copies.rs`（待ちは 30 ms の `pause`、`verify_1662_walk.rs` と同じ形）。
- ADR 110：`docs/adr-110-…` 8117b2e2、Consequences の「この決まりの費用」。

## 追記（全体レビューのあと）

- 元のIDへのトランスクルージョンは、確かめた：規則(i)では、元のIDは2台とも無くなり、トランスクルージョンしていた項目は2台とも本文だけの項目になる。`main` では、動かした端末に残る。テストが固定する。
- 元のIDを残す小さい手立てを試した。結果は `scratch/report.md` と `scratch/keep-the-id-1721.patch`、ADR 110 の「列Dで元のIDを残す手立て」。
