# ADR 096: Hand the Constraint That Keeps Judgments Out of the Bridges to Praesepe

## Status

Accepted

このADRは、ADR 095の「ブリッジ」の定義を直す。
また、ADR 091の「このADRで決めないこと」のうち、praesepeを置くリポジトリを決める。

## Context

### 言葉の定義

このADRでは、クライアントを次の4つの層に分けて書く。

- **core**
  - 判断を持つ層。いわゆるモデル。
  - Rust
  - `client-core`
- **core-api**
  - coreのうち、bridgeに公開された関数。いわゆるAPI。
  - Rust
  - `client-core-api`
- **bridge**
  - coreとshellのインターフェースとなるブリッジ。
  - Rust
  - shellから届いた`Event`をcoreへ送り、coreの`Effect`を実行し、リストの差分やパネルをshellへ渡す。core-apiで公開された関数を利用する。
  - `client-web-bridge`、`client-native-bridge`、`client-shell-http`、`client-shell-embedded`、`client-stickies`、`outliner-emacs`
- **shell**
  - 画面を描き、利用者の入力を受ける層。いわゆるプレゼンテーション。入力を解釈して`Event`としてbridgeへ送る。
  - ネイティブ
  - `outliner-react`（TypeScript）、stickies-win（C#）、stickies-macとoutliner-ios（Swift）、outliner-android（Kotlin）、`peta-journal.el`（Emacs Lisp）

`outliner-emacs`は、名前はアプリのパッケージの形である（ADR 040）が、役目はbridgeである。
このため、Emacs版のRustのプロセスとして、`Effect`を実行し、本文をEmacsTextにする。

逆に`client-shell-http`と`client-shell-embedded`は、名前に「shell」が含まれているが、役目はbridgeである。

そこで、2026-11-30に、bridgeに`outliner-emacs`を含めると決めた。

### ADR 095の「ブリッジ」の定義

ADR 095は、「ブリッジ」を、ADR 064のS1の境界のうち`client`の側のクレートと定めた。
S1にルールがあったのは5つのクレートだけで、`outliner-emacs`は入っていなかった。
そのため、`outliner-emacs`はAPIクレート`client-core-api`の対象から外れ、非公開であるべき`client-core`を直接使い続けた。
APIに通すかは、#1390で決めることになっていた。

APIは「窓口」とも呼んできたが、以降、APIと呼ぶ。

### Emacsの実装で分かったこと

#1390において、`outliner-emacs`はbridgeであるのに、非公開であるべきcoreの判断を直接利用する箇所が発見された。
具体的には、coreの判断の関数と定数を、次の5つの所で直接使っていた。

- 日付と単位（日・週・月・年）から、ジャーナルのページの名前を作る（`util::date::Date`、`util::week::week_page_name`、`screens::calendar::{month_page_name, year_page_name}`）。
  Emacsの`C-c C-x c`の機能である。
  現在のWebのカレンダーは、coreの`CalendarView`の`month_page`、`year_page`、`week.page`を読むだけで、名前を作るのはcoreである。
  ここは食い違いとなっており、Emacsだけが、同じ名前を自分で作っていた（#1397）。
- プロパティのキーの見せる名前と、まだページにないキーの値の型を、`model::bare_name`と`model::value_type_of`で決める（#1399）。
- 開いたページの道を、`model::PageExt::canonical_path()`で組み立てる（#1400）。
- カーソルの下にリンクがあるかを、`util::link_at`で判断し、なければ「No link here」を出す。
  coreの`OpenLinkAt`も同じ判断をしているため、`outliner-emacs`側の判断を削除するならば、coreのこの判断を直接利用することになる（#1398）。
- 閉じるときに、タイマーの長さが`screens::day::CHECK_MS`（60秒）かどうかで時計を見るタイマーを見分け、待たなくてよいと決める。
  どのタイマーがまだ何かを保存しうるかは、coreが知ることである。
  #1390で、coreの`Event::Closing`と`Effect::Close`に置き換えた。

はじめの4つは、#1390でAPIの`candidate`に置き、それぞれをissueにした。

### 防げなかった理由

次の4つの理由で、これらの判断はbridgeに書かれ、そのまま残っていた。

1. **検査の対象から外れていた。**
   S1は5つのクレートにしかルールがなく、ADR 095のAPIも、同じ5つから始めた。
   `outliner-emacs`は、どちらにも入っていなかった。
