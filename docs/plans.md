2026-11-23 ギア5速：テストもコードもAIが書く。人間は仕様書やADRを作成するだけで、コードレビューはしない
2026-10-31 ギア5速：テストもコードもAIが書く。人間は仕様書やADRを作成するだけで、コードレビューはしない

## #1316 子が1つのグループのblobに、親の位置も加える

### `atlas.js`

- [x] 子が1つのグループは、親の位置もblobの形に加える
- [x] 子が2つ以上のグループは、親の位置を加えない（blobは今のまま）
- [x] 子のグループも子に数え、コールアウトは子に数えない
- [x] 子が1つのグループのblobは、親の位置を含む（Playwright、`atlas-canvas.spec.ts`）
- [x] 子が1つのグループで子を動かすと、親の位置は動かず、blobの形が変わる（Playwright、`atlas-canvas.spec.ts`）
- [x] 親を動かすと、子も一緒に動き、blobの位置は変わるが形は変わらない（Playwright、`atlas-canvas.spec.ts`）
- [ ] Ctrlを押したドラッグで、子が1つのグループの子を外へ出せる（#1303、Playwright、`atlas-canvas.spec.ts`）

### Web版

- [ ] Ctrl+Shiftで親子にした文字だけのカードの子をドラッグしても、親の`atlas_bounds`は変わらず、子の相対の位置だけが変わる（Playwright、`atlas-drag.spec.ts`）

### 文書

- [ ] ADR 053に、2026-11-29の追記として、子が1つのグループのblobの決まりを書く
