#!/bin/sh
# Makes generated/ from the dist/ of the two Android bridges: the types of the border and the class
# that calls the core, as Kotlin (kotlin/), and the core as a library for each kind of device
# (jniLibs/). It builds nothing (ADR 101): after a change in Rust, run `node scripts/checks.mjs
# run client-native-bridge-android` and `client-shell-embedded-android` on Linux, then this again. It is generate.ps1 for Git Bash.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
node "$here/border.mjs"
