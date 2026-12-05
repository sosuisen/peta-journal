#!/usr/bin/env bash
# Breaks the rules of ADR 104 in a shell one at a time, and tells which tests catch each break
# (#1644, #1663). Each patch in audit/<shell>/ breaks one rule. For each patch, and once with no
# patch ("none", to see the tests that fail now and then without any break), this script:
#   1. makes a throwaway branch audit/<shell>/<patch>-<commit> from HEAD with the patch applied,
#      and pushes it;
#   2. runs the CI of that branch <runs> times, one after another (the CI cancels a run on the
#      same branch); the branches of the patches run side by side;
#   3. writes, per run, the failed tests of the shell's job and the first lines of each failure.
# It changes no file of the repository: the patches are applied in a temporary worktree.
#
# Usage, from anywhere in the repository, with gh logged in:
#   client/tools/shell-check/audit/audit.sh <shell> <runs> <out-dir> [patch ...]
#   client/tools/shell-check/audit/audit.sh stickies-win 3 /tmp/audit          # all patches
#   client/tools/shell-check/audit/audit.sh stickies-win 3 /tmp/audit R1 R3    # some of them
# Then <out-dir>/table.md is the table: one line per patch, the failed tests with the count of
# the runs they failed in. <out-dir>/<patch>.txt has each run and the failure messages.
# `<runs>` = table only writes the table again from the files in <out-dir>.
# Delete the branches afterwards: git push origin --delete audit/<shell>/<patch>-<commit> ...
#
# A new shell: put its patches in audit/<shell>/ and add a case below with the name of its job
# in the CI and the inputs of ci.yml that run only that job's machine.
set -euo pipefail

shell=${1:?shell}; runs=${2:?runs}; out=${3:?out-dir}; shift 3
case "$shell" in
  stickies-win)
    job="client/apps/native-app/stickies-win"
    inputs=(-f linux=false -f macos=false -f windows=true) ;;
  *) echo "no CI job is known for $shell" >&2; exit 2 ;;
esac

here=$(cd "$(dirname "$0")" && pwd)
root=$(git rev-parse --show-toplevel)
repo=$(gh repo view --json nameWithOwner --jq .nameWithOwner)
base=$(git rev-parse --short HEAD)
patches=("$@")
if [ ${#patches[@]} -eq 0 ]; then
  for p in "$here/$shell"/*.patch; do patches+=("$(basename "$p" .patch)"); done
fi
patches=(none "${patches[@]}")
mkdir -p "$out"

# Makes and pushes the branch of one patch; prints its name
branch_of() {
  local name=$1 branch="audit/$shell/$1-$base" tree
  tree=$(mktemp -d)
  git -C "$root" worktree add -q --detach "$tree" HEAD
  if [ "$name" != none ]; then
    git -C "$tree" apply "$here/$shell/$name.patch"
    git -C "$tree" commit -q -am "test($shell): audit $name of #1644, not for main"
  fi
  git -C "$tree" push -q origin "HEAD:refs/heads/$branch" >&2
  git -C "$root" worktree remove --force "$tree"
  echo "$branch"
}

# Runs the CI of the branch once and appends the result of the shell's job to the file
run_once() {
  local branch=$1 file=$2 i=$3 last id jid conclusion log
  last=$(gh run list --workflow ci.yml --branch "$branch" --event workflow_dispatch --limit 1 --json databaseId --jq '.[0].databaseId // 0')
  gh workflow run ci.yml --ref "$branch" "${inputs[@]}" >/dev/null
  id=""
  for _ in $(seq 1 60); do
    sleep 10
    id=$(gh run list --workflow ci.yml --branch "$branch" --event workflow_dispatch --limit 1 --json databaseId --jq '.[0].databaseId // 0')
    [ "$id" != "$last" ] && [ "$id" != 0 ] && break
    id=""
  done
  if [ -z "$id" ]; then echo "run $i: no run appeared" >> "$file"; return; fi
  until [ "$(gh run view "$id" --json status --jq .status)" = completed ]; do sleep 60; done
  read -r jid conclusion < <(gh run view "$id" --json jobs --jq ".jobs[]|select(.name==\"$job\")|\"\(.databaseId) \(.conclusion)\"")
  {
    echo "run $i: $id $conclusion"
    if [ "$conclusion" != success ]; then
      gh run view "$id" --json jobs --jq ".jobs[]|select(.name==\"$job\")|.steps[]|select(.conclusion==\"failure\")|\"  step failed: \(.name)\""
      log=$(gh api --allow-escape-sequences "repos/$repo/actions/jobs/$jid/logs" 2>/dev/null | sed 's/\x1b\[[0-9;]*m//g; s/^[0-9T:.-]*Z //')
      # A failed test, with the first lines of its message
      echo "$log" | grep -A4 -E "^ *failed [A-Za-z0-9_]+ \(" | grep -vE "^--$|^ *(at |Stack)" | cut -c1-400 | sed 's/^/  /' || true
    fi
  } >> "$file"
}

for name in "${patches[@]}"; do
  [ "$runs" = table ] && break
  (
    branch=$(branch_of "$name")
    file="$out/$name.txt"
    echo "$name on $branch (base $base)" > "$file"
    for i in $(seq 1 "$runs"); do run_once "$branch" "$file" "$i"; done
  ) &
  sleep 5
done
wait

{
  echo "| patch | runs | failed tests (runs they failed in) |"
  echo "|---|---|---|"
  for name in "${patches[@]}"; do
    file="$out/$name.txt"
    done_runs=$(grep -c "^run [0-9]*: [0-9]" "$file" || true)
    failed=$( (grep -oE "^   *failed [A-Za-z0-9_]+" "$file" || true) | awk '{print $2}' | sort | uniq -c | awk '{printf "%s%s (%s)", sep, $2, $1; sep=", "}')
    steps=$( (grep -oE "step failed: .*" "$file" || true) | sort | uniq -c | awk '{c=$1; $1=""; printf "%s%s (%s)", sep, substr($0,2), c; sep=", "}')
    # A failed step with no failed test is a build or a check that failed: name it
    if [ -n "$failed" ]; then steps=""; fi
    echo "| $name | $done_runs | ${failed:-${steps:-none}} |"
  done
} > "$out/table.md"
cat "$out/table.md"
