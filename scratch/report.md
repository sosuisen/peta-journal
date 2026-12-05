2026-12-05 (UTC) — scan order, steps A to C. Stopped after C as told: 5 rows are worse than main on ext4. D and E not started.

Branch `fix/scan-takes-the-page-file-before-its-copies`, pushed once: da5f67f25 (66144e951 + merge of main a2f15d0ac + one test commit). No PR opened.

## A. Branch brought to main, scan read again

- Merge of main a2f15d0ac, one conflict in `reconcile_service.rs` (both sides kept: `in_scan_order` and `Gone`). Commit 2d99c344f.
- There is one scan only: `do_scan` (reconcile_service.rs). Every path ends there:
  - server start and the watcher's request: `scan_async` (state.rs:219, `run_requested_scan`)
  - the `scan` API: `scan()` (rest/sync.rs:70), also page_files.rs:35 and asset_names.rs:106
  - the phone: `client-shell-embedded` lib.rs:222 calls `core.reconcile.scan()`
  So `in_scan_order` is applied on every scan path. The watcher takes single files as they come (not a scan).
- Other things in `do_scan` that depend on an order:
  1. The sort is done per top folder (`docs`, then `journals`). A copy is merged by the path of its page, which is in the same top folder, so this is fine.
  2. `take_in_definitions` reads `settings/` in `read_dir` order (not sorted). The merge is key by key by date, so I expect no effect, but I did not test it.
  3. Files gone (`states.values()`, a BTreeMap) and pages without a file (`find_all`) do not come from `read_dir`.
  4. **The order between the files of two pages matters** (found in C, below). The sort fixes it by name; it does not make it right.

## B. Test at the root

- New seam under the existing feature `test-hooks`: `MarkdownReconcileService::list_files_as(order)`, applied right after `walk_files`, before `in_scan_order`.
- New test `item_merge::a_scan_gives_the_same_result_in_whatever_order_the_folder_lists_its_files`: the folder of A holds the version of B that won and A's own version as a conflicted copy; one scan with the files listed by name, one with them listed backwards.
  - Red without the sort call: `left: (["from B", "x", "y"], true)`, `right: (["from A", "from B", "x", "y"], false)` (copy first: the copy waits and stays).
  - Green with it. The unit test `a_scan_takes_the_files_of_pages_before_their_conflicted_copies` is unchanged and green.
- Branch: fmt ok, clippy (`-D clippy::disallowed_methods`) ok, `cargo test --workspace` green (with setpriv), `--no-default-features` green except the 4 known `writing_files` tests that fail as root.

## C. Matrix, all 8 parts, 1640 rows, main a2f15d0ac vs branch, each on tmpfs (/dev/shm) and on ext4 (/tmp)

| | tmpfs | ext4 |
|---|---|---|
| main | 8 parts pass | **parts 3 and 4 fail** (the 5 rows below) |
| branch | 8 parts pass | 8 parts pass |

- Branch tmpfs vs branch ext4: **0 rows differ** (item ids in the `refused` text left out). Main tmpfs vs main ext4: 47 rows differ.
- No expectation in `sync_matrix.rs` was changed. None needed a change.
- Rows that change, main → branch (full lists by case: `scratch/scan-order-matrix-tmpfs.txt`, `scratch/scan-order-matrix-ext4.txt`):

| change | rows on tmpfs | rows on ext4 | verdict |
|---|---|---|---|
| one `.conflict` backup fewer on one device (1→0 or 2→1), same final state, nothing lost | 215 | 180 | same (fewer needless backups) |
| `delete/delete same-item`, concurrent: a conflicted copy left in the folder 1→0 | 5 | 3 | better (stuck copy gone) |
| `body/move-to-page` and `move-to-page/body same-item`, concurrent: the edited item twice in page a (`a[x,y-E1,y-E1,z]`) → once | 5 | 0 | better |
| `move-to-page/body same-item`, ordered, all 20 rows: the edit of the second device was refused ("Item not found") → made (`b[w,y]` → `b[w,y-E2]`) | 20 | 20 | better |
| **the 5 rows below**: `a[x,y-E1,z] \| b[w,y]`, lost `[]` → `a[x,z] \| b[w,y]`, lost `[("1", false)]` | 0 | 5 | **worse than main on ext4**, same as main on tmpfs |

Devices end alike in every changed row, before and after.

### The 5 rows (the container-only rows)

- `body/move-to-page same-item`, concurrent, written first, Crossed, second ahead, skew 0 / 3000 / 300000
- `move-to-page/body same-item`, concurrent, written first, Straight, second behind, skew 3000 / 300000

| | final state | lost |
|---|---|---|
| main on tmpfs | `a[x,z] \| b[w,y]` | the edit, no `.conflict` (listed in `NOT_KEPT`) |
| main on ext4 | `a[x,y-E,z] \| b[w,y]` (item twice, ADR 110 cost 1 shape) | nothing — so the test fails: "though listed in NOT_KEPT" |
| branch, both | `a[x,z] \| b[w,y]` | the edit, no `.conflict` (as `NOT_KEPT` expects) |

So these rows pass on the branch now on both file systems, but they pass because the known loss happens everywhere. On ext4 main happened to keep the edit.

### Why: two order effects, not one (local experiment, not committed)

I ran the matrix with three other orders (env switch in a local build only):

| order | vs branch |
|---|---|
| copies first, pages by name | the 215 backups and the 5 stuck copies come back; nothing else |
| pages by name backwards (b.md before a.md), copies after | the 5 rows keep the edit (item twice, nothing lost); but the 20 ordered `move-to-page/body` rows are refused again ("Item not found"); parts 3 and 4 fail |
| both | both effects |

1. Copy after its page: only good (fewer backups, no stuck copy). This is what the fix is for.
2. The file of the page an item left (a.md) and the file of the page it went to (b.md): taken a first, the ordered edit works and the concurrent edit is lost; taken b first, the concurrent edit is kept (twice) and the ordered edit is refused. By-name order picks "a first" here only because of the names. A move from b to a would get the other result. This is a defect of taking in a move between pages file by file; the sort only makes it the same on every machine.

## Decision needed (not mine to make)

- Take the branch as it is: same result everywhere, expectations unchanged, 30 rows better, but the 5 rows lose the edit on every file system (today only where the listing order happens to be "a first", e.g. tmpfs).
- Or first fix effect 2 (e.g. take in a move between pages as one step, whatever the order), then this.

I did not change expectations and did not start D (walks) or E (#1759). Tell me whether to go on with D on this branch as it is.
