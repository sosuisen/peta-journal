2026-11-23 ギア5速：テストもコードもAIが書く。人間は仕様書やADRを作成するだけで、コードレビューはしない
2026-10-31 ギア5速：テストもコードもAIが書く。人間は仕様書やADRを作成するだけで、コードレビューはしない

# plans

## #1388 client-shell-embeddedが開くものが日記かドキュメントかをcoreが決める

- [ ] core: 日記の名前のページのルートを探す操作は、その名前の日記を探す
- [ ] core: 日記でない名前のページのルートを探す操作は、フォルダーと題に分けてドキュメントを探す
- [ ] core: `today`のルートを探す操作は、渡した今日の日付の日記を探す
- [ ] core: 設定のルートには、探す操作がない
- [ ] core: `Api::find_page`は、同じ組み立てを使う（リファクタリング）
- [ ] client-shell-embedded: `is_there`は、coreが作った操作を実行するだけにする（リファクタリング）
- [ ] client-core-api: `candidate`から`split_doc_path`と`is_journal_file_name`を消す
