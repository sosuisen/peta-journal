"""Counts the lines that the whole table of tests/it/sync_matrix.rs prints (ADR 105).

Usage, from journal:

    JOURNAL_TEST_MATRIX_PRINT=1 cargo test -p journal-core --test it sync_matrix -- \
        --ignored --nocapture | python3 -I scripts/sync-matrix-summary.py

JOURNAL_TEST_MATRIX_SKEWS=660000,7200000 gives other skews than those of the table, in
milliseconds. To compare two versions of the code, run the same sync_matrix.rs on both and
hold the two summaries side by side.

The columns are found by the names in the line `H` that the table prints first.

For each skew it prints: the runs, the lost texts (what a change wrote into an item or a card
and no device holds in the end), how many of them a `.conflict` file holds, the `.conflict`
files, the runs with one, and the runs in which a device kept a copy of its own page
(`.conflict-local-`) though no text was lost.
"""

import re
import sys
from collections import Counter

lines = [line.rstrip("\n").split("\t") for line in sys.stdin]
headers = [row[1:] for row in lines if row[0] == "H"]
if not headers:
    sys.exit("no line H with the names of the columns: is this the output of sync_matrix?")
names = headers[0]
needed = ["pair", "order", "second", "arrival", "skew", "written_first"]
needed += ["backups_a", "backups_b", "lost", "local_backups"]
missing = [name for name in needed if name not in names]
if missing:
    sys.exit(f"the line H has no column {missing}: it has {names}")

counts = {}
seen = set()
for row in lines:
    if row[0] != "R":
        continue
    if len(row) - 1 != len(names):
        sys.exit(f"a line R has {len(row) - 1} columns, the line H has {len(names)}")
    col = dict(zip(names, row[1:]))
    case = tuple(col[name] for name in needed[:6])
    if case in seen:
        continue
    seen.add(case)
    count = counts.setdefault(int(col["skew"]), Counter())
    kept = re.findall(r"\(\"[^\"]*\", (true|false)\)", col["lost"])
    files = int(col["backups_a"]) + int(col["backups_b"])
    count["runs"] += 1
    count["lost texts"] += len(kept)
    count["lost texts in a .conflict file"] += kept.count("true")
    count["lost texts in no .conflict file"] += kept.count("false")
    count["runs with a lost text in no .conflict file"] += "false" in kept
    count[".conflict files"] += files
    count["runs with a .conflict file"] += files > 0
    count["runs with a copy of the own page and no lost text"] += (
        int(col["local_backups"]) > 0 and not kept
    )

for skew in sorted(counts):
    print(f"skew {skew} ms")
    for name, number in counts[skew].items():
        print(f"  {number:5} {name}")
