2026-11-23 ギア5速：テストもコードもAIが書く。人間は仕様書やADRを作成するだけで、コードレビューはしない
2026-10-31 ギア5速：テストもコードもAIが書く。人間は仕様書やADRを作成するだけで、コードレビューはしない

# plans

## #1397 日付と単位でジャーナルを開くEvent `GoToJournalPage`

- [ ] コア: 日の単位では、その日のジャーナルを開く
- [ ] コア: 読めない日付は、何も開かない（panicしない）
- [ ] コア: 週・月・年の単位では、そのページを開く。週の数え方は設定に従う
- [ ] コア: `open_in`に従い、別のビューやブラウザーで開く
- [ ] コア: `CalendarView`は、月の最初の日を持つ。`month_page`、`year_page`、`weeks[].page`は消す
- [ ] outliner-emacs: `go_to_date`は、日付と単位を`GoToJournalPage`で送るだけにする
- [ ] outliner-react: 日・週・月・年のクリックで`GoToJournalPage`を送る
- [ ] nativeのテストのデータと境界の値の例を直す
- [ ] S2: outliner-reactとoutliner-emacsは扱う。ほかの4つのシェルは除外リストに足す
- [ ] 窓口の`candidate`から、`go_to_date`だけが使っていた項目を消す
