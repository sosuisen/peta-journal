# Runs the screen tests that a filter picks, many times, each time in a new process, and counts
# the runs that failed: a test that fails now and then in the CI can be measured where it fails.
# The CI runs it by hand only (the repeat input of workflow_dispatch), after the checks of
# stickies-win built the tests and the journal server.
#   pwsh -NoProfile -File repeat.ps1 -Filter "FullyQualifiedName~Keep_on_top" -Times 100 [-Covered]
# -Covered runs each under coverlet, as the Coverage target of the CI does: the measured code is
# slower then.
param(
    [Parameter(Mandatory)] [string] $Filter,
    [int] $Times = 100,
    [switch] $Covered
)
$ErrorActionPreference = 'Stop'
$here = $PSScriptRoot
# The tests with the journal server are skipped without it, as the checks of stickies-win give it
if (-not $env:PETA_E2E_SERVER) {
    $env:PETA_E2E_SERVER = (Resolve-Path "$here/../../../../journal/target/debug/journal-server.exe").Path
}
$tests = Get-ChildItem "$here/PetaScreens.Tests/bin/Debug/*/win-x64/PetaScreens.Tests.exe" | Select-Object -First 1
if (-not $tests) { throw 'The screen tests are not built: run the checks of stickies-win first' }
$dll = [IO.Path]::ChangeExtension($tests.FullName, '.dll')
$probe = Join-Path ([IO.Path]::GetTempPath()) 'hover-probe.txt'
# Every hover is written down, also those heard: what differs in those not heard shows then
$env:HOVER_PROBE_ALL = '1'
Remove-Item $probe -ErrorAction SilentlyContinue
$failed = 0
Push-Location $here
try {
    for ($n = 1; $n -le $Times; $n++) {
        if ($Covered) {
            $out = & dotnet coverlet $dll --target $tests.FullName --targetargs "--filter `"$Filter`"" --include '[PetaBorder]*' --include '[PetaScreens]*' --format json --output "$env:TEMP/repeat-coverage/" 2>&1
        } else {
            $out = & $tests.FullName --filter $Filter 2>&1
        }
        $ran = $LASTEXITCODE
        if ($n -eq 1) { $out | Select-Object -Last 12 | ForEach-Object { Write-Host "  run 1: $_" } }
        # Why: a run that skipped the tests, or found none, measures nothing
        if ($out -match '(total|合計):\s*0\b' -or $out -match '(skipped|スキップ\S*):\s*[1-9]') {
            $out | Select-Object -Last 15 | ForEach-Object { Write-Host "  $_" }
            throw "run $n ran no test, or skipped one"
        }
        if ($ran -ne 0) {
            $failed++
            Write-Host "run $n FAILED"
            $out | Select-String -Pattern 'failed |never happened|PROBE|Assertion|heard|place=|timeline=' | ForEach-Object { Write-Host "  $($_.Line)" }
        }
    }
} finally {
    Pop-Location
}
$hovers = if (Test-Path $probe) { @(Get-Content $probe) } else { @() }
$lost = @($hovers | Where-Object { $_ -match 'heard=False' })
if (Test-Path $probe) { Copy-Item $probe "$here/hover-probe.txt" }
Write-Host "runs=$Times failed=$failed hovers=$($hovers.Count) not heard=$($lost.Count)"
$lost | ForEach-Object { Write-Host "  $_" }
if ($failed -gt 0) { exit 1 }
