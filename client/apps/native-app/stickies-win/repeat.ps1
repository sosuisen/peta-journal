# Runs the screen tests that a filter picks, many times, each time in a new process, and counts
# the runs that failed: a test that fails now and then in the CI can be measured where it fails
# (#1301). The CI runs it by hand only (the repeat input of workflow_dispatch), after the checks
# of stickies-win built the tests and the journal server.
#   pwsh -NoProfile -File repeat.ps1 -Filter "Name=<test>" -Times 100 [-Covered]
# A filter that picks every screen test: "FullyQualifiedName~PetaScreens".
# -Covered runs each under coverlet, as the Coverage target of the CI does: the measured code is
# slower then.
# It also counts the moves of the mouse that Screen.Hover tried before the element heard one:
# more than one try means that the windows missed a move.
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
$env:PETA_HOVER_TRIES = Join-Path ([IO.Path]::GetTempPath()) "hover-tries-$PID.txt"
Remove-Item $env:PETA_HOVER_TRIES -ErrorAction SilentlyContinue
$failed = 0
Push-Location $here
try {
    for ($n = 1; $n -le $Times; $n++) {
        if ($Covered) {
            $out = & dotnet coverlet $dll --target $tests.FullName --targetargs "--filter `"$Filter`"" --include '[PetaBorder]*' --include '[PetaScreens]*' --format json --output "$([IO.Path]::GetTempPath())repeat-coverage/" 2>&1
        } else {
            $out = & $tests.FullName --filter $Filter 2>&1
        }
        $ran = $LASTEXITCODE
        # Why: a run that skipped the tests, or found none, measures nothing
        if ($out -match '(total|合計):\s*0\b' -or $out -match '(skipped|スキップ\S*):\s*[1-9]') {
            $out | Select-Object -Last 15 | ForEach-Object { Write-Host "  $_" }
            throw "run $n ran no test, or skipped one"
        }
        if ($ran -ne 0) {
            $failed++
            Write-Host "run $n FAILED"
            $out | Select-String -Pattern 'failed |never happened|Assertion|place=|timeline=|tries=' | ForEach-Object { Write-Host "  $($_.Line)" }
        }
    }
} finally {
    Pop-Location
}
$tries = if (Test-Path $env:PETA_HOVER_TRIES) { @(Get-Content $env:PETA_HOVER_TRIES | ForEach-Object { [int]$_ }) } else { @() }
$again = @($tries | Where-Object { $_ -gt 1 })
Write-Host "runs=$Times failed=$failed hovers heard=$($tries.Count) heard after more than one try=$($again.Count) tries then=[$($again -join ',')]"
if ($failed -gt 0) { exit 1 }
