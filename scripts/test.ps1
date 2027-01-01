# Portable Windows checks. Does not boot Android.
$ErrorActionPreference = "Stop"
. (Join-Path $PSScriptRoot "windows-env.ps1")
$Root = Get-GawaiRoot
Set-Location $Root

Push-Location (Join-Path $Root "scripts")
try {
    Invoke-GawaiPython -B -m unittest test_measure test_gps_session test_lineage_metrics test_vm_mcp
}
finally {
    Pop-Location
}

$javaTmp = Join-Path ([IO.Path]::GetTempPath()) ("gawai-java-" + [guid]::NewGuid().ToString("n"))
New-Item -ItemType Directory -Force -Path $javaTmp | Out-Null
try {
    if ((Get-Command javac -ErrorAction SilentlyContinue) -and (Get-Command java -ErrorAction SilentlyContinue)) {
        & javac --release 11 -d $javaTmp native\lineage24\gps\Route.java native\lineage24\gps\RouteTest.java
        if ($LASTEXITCODE -ne 0) { throw "javac RouteTest failed" }
        & java -ea -cp $javaTmp dev.gawai.gps.RouteTest
        if ($LASTEXITCODE -ne 0) { throw "RouteTest failed" }
        & javac --release 11 -d $javaTmp native\lineage24\gps\monitor\FixGate.java native\lineage24\gps\monitor\FixGateTest.java
        if ($LASTEXITCODE -ne 0) { throw "javac FixGateTest failed" }
        & java -ea -cp $javaTmp dev.gawai.receiver.FixGateTest
        if ($LASTEXITCODE -ne 0) { throw "FixGateTest failed" }
        & javac --release 11 -d $javaTmp native\lineage24\gps\Route.java native\lineage24\gps\drive\Plan.java native\lineage24\gps\drive\PlanTest.java
        if ($LASTEXITCODE -ne 0) { throw "javac PlanTest failed" }
        & java -ea -cp $javaTmp dev.gawai.gps.PlanTest
        if ($LASTEXITCODE -ne 0) { throw "PlanTest failed" }
    } else {
        Write-Host "skip Java GPS tests; javac is not on PATH"
    }
}
finally {
    Remove-Item -LiteralPath $javaTmp -Recurse -Force -ErrorAction SilentlyContinue
}

cargo test --manifest-path (Join-Path $Root "Cargo.toml") --workspace
if ($LASTEXITCODE -ne 0) { throw "cargo test failed" }
Write-Host "Portable Windows Gawai tests passed"
