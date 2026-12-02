#!/bin/sh
# Makes generated/PetaCore from the dist/ of client-shell-embedded: the core with the journal
# inside, as a library for a device, for the simulator and for the Mac, with the Swift that calls
# it. The types of the border (PetaTypes) are read from the dist/ of client-native-bridge, and
# this checks that they are there. It builds nothing (ADR 101): after a change in Rust, publish
# them again on a Mac with the jobs client-native-bridge-apple and client-shell-embedded-apple
# (README.md), then run this again.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
node "$here/border.mjs"
