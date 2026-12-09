# React シェルの編集モードの状態遷移

React シェル（outliner-react）の、ページ編集モードとアイテム編集モードの状態遷移を書く。
今の実装の遷移である。2026-12-09 に、キーでモードを行き来する遷移を足した（#1838）。

この図は、作業の issue の本文にも、同じものを置く。図を変えるときは、両方を同時に変える。

## モードと状態

| モード | 状態 | 中身 | 今のコードでの表し方 |
|---|---|---|---|
| ページ編集モード | NoSelection（無選択） | 項目を編集していない。項目が1つも選択されていない | `editing_item_ids`が空、`item_selection_mode`が偽 |
| ページ編集モード | Selection（選択） | 項目を編集していない。1つ以上の項目が選択されている。選択の始点と、選択カーソルを1つ持つ | `item_selection_mode`が真、`Selection`の`anchor_item_id`と`extent_item_id` |
| アイテム編集モード | Editing（編集中） | 1つの項目を編集している | `editing_item_ids`に1つ |

- 選択の始点は、選択を始めた項目である。選択カーソルは、矢印キーで動く側の端である。
- 選択範囲は、始点から選択カーソルまでである。親を選ぶと、子も選ばれる。
- 選択カーソルは、画面に出さない。
- 項目を編集中にすると、選択は解ける（`OutlineState::add_editing_item`）。Editing と Selection は、同時に立たない。

## 状態遷移図

```mermaid
stateDiagram-v2
    direction TB
    [*] --> NoSelection

    state "ページ編集モード" as P {
        state "NoSelection（無選択）" as NoSelection
        state "Selection（選択。始点と、選択カーソル1つ）" as Selection

        NoSelection --> NoSelection: PageUp / PageDown で1画面スクロール<br/>Shift 付きで半画面<br/>Ctrl+Z / Ctrl+Shift+Z（選択の操作を戻すとき）<br/>畳む印、チェックボックス、項目の ⋯<br/>日付が変わり、今日の日誌が新しい日を開く
        NoSelection --> Selection: ↓ で、一部でも見えている一番上の項目を子ごと選択<br/>↑ で、一部でも見えている一番下の項目を子ごと選択
        NoSelection --> Selection: 本文からドラッグして項目の外へ<br/>URL が項目を指すページを開く（検索の結果、ページと項目のリンク、戻る・進む）
        Selection --> Selection: ↑ / ↓ で、選択を1つ（子ごと）に縮めて、前 / 次の行の項目へ
        Selection --> Selection: Shift+↑ / Shift+↓ で範囲を広げる<br/>Shift+Alt+↑ / ↓ で選択した項目を移動<br/>Tab / Shift+Tab、Shift+Alt+← / → で字下げ / 字上げ<br/>Ctrl+C（copy）でコピー<br/>PageUp / PageDown でスクロール<br/>Ctrl+Z / Ctrl+Shift+Z（選択の操作を戻すとき）<br/>チェックボックス、項目の ⋯、脚注、Ctrl / Shift 付きのリンク<br/>項目の ⋯ のメニューを Esc で閉じる<br/>削除の確認で Cancel、削除の失敗<br/>URL が項目を指すページを開く（選び直し）
        Selection --> NoSelection: Esc<br/>クリック（本文・チェックボックス・⋯・脚注のほか、どこでも）<br/>Delete / Backspace / Ctrl+X（cut）の削除が済む<br/>ページの切り替え<br/>日付が変わり、今日の日誌が新しい日を開く
    }

    state "アイテム編集モード：Editing（項目 x を編集中）" as Editing
    Editing --> Editing: 文字を打つ、カーソルを動かす、Shift+Enter で改行<br/>Enter で項目を分ける（新しい項目の編集へ）<br/>↑ / ↓ を端の行で、← / → を端で（上 / 下の項目の編集へ）<br/>先頭の Backspace / 末尾の Delete でつなぐ<br/>ほかの項目の本文を押す（右・中ボタンも）<br/>Tab、Shift+Alt+矢印で x を動かす（日をまたぐと、その日で編集）<br/>Ctrl+Enter、Ctrl+↑ / ↓<br/>Ctrl+V（複数行なら、貼った最後の項目へ）<br/>Ctrl+Z / Ctrl+Shift+Z（戻した場所へ）<br/>PageUp / PageDown でスクロール<br/>ページ名の候補の ↑ / ↓ / Enter / Esc（候補が出ているとき）<br/>IME の変換中のキー（Esc は変換の取り消しだけ）<br/>x がほかのクライアントで消される（前の項目の編集へ）

    NoSelection --> Editing: 項目の本文を押す（右・中ボタン、修飾キー付きも）<br/>ウィンドウにフォーカスが戻る（離れる前に編集中だったとき）<br/>Ctrl+Z で戻した場所へ
    Selection --> Editing: Enter で、選択カーソルの項目を編集（カーソルは本文の末尾。壊れた写しでは何もしない）
    Selection --> Editing: 項目の本文を押す（右・中ボタンも）<br/>すべて削除したあとの空の項目<br/>Ctrl+Z で戻した場所へ（選択は解ける）
    Editing --> Selection: Esc で、打った文を保存し、x に選択カーソルを置いて、子ごと選択
    Editing --> Selection: Shift+↑ を最初の行で / Shift+↓ を最後の行で（x を選択）<br/>本文からドラッグして項目の外へ<br/>URL が項目を指すページを開く（Ctrl+O、検索の結果、ページと項目のリンク）
    Editing --> NoSelection: 項目の外をクリック（入力欄の blur。x のチェックボックス・畳む印・⋯ も）<br/>ウィンドウがフォーカスを失う<br/>ページの切り替え<br/>Ctrl+Z で選択の操作を戻す<br/>x が消され、前に項目がない
```

