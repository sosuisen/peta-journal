# audit: which tests catch a broken rule

The audit of #1644, made repeatable (#1663, step 1). Each patch here breaks one rule of ADR 104
in one shell, in its real screen code. The script applies one patch at a time, runs the CI of
the shell's job, and tells which tests failed. A rule that no test catches is a hole. After a
fix or a new test, the same script measures again.

| rule | ADR 104 | the patch breaks it so |
|---|---|---|
| R1 | decision 1: overwrite the field only when `told` has the last number and no IME composition | always overwrite |
| R2 | decision 1: forget the numbers of the items gone from the rows | keep them |
| R3 | decision 2: answer `FocusEditor` after the field takes the keyboard | answer before the field takes it |
| R4 | decision 3: put the given-back keys in, then answer | answer, then put the keys in |
| R5 | decision 3, 3a: do not hold again the keys the core gave back | replay them through the holding |
| R6 | decision 3: hold the keys typed while `keyRelayHolding` | put them into the field |

## Use

From anywhere in the repository, with `gh` logged in:

```
client/tools/shell-check/audit/audit.sh stickies-win 3 <out-dir>          # every patch
client/tools/shell-check/audit/audit.sh stickies-win 3 <out-dir> R1 R3    # some of them
```

- It also runs `none`: the same commit with no patch. A test that fails in `none` fails now and
  then without any break (such as the Keep on top shape of #1301). Read the failure messages in
  `<out-dir>/<patch>.txt` before you count a failure for a patch.
- Each patch gets a throwaway branch `audit/<shell>/<patch>-<commit>`, pushed to `origin`. The
  CI runs on each branch `<runs>` times, one run after another; the branches run side by side.
  Nothing in `ci.yml` or `scripts/checks.mjs` changes: the script uses the `workflow_dispatch`
  inputs that run only one machine.
- `<out-dir>/table.md` has one line per patch: the failed tests, with the number of runs each
  failed in, and the failed steps.
- Delete the branches afterwards: `git push origin --delete audit/<shell>/<patch>-<commit> ...`.
- A rule that a test catches only now and then (R1 in #1644) needs more runs. 3 runs is the
  number the 2026-12-04 table used.

## Another shell

1. Break each rule in the shell's screen code, one commit per rule, on the commit to measure.
   Save each as `audit/<shell>/<rule>.patch` with `git diff > ...`. Lines before `diff --git`
   are comments: write there which rule it breaks.
2. Add a `case` for the shell in `audit.sh`: the name of its CI job and the `ci.yml` inputs that
   run only its machine.
3. When the code under a patch changes, `git apply --check` fails: break the same rule again in
   the new code, and save the new patch.

The patches break the shell, not the shared parts (`FocusOrders`, `ToldBodies`): the unit tests
and the race examples run only those parts, so they cannot catch these breaks (#1644).
