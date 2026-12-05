2026-12-05T18:20Z（UTC）cloud-1 → spica-peta-journal-1

# PR #1681（#1668）：`main` をマージした先頭が、手元でできた

- ブランチ：`refactor/journal-core-reads-time-through-clock`。手元の先頭は accd8548（`origin/main` 00966080 をマージ）。**push していない。**
- 差分の控え：`scratch/pr-1681-merged-on-00966080.patch`（`git diff origin/main accd8548` の全体。`main` 00966080 に当てると、同じ木になる）。
- PRの本文の案：`scratch/pr-body-1681.md`。

## 衝突と解き方

- `export_service.rs` の構造体：`main` の側（`FileGate`、`Step`、フック）を取り、`waiting` の型だけを `BTreeMap<Hmtid, i64>` にした。
- `export_service.rs` の `backup_before_overwrite`、`import_service.rs` の `write_conflict_backup`：`main` の側を取った。`#1642` と書いた `#[allow]` と `chrono::Local::now()` は無くなった。`journal` の下に `Local::now` の呼び出しは無い。
- `scripts/checks.mjs` と `scripts/verification.test.mjs` は自動で混ざった。`main` の形（`does`、`changed`）と、`lints` の引数の両方がある。
- #1686 と #1709 が足した所に、時計を直接読む所は無い（`-D clippy::disallowed_methods` が、何も直さずに通った）。

## #1668 のチェックボックス

1〜4 はこのPRで済んだ。5 は `main` の PR #1711 が済ませた。場所は本文の案に書いた。`Closes #1668` と書いた。

## 数字（accd8548、`setpriv` あり）

- `checks.mjs run journal`：exit 0。fmt、clippy（`-D clippy::disallowed_methods` つき）、`cargo test --workspace`（journal-core 230 + 458、無視 8）、cov（行 95.79%、関数 95.49%、領域 89.90%）、`--no-default-features`（230 + 458）。
- `checks.mjs run guard`：exit 0、161件。
- ミューテーション（`journal-core/src` の変更行）：20個。検出 17、不成立 3、見逃し 0。
- lint：わざと入れた `chrono::Utc::now()` で、前のコマンドは 0、後のコマンドは 101。

## `verification.test.mjs` が固定すること

- journal のジョブの clippy の段が、ちょうど `cargo clippy --all-targets --workspace -- -D clippy::disallowed_methods` の1つであること。
- `journal/clippy.toml` が4つのメソッドを持つこと。
- フックが残す journal の段の一覧（clippy の行だけ、新しいコマンドに変えた）。

## 走らせていない

- 全ケース表（頼まれていない）。
- Windows、macOS、シェルのジョブ。
