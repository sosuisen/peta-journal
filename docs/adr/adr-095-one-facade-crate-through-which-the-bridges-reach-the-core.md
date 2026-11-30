# ADR 095: One Facade Crate Through Which the Bridges Reach the Core

## Status

Accepted

このADRは、`client`の側について、ADR 064のS1を置き換える。

## Context

### S1を試した結果

ADR 064のS1は、境界のクレートが使う`client_core`の道を、境界ごとの許可リストと比べる（#1052、2026-11-30）。
境界は、`client-web-bridge`、`client-native-bridge`、`client-shell-embedded`、`client-shell-http`、`client-stickies`と、`journal-server`の`presentation/`である。
許可リストは`client/tools/shell-check/rules/s1/<境界>.toml`にあり、項目は`allowed`と`candidate`に分かれる。
共通の一覧`rules/s1/core.toml`には、`Event`、`view`、`effects`など、ADRで決めた7項目がある。

S1は、過去の2件（`util::auto_close`と`util::date`）を捕まえた。
今の`main`の123の道は、境界の63項目（`allowed`が46、`candidate`が17）と共通の7項目に分かれた。
`candidate`は、#1381から#1388のissueにした。

S1は、ソースを文字列として読む。
型を解決しないので、次のものを捕まえない。
`Cargo.toml`で名前を変えた依存、`*`で取り込んで裸で使う名前、マクロが作る道、`crate::`を通した再エクスポートの先である。
読み取りのコードは、`s1.rs`で約440行、テストを含めて約670行ある。

### Rustの可視性で書けないこと

Javaでは、JPMSの`exports p to m;`で、パッケージを見せる相手のモジュールを決められる。
Rustの可視性には、見せる相手を決める書き方がない。
`pub(crate)`と`pub(in path)`が指せるのは、同じクレートの中だけである（RFC 1422）。
2026年4月に、クレートの中にAPIの境界を宣言する`pub(api)`のPre-RFCが出たが、提案の段階である。

一方で、Cargoは、`Cargo.toml`に書いたクレートしか、コードから名前で使わせない。
依存の依存は、名前で使えない。
そのため、境界の`Cargo.toml`から`client-core`を外し、窓口のクレートだけに依存させれば、窓口が見せないものは、コンパイラが止める。

### 窓口のクレートの先例

2026-11-30に、窓口のクレートを持つ実装を、GitHubのソースで確かめた。

| 実装 | 窓口の中身 | 窓口を飛ばした直接の依存を止めるか |
|---|---|---|
| godot-rust（`godot`） | `pub use`だけで、自前の`pub fn`はない | 止めない。`godot-core`に直接依存しないよう、文書で頼むだけである |
| rust-analyzer（`ide`、`hir`） | 自前の型とメソッドが中心で、一部を`pub use`で見せる | 止めない。本体の`rust-analyzer`は、`hir-def`、`hir-ty`、`ide-db`に直接依存している |
| rustc（`rustc_public`） | 自前の型に移し替え、処理を`rustc_public_bridge`に任せる | 止めない。抜け道の`rustc_internal`を残している |

どの実装も、窓口は、利用者に見せる形を整えるためのものである。
シェルから判断を締め出すためのものではない。
窓口を守らせる仕組みを持つ実装は、なかった。
多様なシェルを持ち、両側がRustである場面で、Rustがまだあまり使われていないためと考える。

Crux（Red Badger）は、ブリッジが見せるものを`update`、`resolve`、`view`の3つに絞る。
どれも、直列化したバイト列を受け渡す。
シェルは判断の関数を呼べないが、ADRが直接呼ぶと決めた関数（`drag::edge_step`など）も呼べない。

### Event、Effect、ViewModelの仕組み

`Event`、`Effect`、`ViewModel`と、それを受け渡す仕組みは、どのアプリにも共通の、純粋なコアである。
ADR 091は、この仕組みを、フレームワークのpraesepeに持たせると決めた。
今の`client-core`では、この仕組みが、判断の関数と同じクレートにある。
`effects.rs`と`view.rs`は、`screens`、`ops`、`util`などの判断のモジュールを使っている。

### 依存を検査する道具

cargo-deny（Embark Studios）は、Rustの依存のクレートを検査する道具である。
`bans`の`wrappers`は、禁止したクレートを、並べたクレートが直接依存するときだけ許す。
同じ道具の`licenses`と`advisories`で、依存のライセンスと脆弱性も確かめられる。
今の検証には、ライセンスと脆弱性の確認がない（#1391）。

