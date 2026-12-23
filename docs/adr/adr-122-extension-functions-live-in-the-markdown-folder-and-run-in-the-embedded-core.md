# ADR 122: Extension Functions Live in the Markdown Folder and Run in the Embedded Core

## Status

Accepted

## Context

### 言葉

`journal-core`は、ページと項目を持つRustのライブラリである（ADR 029）。
使う側は2つある。
ジャーナルサーバーは、PCで動くプロセスで、`journal-core`をRESTとMCPで外に見せる。
AndroidとiOSのアプリは、`journal-core`をアプリの中に持つ。
このADRでは、アプリの中の`journal-core`を「embed版」と呼ぶ。
embed版は、`client-shell-embedded`のクレートが組み込む。

項目は、ページの中の1つのブロックである。
ジャーナルは、日付を名前に持つページである。

拡張関数は、利用者が書くJSのプログラムである（ADR 009）。
`journal-core`は、利用者やMCPのクライアントの操作でページを作るときと、ページにタグを足すときに、拡張関数を呼ぶ。
Markdownフォルダーのファイルを読んでページにするときは、呼ばない。
拡張関数は、そのページに項目を足せる。
`journal-core`の中で`main.js`を動かす部分を、このADRでは「実行環境」と呼ぶ。

1つの拡張関数は、1つのフォルダーである。
フォルダーは、拡張関数の表示名を書いた`config.json`と、プログラムの`main.js`を持つ。
`main.js`が読むデータのファイルも、同じフォルダーに置く。
`journal-core`は、`peta`という名前のオブジェクトで、`main.js`に関数を渡す。
`main.js`が外に触れる手段は、`peta`の関数だけである。

今ある拡張関数は、`auto-template`だけである。
`auto-template`は、新しいページと、タグが足されたページに、テンプレートの項目を入れる。
テンプレートは、`auto-template`のフォルダーの`.md`ファイルに書く。

設定フォルダーは、ジャーナルサーバーが自分の`config.json`を置くフォルダーである。
PCごとにあり、同期されない。

Markdownフォルダーは、利用者のページを`.md`ファイルとして持つフォルダーである。
場所は、利用者が設定で選び、あとから替えられる。
PCではDropboxのアプリが同期し、スマートフォンではアプリの中の`client-cloud-sync`が同期する（ADR 054）。

### 制約

コミット`3602a990e`の時点で、拡張関数には次の3つの制約がある。

第一に、置き場所がPCごとである。
`journal-core`は、拡張関数を設定フォルダーの`functions/<名前>/`から読む。
そのため、PCを2台使う利用者は、同じ拡張関数を2台に手で置く。
AndroidとiOSのアプリには、利用者がファイルを置く手段がない。

第二に、embed版は拡張関数を動かさない。
`journal-core`は、JSのエンジンにQuickJSを使う。
QuickJSはCで書かれていて、`rquickjs` 0.14.0のクレートを通して使う。
`rquickjs`は、`rquickjs-sys`のクレートに、QuickJSのCのソースと、バインディングを持つ。
バインディングは、QuickJSのCの関数をRustから呼ぶための宣言で、ターゲットごとに1つのファイルである。
`rquickjs-sys` 0.14.0は、AndroidとiOSのバインディングを同梱していない。
2026-12-23の時点で最新の0.15.0も、同梱していない。
そこで、`journal-core`はQuickJSを`extensions`フィーチャーの下に置き、`client-shell-embedded`はこのフィーチャーを外している（ADR 029）。

その結果、スマートフォンで作ったページには、`auto-template`のテンプレートが入らない。
PCで作ったページと、中身が違ってくる。
アプリは、日付が変わっても、新しい日のジャーナルを自動では作らない（#1307）。
テンプレートのないジャーナルを作らないためである。

第三に、`journal-core`は、拡張関数の一覧を起動時に1回だけ読む。
`main.js`とデータのファイルは、実行のたびに読む。
そのため、拡張関数のフォルダーを足したときは、ジャーナルサーバーの再起動が要る。

### 同期するフォルダーの今の決まり

Markdownフォルダーには、すでに`settings/`がある。
`settings/properties.json`が、プロパティの定義を端末の間で運ぶ（ADR 046）。

`client-cloud-sync`の`MarkdownFolder::keeps`は、スマートフォンとDropboxの間で運ぶファイルを決める。
運ぶのは、`.md`のファイル、`assets/`の下のファイル、`settings/properties.json`である。

`journal-core`は、Markdownフォルダーの`.md`ファイルを読んで、自分のDBのページにする。
ページにするのは、`docs/`と`journals/`の下の`.md`だけである。
`settings/`の下の`.md`は、ページにしない。

### 調べたこと

