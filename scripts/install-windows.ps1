# Install Gawai host tools on Windows. Does not download guest media.
# QEMU is GPL-2.0 and is not bundled. Use -InstallQemu to fetch it with winget.
param(
    [switch]$InstallQemu,
    [switch]$Portable
)
$ErrorActionPreference = "Stop"
. (Join-Path $PSScriptRoot "windows-env.ps1")
$Root = Get-GawaiRoot
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) { throw "cargo is required. Install Rust from https://rustup.rs" }

$qemu = Add-GawaiQemuToPath
if (-not $qemu -and $InstallQemu) {
    $winget = Get-Command winget -ErrorAction SilentlyContinue
    if (-not $winget) { throw "QEMU is missing and winget is not available. Install QEMU from https://qemu.weilnetz.de/w64/" }
    Write-Host "Installing QEMU with winget (SoftwareFreedomConservancy.QEMU)"
    & winget install -e --id SoftwareFreedomConservancy.QEMU --accept-package-agreements --accept-source-agreements
    $qemu = Add-GawaiQemuToPath
}
if (-not $qemu) {
    Write-Host "QEMU was not found. Install it, then re-run this script:"
    Write-Host "  winget install -e --id SoftwareFreedomConservancy.QEMU"
    Write-Host "  or https://qemu.weilnetz.de/w64/"
}

cargo build --release -p gawai-host -p gawai-apk --manifest-path (Join-Path $Root "Cargo.toml")
if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }

$Dest = if ($Portable) {
    Join-Path $Root "dist\gawai-windows-x86_64"
} else {
    Join-Path $env:LOCALAPPDATA "Gawai\bin"
}
New-Item -ItemType Directory -Force -Path $Dest | Out-Null
Copy-Item (Join-Path $Root "target\release\gawai.exe") (Join-Path $Dest "gawai.exe") -Force
Copy-Item (Join-Path $Root "target\release\gawai-apk.exe") (Join-Path $Dest "gawai-apk.exe") -Force

if (-not $Portable) {
    $userPath = [Environment]::GetEnvironmentVariable("Path", "User")
    if (-not $userPath) { $userPath = "" }
    $parts = $userPath -split ";" | Where-Object { $_ }
    if ($parts -notcontains $Dest) {
        [Environment]::SetEnvironmentVariable("Path", (($parts + $Dest) -join ";"), "User")
        Write-Host "added $Dest to the user PATH. Open a new terminal to use gawai."
    }
}

Write-Host "installed $Dest\gawai.exe"
Write-Host "Media cache: $(Get-GawaiMediaRoot)"
Write-Host "WHPX is used when Windows Hypervisor Platform works. Otherwise Gawai falls back to TCG."
Write-Host "Enable WHPX (Administrator, then reboot):"
Write-Host "  DISM /online /Enable-Feature /FeatureName:HypervisorPlatform /All"
Write-Host "Fetch media later with:"
Write-Host "  python native\lineage24\prepare.py --download"
Write-Host "Headless smoke:"
Write-Host "  .\scripts\smoke.ps1"