### 図の注

- NoSelection と Selection のキーは、フォーカスがページ（body）か、文字を打たない所（ボタン・畳む印・チェックボックス・radio・リンク・フォーカスのあるスクロール枠）にあるときに効く。フォーカスのあるスクロール枠の ↑ / ↓ も、枠のスクロールでなく、NoSelection / Selection のキーになる。検索欄・ページの題・プロパティのような文字を打つ入力欄にフォーカスがあるときと、開いた箱（項目の ⋯、項目のプロパティ、サイドバーのメニュー、並べ替えのメニュー、ページの ⋮ メニュー、確認のダイアログ、アトラスのダイアログ）の中か、それが開いている間は、コアに渡さない（`Outline.tsx`の`isOutlineKey`。開いた箱は、外側の要素に印 `data-takes-keys` を持つ）。Esc で自分を閉じた箱の Esc も、箱のものである。
- フォーカスのある所を押すキーは、その所のものである：ボタンの Enter と Space、リンクの Enter、チェックボックスと radio の Space。これらは Selection の Enter にしない。チェックボックスの Enter は押さないので、Selection の Enter になる。
- NoSelection の Ctrl+C / Ctrl+X は、ブラウザのコピーのままである。選択のコピー（クリップボードへの書き込み）は Selection のときだけ始める。
- NoSelection の ↓ / ↑ は、Esc で選択を解いた直後も、開いた直後も、いつも見えている範囲の端から選ぶ。前の選択カーソルの場所は覚えない。見えている項目がないとき（末尾の余白だけが見えているときなど）は、何もしない。
- Selection の ↑ / ↓ は、最初の行の ↑、最後の行の ↓ では何もしない。日誌では、日付の区切りをまたぐ。前の日の読み足しは、選択カーソルを見せるスクロールで起きる分に任せる。
- 選択カーソルが画面の外へ出るときは、その項目が見える所まで最小限だけスクロールする（上へ出たら上の端、下へ出たら下の端に合わせ、画面より高い項目は上の端に合わせる）。↑ / ↓、Shift+↑ / ↓、NoSelection の ↓ / ↑ に当てる。
- ドラッグで選んで、同じ項目の上か項目でない所で離したときは、選択の始点が選択カーソルになる。
- B1（Editing から Selection への Esc）の順：IME の変換中の Esc は、変換の取り消しだけで、編集は終わらない。ページ名の候補が出ていれば、候補を閉じるだけである。どちらでもないとき、B1 になる。
- ほかのクライアントの変更で選択した項目が消えても、選択は掃除しない（今のまま。同期の件は #1653 の A で扱う）。ただし、選択カーソルの項目が消えたあとの Enter は、何もしない（消えた項目を編集中にしない。編集中に残ると、日誌の日付の切り替えが止まるため）。NoSelection の ↓ / ↑ も、見えている行として渡された項目がもうなければ、何も選ばない。ページの読み直しで項目が新しい id になったときは、古い id で渡されても新しい id の項目を選ぶ（ADR 098）。
- ドラッグの途中で編集が始まって選択が解けたら（非同期の答えが編集に入れるときなど）、ドラッグも終わる。次に項目へマウスが入っても、選択は戻らない。

