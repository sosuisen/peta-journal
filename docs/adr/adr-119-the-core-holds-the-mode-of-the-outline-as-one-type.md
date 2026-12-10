# ADR 119: The Core Holds the Mode of the Outline as One Type

## Status

Accepted

## Context

### モード

アウトラインは、利用者から見て 3 つのモードを取る。
`docs/edit-modes-web.md` は、これを Read、Select、Input と呼ぶ。
この ADR が指すのは、コミット `1dd8d2a94` の `docs/edit-modes-web.md` である。この文書は、実装とともに書き換わる。

- Read：項目を 1 つも選択していない。編集もしていない。
- Select：1 つ以上の項目を選択している。
  選択は、始点の項目から、選択カーソルの項目までの範囲である。
  始点（anchor）は、選択を始めた項目で、動かない。選択カーソルは、Shift+↑ / ↓ やドラッグで動く側の端である。
- Input：1 つの項目の本文を編集している。キーボードの入力は、その項目の本文に入る。

Read と Select を合わせて、page browsing と呼ぶ。
同じ文書の mermaid の状態図（以下、状態図）が、3 つのモードの間の主な遷移を定める。

### 今の client-core の持ち方

client-core（`client/libs/client-core`）は、シェル（画面を描く側）が送る `Event` を、`update` という 1 つの関数で受け、`Model` を書き換える。
`Model` は client-core の状態の全体で、その中の `OutlineState` が、開いているページの項目の並びと、その表示の状態を持つ。

client-core は、モードを型として持たない。
次の欄の組み合わせが、モードを表す。

| 欄 | 持つ構造体 | 意味 |
|---|---|---|
| `editing_item_ids: HashSet<String>` | `OutlineState` | 編集中の項目の id |
| `item_selection_mode: bool` | `OutlineState` | 選択中か |
| 選択した項目の id の集合 | `OutlineState` | 選択した項目 |
| `anchor_item_id`、`extent_item_id`、`dragging` | `Model.selection`（`Selection`） | 選択の始点、選択カーソル、ドラッグ中か |

遷移を 1 か所で決める関数はない。
`Event` ごとの処理が、それぞれの欄を書き換える。
テストを除くと、`OutlineState::add_editing_item` を呼ぶ所が約 10、`remove_editing_item` を呼ぶ所が約 10、`Selection::exit` を呼ぶ所が約 5 ある。

### 起きた問題

型は、あってはならない組み合わせを止めない。
PR #1840（issue #1838）で、次の 2 つの道が見つかった。

1. Select で Ctrl+Z を押すと、client-core は、元に戻した項目にカーソルを戻すために、その項目を編集中にする。このとき、`item_selection_mode` は真のまま残った。
   そのあとの Backspace が、選択した項目を消した。
2. ドラッグで選択している途中に、サーバーの答えを受けた処理（項目を分けたあとのフォーカス、ページの読み直しなど）が項目を編集中にすると、選択は解けるが、`dragging` は真のまま残った。
   次にマウスがほかの項目に入ると、編集中のまま、選択した項目の集合がふたたび作られた。

PR #1840 は、この 2 つを、それぞれの場所で塞いだ（`add_editing_item` の中と、`Selection::extend_drag_to` の頭）。
選択を終える処理を 1 か所にはできなかった。
`add_editing_item` は `OutlineState` のメソッドで、`Model.selection` に届かないためである。

### `editing_item_ids` が集合である理由

`editing_item_ids` には、2 種類の項目が入る。

1. キーボードの入力を受けている項目。これは、いつも 1 つ以下である。
2. キーボードの入力を受けなくなったが、client-core がまだ編集中として扱っている項目。
   client-core は、その項目の編集が終わったと確かめるまで、この項目を `editing_item_ids` に残す。
   編集の終わりに保存を出した項目では、その保存の答え（`Event::EditorClosed`）を受けたときに確かめる。ADR 104 が、サーバーが確かめていない状態は client-core が持ち続ける、と決めているためである。
   そのほかの項目では、入力欄の編集が終わったという知らせ（`Event::EditFinished`）を受けたときに確かめる。保存するものがない項目と、利用者がほかの項目の編集に移ったときに、打った文字を client-core が先に保存した項目である。
   そのため、2 の項目には、保存の答えを待っていない項目も入る。

