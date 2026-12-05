#!/usr/bin/env bash
# Breaks the rules of ADR 104 in a shell one at a time, and tells which tests catch each break
# (#1644, #1663), on this machine rather than in the CI (audit.sh). For each patch in
# audit/<shell>/, and once with no patch ("none", to see the tests that fail now and then without
# any break), this script:
#   1. applies the patch to the working tree, and builds the tests;
#   2. runs all the tests of the shell <runs> times;
#   3. runs each test that failed once more alone, to tell a failure of the break from one that
#      comes now and then;
#   4. takes the patch out again (also when it is stopped).
# It writes the same files as audit.sh: <out-dir>/<patch>.txt with each run and the failure
# messages, and <out-dir>/table.md with one line per patch.
#
# Usage, from anywhere in the worktree to measure, once the shell builds there:
#   client/tools/shell-check/audit/audit-local.sh <shell> <runs> <out-dir> [patch ...]
#   client/tools/shell-check/audit/audit-local.sh stickies-mac 3 /tmp/audit          # all
#   client/tools/shell-check/audit/audit-local.sh stickies-mac 3 /tmp/audit none R1  # some
#   client/tools/shell-check/audit/audit-local.sh stickies-mac table /tmp/audit      # table only
# Without patch names it runs none and every patch. A run of all the tests of stickies-mac takes
# about 1.5 minutes: name a few patches at a time to keep each call short. The table is written
# from all the files in <out-dir>, so the calls add up.
#
# A new shell: put its patches in audit/<shell>/ and add a case below: the folder to run in, the
# command that builds the tests, the command that runs them (with an optional filter), and how a
# failed test and its message read in the output.
set -euo pipefail

shell=${1:?shell}; runs=${2:?runs}; out=${3:?out-dir}; shift 3
here=$(cd "$(dirname "$0")" && pwd)
root=$(git rev-parse --show-toplevel)

case "$shell" in
  stickies-mac)
    dir="$root/client/apps/native-app/stickies-mac"
    server="$root/journal/target/debug/journal-server"
    build() { swift build --build-tests; }
    # Runs all the tests, or those that the filter names, but those that the skip names
    run_tests() { PETA_E2E_SERVER="$server" swift test --skip-build ${1:+--filter "$1"} ${2:+--skip "$2"}; }
    # The lines of a failure: "<file>:<line>: error: -[<Target>.<Class> <test>] : <message>"
    failures() { grep -E "error: -\[[A-Za-z0-9_]+\.[A-Za-z0-9_]+ [A-Za-z0-9_]+\]" | sort -u || true; }
    name_of() { sed -E 's/.*error: -\[[A-Za-z0-9_]+\.([A-Za-z0-9_]+) ([A-Za-z0-9_]+)\].*/\1\/\2/'; }
    message_of() { sed -E 's/.*error: -\[[^]]*\] : //' | cut -c1-300; }
    # A test that stopped the process (a fatal error): the tests after it did not run. Prints
    # it as a line of a failure, or nothing
    crash() {
      local log; log=$(cat)
      grep -q "Fatal error" <<< "$log" || return 0
      local last; last=$(grep -oE "Test Case '-\[[A-Za-z0-9_]+\.[A-Za-z0-9_]+ [A-Za-z0-9_]+\]' started" <<< "$log" | tail -1 | sed -E "s/Test Case '(.*)' started/\1/")
      echo "crash: error: $last : crashed: $(grep -m1 "Fatal error" <<< "$log" | sed 's/.*Fatal error: //' | cut -c1-200)"
    }
    # The skip pattern of a failed test
    skip_of() { echo "$1"; }
    if [ ! -x "$server" ]; then
      echo "build the server first: (cd journal && cargo build -p journal-server)" >&2; exit 2
    fi ;;
  *) echo "no local run is known for $shell" >&2; exit 2 ;;
esac

