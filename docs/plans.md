2026-11-23 ギア5速：テストもコードもAIが書く。人間は仕様書やADRを作成するだけで、コードレビューはしない
2026-10-31 ギア5速：テストもコードもAIが書く。人間は仕様書やADRを作成するだけで、コードレビューはしない

# plans

## #1355 atlas.jsをTypeScriptにする

- [x] `atlas/web`に、TypeScriptとpixi.jsの型だけのpackage.jsonとtsconfig.jsonを置く
- [x] グローバル`PIXI`の型を、`import type`だけで付ける（pixi-global.d.ts）
- [x] ページが使う型を`atlas-api.d.ts`に置き、`atlas.ts`で実装する
- [x] `atlas.ts`に、strictで型の誤りが0になるまで型を付ける。振る舞いは変えない
- [x] tscで`atlas.js`を作り、前の`atlas.js`と、整形のほかに違いがないことを確かめる
- [x] `atlas.test.mjs`は.mjsのまま、作った`atlas.js`で通る
- [x] Atlas.tsxの手書きの型を、`atlas-api.d.ts`の型に置き換える
- [x] checks.mjsのatlasのジョブに、作り直しと、コミットされた`atlas.js`との比べを足す
- [x] ガードのテストを強める（`atlas.ts`の除外のコメント、作り直しの段）
- [x] ci.ymlのatlasのジョブに、Nodeを入れる段だけを足す
- [x] ADR 038、ADR 053、BUILD.mdに、`atlas.js`の作り方を書く
- [ ] `node scripts/checks.mjs run atlas`と`run outliner-react`を回す
- [ ] アトラスのe2eのテスト（atlas-canvas*、atlas-list、atlas-drag）を回す
- [ ] ブランチをpushする