2026-12-23に、2つのエンジンを、小さなクレートで試した。

`rquickjs`には`bindgen`フィーチャーがある。
このフィーチャーは、ビルドのときにlibclangを使って、そのターゲットのバインディングを作る。

| エンジン | ターゲット | ビルド | 要ったもの |
|---|---|---|---|
| `rquickjs` 0.14.0と`bindgen` | `aarch64-linux-android`（Windowsで） | 通った | `LIBCLANG_PATH`と、`BINDGEN_EXTRA_CLANG_ARGS`にNDKの`sysroot`と`lib/clang/18/include` |
| `rquickjs` 0.14.0と`bindgen` | `aarch64-apple-ios`（Macで） | 通った | なし。Xcodeのlibclangを使った |
| `rquickjs` 0.14.0と`bindgen` | `aarch64-apple-ios-sim`（Macで） | 通った | なし |
| Boa 0.22.0 | `aarch64-linux-android`（Windowsで） | 通った | なし |

Boaは、Rustだけで書かれたJSのエンジンである。

`aarch64-linux-android`では、エンジンを呼ぶだけの小さなライブラリを、同じ設定で`.so`にした。
QuickJSでは約1.2MB、Boaでは約9.4MBだった。

Boaでは、今の`auto-template`の`main.js`を、PCで動かした。
`peta`のオブジェクトは、JSで書いた仮のものに替えた。
`main.js`は、最後まで動いた。

どのターゲットでも、AndroidやiOSの上でライブラリを動かしてはいない。
BoaをiOS向けにビルドしてはいない。

## Decision

拡張関数を、Markdownフォルダーの`settings/functions/<名前>/`に置く。
embed版も、QuickJSで拡張関数を動かす。

### 置き場所

`journal-core`は、拡張関数をMarkdownフォルダーの`settings/functions/<名前>/`から読む。
フォルダーの中の形は、変えない。
設定フォルダーの`functions/`は、読まない。

このプロジェクトの利用者は、今は開発者だけである。
設定フォルダーの`functions/`にあるファイルは、開発者が手でMarkdownフォルダーへ移す。
両方の場所を読む移行の期間は、設けない。
読む場所が2つあると、どちらの拡張関数が動いたかが分からなくなるためである。

Markdownフォルダーが設定されていないときは、拡張関数は1つも動かない。

リポジトリの`ext-functions/auto-template/`は、`auto-template`のソースである。
利用者は、ここから`config.json`と`main.js`をコピーして使う。
この場所は変えない。

### 一覧を読む時期

`journal-core`は、拡張関数の一覧を持たない。
ページを作るときと、タグを足すときに、そのつど`settings/functions/`を読む。
同期で後から届いた拡張関数も、Markdownフォルダーを替えたあとの拡張関数も、ジャーナルサーバーやアプリの再起動なしで動く。

読むのは、`settings/functions/`のフォルダーの一覧と、拡張関数ごとの`config.json`である。
読む量は、拡張関数の数に比例する。
拡張関数は、利用者が手で置く数個のフォルダーである。
ページを作ることとタグを足すことは、1日に数回から数十回である。
そのため、この負担は小さい。

### スマートフォンへの同期

`MarkdownFolder::keeps`は、`settings/functions/`の下のすべてのファイルを通す。
これで、スマートフォンのアプリは、Dropboxにある`settings/functions/`のファイルを、端末のMarkdownフォルダーへダウンロードする。

スマートフォンのアプリは、この変更の前に同期を済ませていることがある。
そのアプリも、Dropboxにすでにある`settings/functions/`のファイルを受け取らなければならない。
ふだんの同期は、前の同期のあとにDropboxで変わったファイルだけを受け取る。
そのため、`keeps`を変えるだけでは、前から置いてあるファイルは届かない。
`client-cloud-sync`は、`keeps`の決まりの版を、端末に保存する。
保存した版がアプリの版と違うときは、Dropboxのフォルダーの全体を調べ直してから、新しい版を保存する。

スマートフォンのアプリは、`settings/functions/`のファイルを書き換えない。
拡張関数は、PCで書いて、PCのMarkdownフォルダーに置く。

conflicted copyは、2つの端末が同じファイルを変えたときに、Dropboxが別の名前で残すファイルである。
`journal-core`は、ページのファイルとプロパティの定義のconflicted copyを、取り込んで片付ける。
`settings/functions/`のconflicted copyには、何もしない。
2台のPCが同じ拡張関数のファイルを変えたときは、利用者が片付ける。

`journal-core`は、`settings/functions/`の下の`.md`をページにしない。
これは今の動きであり、変えない。

### embed版のエンジン

