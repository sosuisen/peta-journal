2026-11-23 ギア5速：テストもコードもAIが書く。人間は仕様書やADRを作成するだけで、コードレビューはしない
2026-10-31 ギア5速：テストもコードもAIが書く。人間は仕様書やADRを作成するだけで、コードレビューはしない

# plans

## #1371 共通のテストの検査が、outliner-reactだけの変更でも回る

- [ ] ルールのあるどのシェルの`sources`のフォルダーを変えても、そのシェルの共通のテストの検査を回す段のあるジョブが選ばれる
- [ ] ルールのあるどのシェルの`[common]`の`tests`のフォルダーを変えても、同じジョブが選ばれる
- [ ] ルールのあるどのシェルの共通のテストのファイル（`test`）を変えても、同じジョブが選ばれる
- [ ] 数える段は、clientの`cargo test --workspace`か、clientの`cargo run -q -p shell-check -- common <シェル>`で、os・ciOnly・screenの印がない
- [ ] outliner-reactのジョブに、clientで`cargo run -q -p shell-check -- common outliner-react`の段がある
- [ ] READMEとADR 089を合わせる
