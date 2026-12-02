# Packs the core for the Windows shell: the C# that calls it and the core as a library for
# win-x64 (PetaCore), with its NuGet package, into dist/csharp of this crate, as boltffi.toml says.
# The publish stage of the job client-shell-http-csharp in scripts/checks.mjs runs it, on Windows
# (ADR 101).
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot

if (Test-Path 'dist/csharp') { Remove-Item 'dist/csharp' -Recurse -Force }

# The app is built for win-x64 only, and BoltFFI packs only for x86_64. On an ARM64 PC the
# default Rust is aarch64, so the x64 Rust of the version in rust-toolchain.toml builds here,
# under emulation. A RUSTUP_TOOLCHAIN that is set already is kept. This script runs in a process
# of its own, so the toolchain and the path of the caller do not change
$arm64 = [System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture -eq 'Arm64'
if ($arm64 -and -not $env:RUSTUP_TOOLCHAIN) {
    $toml = Get-Content (Join-Path $PSScriptRoot '../../../rust-toolchain.toml') -Raw
    if ($toml -notmatch '(?m)^channel = "([^"]+)"') { throw 'rust-toolchain.toml has no channel' }
    $env:RUSTUP_TOOLCHAIN = "$($Matches[1])-x86_64-pc-windows-msvc"
    Write-Host "ARM64: the Rust of $env:RUSTUP_TOOLCHAIN builds the core"
}

# BoltFFI looks for the linker that .cargo/config.toml names. It is part of the Rust toolchain,
# and cargo finds it there, but it is not on the path
$linker = Join-Path (rustc --print sysroot) 'lib/rustlib/x86_64-pc-windows-msvc/bin'
$env:PATH = "$linker;$env:PATH"

boltffi pack csharp --release
exit $LASTEXITCODE
