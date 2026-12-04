# issue #1644: outliner-react で ADR 104 のルールをテストが守っているかの調査

- 対象: `origin/fix/keys-after-a-replayed-enter`(PR #1638、`4340df2`)
- 方法: ルールごとに本物のシェルのコードを1か所だけ壊して、テストを走らせ、次のルールの前に元へ戻した。テストダブルは壊していない。製品コードの変更はコミットしていない。
- 走らせたもの
  - unit: `vitest run`(395 テスト、`focusRaces.test.ts` を含む)、`tsc -b`、`shell-check s2`、`shell-check common`
  - e2e: 全 spec を1回(221 テスト)、次に `outline.spec.ts`、`outline-structure.spec.ts`、`transclusion-enter.spec.ts` を `--repeat-each=10`(46 テスト、460 回)
- 壊していない状態: unit 395/395 成功、e2e 全 spec は 221 成功と 1 skip、10 回くり返しは 460/460 成功。
- 行番号は、壊す前のファイルの行。

## 表

| ルール | 壊した場所 | unit で落ちたテスト | レース例(`focusRaces.test.ts`) | e2e で落ちたテスト | 守られているか |
|---|---|---|---|---|---|
| R1 の代わり (a): 入力中に行の本文が textarea を上書きしない | `src/OutlineItem.tsx` 432〜442 行。本文の layout effect が、比べずに毎回の描画で `el.value = body` を入れる | 1 件(毎回): `OutlineItem.test.tsx`「the height of the editor › each request of the core fits the height again」。これは effect が毎回走ることの副作用(高さ)で落ちた。上書きそのものを見るテストではない | 落ちない | 0 件(全 spec 1 回、460 回とも) | **いいえ** |
| R1 の代わり (b): `input` イベントの中で同期して `core.typed` を呼ぶ | `src/OutlineItem.tsx` 462〜480 行。`core.typed`(`Typed` と `Changed`)を `setTimeout(…, 50)` で遅らせる | 3 件(毎回): `OutlineItem.test.tsx`「typing in the editor」の「typed text goes to the core with the body and the UTF-16 cursor, …」「when the core changes the typed body, the editor takes it, and the cursor stays」「a change that is not typed text hands only the body to the core」 | 落ちない | 全 spec 1 回で 27 件。460 回では 11 件が全部 10/10(下の一覧) | はい |
| R2 | 当てはまらない。outliner-react には told の番号がない(wasm のコアは同期で動く) | – | – | – | – |
| R3: フィールドがフォーカスを取ってから回答する | `src/asked.ts` 85〜91 行。`focus` イベントを待たず、`taken(); focusWithoutScroll(editor);` の順にする | 1 件(毎回): `asked.test.ts`「the replay of the held keys › the answer waits for the focus event of the field」 | 落ちない | 0 件(全 spec 1 回、460 回とも) | はい。ただし unit の 1 件だけ |
| R4 (a): キーを再生してから回答する(PR #1595 の順に壊す) | `src/asked.ts` 109〜175 行。最初の `Press` のキーの直前に `answer()` を呼ぶ | 1 件(毎回): `asked.test.ts`「the replay of the held keys › the answer comes after the keys, a pressed key too」 | 落ちない | 2 件、どちらも 1/1 と 10/10: 「two quick Enters in a row make two items, each with its own text」「the joined item keeps showing the joined text when the cursor moves down right after Backspace」(`outline.spec.ts`) | はい |
| R4 (b): 同じ(PR #1268 の順に壊す) | `src/asked.ts` 109〜168 行。再生のループの前、いちばん最初に `answer()` を呼ぶ | 2 件(毎回): 上と同じ `asked.test.ts` のテストと、`focusRaces.test.ts`「the shell holds the keys in the core and answers a focus after its field took it, in every example of the core」 | 落ちる | R4 (a) と同じ 2 件、どちらも 1/1 と 10/10 | はい |
| R5: 再生したキーは `holdKey` を通さない | `src/asked.ts` 178 行。`replaying` のガードを効かなくする(`(this.replaying && false) \|\|`) | 1 件(毎回): `asked.test.ts`「a key while the core holds keys › is not held when the shell plays it」 | 落ちない | 全 spec 1 回で 6 件。460 回では 4 件が 10/10、2 件が 9/10 と 6/10(下の一覧) | はい |
| R6: コアが保持している間のキーは `KeyHeld` で送る | `src/asked.ts` 184〜193 行。`holdKey` が `preventDefault` も `KeyHeld` もせずに `false` を返す(キーはフィールドに入る) | 3 件(毎回): `App.test.tsx`「the keys of the whole page › a key pressed while the core holds keys goes to the core before any field」、`asked.test.ts`「a key while the core holds keys › goes to the core wherever it is pressed, and nowhere else」、`focusRaces.test.ts`「…in every example of the core」。ほかに `shell-check s2` が「missing: KeyHeld」で落ちる(静的な検査) | 落ちる | 全 spec 1 回で 17 件。460 回では 19 件(11 件が 10/10、8 件が 2/10〜9/10) | はい |

`tsc -b` と `shell-check common` は、どの壊し方でも通った。

「弱く守られている」(e2e でときどきだけ落ち、unit では落ちない)に当たるルールはなかった。

## 守られていないルール、守りが薄いルール

- **守られていない: R1 の代わり (a)「入力中に行の本文が textarea を上書きしない」。** 毎回の描画で `el.value = body` を入れても、上書きを見るテストは unit にも e2e にもない。落ちた 1 件は高さの副作用である。outliner-react では `core.typed` が同期なので、ふつうは本文と textarea の値が同じになり、上書きしても見た目が変わらない。だから e2e でも出ない。
- **守りが薄い: R3。** 落ちるのは `asked.test.ts` の 1 件だけ。レース例でも e2e(460 回)でも出ない。この unit テストが消えるか弱くなると、何も守らない。
- **守りが薄い: R4 の PR #1595 の順。** unit 1 件と e2e 2 件は毎回落ちるが、レース例(`focusRaces.test.ts`)は落ちない。レース例が落ちるのは PR #1268 の順だけである。
- R5 もレース例では落ちない(unit 1 件と e2e で守られている)。

## e2e で落ちたテストの一覧

### R1 の代わり (b)、460 回(全部 10/10)

- `outline-structure.spec.ts`: a move writes with one request, which carries the text typed and not saved yet
- `outline.spec.ts`: text typed right after Enter in the middle goes in front of the text that moved down / Enter sends one request, which carries the text typed and not saved yet / Enter in the middle of the text moves the rest to the new item / the item shows the redone text when the cursor moves down after Redo / text typed right before Backspace at the start reaches the server in the joined item / text typed right before Delete at the end reaches the server in the joined item / Backspace at the start writes with one request, … / Delete at the end writes with one request, … / Ctrl+Z takes back the split
- `transclusion-enter.spec.ts`: text typed into a transclusion right before Enter is cut with the rest of its text

全 spec 1 回では、このほかに `journal.spec.ts` 1 件、`outline-content.spec.ts` 13 件、`outline-logical-outdent.spec.ts` 1 件、`transclusion-move.spec.ts` 1 件が落ちた(合わせて 27 件)。

### R5、460 回

- `outline-structure.spec.ts`: two moves pressed without a pause both happen, in their order(10/10)
- `outline.spec.ts`: Tab right after Enter indents the new item, not the one above(10/10)/ two quick Enters in a row make two items, each with its own text(10/10)/ the joined item keeps showing the joined text when the cursor moves down right after Backspace(10/10)/ text typed right before Backspace at the start reaches the server in the joined item(9/10)/ Backspace at the start writes with one request, …(6/10)

### R6、460 回

- 10/10(11 件): text typed right after a move goes into the moved item(`outline-structure.spec.ts`)/ Tab right after Enter indents the new item, not the one above / text typed right after Enter in the middle goes in front of the text that moved down / two quick Enters in a row make two items, each with its own text / Backspace right after Enter deletes a typed character instead of being lost / the joined item keeps showing the joined text when the cursor moves down right after Backspace / text typed right before Delete at the end reaches the server in the joined item / text typed right after Backspace at the start goes in where the two texts meet / text typed right after Delete at the end goes in where the two texts meet(以上 `outline.spec.ts`)/ in the middle of a transclusion that shows children, the rest is shown as its first child and edited / at the end of the last item a transclusion shows, an empty item is made below the transclusion on this page(`transclusion-enter.spec.ts`)
- ときどき(8 件、`outline.spec.ts`): typing and Enter make a second item, and both reach the server(9/10)/ text typed right after Enter goes into the new item only(8/10)/ Enter in the middle of the text moves the rest to the new item(9/10)/ Backspace at the start joins the item with the one above(9/10)/ the item shows the redone text when the cursor moves down after Redo(7/10)/ Backspace at the start writes with one request, …(2/10)/ Delete at the end writes with one request, …(7/10)/ Ctrl+Z after a join brings both items back, on the screen and on the server(9/10)

## 環境についての注意

- クラウドのコンテナ(Linux)で走らせた。e2e は、リポジトリが固定している Playwright 1.64.1 で、コンテナに入っている Chromium(1.63 用)を動かした。そのための設定ファイルは scratch にだけ置き、コミットしていない。
- e2e の worker は 1 つ(リポジトリの設定のまま)。