## Decision

ブリッジは、1つの窓口のクレートを通してだけ、`client-core`を使う。
窓口は、ブリッジが呼んでよいものと悪いものを、型で分ける層である。
境界ごとに、どのAPIを呼ぶのが妥当かは、S2で確かめる。

### 言葉の定義

- **窓口のクレート**：`client-core`の型と関数のうち、ブリッジが使ってよいものを再エクスポートするクレート。
  名前は`client-core-api`を予定する。
- **ブリッジ**：ADR 064のS1の境界のうち、`client`の側のクレート。
  `client-web-bridge`、`client-native-bridge`、`client-shell-embedded`、`client-shell-http`、`client-stickies`である。
- **純粋なコア**：`Event`、`Effect`、`ViewModel`の型と、それを受け渡す仕組み。

### 窓口は1つにする

窓口のクレートは、すべてのブリッジに共通の1つにする。
ブリッジごとに窓口を分けない。
窓口の役目は、呼んでよいか悪いかを型で決めることであり、ブリッジごとの呼び出しの妥当さは、S2が確かめるためである。

今のS1の許可リストの項目は、次のように窓口に移す。

- 共通の一覧`rules/s1/core.toml`の7項目と、各境界の`allowed`の項目を、窓口の最上位で見せる。
- 各境界の`candidate`の項目を、窓口の`candidate`モジュールで見せる。
  ブリッジのコードには`client_core_api::candidate::…`と書かれるので、コアに移すべき判断を使っている所が目に見える。
  コアに移したら、窓口から消す。

### 窓口には、再エクスポートの一覧だけを書く

窓口の`lib.rs`には、`pub use`と、`pub use`だけを持つ`mod`と、属性とコメントだけを書く。
関数、型、`impl`、`trait`、`const`、`static`、マクロは書かない。
窓口に処理を書けると、ブリッジから締め出した判断が、今度は窓口に溜まるためである。
`pub use`の上のコメントには、許した理由を1行で書く。
今の許可リストの項目ごとの理由を、そのまま移す。

この決まりは、窓口の`lib.rs`を`syn`で読むテストで守らせる。
テストは、決まりの外の項目があれば落ちる。

### 窓口を飛ばした依存を、cargo-denyで止める

cargo-denyを入れ、`bans`の`wrappers`で、`client-core`に直接依存してよいクレートを決める。
許すのは、窓口のクレートと、ブリッジではない`client-core`の利用者である。
今の利用者は、`client-api-http`、`client-api-embedded`、`outliner-emacs`である。
この3つを窓口の対象にするかは、#1390で決める。

cargo-denyの段は、`scripts/checks.mjs`に足し、CIとPRの前のフックで回す。
同じ道具で、依存のライセンスと脆弱性も確かめる。
その作業は#1391で行う。

### 純粋なコアを、別のクレートに分ける

`Event`、`Effect`、`ViewModel`の仕組みは、判断の関数から分け、別のクレートに置く。
純粋なコアが判断のモジュールに依存しないことを、Cargoの依存で守るためである。
窓口は、純粋なコアのクレートと`client-core`の両方から再エクスポートする。

今の`effects.rs`と`view.rs`は判断のモジュールを使っているので、分けるにはコードの組み替えが要る。
そのため、分けるのは、窓口を入れたあとの段にする。
分け方は、ADR 091のpraesepeのコアの形とそろえる。

### 範囲

このADRは、`client`の側だけを対象にする。
`journal-server`の`presentation/`は、今のS1のまま残す。
`journal_core`には、すでに`journal`と`dto`という入口の形があるためである。
`client`の側で窓口の形を確かめてから、`journal`の側に広げるかを決める（#1392）。

### S1の扱い

窓口を通るようにしたブリッジから、S1のルールのファイルを消す。
2つの仕組みで同じことを守ると、片方だけが古くなるためである。
S1の読み取りのコードは、`journal-server`がS1を使う間は残す。

### 進め方

1. 窓口のクレートを作り、今の許可リストの項目を移す。
   ブリッジの`use client_core::…`を、`use client_core_api::…`に書き換える。
   書き換えたブリッジから、S1のルールのファイルを消す。
2. 窓口の`lib.rs`の決まりを守らせるテストを足す。
3. cargo-denyを入れ、`wrappers`で窓口を飛ばした依存を止める。
4. 純粋なコアを、別のクレートに分ける。

1から3は、1つのPRで行う。
窓口と、窓口を守らせる仕組みは、一緒でなければ意味がないためである。
4は、別のissueにする。