names=("$@")
if [ ${#names[@]} -eq 0 ]; then
  names=(none)
  for p in "$here/$shell"/*.patch; do names+=("$(basename "$p" .patch)"); done
fi
mkdir -p "$out"
base=$(git rev-parse --short HEAD)

applied=""
take_out() {
  if [ -n "$applied" ]; then git -C "$root" apply -R "$applied"; applied=""; fi
}
trap take_out EXIT INT TERM

measure() {
  local name=$1 file="$out/$1.txt" log i line test
  if [ -n "$(git -C "$root" status --porcelain -- "$dir/Sources")" ]; then
    echo "the sources of $shell have changes: commit or undo them first" >&2; exit 2
  fi
  if [ "$name" != none ]; then
    git -C "$root" apply "$here/$shell/$name.patch"
    applied="$here/$shell/$name.patch"
  fi
  echo "$name on $base" > "$file"
  log=$(mktemp)
  if ! (cd "$dir" && build) > "$log" 2>&1; then
    echo "run 1: build failed" >> "$file"
    grep -E "error:" "$log" | head -5 | sed 's/^/  /' >> "$file" || true
    take_out; return
  fi
  local failed=()
  for i in $(seq 1 "$runs"); do
    local found="" skip="" crashed parts=0 result=yes
    # A test that stops the process is a failure: run the tests again without it, until none
    # stops it
    while :; do
      (cd "$dir" && run_tests "" "$skip") > "$log" 2>&1 || true
      found+=$(failures < "$log")$'\n'
      crashed=$(crash < "$log")
      if [ -z "$crashed" ]; then
        grep -qE "Executed [0-9]+ tests?, with" "$log" || result=no
        break
      fi
      found+="$crashed"$'\n'
      skip="${skip:+$skip|}$(skip_of "$(name_of <<< "$crashed")")"
      parts=$((parts + 1))
      if [ "$parts" -ge 10 ]; then result=no; break; fi
    done
    found=$(grep -v '^$' <<< "$found" || true)
    if [ "$result" = no ] && [ -z "$found" ]; then
      echo "run $i: no result" >> "$file"; tail -3 "$log" | sed 's/^/  /' >> "$file"; continue
    fi
    echo "run $i: $( [ -z "$found" ] && echo passed || echo failed)" >> "$file"
    # One line per test and run: the first message of the test
    local seen=" "
    while IFS= read -r line; do
      [ -z "$line" ] && continue
      test=$(name_of <<< "$line")
      case "$seen" in *" $test "*) continue ;; esac
      seen="$seen$test "
      echo "  failed $test: $(message_of <<< "$line")" >> "$file"
      failed+=("$test")
    done <<< "$found"
  done
  # Each test that failed, once more alone
  for test in $(printf '%s\n' ${failed[@]+"${failed[@]}"} | sort -u); do
    (cd "$dir" && run_tests "$test") > "$log" 2>&1 || true
    if [ -n "$(failures < "$log")$(crash < "$log")" ]; then
      echo "  alone failed $test" >> "$file"
    else
      echo "  alone passed $test" >> "$file"
    fi
  done
  rm -f "$log"
  take_out
}

if [ "$runs" != table ]; then
  for name in "${names[@]}"; do measure "$name"; done
fi

{
  echo "| patch | runs | failed tests (runs they failed in; alone: failed again or passed) |"
  echo "|---|---|---|"
  for file in "$out"/none.txt "$out"/R*.txt; do
    [ -f "$file" ] || continue
    name=$(basename "$file" .txt)
    done_runs=$(grep -cE "^run [0-9]+: (passed|failed)" "$file" || true)
    failed=$( (grep -oE "^  failed [A-Za-z0-9_/]+" "$file" || true) | awk '{print $2}' | sort | uniq -c |
      while read -r count test; do
        alone=$(grep -oE "^  alone (failed|passed) $test\$" "$file" | awk '{print $2}' || true)
        printf '%s (%s; alone: %s)\n' "$test" "$count" "${alone:--}"
      done | paste -sd $'\x1f' - | sed $'s/\x1f/, /g')
    other=$( (grep -E "^run [0-9]+: (build failed|no result)" "$file" || true) | sed 's/^run [0-9]*: //' | sort -u | paste -sd ',' -)
    echo "| $name | $done_runs | ${failed:-${other:-none}} |"
  done
} > "$out/table.md"
cat "$out/table.md"
