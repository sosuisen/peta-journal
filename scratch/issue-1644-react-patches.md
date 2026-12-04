# issue #1644: outliner-react の調査で使ったパッチとコマンド

`scratch/issue-1644-react.md` の結果を出した道具である。
パッチは、調査のときに使ったファイルそのままである(作り直しではない)。scratch の worktree は消したが、パッチは別の場所に残っていた。

- 当てるコミット: `origin/fix/keys-after-a-replayed-enter` の `4340df2`
- 7 つとも、このコミットに `git apply --check` で当たることを確かめた。
- 1 回に 1 つだけ当てる。次のルールの前に `git checkout -- client` で戻す。

## コマンド

リポジトリのルートで、パッチを当てる。

```bash
git apply R3.patch
```

unit の段(`client/` で静的な検査、`client/apps/web-app/outliner-react/` で vitest と tsc):

```bash
cd client
cargo run -q -p shell-check -- s2 outliner-react
cargo run -q -p shell-check -- common outliner-react
cd apps/web-app/outliner-react
npx vitest run --reporter=json --outputFile=unit.json
npx tsc -b
```

e2e の段(`client/apps/web-app/outliner-react/e2e/` で)。全 spec を 1 回:

```bash
npx playwright test -c scratch.config.ts --trace off --reporter=line,json
```

3 つの spec を 10 回ずつ:

```bash
npx playwright test -c scratch.config.ts --trace off --reporter=line,json --repeat-each=10 tests/outline.spec.ts tests/outline-structure.spec.ts tests/transclusion-enter.spec.ts
```

JSON の結果の場所は、環境変数 `PLAYWRIGHT_JSON_OUTPUT_NAME` で決めた。

`scratch.config.ts` は、このコンテナのためだけのファイルで、コミットしていない。リポジトリの設定に、コンテナの Chromium の場所を足すだけである。ふつうの環境では `-c scratch.config.ts` は要らない。

```ts
import base from './playwright.config';

export default {
  ...base,
  use: { ...base.use, launchOptions: { executablePath: '/opt/pw-browsers/chromium' } },
};
```

注意: 上の `scratch.config.ts` は、消した worktree にあったので、覚えている形から書き直した。中身は「`playwright.config` を読み、`use.launchOptions.executablePath` に `/opt/pw-browsers/chromium` を足す」で、これは正しい。字面は元と少し違うかもしれない。

準備(このコンテナで要ったもの): wasm-pack で wasm を作る、`npx -y npm@11 ci`(npm 10 では `npm ci` が失敗した)、`wasm-opt` は npm の `binaryen` から PATH に入れた。

## パッチ

### R1 の代わり (a): 毎回の描画で本文を textarea に入れる

`R1a.patch`

```diff
diff --git a/client/apps/web-app/outliner-react/src/OutlineItem.tsx b/client/apps/web-app/outliner-react/src/OutlineItem.tsx
index 74646a5f..bf788970 100644
--- a/client/apps/web-app/outliner-react/src/OutlineItem.tsx
+++ b/client/apps/web-app/outliner-react/src/OutlineItem.tsx
@@ -432,11 +432,12 @@ function ItemEditor({
   // The editor always draws its textarea, so the ref is set by its layout effects
   useLayoutEffect(() => {
     const el = area.current as HTMLTextAreaElement;
-    if (el.value !== body) {
-      el.value = body;
+    const changed = el.value !== body;
+    el.value = body;
+    if (changed) {
       autoResize(el);
     }
-  }, [body]);
+  });
 
   // The focus and the cursor the core asks for, when the editor comes and at each new request
   useLayoutEffect(() => {
```

### R1 の代わり (b): `core.typed` を 50 ms 遅らせる

`R1b.patch`

```diff
diff --git a/client/apps/web-app/outliner-react/src/OutlineItem.tsx b/client/apps/web-app/outliner-react/src/OutlineItem.tsx
index 74646a5f..faa30b4c 100644
--- a/client/apps/web-app/outliner-react/src/OutlineItem.tsx
+++ b/client/apps/web-app/outliner-react/src/OutlineItem.tsx
@@ -462,19 +462,18 @@ function ItemEditor({
     if (typed) {
       // Each typed text, not each letter: the core closes the openings just typed (ADR 057)
       const cursor = charsOfUtf16(el.value, el.selectionStart);
-      core.typed({
-        kind: 'Typed',
-        item_id: id,
-        body: el.value,
-        cursor: BigInt(el.selectionStart),
-      });
-      const shown = core.current().rows.find(r => r.item.id === id)?.item.body;
-      if (shown !== undefined && shown !== el.value) {
-        el.value = shown;
-        setCursorChars(el, cursor);
-      }
+      const late = { body: el.value, at: BigInt(el.selectionStart) };
+      setTimeout(() => {
+        core.typed({ kind: 'Typed', item_id: id, body: late.body, cursor: late.at });
+        const shown = core.current().rows.find(r => r.item.id === id)?.item.body;
+        if (shown !== undefined && shown !== el.value) {
+          el.value = shown;
+          setCursorChars(el, cursor);
+        }
+      }, 50);
     } else {
-      core.typed({ kind: 'Changed', item_id: id, body: el.value });
+      const late = el.value;
+      setTimeout(() => core.typed({ kind: 'Changed', item_id: id, body: late }), 50);
     }
     autoResize(el);
     checkWikiLink(core, id, el);
```

