#!/bin/sh
# Publishes the program (the release build) in dist/bin of this folder, by the publish stage of
# the outliner-emacs job (ADR 101). The mode of Emacs finds it there.
set -eu
cd "$(dirname "$0")"
exec node ../../../../scripts/checks.mjs run outliner-emacs