`client-shell-embedded`は、`journal-core`の`extensions`フィーチャーを入れる。
AndroidとiOSのターゲットでは、`rquickjs`の`bindgen`フィーチャーを入れる。
エンジン、`peta`の関数、時間の上限（2秒）、メモリの上限（32MiB）は、ジャーナルサーバーと同じにする。
利用者に確認を求める関数は、タグを足すときだけ使える。
アプリは、確認をダイアログで出す。
答えを待つ時間は、時間の上限に数えない。
これも、ジャーナルサーバーと同じである。

embed版で拡張関数が足した項目は、利用者が書いた項目と同じく、Dropboxへアップロードされる。

アプリは、日付が変わったときに、新しい日のジャーナルを自動で作る。
#1307で止めた動きを、戻す。
`settings/functions/`に拡張関数がない端末では、テンプレートのないジャーナルができる。
これは、拡張関数を置いていないPCと同じ動きである。

`extensions`フィーチャーと、フィーチャーを外したときの何もしない実行環境は、残す。
このプロジェクトのビルドは、どれもこのフィーチャーを入れる。
残すのは、あるターゲットで`bindgen`が通らなくなったときに、そのターゲットだけ外せるようにするためである。

### ビルドに要るもの

embed版をAndroidとiOS向けにビルドする機械には、libclangが要る。
embed版は、`client-shell-embedded`の`pack-android.sh`と`pack-apple.sh`がビルドする（ADR 101）。

- iOS向けは、Macでビルドする。
  Xcodeのlibclangを使うので、設定は要らない。
- Android向けは、Windows、Linux、Macのどれでもビルドする。
  `pack-android.sh`が、`ANDROID_NDK_HOME`から`BINDGEN_EXTRA_CLANG_ARGS`の値を作る。
  値は、NDKの`sysroot`と、NDKのclangのヘッダーの場所である。
  libclangは、ビルドする機械のものを使う。
  - Windowsの開発者は、LLVMを1回インストールし、`LIBCLANG_PATH`を設定する。
  - LinuxとCIの`ubuntu-latest`は、OSのパッケージのlibclangを使う。
  - Macは、Xcodeのlibclangを使う。

手順は、`BUILD.md`に書く。

ジャーナルサーバーのビルドには、libclangは要らない。
`rquickjs-sys`が、Windows、Linux、macOSのバインディングを同梱しているためである。

### 信頼の範囲

信頼の範囲は、広がる。
今は、PCの設定フォルダーに置いた`main.js`だけが、そのPCで動く。
このADRのあとは、Markdownフォルダーに書ける人が置いた`main.js`が、そのフォルダーを同期したすべての端末で動く。

これを受け入れる。
理由は2つある。
Markdownフォルダーに書ける人は、すでにすべてのページを書き換えられる。
`main.js`ができることは、`peta`の関数に限られる。`peta`の関数は5つある。ページに項目を足す関数、Markdownの文を項目に分ける関数、拡張関数のフォルダーのファイルの一覧を返す関数、そのファイルを読む関数、利用者に確認を求める関数である。
`main.js`が新しくできることは、2つである。
確認のダイアログを出すことと、上限までの時間とメモリを使うことである。
端末のほかのファイルやネットワークには、触れられない。

### 置き換えるもの

このADRは、ADR 009の「設定フォルダの`functions/`に置く」を置き換える。
ADR 029の「最初のAndroid版は、これを外してビルドする」も置き換える。

ADR 013は、項目を描くWebAssemblyのプログラム（view）を、`functions/<名前>/view.wasm`に置くと決めている。
viewの置き場所は、このADRでは決めない。

## Alternatives

### Alternative 1: 置き場所を設定フォルダーのままにする

拡張関数を設定フォルダーに置いたまま、スマートフォンへは別の手段で運ぶ。

長所は、PCの今の動きを変えないことと、信頼の範囲が広がらないことである。
短所は、運ぶ手段を新しく作ることである。
スマートフォンのアプリが同期するのは、Markdownフォルダーだけである。
PCが2台のときの手間も残る。
そのため採らなかった。

### Alternative 2: JSのエンジンをBoaに替える

長所は、Android向けのビルドにlibclangが要らないことである。
短所は3つある。
`aarch64-linux-android`の`.so`が約9.4MBになり、QuickJSの約1.2MBより大きい。
Boa 0.22.0の文書にある上限は、ループの回数、再帰の深さ、スタックの大きさであり、時間とメモリの上限がない。
ジャーナルサーバーも替えるなら、実行環境を書き直す。替えないなら、PCとスマートフォンでエンジンが違う。
そのため採らなかった。

### Alternative 3: 作ったバインディングをリポジトリに持つ

`bindgen`で作ったAndroidとiOSのバインディングをリポジトリに置き、`rquickjs-sys`の写しを直して読ませる。

