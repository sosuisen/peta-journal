2026-11-23 ギア5速：テストもコードもAIが書く。人間は仕様書やADRを作成するだけで、コードレビューはしない
2026-10-31 ギア5速：テストもコードもAIが書く。人間は仕様書やADRを作成するだけで、コードレビューはしない

# plans

## #1365 shell-checkのS2の抜けと誤り

- [x] ルールのあるどのシェルのソースを変えても、そのシェルのS2を回すジョブが選ばれる（outliner-reactのソースだけの変更を含む）
- [x] 行コメント（`//`）の中の名前は、種類に数えない
- [x] ブロックコメント（`/* */`）の中の名前は、種類に数えない
- [x] Swift、Kotlin、Rustでは、入れ子のブロックコメントも、全体がコメントである
- [x] 文字列の中の`//`や`/*`（URLなど）は、コメントの始まりではない。TypeScriptの`'`と`` ` ``の文字列も同じである
- [x] Rust、Kotlin、C#の文字のリテラル（`'"'`）は、文字列の始まりではない
- [x] シェルのソースのコメントの中だけにある種類は、missingとして出る
- [x] Swiftでは、`Event`を受ける関数（`func send(_ event: Event)`）の引数の暗黙のメンバーだけを、種類に数える。ほかの関数の引数（`onKey?(.undo)`、`typed(.typed(...))`）は数えない
- [x] TypeScriptでは、`send(`に渡すオブジェクトの`kind`だけを、種類に数える。`typed({ kind: 'Typed' })`や、入れ子のオブジェクトの`kind`は数えない
- [x] 締めた照合でmainのシェルに出る種類を、理由とともに除外する（stickies-macの`Undo`、`Redo`、`Typed`、outliner-iosとoutliner-reactの`Typed`）
- [x] outliner-reactの`WikiKey`の除外を消す。outliner-androidの`Open`の理由を、今の実装に合わせる
- [x] README と ADR 064 を、変えた決まりに合わせる
