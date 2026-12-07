# sync-probe

Dropboxが3台の端末のあいだで、ファイルをどう届けるかを確かめるユーティリティーである（ADR 114）。
ADR 115の同期の決まりが置く前提（前提1〜11）を、本物のDropboxで確かめる。

`sync-probe`を起動するのは、開発者である。
AIは、起動せず、`--out`に残った結果だけを読む。
テストは、一時フォルダーと、そのあいだでファイルを写す偽のクラウドストレージだけを使い、Dropboxには触れない。

## 形

- `sync-probe agent`：3台それぞれで動く。指揮役の命令でファイルを書き、消し、名前を変え、`peta-sync-probe/`の中で見えたことを記録する。
- `sync-probe run`：spicaで動く指揮役である。場面（S1〜S34、`scenes.toml`）を回し、落ち着くのを待って判定し、結果を書く。

`agent`が触れるのは、Dropboxのフォルダーの直下の`peta-sync-probe/`の中の、回ごとのフォルダー`run-<id>/`だけである（決定3）。
パスはすべて`ProbeRoot`を通り、その外へのパスと、リンクをたどるパスは断る。
`--log`と`--out`は、Dropboxのフォルダーの中や、名前に「Dropbox」を含むパスを断る。

## 回す前に（ADR 114の決定8）

1. 3台で、リポジトリを最新にし、このフォルダーで`cargo build --release`を行う。
2. 3台のDropboxで、Dropboxのフォルダーの直下に`peta-sync-probe`のフォルダーを作る。`agent`は、このフォルダーを作らない。
3. achernar（Mac）とpolaris（Windows）で、`peta-sync-probe`を「オフラインで使用可能」にする。初めの回で、あとから作られる`run-<id>/`にも及ぶかを確かめる。
4. achernarで、`sync-probe`を動かすターミナルに、`~/Library/CloudStorage`を読む許可を与える。
5. polarisとachernarのファイアウォールで、ポート47114への受信を許す。Windowsでは、ネットワークを「プライベート」にする。
6. spicaで、`sysctl fs.inotify.max_user_watches`に余裕があるかを見る。
7. 3台が回すあいだに眠らないよう、電源の設定を変える。

## 起動

3台それぞれで、`agent`を起動する（IPアドレスは例である）。

```sh
# spica（Ubuntu）
./target/release/sync-probe agent --dropbox ~/Dropbox --listen 192.168.1.10 --conductor 192.168.1.10 --log ~/sync-probe-log
# polaris（Windows）
.\target\release\sync-probe.exe agent --dropbox C:\Users\<利用者名>\Dropbox --listen 192.168.1.11 --conductor 192.168.1.10 --log C:\sync-probe-log
# achernar（Mac）
./target/release/sync-probe agent --dropbox ~/Library/CloudStorage/<Dropboxのフォルダー> --listen 192.168.1.12 --conductor 192.168.1.10 --log ~/sync-probe-log
```

spicaで、指揮役を起動する。

```sh
./target/release/sync-probe run S1,S2 --agents spica=192.168.1.10,polaris=192.168.1.11,achernar=192.168.1.12 --out ~/src/peta-journal/docs/sync-probe
```

- 場面は、`S1`、`S2,S3`のように並べるか、`all`を渡す。
- ポートは47114で、`--port`で変えられる（`agent`と`run`の両方に渡す）。
- 途中で止まったら、同じ引数に`--resume`を付けて続ける。止まった回は「中断」と記録し、計画の最後で回し直す。残った`run-<id>/`は、spicaの`agent`が消す。
- LAN同期を切る回は、計画の最後にまとまっている。指揮役が合図を出したら、3台のDropboxでLAN同期を切ってEnterを押す。終わったら、入れ直すよう合図が出る。
- S22では、指揮役の合図に従い、端末Cのネットワークを手で切り、手で戻す。

## 負荷の決まり（決定10）

指揮役が、自分で守る。

- 1日に回すのは2時間まで。30分回したら30分休む。各回のあとに2分休む。
- 1日に書くのは100MiBまで。1つのファイルは8MiBまで（`agent`も断る）。
- 次の時には、その日は止まる：落ち着かなかった回、届かなかった回、落ち着くまでがその日の初めの3回の真ん中の値の3倍を超えた回、`agent`が共有違反のほかのエラーを記録した回。
- 止まったときは、Dropboxのアプリに知らせが出ていないかを見て、次の日以降に`--resume`で続ける。

## 結果（決定7）

`--out`に、次のファイルを書く。

- `plan-<場面>.json`：計画と、回ごとの状態と判定。続きはここから読む。
- `<日付>-<場面>.md`：前提ごとの判定の表、回の一覧、判定しない記録、回数を増やす候補。
- `<日付>-<場面>-failed.jsonl`：前提が外れた回の判定と、3台の記録。
- `forms.toml`（あれば読む）：競合コピーの名前の形（`conflict_copy`、正規表現）、どちらの版が競合コピーになるか（`copy_rule = "earlier" | "later"`）、場面ごとの決めた形（`[shapes]`）。ADR 114の「決めた形」を、初めの回の結果を見て書く。

記録に書く文では、`agent`のIPアドレスを端末名に置き換える。

## テスト

```sh
cargo test        # 単体テストと、偽のクラウドストレージの上で指揮役と3つのagentを回すテスト
cargo cov         # カバレッジ。行の9割未満で失敗する（.cargo/config.toml）。src/main.rsは測らない
cargo mutants --in-diff <diffのファイル>   # 変えた所のミューテーションテスト（.cargo/mutants.toml）
```

ADR 114は不採用（Rejected）になった（2026-12-07）。コードは参考のためにmainに残すが、CIでもPRの前のフックでも回らない。手で回すには、このフォルダーで`cargo test`と`cargo cov`を回す。
WindowsとmacOSだけで動く所（隠し属性、リパースポイント、`st_flags`）は、CIでは確かめていない。
