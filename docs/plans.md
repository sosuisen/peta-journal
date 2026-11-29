2026-11-23 ギア5速：テストもコードもAIが書く。人間は仕様書やADRを作成するだけで、コードレビューはしない
2026-10-31 ギア5速：テストもコードもAIが書く。人間は仕様書やADRを作成するだけで、コードレビューはしない

# plans

## #1242 アトラスの`Event`を整理する

- [ ] アトラスの上へボタンが開くページのパスを、フォルダのパスから求められる（`a/b/`なら`a/index`、`a/`なら`index`）
- [ ] 上へボタンを押すと、シェルは一つ上のフォルダの`index`を`GoToPage`で開く
- [ ] `AtlasUp`を消す
- [ ] `PlaceAtlasCard`で置いた吹き出しは、`MoveAtlasCallout`と同じ境界になる（倍率は1/100に丸め、幅は自動）
- [ ] 吹き出しをドラッグで動かすと、`atlas.js`は`onPlace`で知らせる。`MoveAtlasCallout`を消す
- [ ] `ScaleAtlasCard`で吹き出しの倍率を変えられる（1/100に丸め、位置は変わらない）
- [ ] 吹き出しの拡大縮小は、`atlas.js`が`onScale`で知らせる。`ScaleAtlasCallout`を消す
- [ ] `RemoveAtlasLink`を`DeleteAtlasCard`に、`RemoveAtlasCard`の欄`page_id`を`card_id`にする
- [ ] 古いコメントを直す（`AtlasUp`、`parent_dir_label`、`PlaceAtlasCard`）
- [ ] 使われていないコードを消す（`atlas.js`の`onMenu`、`screens/atlas.rs`の再エクスポート）
- [ ] テストの準備の`index_atlas`の名前を直す
- [ ] shell-checkのルール、境界の値の例を直す
