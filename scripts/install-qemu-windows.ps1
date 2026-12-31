# Install QEMU for Windows CI and local setup. Does not bundle QEMU in git.
# QEMU Windows packages are GPL-2.0. Prefer winget, then the official installer.
$ErrorActionPreference = "Stop"
$QemuDir = Join-Path ${env:ProgramFiles} "qemu"
$QemuExe = Join-Path $QemuDir "qemu-system-x86_64.exe"

function Add-QemuPath {
    if ($env:GITHUB_PATH) {
        $QemuDir | Out-File -FilePath $env:GITHUB_PATH -Encoding utf8 -Append
    }
    if (-not (($env:PATH -split ";") -contains $QemuDir)) {
        $env:PATH = "$QemuDir;$env:PATH"
    }
}

if (Test-Path -LiteralPath $QemuExe) {
    Add-QemuPath
    Write-Host "QEMU already installed at $QemuExe"
    exit 0
}

$winget = Get-Command winget -ErrorAction SilentlyContinue
if ($winget) {
    Write-Host "Installing QEMU with winget"
    & winget install -e --id SoftwareFreedomConservancy.QEMU --silent --accept-package-agreements --accept-source-agreements --disable-interactivity
}

if (-not (Test-Path -LiteralPath $QemuExe)) {
    $name = "qemu-w64-setup-20261218.exe"
    $base = "https://qemu.weilnetz.de/w64/2026"
    $setup = Join-Path ([IO.Path]::GetTempPath()) $name
    $shaFile = Join-Path ([IO.Path]::GetTempPath()) "$name.sha512"
    Write-Host "Downloading $base/$name"
    Invoke-WebRequest -Uri "$base/$name" -OutFile $setup
    Invoke-WebRequest -Uri "$base/$name.sha512" -OutFile $shaFile
    $expected = ((Get-Content -LiteralPath $shaFile -Raw) -split "\s+")[0].Trim().ToLowerInvariant()
    $actual = (Get-FileHash -LiteralPath $setup -Algorithm SHA512).Hash.ToLowerInvariant()
    if ($expected -ne $actual) { throw "QEMU installer SHA-512 mismatch" }
    Write-Host "Running silent QEMU installer"
    $proc = Start-Process -FilePath $setup -ArgumentList "/S" -Wait -PassThru
    if ($proc.ExitCode -ne 0) { throw "QEMU installer exited $($proc.ExitCode)" }
}

if (-not (Test-Path -LiteralPath $QemuExe)) { throw "QEMU install failed: $QemuExe missing" }
Add-QemuPath
Write-Host "installed $QemuExe"