### 3 つの状態に収まらない状態

| 状態 | どうなるか |
|---|---|
| フォーカスがボタンやサイドバーにある NoSelection | ボタン・畳む印・チェックボックスなら、NoSelection のキーが効く。入力欄なら効かない |
| 検索欄にフォーカスがある Selection | Selection のキーはコアに渡らない。検索欄の操作だけになる |
| 項目の ⋯ メニューが開いている | Selection のキーは止まる。Esc はメニューだけを閉じ、選択は残る |
| 確認のダイアログ | キーもクリックも、選択には渡らない。Editing では blur で NoSelection になり、答えたあと Editing に戻る |
| ページ名の候補が出ている（Editing の中） | ↑ / ↓ / Enter / Esc を候補が取る |
| IME の変換中（Editing の中） | キーはコアに渡らない |
| キーを預かっている間（Editing の中、ADR 087） | ページで押したキーも預かり、次の編集に流す |
| ドラッグ中 | 外のクリックで選択が解けない |
| ウィンドウが離れ、編集を覚えている NoSelection | focus で Editing に戻る |
| ページの題・プロパティの編集中 | 入る時のクリックで NoSelection。入力欄の中のキーは NoSelection の扱いに入らない |
| atlas の画面、Settings の画面 | ページ編集モードの外。アウトラインがなく、選択のキーの受け手もない |

## 操作と状態の表

図の根拠である。「→NoSelection」は「NoSelection になる」、「=」は「変わらない」の意味である。2026-12-09 の検証（issue #1838 のコメント）の表を、#1838 の実装のあとの動きに直した。「確かめていない」とある行は、検証のままである。

### キー

| 操作 | NoSelection で | Selection で | Editing で |
|---|---|---|---|
| PageUp/Down（Shift で半画面） | スクロール = | スクロール = | スクロール = |
| Ctrl+Z / Ctrl+Shift+Z | 戻す。選択の操作を戻したときは =。そのほかは →Editing | 選択の操作なら =。そのほかは →Editing（選択は解ける） | 選択の操作なら →NoSelection。そのほかは Editing(y) |
| Ctrl+Y | 何もしない | 同じ | ブラウザーに任される |
| ↑ / ↓ | ↓ で見えている一番上、↑ で一番下の項目を子ごと →Selection | 選択を1つに縮めて前 / 次の行へ = | 端の行なら上 / 下の項目を編集 Editing(y)。端でなければ = |
| ← / → | ブラウザーに任される | 何もしない | 先頭で ← / 末尾で → なら、前 / 次の項目を編集 Editing(y) |
| Shift+↑ / ↓ | 何もしない | 範囲を広げる = | 最初 / 最後の行なら →Selection |
| Shift+Alt+↑ / ↓ | 何もしない | 移動 =（日をまたいだときは、確かめていない） | x を移動 =。日をまたぐと別の日へ移り、そこで Editing |
| Shift+Alt+← / → | 何もしない | 字上げ / 字下げ = | 字上げ / 字下げ = |
| Tab / Shift+Tab | ブラウザーがフォーカスを動かす | 字下げ / 字上げ = | 字下げ / 字上げ = |
| Enter | 何もしない | 選択カーソルの項目を編集 →Editing（壊れた写しでは =） | 項目を分ける Editing(新しい項目) |
| Shift+Enter | — | — | 項目の中で改行 = |
| Ctrl+Enter | 何もしない | 何もしない | タスクの印 = |
| Ctrl+Alt+Enter（Home を開く） | →NoSelection | →NoSelection | →NoSelection |
| Ctrl / Cmd+↑ / ↓ | 何もしない | 何もしない | x を畳む / 開く = |
| Ctrl+O | — | — | リンク先へ →NoSelection。項目を指すリンクなら →Selection。リンクがなければ = |
| Backspace / Delete | 何もしない | 選択を消す。消し終えたら →NoSelection、ページが空になれば →Editing。確認で Cancel、または失敗なら = | 先頭の Backspace、末尾の Delete で項目をつなぐ → Editing(前の項目) または = |
| Esc | 何もしない | →NoSelection（⋯ のメニューが開いていれば、メニューだけ閉じる =） | 候補が出ていれば閉じる =。IME の変換中なら変換の取り消し =。どちらでもなければ →Selection |
| 候補が出ているときの ↑ / ↓ / Enter | — | — | 候補を選ぶ。Enter で決める = |
| Ctrl / Cmd+C | ブラウザーに任される | 項目をコピー = | 文字のコピー（ブラウザー） |
| Ctrl / Cmd+X | ブラウザーに任される | 削除 →NoSelection | 文字の切り取り = |
| Ctrl+V | 何もしない | 何もしない | 貼り付け。複数行なら、貼った最後の項目の編集 Editing(y) |
| Ctrl+A / Home / End / Space / F2 / 文字のキー | ブラウザーに任される | 同じ（Ctrl+A はページの文字を選ぶ） | テキストエリアの中の動き = |
| `/`、Ctrl+/ | 検索欄へフォーカス。NoSelection のまま | 検索欄へフォーカス。Selection のまま。検索欄で打ったキーは選択に渡らない | Ctrl+/ で入力欄の blur → NoSelection |
| Mac の Cmd+Z | ブラウザーに任される | 何もしない | テキストエリア自身の undo になる |
| IME の変換中の Enter / Esc / 矢印 | — | — | コアに渡らない = |
| キーを預かっている間の押下（ADR 087） | 預かって次の編集へ回す | — | 同じ |

