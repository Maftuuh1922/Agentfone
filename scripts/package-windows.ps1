# Build a portable Windows zip. Does not bundle QEMU or guest images.
$ErrorActionPreference = "Stop"
. (Join-Path $PSScriptRoot "windows-env.ps1")
$Root = Get-GawaiRoot
$Stage = Join-Path $Root "dist\gawai-windows-x86_64"
$Zip = Join-Path $Root "dist\gawai-windows-x86_64.zip"

& (Join-Path $PSScriptRoot "install-windows.ps1") -Portable
if (Test-Path -LiteralPath $Stage) {
    foreach ($rel in @(
        "LICENSE", "NOTICE", "README.md",
        "docs\WINDOWS.md", "docs\SMOKE.md", "docs\MEDIA.md", "docs\SUPPORT.md",
        "scripts\smoke.ps1", "scripts\install-windows.ps1", "scripts\windows-env.ps1",
        "scripts\make_smoke_apk.ps1", "scripts\make_enforcing_ramdisk.py", "scripts\lz4_block.py",
        "native\lineage24\prepare.py"
    )) {
        $src = Join-Path $Root $rel
        if (-not (Test-Path -LiteralPath $src)) { throw "missing $rel" }
        $dst = Join-Path $Stage $rel
        New-Item -ItemType Directory -Force -Path (Split-Path -Parent $dst) | Out-Null
        Copy-Item -LiteralPath $src -Destination $dst -Force
    }
}
if (Test-Path -LiteralPath $Zip) { Remove-Item -LiteralPath $Zip -Force }
Compress-Archive -Path (Join-Path $Stage "*") -DestinationPath $Zip
Write-Host "wrote $Zip"
Write-Host "QEMU is not in the zip. After unzip:"
Write-Host "  winget install -e --id SoftwareFreedomConservancy.QEMU"
Write-Host "  .\gawai.exe detect"