2. **S2は`Event`の漏れしか見ない。**
   S2は、`Event`の種類がシェルのソースに出てくるかを確かめる（ADR 064）。
   `outliner-emacs`は、正しく`GoToPage`を送っていたので問題を検出できなかったが、実際はGoToPageで送信するページの名前を日付と単位から自分で作っている問題があった。
3. **1つのshellだけの機能について、決まりがなかった。**
   日付のジャンプ、リンクの先回り、閉じるときの待ちは、どれもEmacsだけにある機能である。
   ほかのshellにない機能なので、coreに足す理由が見えにくく、bridgeの中に書かれた。
4. **bridgeが流れの主導権を持っている。**
   bridgeは、shellから`Event`を受け取る。また、`Effect`を自分で実行する。
   その間で、何でも計算できる。
   APIによって制限できるのは、bridgeが名前を書けるcoreの道だけである。
   coreの部品を使わずに一から書いた判断は、APIにも、S1にも、S2にも出ない。

### 規約ではなく、フレームワークで縛る

検査の対象を広げ、決まりを書き足すことも検討した。
たとえば
「bridgeがしてよいのは、入力を`Event`にすること、`Effect`を実行すること、パネルと差分を渡すことだけである」
「1つのshellだけの機能も、coreから作る」
という規約である。

しかし、単なる言葉上の規約は、書いても破られてしまうことがある。

### praesepeとの関係

ADR 091は、IDつきのリストを中心にしたアプリのために、共用のRustのフレームワークpraesepeを作ると決めた。
praesepeは、ライブラリではなくフレームワークにし、ループと境界を持つ。

これは、決まりを守らせるためである。
ただしADR 091が決めたのは、praesepeがcoreの側で持つもの（エフェクトの実行器、ルーター、差分の境界、決まりの検査）である。
bridgeをどう縛るかはまだ決めていなかった。

praesepeについてはまだ具体的な議論に欠けるところがあったが、ちょうど今回それが始まったといえる。
praesepeのリポジトリは、すでに https://github.com/sosuisen/praesepe にある。

## Decision

抽象度がbridge以下の層に判断を置けないことは、規約ではなく次のような依存性逆転の構造で守る。

- フレームワークが流れを持つ。
  入力を受け、coreの更新を呼び、`Effect`を振り分け、`view`と差分を作る。
- bridgeは、フレームワークが決めたトレイト（ポート）を実装するだけにする。
  たとえば「HTTPを送って結果を返す」「タイマーを鳴らす」「差分をshellへ渡す」「shellからの入力を受け取る」である。
- bridgeは、core-apiにだけ依存し、coreには依存しない。
  cargo-denyで、これを守らせる。
  bridgeが使える判断は、coreがcore-apiで公開したものだけである。
- 入力から`Event`への解釈はshellが行い、bridgeはそれをそのままcoreへ渡す。
  現在、outliner-emacs以外は既にこの形になっている。

`outliner-emacs`は`client-emacs-bridge`と`outliner-emacs`に分ける。
`outliner-emacs`では、入力から`Event`への解釈のみを行い、その他の部分は`client-emacs-bridge`に委譲する。

こうすると、bridgeにできることは、次の3つだけになる。

- shellから届いた`Event`をcoreへ渡し、リストの差分とパネルをshellへ渡す。
- coreの`Effect`を実行する（HTTP、タイマーなどの入出力）。
- core-apiで公開された関数を呼ぶ。

画面を変える手段がcoreしかないので、bridgeで判断を書く理由がなくなる。

上の依存性逆転の形は、フレームワークであるpraesepeが持つべきものである。

### praesepeへ渡すもの

抽象度がbridge以下の層に判断を置けないようにする議論は、PetaJournalでは、ここでいったん止める。
議論の続きは、praesepeのプロジェクト（https://github.com/sosuisen/praesepe）へ委ねる。

次の3つを、praesepeの議論の出発点として渡す。

- Emacsの実装で分かったこと（このADRのContext）。
- 防げなかった4つの理由。
- 依存性逆転でbridgeを縛る形と、構造でも止められないもの。

### ADR 095の「ブリッジ」の定義を直す

