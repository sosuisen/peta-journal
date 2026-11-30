2026-11-23 ギア5速：テストもコードもAIが書く。人間は仕様書やADRを作成するだけで、コードレビューはしない
2026-10-31 ギア5速：テストもコードもAIが書く。人間は仕様書やADRを作成するだけで、コードレビューはしない

# plans

## #1407 テストが一時フォルダーを消す

- [ ] `scripts/`のテストの一時フォルダーの道具（`temp-folder.mjs`）が、テストの終わりにフォルダーを消す
- [ ] `hook.test.mjs`、`mac.test.mjs`、`verification.test.mjs`が、その道具を使う
- [ ] `scripts/`のテストが`mkdtemp`を直接呼ばないことを、見張りのテストが確かめる
- [ ] shell-checkのテスト（`common.rs`、`process.rs`、`repository.rs`）が、一時フォルダーを消す
- [ ] `list_change_examples.rs`が、一時フォルダーを消す
- [ ] `peta-journal-core-*`と`peta-journal-it-*`が残る理由を調べ、直せるなら直す
- [ ] Playwrightのe2e（`peta-journal-e2e-*`）が、一時フォルダーを消す
- [ ] ほかの一時フォルダーを作るテストを調べる
