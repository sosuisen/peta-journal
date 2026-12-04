2026-12-04 ギア5速：テストもコードもAIが書く。人間は仕様書やADRを作成するだけで、コードレビューはしない
2026-11-23 ギア5速：テストもコードもAIが書く。人間は仕様書やADRを作成するだけで、コードレビューはしない
2026-10-31 ギア5速：テストもコードもAIが書く。人間は仕様書やADRを作成するだけで、コードレビューはしない

# plans

## #1566 stickies-win（ADR 104 決定1〜3）

- [ ] races.json の told の例を、すべて回す（番号と mayOverwrite）
- [ ] 番号は項目ごとに1から増える。番号のない項目は0
- [ ] 変換中は、最後の番号でも書き換えない
- [ ] 行から消えた項目、ほかのページを開いたときの番号は捨てる。idが変わった項目は番号を移す
- [ ] Typed と BodyChanged（Changed）に番号を付けて送る
- [ ] RowView は told と変換中で書き換えを決める
- [ ] races.json の focus の例を、すべて回す（預けるキー、キーボードを取ってから答える）
- [ ] FocusEditor には GotFocus で答える
- [ ] keyRelayHolding の間のキーを KeyHeld で預け、replay_keys を入力欄に入れる（#1146）
- [ ] stickies-win.toml の told-races と focus-races を pending から外す