### マウス

| 操作 | NoSelection で | Selection で | Editing で |
|---|---|---|---|
| 本文を押す（右・中ボタン、修飾キー付きも） | →Editing | →Editing | Editing(y) |
| ダブルクリック | →Editing。2 回目で語を選ぶ | →Editing | = |
| リンク・タグをクリック | ページを移る →NoSelection。項目を指せば →Selection | 同じ。Ctrl / Shift 付きで別のタブへ開くときは Selection のまま | ページを移る |
| 脚注をクリック | スクロールだけ = | Selection のまま | blur → NoSelection |
| 項目の記号をクリック | 何もしない = | →NoSelection | blur → NoSelection |
| 畳む印をクリック | 畳む。NoSelection のまま | 畳む → NoSelection | blur → NoSelection、そして畳む |
| チェックボックスをクリック | タスクの印。NoSelection のまま | タスクの印。Selection のまま | x の印でも blur → NoSelection |
| 項目の ⋯（メニューを開く） | メニュー。NoSelection のまま | メニュー。Selection のまま。開いている間は Selection のキーが止まる | blur → NoSelection |
| メニューの各項目 | 動いて NoSelection のまま | 動いてから →NoSelection | — |
| 空いた所・ヘッダー・サイドバーをクリック | 何もしない | →NoSelection | blur → NoSelection |
| 本文からドラッグして項目の外へ | →Editing → Selection | →Editing → Selection（選び直し）。外へ出なければ Editing | Selection |
| ドラッグを離した直後の click | — | 選択は残る（e2e で確かめた） | — |
| Shift+ホイール（行の上で） | 拡大縮小 = | = | = |
| 画像のドロップ | 本文の末尾へ。NoSelection のまま | = | カーソルの所へ = |
| 右クリック（本文でない所） | ブラウザーのメニュー | Selection のまま | blur → NoSelection |
| ブラウザーのメニューで「コピー」「切り取り」 | ブラウザー | copy → コピー =、cut → 削除 → NoSelection | ブラウザー |

### ページの外の部品と、利用者でない変化

| 操作 | NoSelection で | Selection で | Editing で |
|---|---|---|---|
| サイドバーのページ、ヘッダーのボタン、パンくず、日誌の < >、カレンダー、Backlinks、戻る・進む | →NoSelection | →NoSelection | →NoSelection |
| 項目を指す URL を開く（検索の結果の項目、ページと項目のリンク、戻る・進む） | →Selection | →Selection（選び直し） | →Selection |
| サイドバーの Contents（見出し） | スクロール = | →NoSelection | blur → NoSelection |
| 検索欄で Enter（項目の結果） | →Selection（フォーカスが検索欄に残るかは、確かめていない） | 同じ | — |
| ページの題・パンくずの編集、ページのプロパティ | クリックで始まる | →NoSelection | →NoSelection |
| atlas への切り替え | アウトラインが消える | click で NoSelection | blur → NoSelection |
| 確認のダイアログ | キーもクリックも、選択には渡らない | Cancel なら Selection のまま | つなぐ確認なら blur → NoSelection。No ならカーソルが戻る |
| ウィンドウの blur | = | = | →NoSelection（編集を覚える） |
| ウィンドウの focus | 覚えた編集があれば →Editing | = | — |
| 日付が変わる（今日の日誌を表示中で、編集中でないとき） | 新しい日を開く →NoSelection | →NoSelection | 開かない |
| ほかのクライアントの変更で読み直し | = | Selection のまま。消えた項目が選択に残る | x が消されたら Editing(前の項目)。前に項目がなければ NoSelection |
| 保存の失敗 | alert = | = | = |
| タッチ | 専用の扱いはない。タップで Editing。画面のキーボードには矢印・Esc がない | | |