長所は、ビルドのときにlibclangが要らないことである。
短所は、`rquickjs-sys`の写しを持ち、版を上げるたびにバインディングを作り直すことである。
そのため採らなかった。

### Alternative 4: 一覧を、決まった時期に読み直す

起動のとき、同期のあと、Markdownフォルダーを替えたときに、一覧を読み直す。

長所は、フォルダーを読む回数が少ないことである。
短所は、読み直すきっかけを3か所に書き、1つでも抜けると古い一覧が残ることである。
そのため採らなかった。

### Alternative 5: ビルドのスクリプトがlibclangを取ってくる

Windowsのビルドのスクリプトが、pipの`libclang`のwheelをダウンロードして使う。

長所は、開発者がLLVMをインストールしなくてよいことである。
短所は、ビルドがPythonとネットワークに頼ることである。
そのため採らなかった。

## Confidence Level

中程度である。

置き場所をMarkdownフォルダーに移すことには、確信が高い。
スマートフォンのアプリが受け取れるフォルダーは、Markdownフォルダーだけである。
`settings/`は、`settings/properties.json`で、端末の間の設定を運ぶ場所としてすでに使っている。

エンジンには、確信が中程度である。
確かめたのは、小さなクレートのビルドが通ることだけである。
次のことは、確かめていない。

- できたライブラリが、Androidの実機とエミュレーター、iOSの実機とシミュレーターで動くこと。時間とメモリの上限が、そこでも働くこと。
- `pack-android.sh`と`pack-apple.sh`を通したビルドが通ること。
- `x86_64-linux-android`向けのビルドが通ること。CIのエミュレーターは、この種類である。
- CIの`ubuntu-latest`で、libclangが見つかること。
- LinuxとMacで、Android向けのビルドが通ること。
- PCとスマートフォンが同じ日のジャーナルをそれぞれ作ったあと、同期した結果のページに、テンプレートの項目が二重に入らないこと。

次のときに見直す。

- ビルドか実行のどれかが通らず、設定でも直せないとき。Alternative 2かAlternative 3を見直す。
- 同じ日のジャーナルに、テンプレートの項目が二重に入るとき。アプリが新しい日のジャーナルを自動で作ることを見直す。
- `rquickjs-sys`が、AndroidとiOSのバインディングを同梱したとき。`bindgen`フィーチャーを外す。
- スマートフォンで拡張関数を書き換える機能を作るとき。`settings/functions/`のconflicted copyの扱いを決める。
- `peta`に、ページと拡張関数のフォルダーの外に触れる関数を足すとき。信頼の範囲を見直す。
- 誰が書いたか分からない拡張関数を、Markdownフォルダーに置くようになったとき。信頼の範囲を見直す。

## Consequences

### 良い結果

- スマートフォンで作ったページにも、`auto-template`のテンプレートが入る。
- アプリが、新しい日のジャーナルを自動で作る。
- 拡張関数を1か所に置けば、すべての端末に届く。
- 拡張関数を足したあとの再起動が要らない。

### 悪い結果

- embed版のAndroidとiOS向けのビルドに、libclangが要る。Windowsの開発者は、LLVMを入れる。
- embed版のビルドが、`bindgen`の分だけ長くなる。
- アプリが、QuickJSの分だけ大きくなる。
- 開発者は、設定フォルダーの`functions/`を、手でMarkdownフォルダーへ移す。移すまで、拡張関数は動かない。
- Markdownフォルダーに書ける人は、同期したすべての端末で`main.js`を動かせる。
- 拡張関数の不具合が、すべての端末に届く。
- `auto-template`は、自分のフォルダーの`.md`をすべてテンプレートとして読む。2台のPCが同じテンプレートのファイルを変えると、Dropboxのconflicted copyもテンプレートになり、項目が二重に入る。
- 最初の同期が終わる前に作ったページには、テンプレートが入らない。
- Markdownフォルダーを設定していないジャーナルサーバーでは、拡張関数が動かなくなる。今は、設定フォルダーの拡張関数が動く。
- PCとスマートフォンが、同期の前に同じ日のジャーナルをそれぞれ作ると、両方にテンプレートが入る。今は、PCのジャーナルにだけ入る。
- ページを作るたび、タグを足すたびに、`settings/functions/`を読む。

### 中立的な結果

- Markdownフォルダーの`settings/`に、`journal-core`が書かないファイルが入る。
- `.md`のファイルは、今の`MarkdownFolder::keeps`も通す。このADRで新しく通すのは、`settings/functions/`の下の`.md`でないファイルである。
- ADR 013のviewを作るときは、viewの置き場所を、このADRに合わせるかを決める。
