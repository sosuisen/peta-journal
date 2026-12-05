# #1697 の調べ：保存が届く前の取り消しで、モデルとサーバーが食い違うか

調べた木：`origin/test/failed-save-loses-text`（`44903cf1`、main と同じコード）。
スパイク：ブランチ`spike/failed-save-and-undo`（`8fd7a07a`）。
「推測」と書いた所は、動かして確かめていない。

## 先に結論

**issue の順は、今のシェルでは起きない。** コアを直す必要は、今はないと考える。

- issue の順は、「取り消しの`ApplyBatch`が、先に出た`UpdateItem`より前に、サーバーに届く」ことを要る。
- シェルは、APIの要求を1つずつ、コアが出した順に送る（`policy::InOrder`、ADR 052）。前の要求の答えが返るまで、次の要求を出さない。
- `Effect::Api`を受ける所は、3つしかない。3つとも`InOrder`を使う（読んだ）。
  - `client-web-bridge/src/bridge/mod.rs`の`call`、`call_next`
  - `client-native-bridge/src/shell.rs`の`Lanes::call`（テスト`the_requests_reach_the_server_one_at_a_time_in_the_order_the_core_made_them`がある）
  - `apps/emacs/outliner/src/runtime.rs`の`ask_server`
- だから、あとの要求は、待っている保存を追い越せない。
- issue のテストが落ちるのは、ハーネスの`hold("UpdateItem")`が、`UpdateItem`だけを待たせ、あとの`ApplyBatch`を先に答えるためである。これは、シェルが送らない順である。

ADR 052 の文：

> APIの要求を1つずつ、コアが出した順に送ること。

`policy.rs`の文：

> The requests to the journal go one at a time, in the order the core made them (`InOrder`). Sent side by side, a join reached the journal before the save of the text just typed, and the text was lost.

つまり、同じ形の不具合（結合が、打った文の保存を追い越した）は、前に一度起き、シェルの側で直してある。

## 確かめ方（スパイク）

ハーネスに`hold_in_order(name)`を足した（`harness.rs`）。待たせた要求のあとに出た要求は、すべてそのうしろで待つ。答えは1つずつ、古い順に返す。シェルの`InOrder`と同じ順である。

- issue のテスト（`an_undo_while_the_save_of_the_item_left_is_on_its_way_…`）は、この順では、**コアを変えずに通る**。
  `PETA_HARNESS_IN_ORDER=1 cargo test -p client-core --lib -- failed_save::an_undo --include-ignored`
  元のブランチ（#1696 のスパイクなし）にハーネスの変更だけを当てて、確かめた。
- issue のテストそのものは、変えていない（`#[ignore]`のまま）。

## 4. 順ごとの結果

テスト`tests/save_on_its_way.rs`（2件、スパイクのブランチ。元のブランチでも通る）。
どの順も、aに「hello world!」を打ち、その保存（`UpdateItem`）を待たせてから、操作をする。

| 順 | 項目が見せる本文 | サーバー：順に届く（シェルと同じ） | サーバー：追い越す（`hold`） |
|---|---|---|---|
| クリックで出て、取り消し（issue の順） | hello world | 同じ | **hello world!** |
| 自動保存が届く前に、取り消し | hello world | 同じ | **hello world!** |
| さらに打って、取り消しを2回 | hello world | 同じ | **hello world!** |
| さらに打って、取り消し、やり直し | hello world!? | 同じ | **hello world!** |
| さらに打って、Enter（5文字目） | hello | 同じ | **hello world!**（分けた文が2か所に残る） |
| さらに打って、下へ移動 | hello world!? | 同じ | **hello world!** |
| さらに打って、上の項目に結合 | abovehello world!? | 同じ | 同じ（遅れた保存は、消えた項目を指す） |
| さらに打って、貼り付け | pastedhello world!? | 同じ | **hello world!** |

- 「保存が答えてから取り消す」は、表の「順に届く」の列と同じ流れである。食い違わない。
- 追い越しが起きると、取り消しだけでなく、やり直し、Enter、移動、貼り付けでも食い違う。穴は、取り消しのものではなく、「順」のものである。
- 2つの取り消しの`ApplyBatch`どうしの追い越しは、ハーネスで作れなかった（古い順にしか答えない）。順に届くなら起きない（読んだ）。

