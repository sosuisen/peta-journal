#!/usr/bin/env bash
# Installs the emacs snap, and the snaps that it needs, from the files in $SNAPS (#1471). The
# files are kept in the cache of the CI, so a run needs the snap store only when the cache of
# this week is not there yet. Then the files are downloaded again, and the step after this one
# saves them. When the store does not answer, the files of an older cache are installed, with a
# warning. With no store and no cache, Emacs cannot be had, and this fails.
#
# $SNAPS: the folder of the files, restored from the cache or empty
# $HIT: "true" when the cache of this week was restored
# $MATCHED: the key of the cache that was restored, if any
set -euo pipefail

# The snaps, in the order that they are installed. snapd is not a snap on the runner yet: the
# first `snap install` from the store downloads it. The base of emacs is read from its snap
# below. Each is a pair of files, <name>.snap and <name>.assert
order() {
  printf '%s\n' snapd "$1" emacs
}

# Downloads one snap, and its assertions, into the current folder, unless a try before did. A
# store that does not answer can hang, so each download has a limit of time. A download that was
# stopped can leave a part of the snap beside its assertions, which `snap ack` takes and `snap
# install` refuses ("cannot find signatures with metadata", 2026-12-01). So the files get their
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

# Tries the download again, with a pause of 30 seconds, until 10 minutes have passed. A store that
# resets the connections often gives one snap in a try and fails the next (2026-12-01), and each
# try keeps the snaps of the tries before. No try starts after 10 minutes, so that the job ends
# within its limit of time (30 minutes for emacs-e2e)
download_with_tries() {
  rm -rf "$1"
  while true; do
    if download "$1"; then return 0; fi
    if [ $((SECONDS + 30)) -gt 600 ]; then return 1; fi
    echo "the snap store did not answer; trying again in 30 seconds"
    sleep 30
  done
}

# Installs the snaps of the folder $1, in their order. A snap that the runner has already is
# kept as it is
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

# TEMPORARY, to be reverted (#1471): simulates a snap store that does not answer
echo "0.0.0.0 api.snapcraft.io dashboard.snapcraft.io storage.snapcraftcontent.com" | sudo tee -a /etc/hosts
sudo iptables -I OUTPUT -d 185.125.188.0/22 -j REJECT
sudo ip6tables -I OUTPUT -d 2620:2d:4000::/44 -j REJECT
if timeout 60 snap info hello-world > /dev/null; then echo "the simulation does not block the store"; exit 1; fi
echo "the store is blocked"
fresh="$RUNNER_TEMP/emacs-snap-fresh"
if [ "$HIT" = true ]; then
  echo "The snaps come from the cache of this week ($MATCHED)"
  install_from "$SNAPS"
elif download_with_tries "$fresh"; then
  echo "The snaps come from the snap store"
  rm -rf "$SNAPS"
  mv "$fresh" "$SNAPS"
  install_from "$SNAPS"
  echo "fresh=true" >> "$GITHUB_OUTPUT"
elif [ -f "$SNAPS/order" ]; then
  echo "::warning title=Emacs from an older cache::The snap store did not answer. Emacs comes from the snaps of an older cache ($MATCHED)"
  install_from "$SNAPS"
else
  echo "::error title=No Emacs::The snap store did not answer, and no cache holds the snaps of Emacs"
  exit 1
fi
