# Install Gawai host tools on Windows. Does not download guest media.
$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) { throw "cargo is required" }
cargo build --release -p gawai-host -p gawai-apk --manifest-path (Join-Path $Root "Cargo.toml")
$Dest = Join-Path $env:LOCALAPPDATA "Gawai\bin"
New-Item -ItemType Directory -Force -Path $Dest | Out-Null
Copy-Item (Join-Path $Root "target\release\gawai.exe") (Join-Path $Dest "gawai.exe") -Force
Copy-Item (Join-Path $Root "target\release\gawai-apk.exe") (Join-Path $Dest "gawai-apk.exe") -Force
Write-Host "installed $Dest\gawai.exe"
Write-Host "Install QEMU and ensure qemu-system-x86_64.exe is on PATH."
Write-Host "If WHPX is unavailable, gawai falls back to TCG with a warning."