この ADR は、2 の項目を「保存待ちの項目」と呼ぶ。
名前は保存を言うが、保存の答えを待っていない項目も入る。
保存待ちの項目が 1 つ以上あることを、「保存待ちがある」と言う。

保存待ちの項目は、モードとは別に、0 個以上ある。

- 利用者が項目 a を編集し、続けて項目 b をクリックした直後は、モードは Input（b）で、a が保存待ちの項目である。`editing_item_ids` には、a と b が入る。
- 利用者が項目 a を編集し、a の外をクリックした直後は、モードは Read で、a が保存待ちの項目である。
- Select のときに保存待ちがあるかは、確かめていない。

保存待ちがあるかないかで、Read の振る舞いが変わる。
保存待ちがある間、client-core は、Read の ↓ / ↑ と Ctrl+Z / Ctrl+Shift+Z を受け付けず、今日の日誌のページを次の日に切り替えることもしない。
利用者には、どちらも同じ Read に見える。

コミット `1dd8d2a94` の `docs/edit-modes-web.md` は、保存待ちの項目も、保存待ちがあるときの Read の違いも、書いていない。状態図は、この点で足りない。

### 前提

- client-core は、6 つのシェル（outliner-react、outliner-emacs、outliner-ios、outliner-android、stickies-mac、stickies-win）が共通で使う。
  シェルは、client-core が `Model` から作る view を読んで画面を描き、`Event` を送る。
  view には、行ごとの `Row.is_editing` と、`item_selection_mode` をそのまま写した `OutlineView.selection_mode` がある。
- 編集の判断は、シェルではなく client-core が行う（ADR 057）。
- race condition は、TLA+ ではなく、起こりうる場合をコードで数え上げるテスト（以下、列挙のテスト）で確かめる（ADR 106）。
- このプロジェクトは、依存するクレートを足すことに慎重である。
  プロパティテストのクレート proptest は、すでに client-core の dev-dependency にある。

## Decision

client-core は、モードを 1 つの型で持ち、モードの遷移を 1 つの純関数で決める。
振る舞いは変えない。

### 型

`OutlineState` が、次の `Mode` を持つ。

```rust
pub enum Mode {
    Read,
    Select(Selection),
    Input { item_id: String },
}

pub struct Selection {
    anchor: String,
    cursor: String,
    dragging: bool,
    selected: HashSet<String>,
}

impl Mode {
    /// Read か Select のとき、真を返す。
    pub fn is_page_browsing(&self) -> bool { /* … */ }
}
```

- `Mode` の 3 つのバリアントの名前は、文書と状態図の 3 つのモードの名前と同じである。
- page browsing であるかは、`Mode::is_page_browsing` が答える。page browsing を表す型は、作らない。
- モードの名前に、日本語の呼び名は付けない。文書と状態図も、`Mode` のバリアントの名前で呼ぶ。
- モードの名前に、Edit は使わない。
  「編集」という語が、ページの項目を動かしたり消したりすることと、項目の本文を打つことの、2 つの意味で出るのを避けるためである。
  今のコードは、項目の本文を打つことを edit と呼ぶ（`Event::EditRequested`、`is_editing`、`KeyPress::InEditor` など）。この名前は変えない。`Mode::Input` には、`EditRequested` などで入る。
- Read は、キーボードの入力が項目の本文に入らないことを表す。Read でも、チェックボックス、畳む印、メニュー、Ctrl+Z で、データは変わる。
- 新しい `Selection` は、今の `Selection`（`Model.selection`）を置き換える。
  今の 3 つの欄と、選択した項目の id の集合を持つ。`cursor` は、今の `extent_item_id` で、文書の「選択カーソル」である。
- `dragging` は `Selection` の中に置く。選択が終われば、ドラッグも終わるためである。
- `Model.selection` と、`OutlineState` の欄 `item_selection_mode` は、なくす。
- `OutlineState` の今のメソッド（`add_editing_item`、`item_selection_mode()` など）は、同じ名前で残し、中身を、`Mode` を読み書きする形に置き換える。テストを、ほとんど変えずに済ませるためである。
- この型では、Input と Select が同時に立つ状態と、Select でないのにドラッグ中である状態を、書けない。

### 保存待ち