### R3: `focus` イベントを待たずに回答する

`R3.patch`

```diff
diff --git a/client/apps/web-app/outliner-react/src/asked.ts b/client/apps/web-app/outliner-react/src/asked.ts
index ed293248..3327ef85 100644
--- a/client/apps/web-app/outliner-react/src/asked.ts
+++ b/client/apps/web-app/outliner-react/src/asked.ts
@@ -85,7 +85,7 @@ export class AskedOps {
       taken();
       return;
     }
-    editor.addEventListener('focus', taken, { once: true });
+    taken();
     focusWithoutScroll(editor);
   }
 
```

### R4 (a): PR #1595 の順(最初の `Press` のキーの直前に回答する)

`R4a.patch`

```diff
diff --git a/client/apps/web-app/outliner-react/src/asked.ts b/client/apps/web-app/outliner-react/src/asked.ts
index ed293248..7965f864 100644
--- a/client/apps/web-app/outliner-react/src/asked.ts
+++ b/client/apps/web-app/outliner-react/src/asked.ts
@@ -109,6 +109,7 @@ export class AskedOps {
       autoResize(editor);
       checkWikiLink(core, itemId, editor);
     };
+    let answered = false;
     this.replaying = true;
     try {
       for (const key of keys) {
@@ -144,6 +145,10 @@ export class AskedOps {
             );
             break;
           case 'Press':
+            if (!answered) {
+              answered = true;
+              answer();
+            }
             editor.dispatchEvent(
               new KeyboardEvent('keydown', {
                 key: key.key,
@@ -162,7 +167,9 @@ export class AskedOps {
     } finally {
       this.replaying = false;
     }
-    answer();
+    if (!answered) {
+      answer();
+    }
   }
 
   /**
```

### R4 (b): PR #1268 の順(いちばん最初に回答する)

`R4b.patch`

```diff
diff --git a/client/apps/web-app/outliner-react/src/asked.ts b/client/apps/web-app/outliner-react/src/asked.ts
index ed293248..dc93a7d2 100644
--- a/client/apps/web-app/outliner-react/src/asked.ts
+++ b/client/apps/web-app/outliner-react/src/asked.ts
@@ -109,6 +109,7 @@ export class AskedOps {
       autoResize(editor);
       checkWikiLink(core, itemId, editor);
     };
+    answer();
     this.replaying = true;
     try {
       for (const key of keys) {
@@ -162,7 +163,6 @@ export class AskedOps {
     } finally {
       this.replaying = false;
     }
-    answer();
   }
 
   /**
```

### R5: `replaying` のガードを効かなくする

`R5.patch`

```diff
diff --git a/client/apps/web-app/outliner-react/src/asked.ts b/client/apps/web-app/outliner-react/src/asked.ts
index ed293248..3e35df33 100644
--- a/client/apps/web-app/outliner-react/src/asked.ts
+++ b/client/apps/web-app/outliner-react/src/asked.ts
@@ -175,7 +175,7 @@ export class AskedOps {
   holdKey(event: KeyboardEvent): boolean {
     const core = this.answering;
     if (
-      this.replaying ||
+      (this.replaying && false) ||
       event.ctrlKey ||
       event.metaKey ||
       isImeComposing(event) ||
```

### R6: `KeyHeld` を送らず、キーをフィールドに入れる

`R6.patch`

```diff
diff --git a/client/apps/web-app/outliner-react/src/asked.ts b/client/apps/web-app/outliner-react/src/asked.ts
index ed293248..9acae77b 100644
--- a/client/apps/web-app/outliner-react/src/asked.ts
+++ b/client/apps/web-app/outliner-react/src/asked.ts
@@ -184,10 +184,7 @@ export class AskedOps {
     ) {
       return false;
     }
-    event.preventDefault();
-    event.stopPropagation();
-    core.send({ kind: 'KeyHeld', value: deferredKey(event) });
-    return true;
+    return false;
   }
 
   /** The message of the confirm that waits for an answer. */
```

