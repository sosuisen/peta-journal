2026-11-23 ギア5速：テストもコードもAIが書く。人間は仕様書やADRを作成するだけで、コードレビューはしない
2026-10-31 ギア5速：テストもコードもAIが書く。人間は仕様書やADRを作成するだけで、コードレビューはしない

# plans

## #1365 shell-checkのS2の抜けと誤り

- [ ] ルールのあるどのシェルのソースを変えても、そのシェルのS2を回すジョブが選ばれる（outliner-reactのソースだけの変更を含む）
- [ ] 行コメント（`//`）の中の名前は、種類に数えない
- [ ] ブロックコメント（`/* */`）の中の名前は、種類に数えない
- [ ] Swift、Kotlin、Rustでは、入れ子のブロックコメントも、全体がコメントである
- [ ] 文字列の中の`//`や`/*`（URLなど）は、コメントの始まりではない。TypeScriptの`'`と`` ` ``の文字列も同じである
- [ ] Rust、Kotlin、C#の文字のリテラル（`'"'`）は、文字列の始まりではない
- [ ] シェルのソースのコメントの中だけにある種類は、missingとして出る
- [ ] Swiftでは、`Event`を受ける関数（`func send(_ event: Event)`）の引数の暗黙のメンバーだけを、種類に数える。ほかの関数の引数（`onKey?(.undo)`、`typed(.typed(...))`）は数えない
- [ ] TypeScriptでは、`send(`に渡すオブジェクトの`kind`だけを、種類に数える。`typed({ kind: 'Typed' })`や、入れ子のオブジェクトの`kind`は数えない
- [ ] 締めた照合でmainのシェルに出る種類を、理由とともに除外する（stickies-macの`Undo`、`Redo`、`Typed`、outliner-iosとoutliner-reactの`Typed`）
- [ ] outliner-reactの`WikiKey`の除外を消す。outliner-androidの`Open`の理由を、今の実装に合わせる
- [ ] README と ADR 064 を、変えた決まりに合わせる