`OutlineState` は、保存待ちの項目の id を、`Mode` とは別の集合 `awaiting_save: HashSet<String>` で持つ。
`editing_item_ids` は、なくす。
`OutlineState::is_editing(id)` は、id が `Mode::Input` の項目であるか、`awaiting_save` にあるときに、真を返す。
`awaiting_save` に項目を入れるのは、`Mode::Input` の項目を Input でなくする処理のうち、その項目の編集の終わりをまだ待つ処理である。保存を始める処理と、ほかの項目の編集を始める処理が当たる。
`awaiting_save` から項目を外すのは、次の処理である。

- その項目の編集の終わりを受ける処理。編集の終わりに保存を出した項目では、保存の答え（`Event::EditorClosed`）を受けたときである。そのほかの項目では、入力欄の編集が終わったという知らせ（`Event::EditFinished`）を受けたときである。
- その項目の編集をまた始める処理。項目は `Mode::Input` に戻る。
- その項目がなくなったときの処理。
- すべての項目を外す処理。編集から選択に入るとき、ドラッグで選択を始めるとき、ページを開くとき、undo / redo で元に戻すときである。

項目の id が変わるときは、外さずに、新しい id に移す。

保存待ちの項目は、モードにしない。
どのモードからも見える、モードとは別の変数として持ち、下の `transition` が、ガード条件として読む。
UML のステートマシンでいう、拡張状態変数（extended state variable）とガード条件（guard condition）の形である。
保存待ちがある間に client-core が受け付けない操作は、今のままにする。

### 遷移

モード、`Selection` の中身、保存待ちの項目のどれかを変えうる出来事を、`Trigger` という enum で表す。
`Trigger` の値は、その 1 つの行為に当たる。
共通の行為とみなせるきっかけは、1 つの値にまとめる。たとえば、本文を押すこと、項目を分けた答え、キーを項目に返す処理は、どれも `Edit { item }`（この項目の編集を始める）である。
ほかに、たとえば、`EditOver { item }`（この項目の編集が終わった）、`SaveStarted { item }`（編集を終えて保存を出した）、`ClickOutside`（選択の外のクリック）、`SeenRow { item }`（Read の ↓ / ↑ で、シェルが伝えた、見えている端の行の項目）、`PageOpened`（ページを開く）がある。
`Trigger` が持つ値は、項目の id（`Option` に入れたものを含む）、`bool`、id の集合だけにする。選択の範囲（`Selection`）は持たせず、`transition` が `Context` から求める。下の列挙のテストが作る `Trigger` を、有限にするためである。

```rust
pub struct Context<'a> {
    /// 見えている行の項目の並び。選択の範囲と、前後の行の項目を求めるために要る。
    rows: &'a [ItemRef],
    /// ページ自身の項目を、木の順に並べたもの。項目を子ごと選ぶ範囲（ADR 049）を求めるために要る。
    items: &'a [ItemRef],
    /// 保存待ちがあるか。
    awaiting_save: bool,
}

/// 遷移の結果。後のモードと、保存待ちの項目への操作。
pub struct Step {
    pub mode: Mode,
    pub saves: Saves,
}

/// 保存待ちの項目への操作。Park は、Input だった項目を保存待ちに入れる。Release は、外す。
pub enum Saves {
    Keep,
    Park(String),
    Release(Vec<String>),
    ParkAndRelease { park: String, release: String },
    ReleaseAll,
    Rename { old: String, new: String },
}

pub fn transition(mode: &Mode, trigger: &Trigger, context: &Context) -> Option<Step>
```

- `transition` は純関数である。`Context` は、モードのほかに `transition` が読む値で、`transition` は書き換えない。
- `transition` は、後のモードと、保存待ちの項目への操作（`Saves`）を返す。同じモードの変わり方でも、保存待ちの項目を残す遷移と、すべて外す遷移があるためである。
  `transition` は、保存待ちの項目の集合の中身を読まない。読むのは、保存待ちがあるか（`context.awaiting_save`）だけである。
- そのモードで起きない組み合わせと、ガード条件で止まる組み合わせには、`None` を返す。
- 受けるかどうかだけを決める `Trigger` が 2 つある。Read の Ctrl+Z / Ctrl+Shift+Z を受けるか（`PageUndo`）と、今日の日誌が新しい日を開くか（`NewDay`）である。
  `OutlineState` は、この 2 つを、結果を書き込まずに、`transition` が `Some` を返すかだけを聞くメソッドで使う。
  どちらも、モードと保存待ちの項目は、あとの処理（undo を当てる処理、ページを開く処理）が、別の `Trigger` で書き換える。
