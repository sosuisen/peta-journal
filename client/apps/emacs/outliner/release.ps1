# Publishes the program (the release build) in dist/bin of this folder, by the publish stage of
# the outliner-emacs job (ADR 101). The mode of Emacs finds it there.
$ErrorActionPreference = 'Stop'

Push-Location $PSScriptRoot
try {
    node ../../../../scripts/checks.mjs run outliner-emacs
    exit $LASTEXITCODE
}
finally {
    Pop-Location
}