ADR 095の「ブリッジ」に、`outliner-emacs`を含める。
ADR 095のAPIのクレート`client-core-api`は、6つのbridgeが共通に使う。
`outliner-emacs`からAPIのみ呼べるようにする作業は、#1390で行う。
`client-api-http`と`client-api-embedded`は、bridgeではない。
coreの`Effect`を実行する側で、coreを内側から使うので、cargo-denyの`wrappers`に残す。

### praesepeを置くリポジトリ

ADR 091が決めなかった、praesepeを置くリポジトリは、 https://github.com/sosuisen/praesepe とする。

### それまでのPetaJournal

praesepeをPetaJournalに入れるまで（ADR 091の進め方の5）、PetaJournalは次のもので進める。

- ADR 095の窓口(API)と、`candidate`の項目を消すissue（#1397〜#1400）。
- S2と、まだ作っていないS3、S4（ADR 064）。

1つのshellだけの機能の決まりや、bridgeがしてよいことの規約は、このADRでは決めない。
praesepeで構造として決める形を、先に考えるためである。

### GoToPageの修正

Emacs版のみを修正するのではなく、Web版のシェルをEmacs版のシェルにあわせ、GoToJournalPageイベントを追加し、コア側で判断させる。
このことは issue #1397 に追加した。

## Alternatives

### Alternative 1: PetaJournalで規約を先に書く

bridgeとshellがしてよいことと、1つのshellだけの機能もcoreから作ることを、ADRとスキルに書く。
すぐに効く。
しかし、言葉で書いた規約は破れる。
また、praesepeで構造として決める形と、二重に決まりを持つことになる。

### Alternative 2: PetaJournalの中で、bridgeのフレームワークを先に作る

`client-native-bridge`の`Host`トレイトと`EffectRouter`を広げ、6つのbridgeをポートの実装に作り替える。
PetaJournalで早く効く。
しかし、ADR 091は、PetaJournalのコードが大きいため、praesepeを画像ビューアーで先に作ると決めている。
PetaJournalで先に作ると、その判断と食い違う。

### Alternative 3: このADRで、フレームワークの形まで決める

ポートのトレイト、クレートの分け方、入力の解釈の置き場所まで、ここで全て決める。
しかし、praesepeを使うアプリは、PetaJournalのほかにsss-image-viewerとGalleryExplorerがある。
PetaJournalの事情だけで、形を決めることになる。
入力の解釈をshellが行うこと、outliner-emacsを2つに分けることだけは、PetaJournalの都合で部分的に決めた。

## Confidence Level

高い。
議論を止めてpraesepeへ委ねることは、ADR 091の進め方と食い違わない。
`outliner-emacs`をbridgeに含めることは、役目から見て明らかである。

次のときは見直す。

- praesepeの設計が止まり、PetaJournalのbridgeに判断が増え続けるとき。
  そのときは、Alternative 1の規約を先に書く。
- ADR 091の進め方の5で、praesepeをPetaJournalに入れるとき。
- `outliner-emacs`を`client-emacs-bridge`と`outliner-emacs`に分けるとき。

## Consequences

### 良い結果

- bridgeを縛る形を、PetaJournalだけでなく、praesepeを使うすべてのアプリで同じに決められる。
- `outliner-emacs`もAPIを通るので、coreの判断を借りている所が`candidate`として見える。
- ADR 095のAPIの対象が、bridgeの役目と一致する。

### 悪い結果

- praesepeをPetaJournalに入れるまで、bridgeがcoreの部品を使わずに一から書いた判断は、何にも止められない。
- 1つのshellだけの機能の決まりがないので、同じ種類の判断が、またbridgeに書かれうる。
  見つける手段は、APIの`candidate`と、コードを読むことだけである。
- それでも、構造で止められないものは残る。
  - 受け取ったデータの上での計算。
    フレームワークが絞れるのは、bridgeに何が見え、何ができるかだけである。
    トレイトの実装の中で計算することは、言語として止められない。
  - shellの層。
    TypeScript、Swift、C#、Kotlin、Emacs Lispは、Rustのフレームワークの外にある。

### 中立的な結果

- `client-native-bridge`の`NativeShell::close()`は、今も自分で`EditFinished`を送り、APIの呼び出しが終わるのを待っている。
  `Event::Closing`に替えれば、閉じてよいかの判断をcoreに任せられる。
  これは別のissueで扱う。
