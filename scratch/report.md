2026-12-05T04:00Z (UTC)

# 報告: issue #1657 第1段 — フォルダ同期のシミュレーション

- ブランチ: `test/sync-as-a-simulation`(push 済み、コミット `629959732`、1コミット)
- 土台: `origin/fix/clock-rises-past-the-dates-it-reads` に `origin/main` をマージしたもの(`a58e33686`)
- 本番コードの変更: **なし**(決定性のための継ぎ目も不要だった。ファイルの mtime と `file_sync_state` の時刻はドライバが SQL と `set_mtime` で打つ)
- PR は作っていない。issue も立てていない。
- 設計メモ: 同じブランチの `scratch/design-1657.md`(下の「設計メモとの違い」を参照)

## 1. 検証結果(順序を教えずに再発見できたか)

| issue | 結果 | 見つけ方 | 最小の出来事列 / 数 / 時間 |
|---|---|---|---|
| #1642 順序のある編集がずれた時計で失われる | **再発見** (`origin/main` 上で) | 全順序の列挙 | `d0 body y; d1 body y`、時計ずれ [0,−300000] と [0,+300000]。各 232 走、16〜19 秒、`kept:body` が 1 走。11 手: `d0 body y; d0 write; d1 down docs/d/a.md; d1 scan; d1 body y; d1 write; d0 down docs/d/a.md; d0 scan; d0 write; d1 down docs/d/a.md; d1 scan`。ずれ 0 では出ない。修正ブランチ上では 358 走で `aside:body` だけ(=直っている) |
| #1682 プロパティ・タグの変更が失われる | **再発見** | 列挙と種の両方 | 列挙: `d0 body y; d0 body z; d1 prop a note` で `kept:prop`、7 手。順序のある形は抽選順序の種 91、12 手。歩行では 600 本中 `kept:prop` 59 本、`kept:tag` 24 本 |
| #1683 別ページへ移した項目が新しい id になる | **再発見** | 種(抽選順序) | `d0 body y; d0 body z; d1 moveto y b` の抽選 400 順序のうち 297 で `items:nobody-made` |
| #1684 改名・移動と編集で2ページになる | **再発見** | 種(抽選順序と歩行) | 縮めた歩行: `d1 body z; d0 movepage a`。ページ 2 つ・id 2 つ。待たない端末では 2 つのファイルの書き合いが止まらない(`rest`、400 中 241〜245)。待つ端末では止まるが内容が食い違ったまま |
| #1662 の原因 | **一部再発見** | 種(`SIM_JUMPS=1` の歩行) | 種 343、13 手に縮小: `d1 first x; d0 clock -300000; d1 export; d0 add a 2; d1 up; d1 body x; d1 export; d0 export; d0 up; d0 take docs/d/a.md; d1 up; d0 down docs/d/a.md; d0 scan` → `kept:add` と `aside:add`(追加した項目がどの端末にもバックアップにも無い)。`clock -8000`(8 秒)でも起きる。時計を動かさない、または `+300000` なら起きない。仕組みは未解析(推測: 時計が遅れた端末で作った項目が「前回同期より古い」と見え、相手の削除と判定される)。固定シナリオ `d0 body y; d0 clock -300000; d0 body y; d1 body y`(抽選 400)は `aside:body` だけ |
| #1436 | **見つからない** | — | 書き出しが 1 手だから(PR #1686 の継ぎ目が土台に無い)。書き出しを複数の手に割れば対象にできる |

時計ジャンプの歩行で最初に出た `kept:body` / `kept:delete`(3 手)は検査側の誤判定だった(ページ内の位置の移動と、同じページへの移動は「見た」の証拠にならない)。検査を直して消えた。

## 2. 新しい候補(issue は立てていない。過去 issue の検索では近いのは #1661 / #1683 / #1684 のみ)