### ハーネスを全部「順に届く」にすると

`PETA_HARNESS_IN_ORDER=1`で、コアのテストをすべて回した（無視のものも）。1216件が通り、3件が落ちた。

- `file_reload::a_refused_make_drops_the_held_requests_with_the_item_and_sends_the_others`
- `file_reload::a_reload_while_the_new_item_is_made_waits_behind_the_requests_held_before_it`
- `paste::of_two_images_pasted_into_one_item_the_later_one_arriving_first_goes_to_its_own_place`

この3件は、あとの要求が先に答えられる順を使っている。なぜ落ちるかは、調べていない。
3件目（あとの画像が先に届く）は、アップロードも同じ`InOrder`の列を通るので、シェルでは起きない順を試していると考える（推測）。

## 5. 案

スパイクのコードは、(a)(b)(c) のどれにも書かなかった。防ぐ順が、今のシェルでは起きないと分かったためである。頼まれた形と違うので、ここに書いておく。

| 案 | 順に届くとき | 追い越すとき | 費用と危なさ |
|---|---|---|---|
| (a) 取り消しが、触る項目の保存の答えを待つ（`answer_awaited`に足す） | 要らない。シェルの列が、もう同じことを要求の段でしている | 取り消しは直る。Enter、移動、貼り付けは直らない（上の表） | サーバーが遅い間、取り消しのキーが効かないように見える。保存が失敗したときに待ちを解く道が要る |
| (b) 遅れた保存の答えが、今の本文と違う本文を書いたと分かったら、今の本文で保存し直す（`show_saved_body`の枝） | 毎回、要らない保存が1回増える（答えの時点では、追い越したかどうか分からない） | 直る。ただし、自動保存は`BodySaved`を送らないので、そこにも同じ枝が要る | ほかの端末に、古い本文が一瞬見える。#1696 の再試行と同じ「今の本文を送る」形なので、合わせやすい |
| (c) 要求が、置き換える前の本文を運び、サーバーが古いものを断る | 何も起きない | **これだけでは直らない**（下） | サーバー、`journal-core`、HTTPのAPI、埋め込みのAPI、`ApiOp`（境界）が変わる。断られたあとの扱いを、すべての道に書く |

(c) が追い越しを直さないわけ（読んで考えた。テストはない）：

1. 待っている`UpdateItem`は「hello world → hello world!」。取り消しの`ApplyBatch`は「hello world! → hello world」。
2. `ApplyBatch`が先に届く。サーバーは「hello world」を持つので、**取り消しが断られる**。
3. そのあと`UpdateItem`が届く。サーバーは「hello world」を持つので、通る。サーバーは「hello world!」になる。
4. 利用者の取り消しは、効かなかったことになる。コアがページを読み直さなければ、食い違いも残る。

(c) が役に立つのは、ほかの端末との書き合い（あとに書いたものが勝つ）である。それは別の問題である。

### 順に届いても残る場面（推測）

- コアは要求が終わったと見たが、サーバーはまだ処理している場合。たとえば、途中の機器が要求を遅らせ、クライアントの側だけが切れたとき。
  クライアントの要求に時間切れは見つからなかった（`timeout`で探した）。だから、今は起きにくいと考える。
- この場面では、答えが`Err`なので、(a) も (b) も働かない。#1696 の再試行（今の本文を送り直す）が、結果として直す。

## ADR に足す、変える文

- コアの決まりは変わらない。ADR 057、087、104 に、変える文はない。
- ADR 052 の表の行は、今のままで正しい。
  > | APIの要求を1つずつ、コアが出した順に送る | `InOrder` | Web（`client-web-bridge`）、ネイティブ（`client-native-bridge`）、Emacs（`outliner-emacs`） |
- 足すとよい文（ADR 104 か ADR 052）：「コアは、同じ項目への要求がサーバーに届く順を、自分では守らない。シェルの`InOrder`に頼る。コアのテストは、シェルが送らない順を作らない。」
  今は、どこにも書いていない。そのため、レビューとテストが、起きない順を穴として数えた。

## 過去の issue