## 2026-12-09 に変えたこと

| 場面 | 前 | 後 |
|---|---|---|
| NoSelection で ↑ / ↓ | コアに渡らない。ブラウザーに任されていた | 見えている範囲の端の項目を子ごと選択する |
| Selection で ↑ / ↓（修飾キーなし） | キーの表になく、何も起きなかった | 選択カーソルが動く |
| Selection で Enter | キーの表になく、何も起きなかった | 選択カーソルの項目を編集する |
| Editing で Esc | ページ名の候補を閉じるほかは、何も起きなかった（issue 721） | 候補が出ていなければ、x を選択して Selection へ |
| Selection で Shift+↑ / ↓ | スクロールしなかった | 選択カーソルが画面の外に出ると、見える所までスクロールする |
| NoSelection のキーを受ける所 | body だけ | body のほか、ボタン・畳む印・チェックボックスから |
| Selection で、検索欄などの入力欄に来たキー | 選択のキーとしてコアに渡り、Backspace が選んだ項目を消した | コアに渡らない |
| Selection で、⋯ のメニューを開いているときのキー | 選択のキーとしてコアに渡り、Esc でメニューと選択が両方閉じた | 止まる。Esc はメニューだけを閉じる |
| Selection で Ctrl+Z が編集に戻すとき | 選択が残り、Editing と Selection が混ざった | 選択が解ける |
| ドラッグで選び、同じ項目の上で離した Selection | 選択カーソルがなく、Shift+↑ / ↓ が効かなかった | 始点が選択カーソルになる |
| Selection で、ページの ⋮ メニューを開いているときのキー | 選択のキーとしてコアに渡り、↓ や Delete が裏の項目に効いた | 止まる。メニューは外のクリックと Esc でも閉じる（issue 1841）。Esc はメニューだけを閉じる |
| NoSelection で Ctrl+C / Ctrl+X | ブラウザーのコピーのまま | 同じ（この PR の途中で、選択のコピーを始めていたのを戻した） |
| Selection で、チェックボックスにフォーカスがあるときの Enter | （Selection の Enter はなかった） | Selection の Enter になる。Space はチェックボックスのもの |
| ドラッグの途中で編集が始まったとき | 選択の印だけが解け、次に項目へマウスが入ると選択が戻った | ドラッグも終わる |

## 決めたこと

2026-12-09に、開発者が決めた。番号は変えない。

1. **Selection の修飾キーなしの ↑ / ↓**：選択を1つの項目に縮めて、その項目を前 / 次へ移す。範囲を広げるのは、今までどおり Shift+↑ / ↓ である。
2. **「前 / 次の項目」と子**：見えている順の、前 / 次の行である。親の次は、最初の子である。畳まれて隠れた子は、行でないので飛ばす。
3. **選択カーソルを画面に見せるか**：見せない。今と同じである。
4. **選択カーソルが画面の外へ出るとき**：その項目が見える所まで、スクロールする。
5. **Selection の Enter で編集に入るときのカーソルの位置**：本文の末尾。
6. **B1 の Esc で選ぶ範囲**：今の Shift+↑ / ↓ と同じく、子ごと選ぶ。
7. **「見えている範囲の一番上 / 一番下」**：画面に一部でも見えている項目を含める。1つだけで画面に入り切らない大きな項目も、選べるようにするためである。

検証の問い（issue #1838 のコメント）の扱いも、同じ日に決めた。NoSelection のキーは入力欄・ダイアログ・メニューのほかから受ける（問い 2）。NoSelection の ↓ / ↑ は、いつも見えている範囲の端から選ぶ（問い 11）。

## 範囲

- 対象は、React シェル（outliner-react）である。キーの表は、Web の表（`KeyMap`の`web()`）だけに足した。
- ほかのシェル（stickies-mac、stickies-win、outliner-emacs、outliner-ios、outliner-android）の動きは、変えない。選択カーソルを見せるスクロールの注文（`UiOp::RevealItem`）は、Shift+↑ / ↓ でほかのシェルにも届くが、どのシェルも何もしない。