1. **ただの移動でも項目が全端末で新しい id になる**。新ページのファイルが旧ページのファイルより先に取り込まれるとき。1 回の scan に両方あっても起きる: `d1 moveto w a; d1 write; d0 down docs/d/a.md; d0 down docs/d/b.md; d0 scan`。逆向き(y→b)では起きないので scan の順(`read_dir`)による。待っても直らない。#1683 と同じ根かもしれない。
2. **同時に別の項目がそのページへ移されると、追加した項目が両端末から消えバックアップにも無い**。種 549、12 手: `d0 add b 2; d1 moveto x b; d0 export; d1 export; d1 up; d0 up; d0 scan; d1 down docs/d/b (d0's conflicted copy 2026-11-05).md; d1 take docs/d/b (d0's conflicted copy 2026-11-05).md; d0 export; d0 up; d1 down docs/d/b.md`。相手を `d1 body w` に替えると残る。
3. **改名・移動と編集のあと書き戻しが止まらない**(#1684 に書かれていない面)。
4. **2 つめの conflicted copy(名前に ` (1)` が付く)は永久に無視される**。`path_mapper::conflicted_copy_of` は名前が `(… conflicted copy …).md` で終わることを求める。Dropbox の実際の名前は未確認。
5. **タグが失われる(#1682)と、片方の端末にタグページが残り、そのファイルについて尋ね続ける**(`alike:pages`、`asked:page-still-here:tag`)。5 手: `d0 tag b; d0 export; d0 up; d1 add b 1; d1 down docs/d/b.md`。
6. 同時の移動に負けた編集がバックアップに無い(`d1 body x` 対 `d0 moveto x b`)。既知の穴(#1661)。
7. 上表の #1662 行(時計を 8 秒戻した端末で追加した項目が消える)。

どれも `SIM_EVENTS="…"` で再生できる(下)。

## 3. 道具の使い方

場所: `journal/journal-core/tests/it/sync_sim/`(`mod.rs` の先頭に説明)。`TMPDIR=/dev/shm` を勧める。

```bash
cargo test -p journal-core --test it sync_sim
```

```bash
cargo test -p journal-core --test it sync_sim -- --ignored
```

```bash
SIM_SEEDS=0..600 cargo test -p journal-core --test it sync_sim::walks_of_seeds -- --ignored --nocapture
```

```bash
SIM_SEED=343 SIM_KIND=kept:add SIM_JUMPS=1 cargo test -p journal-core --test it sync_sim::the_shortest_events_of_a_seed -- --ignored --nocapture
```

```bash
SIM_EVENTS="d0 body y; d0 write" SIM_PRINT=1 cargo test -p journal-core --test it sync_sim::the_events_given -- --ignored --nocapture
```

- 環境変数: `SIM_SEEDS` `SIM_STEPS` `SIM_SKEWS` `SIM_PAGES` `SIM_JUMPS` `SIM_NO_WAITS` `SIM_RECEIVER_TIME` `SIM_SEED`+`SIM_KIND` `SIM_EVENTS` `SIM_PRINT`
- 通常の `cargo test`: 4 件、**約 2 秒増**(計測 1.76 秒)。往復読み書き、同じ出来事列を 2 回(別のひな形でも)流して同じになること、「編集 対 そのページの削除」の全順序、既知の種類以外を破らない短い歩行 8 本。
- `--ignored`: 15 件、約 221 秒、全て通過(既知の失敗は種類ごとの期待リストに issue 番号付きで持つ)。
- 限界: 列挙は 2 端末・変更 2 つ(同期の手は全て)。走数は印字する(例 232、358)。sleep set で入れ替え可能な順序を省く。省いても終わり方が変わらないことは `the_orders_left_out_give_no_other_end` で確認(472 対 76、35 対 25 走で同じ終わり方)。変更 3 つは 400 の抽選順序。歩行は 40 手、毎秒約 5 本(600 本で約 49 秒)。
- 失敗時は種と出来事列を印字し、そのまま再生できる。

## 4. 設計メモとの違い

- 列挙では書き出しと送信を 1 手 `write` にまとめた(走数を抑えるため)。歩行では別の手。
- 時刻が 1 刻み(4 秒)進むのはユーザー・回答・再起動・時計の手だけ。他の手は端末の時計を 1 ms 進める。
- 歩行の端末は既定で待つ(`waits: true`)。待たない端末は取り込んでいないファイルを上書きするため。固定シナリオは待たない。
- conflicted copy は 1 つごとに別の日付の名前にした(上の候補 4 を避けるため)。

## 5. 確かめていないこと

- Dropbox の実際の動き(conflicted copy の名前、届く順)。雲の模型は「先に送った方が勝ち、古い版は新しい版の後に届かない」。
- 書き出しの途中(#1436)。待ち時間(`export_overwrite_wait` など)は手として刻めない。
- scan の順は `read_dir` 任せ(tmpfs と他のファイルシステムで違い得る)。
- #1662 行と候補 1・2 の原因の解析。3 端末以上。
- `--no-default-features` でのテストは今回流していない。`cargo fmt --check`、`cargo clippy --all-targets --workspace`、`cargo test --workspace` は通過。
