#!/bin/sh
# Packs the core for Android: the class that calls it, as Kotlin, and the core as a library for
# each kind of device, into dist/android of this crate, as boltffi.toml says. The publish stage of
# the job client-shell-embedded-android in scripts/checks.mjs runs it (ADR 101). It needs
# ANDROID_NDK_HOME and libclang.
#
# The core is built for both kinds of device, as boltffi.toml says. PETA_ANDROID_ABIS builds only
# the kinds that it names, as boltffi names them (arm64, x86_64), separated by spaces. The CI sets
# it to the kind of its emulator: each kind takes minutes.
set -eu
cd "$(dirname "$0")"

# The extension functions run on QuickJS (ADR 122). rquickjs has no ready bindings for Android,
# so its build makes them with libclang, which must find the headers of the NDK: those of the C
# library in the sysroot, and those of the compiler, such as stdbool.h. A machine whose
# libclang is not found by itself sets LIBCLANG_PATH (BUILD.md).
if [ -z "${BINDGEN_EXTRA_CLANG_ARGS:-}" ]; then
    for prebuilt in "$ANDROID_NDK_HOME"/toolchains/llvm/prebuilt/*; do
        for headers in "$prebuilt"/lib/clang/*/include; do
            export BINDGEN_EXTRA_CLANG_ARGS="--sysroot=$prebuilt/sysroot -isystem $headers"
        done
    done
fi

overlay=""
if [ -n "${PETA_ANDROID_ABIS:-}" ]; then
    overlay=$(mktemp)
    trap 'rm -f "$overlay"' EXIT
    list=$(printf '"%s", ' $PETA_ANDROID_ABIS)
    printf '[targets.android]\narchitectures = [%s]\n' "${list%, }" >"$overlay"
fi
boltffi pack android --release ${overlay:+--overlay "$overlay"}
