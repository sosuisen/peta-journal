2026-12-06 (UTC) cloud-1 / 調査：スマホは、編集済みのページを尋ねずに消すか（#1740、ADR 030/031/107/111）

ブランチ `test/phone-deletes-an-edited-page`、4ddead93（main 9c013e1f から。push 済み。PR なし）。
足したのはテストだけ：`client/libs/client-shell-embedded/src/gone_tests.rs`（と `cloud.rs` の `mod` の4行）。製品のコードは変えていない。
本物の `PetaCore` と `PetaCloudSync` を、ファイルを持つ偽の Dropbox につないだ。ネットワークなし、一時フォルダーだけ。

## 結果（測った。4回とも同じ）

| # | 順 | 今の結果 | テスト |
|---|---|---|---|
| 0 | スマホは変えていない。Dropbox でファイルが消える | ページは尋ねられずに消える（ADR 030 のとおり） | `a_page_the_phone_did_not_change_goes_without_a_question_when_its_file_went`（通る） |
| 1 | スマホで項目を足す。まだファイルに書いていない。Dropbox でファイルが消える | ページは残る。ファイルは新しいファイルとして上がる（ADR 031 のとおり） | `a_change_not_written_yet_stays_and_is_uploaded_when_the_file_went`（通る） |
| 2 | 足して、ファイルに書いた。アップロードは失敗。Dropbox でファイルが消える | ページは残る。上がる（ADR 031 のとおり） | `a_change_written_and_not_uploaded_stays_and_is_uploaded_when_the_file_went`（通る） |
| 3 | 足して、書いて、**アップロードも済んだ**。Dropbox でファイルが消える | **ページは尋ねられずに消える。足した文は、スマホのどのファイルにも、Dropbox にも残らない** | `today_a_change_written_and_uploaded_goes_with_the_page_and_leaves_no_copy`（通る：今の形） |
| 3' | 同じ順の、望む終わり：文が、ページかスマホのファイルに残る | 落ちる | `a_change_the_phone_uploaded_last_is_still_on_the_phone_after_the_file_went`（`#[ignore = "#1740: …"]`） |
| 4 | 3 のあと、ほかの端末がそのファイルを書き直し、スマホが取り込み、それから消える | ページは尋ねられずに消える（消した端末は見ている） | `a_page_another_device_wrote_after_the_change_of_the_phone_goes_when_its_file_went`（通る） |

赤いテストは1件で、`#[ignore]` を付けた。**この `#[ignore]` は、この調査のブランチだけのものである**（CI を緑に保つため）。直すときは外す。

## 疑いは、半分当たっていた

- 依頼の疑い「編集をファイルに**書いた**あとで消えると失われる」は、書いただけなら当たらない（行2）。ダウンロードが、上げていないファイルを消さないからである（`client-cloud-sync/src/download.rs:54` の `folder.remove(&path, |here| self.is_unsent(here))`、`is_unsent` は 89 行）。
- 失われるのは、**アップロードまで済んだあと**である（行3）。記録のハッシュが手元と同じなので `is_unsent` は偽、ファイルが消える。コアは `delete_pages_of_missing_files`（`client-shell-embedded/src/lib.rs:238`）で、`export.waits` が偽なので、ページを消す。

## 「見てから消した」と「見ないで消した」は、スマホでは区別できない

- Dropbox が伝える削除は、パスだけである（`PetaDropboxEntry::Deleted { path }`、`cloud.rs:31`）。消した端末が、どの版を見て消したかは、来ない。
- だから、依頼の2つの変種（相手が見てから消した／見ないで消した）は、スマホの側では行3の1つのテストになる。
- 区別に使えるのは、「Dropbox が最後に持っていた版を上げたのは、スマホ自身か」だけである。ほかの端末があとで書き直していれば（行4）、その端末はスマホの変更を見ている。今の記録（`CloudRecord`、`record.rs`）は、これを持っていない。

## 測っていないこと

- 本物の Dropbox が、「古い版を見て消した」削除を、新しい版があるときに、削除として伝えるか（偽の Dropbox は、消せば必ず伝える）。
- PC の側で、見ないで消すことが実際に起きるか。考えられる窓（読んだだけ）：PC の Dropbox アプリがスマホの版を置いたあと、PetaJournal の Watcher が取り込む前（2秒の待ち）に、利用者がページを消す。`delete_page_file` は、中身を見ずにファイルを消す。PC がオフラインの間に消した場合に Dropbox がどうするかは、分からない。
- 実機（Android、iOS）。

## ADR 107 の決まりでの判定

行3で、消した端末がスマホの変更を見ていなかったとき：(c) 負けた側がファイルとして残らない。失われるのは文なので、(d) も言いにくい。直す側だと考える。
ADR 111 は「利用者が、編集を持つ端末で、消すと答えた」ことを理由にしているが、スマホは尋ねないので、当たらない（ADR 111 自身が、スマホを含まないとしている）。

## 直し方の案（開発者が選ぶ）

どの案も、まず「最後の版を上げたのはスマホか」を記録に持つ（`CloudFile` に印を1つ、`Uploader` が立て、ダウンロードが下ろす。`serde` の既定値つきで、古い記録は読める。10行ほど）。印がないページは、今までどおり尋ねずに消す。

- **案1：消さずに、上げ直す（編集を優先）。** 印のあるファイルが消えたと伝えられたら、手元のファイルを消さず、記録だけを消す。行2と同じ道で、新しいファイルとして上がり、PC にページが戻る。
  - 2026-12-06 の決定（消したページが相手の編集で戻るのは、ジャーニー2のとおりで、利用者はもう一度消せる）と同じ考えである。
  - 難点：PC が見てから消したときも、1度だけ戻る。戻ったあとも印が立つと、消すたびに戻るので、上げ直したときは印を下ろす（「1度だけ」にする）ことが要る。
  - 量：`client-cloud-sync` に 25〜35 行、テスト 3〜4 件。コアは変えない。
- **案2：消すが、控えを残す。** 印のあるファイルを消す前に、`<名前>.conflict-…md` に名前を変えて残す。コアは `.conflict` を無視し、アップローダーが上げる（ADR 031）。(c) を満たす。
  - 難点：見てから消したときも、控えが残る。ADR 111 が避けた「消すと決めたページがファイルとして残る」に近い（ただし、スマホの利用者は消すと答えていない）。
  - 量：`folder.rs` と `download.rs` に 30〜40 行、テスト 3〜4 件。コアは変えない。
- **案3：スマホも尋ねる。** PC の確認ページと同じ問いを、Android と iOS の画面に足す。
  - いちばん正直だが、大きい。コアに「消えたファイルの一覧」と「答え」の入口、Kotlin と Swift に画面、ADR 030 の Alternative 4 の決め直し。数日。印があるときだけ尋ねる形にもできる。

すすめるのは案1。量が小さく、文を失わず、2026-12-06 の決定と同じ向きである。「1度だけ」の扱いを、テストで先に固める。

## 確かめたこと

- `cargo test -p client-shell-embedded`：62 通過、無視 1（赤いテスト）。`--include-ignored` で、その1件だけが落ちる（4回）。
- `cargo fmt --check -p client-shell-embedded`：通る。
- `cargo clippy -p client-shell-embedded --all-targets -- -D clippy::disallowed_methods`：警告なし。
- `journal-core` の `item_merger.rs`、`sync_matrix.rs` には触れていない。
