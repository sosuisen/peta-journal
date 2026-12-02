#!/usr/bin/env bash
# Installs the emacs snap (#1471, #1476). It runs twice in the action:
#
# `install.sh store` installs emacs from the snap store, and says in the output `installed`
# whether it did. It never fails: a store that does not answer, or that fails partway, leaves the
# install to the files of the cache. The install from the store took 11 to 27 seconds; the one
# from the cache took about 2 minutes, most of it in "Waiting for automatic snapd restart...".
#
# `install.sh cache` runs after the cache step. When the store gave emacs, it downloads the snaps
# for the cache of this week, on main only, when that cache is not there yet. When the store did
# not, it installs the snaps from the files in $SNAPS, with a warning. With no store and no cache,
# Emacs cannot be had, and it fails.
#
# $SNAPS: the folder of the files, restored from the cache or empty
# $STORE: "true" when the store gave emacs
# $HIT: "true" when the cache of this week is there
# $MATCHED: the key of the cache that was restored, if any
# $REFRESH: "true" in a run that keeps the cache of this week fresh (main)
set -euo pipefail

# Asks the store, and installs emacs from it. The store has 10 seconds to answer: on 2026-12-01 it
# did not answer for half an hour. snap retries a question that fails at once, as snapd can be
# restarting when the job starts ("daemon is stopping to wait for socket activation"). The whole
# install has 120 seconds, well above the 11 to 27 seconds that it takes. A store that resets the
# connection partway (2026-12-01) fails the change. A change that ran out of time is aborted, and
# snapd undoes it, so that the files of the cache can be installed after it
from_store() {
  # Temporary, to be reverted: the client job sees a store that does not answer, and emacs-e2e an
  # install that runs out of time
  if [ "$GITHUB_JOB" = rust ]; then echo "10.255.255.1 api.snapcraft.io" | sudo tee -a /etc/hosts; fi
  if [ "$GITHUB_JOB" = emacs-e2e ]; then
    change=$(sudo snap install emacs --classic --no-wait) || return 1
    timeout 2 snap watch "$change" || {
      echo "::warning title=Emacs not from the store::The install from the snap store failed or took over 120 seconds"
      sudo snap abort "$change" || true
      timeout 60 snap watch "$change" || true
      return 1
    }
  fi
  if ! timeout 10 bash -c 'until snap info emacs > /dev/null; do sleep 1; done'; then
    echo "::warning title=No snap store::The snap store did not answer in 10 seconds"
    return 1
  fi
  local change
  change=$(sudo snap install emacs --classic --no-wait) || return 1
  if timeout 120 snap watch "$change"; then return 0; fi
  echo "::warning title=Emacs not from the store::The install from the snap store failed or took over 120 seconds"
  sudo snap abort "$change" || true
  timeout 60 snap watch "$change" || true
  return 1
}

# The snaps, in the order that they are installed. snapd is not a snap on most images of the
# runner, and the deb snapd installs the snapd snap from the store before emacs ("cannot install
# system snap snapd" without a store, #1476). So it is kept in the cache too. The base of emacs
# is read from its snap below. Each is a pair of files, <name>.snap and <name>.assert
order() {
  printf '%s\n' snapd "$1" emacs
}

# Downloads one snap, and its assertions, into the current folder, unless a try before did. A
# store that does not answer can hang, so each download has a limit of time. A download that was
# stopped can leave files that are not whole: on 2026-12-01 the next try took them as done, and
# `snap install` refused them ("cannot find signatures with metadata"). So the files get their
# names only when the download ended well. The three snaps take about 550 MB; the store gave them
# in about 30 seconds to the runner on a good day
fetch() {
  [ -f "$1.assert" ] || {
    rm -f "part-$1".* &&
      timeout 180 snap download --basename="part-$1" "$1" &&
      mv "part-$1.snap" "$1.snap" &&
      mv "part-$1.assert" "$1.assert"
  }
}

# Downloads all the snaps into the folder $1. Fails when the store does not answer. It is called
# in the condition of an `if`, where bash ignores `set -e`, so each command is joined with &&
download() {
  mkdir -p "$1" && (
    cd "$1" &&
      fetch emacs &&
      base=$(unsquashfs -cat emacs.snap meta/snap.yaml | sed -n 's/^base: *//p') &&
      { [ -n "$base" ] || { echo "the emacs snap names no base" >&2 && false; }; } &&
      fetch snapd &&
      fetch "$base" &&
      order "$base" > order
  )
}

# Tries the download again, with a pause of 30 seconds, until 5 minutes have passed. A store that
# resets the connections often gives one snap in a try and fails the next (2026-12-01), and each
# try keeps the snaps of the tries before
download_with_tries() {
  rm -rf "$1"
  local start=$SECONDS
  while true; do
    if download "$1"; then return 0; fi
    if [ $((SECONDS - start + 30)) -gt 300 ]; then return 1; fi
    echo "the snap store did not answer; trying again in 30 seconds"
    sleep 30
  done
}

# Installs the snaps of the folder $1, in their order. A snap that the runner has already, such
# as one that the store gave before it failed, is kept as it is
install_from() {
  while read -r name; do
    if snap list "$name" > /dev/null 2>&1; then
      echo "$name is installed already"
      continue
    fi
    sudo snap ack "$1/$name.assert"
    if [ "$name" = emacs ]; then
      sudo snap install "$1/$name.snap" --classic
    else
      sudo snap install "$1/$name.snap"
    fi
  done < "$1/order"
  snap list
}

case "$1" in
  store)
    if from_store; then
      echo "Emacs comes from the snap store"
      echo "installed=true" >> "$GITHUB_OUTPUT"
    fi
    ;;
  cache)
    fresh="$RUNNER_TEMP/emacs-snap-fresh"
    if [ "$STORE" = true ]; then
      if [ "$REFRESH" = true ] && [ "$HIT" != true ]; then
        if download_with_tries "$fresh"; then
          echo "The snaps of this week are downloaded for the cache"
          rm -rf "$SNAPS"
          mv "$fresh" "$SNAPS"
          echo "fresh=true" >> "$GITHUB_OUTPUT"
        else
          echo "::warning title=Old Emacs cache::The snaps for the cache of this week could not be downloaded"
        fi
      fi
    elif [ -f "$SNAPS/order" ]; then
      echo "::warning title=Emacs from the cache::The snap store did not give Emacs. It comes from the snaps of the cache ($MATCHED)"
      install_from "$SNAPS"
    else
      echo "::error title=No Emacs::The snap store did not give Emacs, and no cache holds its snaps"
      exit 1
    fi
    ;;
  *)
    echo "usage: install.sh store|cache" >&2
    exit 2
    ;;
esac