- 1 つの `Event` の処理が、いくつかの `Trigger` を順に当てることがある。たとえば、Input の Esc は、編集を終える `Trigger` のあとに、選択を始める `Trigger` を当てる。この順は、変えない。保存するかどうかの判断が、順によるためである。
- 保存待ちがあると効かない遷移は、`transition` が、`context.awaiting_save` を見て `None` を返す。
  この確かめを、`transition` を呼ぶ側には置かない。遷移が起きるかどうかを決める所を、1 か所にするためである。
- ガード条件は、`Context` と `Mode` だけを読む、副作用のない述語にする。
  ガード条件は、増やしすぎない。増えると、遷移の条件が `if` として散らばった今の形に戻るためである。
- `OutlineState` のモードと `awaiting_save` を書き換える所は、`transition` の結果を書き込む 1 つのメソッドだけにする。
  `OutlineState` の今のメソッドは、その中から、このメソッドを呼ぶ。
- 副作用（保存、フォーカスの要求、スクロールの要求）と、渡された id の確かめ（項目がページにあるか、など）は、今の `Event` ごとの処理に残す。
  その処理が、`Event` を `Trigger` に直して、上のメソッドを呼ぶ。

### 状態図との突き合わせ

`docs/edit-modes-web.md` の状態図の矢印のラベルの行のうち、モード、`Selection` の中身、保存待ちの項目のどれかを変える操作に、番号（`T01` から）を振る。番号は、ラベルのその行に書く。
ガード条件は、ラベルのその行に `[保存待ちがない]` のように書く。ガード条件は、それを書いた行の操作だけに掛かる。mermaid の状態図には、ガード条件の構文がないので、ラベルの文字として書く。
モードの名前とガード条件を、この ADR に合わせた状態図は、コミット `5d3546f33` の `docs/edit-modes-web.md` にある。番号は、まだ振っていない。
この状態図は、主な遷移だけを描く。ページの切り替えのように、図に描かず注に書いた遷移があり、1 行に 2 つの操作を書いた所もある。図は、今の細かさのままにする（2026-12-10 に決めた）。そのため、番号の表と状態図は、1 対 1 にしない。

- 表にあって図にない番号がある。保存待ちの項目だけを変える遷移、ページの切り替え、ドラッグの途中の遷移などである。
- 1 つの操作が 2 つの遷移を続けて通る行には、番号を 2 つ、`T11+T08` のように書く。Read の Ctrl+Z（受けるかどうかと、行き先）、Input から項目を指す URL を開く操作（ページを開く遷移と、読み込みの答えで選ぶ遷移）、Select から Input に入る操作（選択を解く遷移と、編集を始める遷移）などが当たる。
- 1 つの操作が、場合によって別の遷移になる行には、番号を `T05 / T07` のように並べて書く。たとえば、入力欄がフォーカスを失う操作は、保存を出すかどうかで、別の遷移になる。
- Input から Select に入る操作（Esc、端の行の Shift+↑ / ↓、項目の外へのドラッグ）は、中では、編集を終える遷移と、選択を始める遷移の 2 つを通る。図には、結果が同じ 1 つの遷移（Input から、選択を始める `Trigger`）の番号を書く。
client-core は、番号、前のモードの種類（Read、Select、Input）、`Trigger` の種類、ガード条件、後のモードの種類、保存待ちの項目への操作の種類の表を持つ。
テストが、次の 2 つを確かめる。

1. テストは `docs/edit-modes-web.md` を読み、mermaid の矢印から、番号と前後の状態を取り出す。
   取り出した番号は、どれも表にある。
   表では、1 つの番号が、前のモードの種類ごとに 1 行ずつ、いくつかの行を持つことがある。
   番号が 1 つの行では、矢印の前後が、その番号のどれかの行の、前後のモードの種類と同じである。
   `T11+T08` と書いた行では、矢印の前が 1 つ目の番号のどれかの行の前と、矢印の後が 2 つ目の番号のどれかの行の後と、同じである。その 1 つ目の行の後と、2 つ目の行の前も、同じである。
   `T05 / T07` と書いた行では、それぞれの番号を、番号が 1 つの行として比べる。
