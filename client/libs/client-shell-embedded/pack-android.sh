#!/bin/sh
# Packs the core for Android: the class that calls it, as Kotlin, and the core as a library for
# each kind of device, into the dist/ of the Android bridge, as boltffi.toml says. The publish
# stage of the job client-native-bridge-android in scripts/checks.mjs runs it (ADR 101). It needs
# ANDROID_NDK_HOME.
#
# The core is built for both kinds of device, as boltffi.toml says. PETA_ANDROID_ABIS builds only
# the kinds that it names, as boltffi names them (arm64, x86_64), separated by spaces. The CI sets
# it to the kind of its emulator: each kind takes minutes.
set -eu
cd "$(dirname "$0")"

overlay=""
if [ -n "${PETA_ANDROID_ABIS:-}" ]; then
    overlay=$(mktemp)
    trap 'rm -f "$overlay"' EXIT
    list=$(printf '"%s", ' $PETA_ANDROID_ABIS)
    printf '[targets.android]\narchitectures = [%s]\n' "${list%, }" >"$overlay"
fi
boltffi pack android --release ${overlay:+--overlay "$overlay"}
