# audit of stickies-mac

The patches here break the rules R1 to R6 of ADR 104 in the screen code of stickies-mac
(`Sources/PetaBorder/Shell.swift`, `Sources/PetaScreens/ItemText.swift`), one rule each, as the
patches of `../stickies-win/` do for stickies-win (#1644, #1663). The rules are in `../README.md`
on the branch of stickies-win, and in #1644.

stickies-mac is measured on a Mac, not in the CI: its screen tests run there, and a run of all
its tests takes about 1.5 minutes. `../audit-local.sh` applies each patch to the working tree,
runs all the tests of stickies-mac `<runs>` times, runs each test that failed once more alone,
and takes the patch out. It writes the same `table.md` as `../audit.sh`.

```
# once: the dist of the bridges and generated/PetaCore (README of stickies-mac), and the server
(cd journal && cargo build -p journal-server)
client/tools/shell-check/audit/audit-local.sh stickies-mac 3 <out-dir> none R1   # about 9 minutes
client/tools/shell-check/audit/audit-local.sh stickies-mac 3 <out-dir> R2 R3
client/tools/shell-check/audit/audit-local.sh stickies-mac table <out-dir>       # the table again
```

- Commit or undo any change of the sources first: the script stops when they have changes.
- A test that fails in `none` fails now and then without any break. One that fails for a patch
  and passes alone may be such a test too: read its message in `<out-dir>/<patch>.txt`.
- When the code under a patch changes, `git apply --check` fails: break the same rule again in
  the new code, and save the new patch with `git diff`. The lines before `diff --git` say which
  rule it breaks and how.
- R4 and R5 change the same lines: apply one at a time.