- 「undo save order」「overtook」で探した。この順を扱った issue は、#1697 のほかに、なかった。
- #1658（届く順を数え上げる模型のシェル）：模型のシェルが`InOrder`を守るなら、この順は出ない。模型に`InOrder`を入れることを、#1658 に書くとよい。
- #812（memoview-win のAPIを`client-native-bridge`へ）：memoview-win は、今は自分のAPIクライアントを持つ。`client-core`を使っているかは、調べていない。

## 勧め（私の考え）

1. **#1697 は、コアを直さずに閉じる。** 理由は上のとおり。
2. issue のテストは、`hold`を`hold_in_order`に替えて、`#[ignore]`を外す。そのままで通る。
   ただし、既存のテストを変えることになるので、開発者が決める。
3. `hold_in_order`と`tests/save_on_its_way.rs`を、mainに入れる。「順に届けば一致する」「追い越すと食い違う」の2件が、`InOrder`がなぜ要るかの見張りになる。
4. 上の文を、ADR 052 か ADR 104 に足す。
5. `PETA_HARNESS_IN_ORDER=1`で落ちる3件は、別に調べる（シェルが送らない順を試しているなら、テストを直す）。
6. (c) は、ほかの端末との書き合いを扱うときに、別の issue で考える。

## 追記：manager の知らせ（#1658 のコメント）を、別に確かめた

manager の知らせ（「要求が1つずつ順に届けば、#1697 は起きない」）は、この報告の結論と同じである。私は、その知らせを読む前に、コードとスパイクで同じ結論に着いた。

### 2つの要求が同時にサーバーへ向かう道はあるか

| 道 | 同時に向かうか | 根拠 |
|---|---|---|
| コアが出すAPIの要求（保存、取り消し、読み直し） | 向かわない | `Effect::Api`を受ける所は3つだけ（`grep "Effect::Api"`）。3つとも`InOrder` |
| SSEで始まるページの読み直し | 向かわない | 読み直しは、コアの`Api`から`Effect::Api`として出る。同じ列を通る（読んだ） |
| 画像のアップロード | 向かわない | `ApiOp::UploadAsset`も同じ列（`call_next`、`ask_server`の`ToServer::Upload`） |
| `client-api-embedded` | 向かわない | ネイティブのブリッジの1本のスレッドが`lanes.perform`を順に呼ぶ（読んだ） |
| ブラウザー版で、ブリッジを通らない`fetch` | 見つからなかった | `apps/web-app/outliner-react/src`を`fetch(`で探した。0件 |
| 2つ目のウィンドウ、2つ目のシェル、ほかの端末 | **向かう** | コアと列は、ウィンドウごとに別である。ただし、これは「ほかの端末との書き合い」で、#1697 の順（同じコアの2つの要求）ではない |
| memoview-win（#812） | 調べていない | 自分のAPIクライアントを持つ。`client-core`を使うかは見ていない |

### `origin/test/failed-save-loses-text`の4つの無視中のテスト

| テスト | `hold`を使うか | 1つずつ順に届く列で、その順は起きるか |
|---|---|---|
| `the_text_of_an_item_left_with_an_arrow_is_not_lost_when_its_save_fails` | 使わない（`fail_next`） | 起きる |
| `the_text_of_an_item_left_with_a_click_is_not_lost_when_its_save_fails` | 使わない | 起きる |
| `the_text_of_an_item_whose_field_is_left_is_not_lost_when_its_save_fails` | 使わない | 起きる |
| `an_undo_while_the_save_of_the_item_left_is_on_its_way_…`（#1697） | **使う**（`hold("UpdateItem")`） | **起きない**。列が禁じる追い越しに頼っている |

### ハーネスの「本当の順」のやり方（案。スパイクのブランチにある）

- `Harness::hold_in_order(name)`：`name`の要求を待たせ、そのあとに出た要求を、すべてうしろに並べる。`release_held`は、1つ答えるたびに`pump`し、答えが出した要求を列のうしろに足す。
- 今の`hold`は残す。答えが、タイマーやSSEと前後する順は、今の`hold`でも本物である。
- 既存のテストで振る舞いが変わる数：`PETA_HARNESS_IN_ORDER=1`（すべての`hold`を順にする）で、**1219件のうち3件**（上の「ハーネスを全部『順に届く』にすると」の3件）。`hold`を使う所は65か所ある。
- mainに入れるなら、環境変数は外し、`hold_in_order`だけを残すのがよい（私の考え）。