2. 列挙のテストである。
   数個の項目からなる決まったアウトライン（親と子、畳んだ項目を含む）を 1 つ置く。
   モードは、Read と、各項目の Input と、そこから `transition` を繰り返し当てて届く Select を集める。
   そのすべてのモードと、その項目の id と、ページにない id だけを使って作れるすべての `Trigger` と、保存待ちがある・ないの組み合わせに、`transition` を当てる。
   結果が `Some` なら、その前のモードの種類、`Trigger` の種類、後のモードの種類、保存待ちの項目への操作の種類の組が、表にある。
   表のどの行にも、その行に当たる組み合わせが 1 つ以上ある。

「文字を打つ」や、選択した項目の移動のように、モードも `Selection` の中身も保存待ちの項目も変えない操作には、番号を振らない。
それに当たる `Trigger` は作らず、表にも入れない。
上の、受けるかどうかだけを決める `PageUndo` と `NewDay` は、例外である。何も変えないが、`Trigger` であり、表に番号がある。

### シェルに見える形

view と `Event` は変えない。
`Row.is_editing`、`OutlineView.selection_mode` などは、`Mode` と `awaiting_save` から導く。

### 入れる順

次の順に、別々の PR で入れる。

1. 不変条件の検査と、振る舞いの記録を入れる。
   不変条件は、今の欄について、次の 3 つである。選択中なら、キーボードの入力を受けている項目はない。ドラッグ中なら、選択中である。選択中なら、始点と選択カーソルがある。
   検査は、テストのハーネス（テストが `Event` を送るのに使う共通のコード）が、`update` のたびに呼ぶ。
   記録は、proptest で作った `Event` の列を送り、1 つ送るごとの view を書き出したファイルである。あとの PR は、同じ列から同じファイルが出ることを確かめる。
   Select のときに保存待ちがあるかも、この検査で確かめ、`docs/edit-modes-web.md` に書く。
2. `Selection` を `OutlineState` に移し、`Model.selection` をなくす。
3. `Mode::Input` と `awaiting_save` を入れ、`editing_item_ids` をなくす。
4. `Trigger`、`transition`、番号の表、状態図との突き合わせのテストを入れる。

3 が入ったあと、4 の形を見直した（2026-12-10）。上の「遷移」と「状態図との突き合わせ」は、見直したあとの形である。
見直す前は、`transition` は `Option<Mode>` を返し、`Context` は `rows` と `awaiting_save` だけを持ち、`Trigger` の値は操作の 1 つに当たる、としていた。

### この決定に入れないもの

次は、振る舞いを変えるので、この決定に入れない。

- 選択カーソルを、項目の id ではなく、見えている行で持つこと。
- `OutlineState::rename_item`（ADR 098）が、選択の始点と選択カーソルの id も読み替えること。
- キーを押したときに、Input、Select、Read のどのキーの表を使うか（`KeyPress::InEditor`、`InSelection`、`OnPage`）を、シェルではなく client-core が選ぶこと。今は、シェルが view を見て選ぶ。
- 保存待ちがある間に、Read の ↓ / ↑ などを受け付けること。

## Alternatives

### Alternative 1: 今の欄を残し、モードを導く関数と不変条件の検査だけを足す

変える量は約 70 行で済む。
しかし、あってはならない組み合わせを型は止めず、遷移も 1 か所にならない。
この案の検査は、上の「入れる順」の 1 として入れる。

### Alternative 2: `Mode` を `Model` に置き、1 つの PR で置き換える

同じ形の `Mode` を、`OutlineState` ではなく `Model` に置き、`transition` を作らずに、`Event` ごとのメソッドの中でモードを `match` する。
`OutlineState` だけを受け取る関数からは、`Mode` に届かない。
今の欄を読み書きする所を、テストの中の約 120 か所も含めて、一度に書き換える。変える量は約 1500 行で、1 つの PR では見直せない大きさになる。
採った案は、`OutlineState` の今のメソッドを同じ名前で残すので、テストはほとんど変えずに済む。
落ちたときに、原因を絞れない。
遷移がメソッドに散るので、状態図との突き合わせも書きにくい。

### Alternative 3: `Mode` を、page browsing と Input の 2 段にする

`Mode { PageBrowsing(PageBrowsing), Input { item_id } }` と `PageBrowsing { Read, Select(Selection) }` にする。
型が、page browsing と Input の区別をそのまま表す。
しかし、状態図の 3 つのモードが、型では 2 つの段に分かれ、同じ並びにならない。
2 段にして得るのは、page browsing であるかの判定だけで、それはメソッド 1 つで足りる。

