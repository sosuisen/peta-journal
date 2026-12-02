#!/bin/sh
# Packs the core for iOS: the Swift that calls it and the core as an xcframework for a device, for
# the simulator and for the Mac, into dist/apple/PetaCore of this crate, as boltffi.toml says. The
# publish stage of the job client-shell-embedded-apple in scripts/checks.mjs runs it, on macOS
# (ADR 101).
set -eu
cd "$(dirname "$0")"

# The oldest systems the app runs on, as in Package.swift of outliner-ios. Rust builds for iOS 10
# by default, and the C code of SQLite and zstd then asks for what only iOS 13 and later have
# (`___chkstk_darwin`): the library for a device does not link
IPHONEOS_DEPLOYMENT_TARGET=17.0 MACOSX_DEPLOYMENT_TARGET=14.0 boltffi pack apple --release
