"""Counts the lines that the whole table of tests/it/sync_matrix.rs prints (ADR 105).

Usage, from journal:

    JOURNAL_TEST_MATRIX_PRINT=1 cargo test -p journal-core --test it sync_matrix -- \
        --ignored --nocapture | python3 -I scripts/sync-matrix-summary.py

JOURNAL_TEST_MATRIX_SKEWS=660000,7200000 gives other skews than those of the table, in
milliseconds. To compare two versions of the code, run the same sync_matrix.rs on both and
hold the two summaries side by side.

For each skew it prints: the runs, the lost texts (what a change wrote into an item or a card
and no device holds in the end), how many of them a `.conflict` file holds, the `.conflict`
files, the runs with one, and the runs in which a device kept a copy of its own page
(`.conflict-local-`) though no text was lost.
"""

import re
import sys
from collections import Counter

counts = {}
seen = set()
for line in sys.stdin:
    if not line.startswith("R\t"):
        continue
    row = line.rstrip("\n").split("\t")
    case = tuple(row[1:7])
    if case in seen:
        continue
    seen.add(case)
    count = counts.setdefault(int(row[5]), Counter())
    kept = re.findall(r"\(\"[^\"]*\", (true|false)\)", row[15])
    files = int(row[9]) + int(row[10])
    count["runs"] += 1
    count["lost texts"] += len(kept)
    count["lost texts in a .conflict file"] += kept.count("true")
    count["lost texts in no .conflict file"] += kept.count("false")
    count["runs with a lost text in no .conflict file"] += "false" in kept
    count[".conflict files"] += files
    count["runs with a .conflict file"] += files > 0
    count["runs with a copy of the own page and no lost text"] += int(row[16]) > 0 and not kept

for skew in sorted(counts):
    print(f"skew {skew} ms")
    for name, number in counts[skew].items():
        print(f"  {number:5} {name}")