### Alternative 4: ステートマシンのクレート（statig）を使う

階層のあるステートマシンを、マクロで書ける。
しかし、依存が増え、マクロが遷移の `match` を隠す。
状態図と突き合わせる表は、どのみち自分で書くことになる。

### Alternative 5: typestate で、モードごとに別の型にする

コンパイル時に、誤った遷移を止められる。
しかし、`update(&mut Model)` は実行時にモードを持つので、結局 enum で包むことになり、利点が残らない。

### Alternative 6: 状態図のラベルの文を、テストがコードの表と比べる

番号を振らずに済む。
しかし、文書の言い回しを直すたびにテストが落ち、コードが日本語の文を持つことになる。

### Alternative 7: モードの名前を、ほかの語にする

次の名前を検討した。

- NoSelection、Selection、Editing：`Selection(Selection)` と、同じ語が 2 回出る。3 つの名前の形がそろわない。
- View、Select、Edit：client-core には、シェルに見せる形を指す view（`ViewModel`）がすでにあり、語がぶつかる。
- Read、Edit、Input（Edit が選択のモード）：今のコードの edit（項目の本文を打つこと）と、逆の意味になる。`EditRequested` で `Mode::Edit` にならない。
- ページ編集モード、アイテム編集モードという日本語の呼び名：「編集」が 2 つの意味で出る。

### Alternative 8: 保存待ちの確かめを、`transition` を呼ぶ側に残す

`transition` は、モードと `Trigger` だけを見る。
`transition` は小さくなるが、遷移が起きるかどうかを決める所が、2 か所に分かれる。
UML、SCXML、XState は、どれも、ガード条件を遷移の定義の一部として書く。呼ぶ側で先に確かめる形を勧める資料は、見つからなかった（issue #1839 のコメントに、調べた結果と出典がある）。

### Alternative 9: 保存待ちを、モードにする

Read を、保存待ちがない Read と、保存待ちがある Read の 2 つに分ける。
保存待ちの項目は、Input のときにもあるので、Input も 2 つに分けることになり、モードの数が倍になる。
保存待ちが変えるのは、一部の遷移が効くかどうかだけなので、ガード条件で足りる。

## Confidence Level

中程度である。

型の形（`Mode`、`Selection`）と、保存待ちの項目をモードと分けて持つことには、確信がある。
PR #1840 で見つかった 2 つの道は、どちらも、この型では書けないためである。

`Trigger` と `transition` の形には、確信が低い。
渡された id の確かめと副作用を `Event` ごとの処理に残すので、遷移の判断が 2 か所に分かれて見えるおそれがある。
そのため、入れる順の 3 のあとで見直した（2026-12-10）。
見直したあとの形は、コードを読んで設計しただけである。実装で合わない所が出たら、この ADR を直す。

次のときは、この決定を見直す。

- 保存待ちの項目と `Mode::Input` を分けると、保存待ちがあるときの振る舞いを確かめている今のテスト（`tests/editor_closed.rs`、`tests/race_examples.rs`）を通せないと分かったとき。
- モード、`Selection` の中身、保存待ちの項目のどれかを変える処理の多くが、`Trigger` に直せず、`transition` を通らないと分かったとき。

## Consequences

### 良い結果

- Input と Select が同時に立つ状態を、書けなくなる。PR #1840 の 2 つの手当てを消せる。
- 選択を終える処理が 1 か所になる。
- 状態図に番号を書いた遷移について、状態図とコードの食い違いを、テストが見つける。
- 保存待ちの項目が、名前のある欄（`awaiting_save`）になり、保存待ちがあるときの違いが、ガード条件として状態図に載る。

### 悪い結果

- 4 つの PR で、合わせて約 800 行を書き換える。振る舞いは変わらないので、利用者には何も増えない。
- 状態図の矢印に番号が付き、図が少し読みにくくなる。
- 状態図の矢印を変えるときは、コードの表も同時に変える必要がある。

### 中立の結果

- 6 つのシェルは変わらない。シェルと client-core の境の形を確かめる道具 shell-check の rules と、その見本のファイル（`border-web.json`、`border-native.json`）も変わらない。
- 選択カーソルを行で持つかなど、「この決定に入れないもの」は、別の issue で決める。
