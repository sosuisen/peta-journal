#!/bin/sh
# Makes the two C# projects under generated/ from the dist/ of the bridges: the types of the
# border (csharp/PetaTypes.csproj), from client-native-bridge, and the core as a library with the
# C# that calls it (PetaCore), from client-shell-http. It builds nothing (ADR 101): after a change
# in Rust, publish them again on Windows with the jobs client-native-bridge-csharp and
# client-shell-http-csharp (README.md), then run this again. It is generate.ps1 for Git Bash.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
node "$here/border.mjs"