## Alternatives

### Alternative 1: ブリッジごとに窓口を分ける

ブリッジごとに窓口のクレートを作り、ブリッジごとに見せるものを変える。
今のS1の、境界ごとの許可リストと同じ形になる。

選ばなかった。
ブリッジごとの呼び出しの妥当さは、S2が確かめる。
窓口は、呼んでよいか悪いかだけを型で決めればよい。
窓口を分けると、クレートが6つほど増える。

### Alternative 2: `client-core`の`pub`を絞る

`client-core`そのものの`pub`を、ブリッジが使ってよいものだけにし、ほかは`pub(crate)`にする。
窓口のクレートは要らない。

選ばなかった。
`client-api-*`、`outliner-emacs`、`client-core`の`tests/`も、同じ制限を受ける。
`candidate`を、ほかと分けて見せる場所がない。

### Alternative 3: Cruxの形にする

ブリッジが見せるものを、`Event`を入れ、`Effect`と`ViewModel`を出す入口だけにする。

選ばなかった。
ADRが直接呼ぶと決めた関数（`drag::edge_step`はADR 064のContext、`policy`はADR 052、`util::utf16`はADR 043）を、`Event`か`ViewModel`に移す必要がある。
`drag::edge_step`は、`Event`を送ると重いので、直接呼ぶと決めたものである。

### Alternative 4: 窓口で、自前の型に移し替える

rustc_publicのように、窓口に自前の型と関数を作り、`client-core`の型を隠す。

選ばなかった。
窓口に処理を書くことになり、判断が窓口に溜まる余地ができる。
自前の型への移し替えは、ブリッジがすでに行っている。
ブリッジは、コアの型をJS、Swift、Kotlin、C#の型に移し替えている。

### Alternative 5: 今のS1のまま続ける

選ばなかった。
型を解決しないので、別名の依存、`*`の裸の名前、マクロ、再エクスポートの先を捕まえない。
読み取りのコードを、保守し続けることになる。

### Alternative 6: cargo-denyを入れず、`cargo metadata`のテストで依存を止める

`cargo metadata`の依存の表を読むテストで、`client-core`に直接依存するクレートを確かめる。
新しい道具は要らない。

選ばなかった。
依存のライセンスと脆弱性の確認も、cargo-denyで行うためである（#1391）。
自前のテストを作ると、同じ道具で守れることを、2つの仕組みで守ることになる。

## Confidence Level

中くらいである。
窓口の形と、cargo-denyの`wrappers`は、どちらも使われている仕組みである。
ただし、2つを組み合わせ、ブリッジから判断を締め出すために使った例は、見つかっていない。

次のことは、進め方の1から3で確かめる。

- cargo-denyの`wrappers`が、同じワークスペースのパス依存のクレートにも効くか。
  効かなければ、Alternative 6に戻る。
- 窓口の`pub use`の一覧が、今の許可リストの項目と同じ長さに収まるか。

次のときは、見直す。

- 純粋なコアを分ける段で、`effects.rs`と`view.rs`を判断のモジュールから切り離せないと分かったとき。
- ADR 091の進め方の5で、praesepeをPetaJournalに入れるとき。
  窓口と純粋なコアの形を、praesepeの形に合わせて見直す。

## Consequences

### 良い結果

- ブリッジが使ってよいものを、コンパイラが型で守らせる。
  別名、`*`、マクロ、再エクスポートでも、漏れない。
- `client`の側のS1のルールのファイル（5つ）が要らなくなる。
- 窓口の`candidate`モジュールで、コアに移すべき判断を使っている所が、ブリッジのコードの上で目に見える。
- 依存のライセンスと脆弱性を確かめる道具が、検証に入る。

### 悪い結果

- クレートが増える。
  窓口のクレートが1つと、純粋なコアのクレートが1つである。
- ブリッジの`use`の道が、すべて書き換わる。
- 新しい道具（cargo-deny）を、手元とCIに入れる。
- 窓口は1つなので、あるブリッジに許したものは、ほかのブリッジにも見える。
  ブリッジごとの妥当さは、S2が確かめるが、S2は`Event`の参照を確かめるものであり、許した関数を呼ぶことの妥当さまでは確かめない。

### 中立的な結果

- `journal-server`の`presentation/`は、今のS1のまま残る。
  S1の読み取りのコードも残る。
- `client-api-http`、`client-api-embedded`、`outliner-emacs`は、#1390で決めるまで、`client-core`に直接依存したままである。
