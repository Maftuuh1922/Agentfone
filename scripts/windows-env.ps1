# Shared Windows helpers for Gawai host scripts.
function Get-GawaiRoot {
    return (Split-Path -Parent $PSScriptRoot)
}

function Get-GawaiPython {
    # Prefer python.exe. A single-element return must stay a string; indexing a
    # PowerShell string yields the first character, which made CI run "C".
    foreach ($name in @("python", "python3", "py")) {
        $cmd = Get-Command $name -ErrorAction SilentlyContinue
        if (-not $cmd) { continue }
        if ($name -eq "py") {
            return @{ Exe = "py"; Prefix = @("-3") }
        }
        $source = $cmd.Source
        if ($source -and (Test-Path -LiteralPath $source)) {
            return @{ Exe = $source; Prefix = @() }
        }
    }
    throw "Python 3 is required"
}

function Invoke-GawaiPython {
    param([Parameter(ValueFromRemainingArguments = $true)][string[]]$PythonArgs)
    $py = Get-GawaiPython
    $invoke = @($py.Prefix + $PythonArgs)
    & $py.Exe @invoke
    if ($LASTEXITCODE -ne 0) { throw "python failed: $PythonArgs" }
}

function Get-GawaiQemu {
    param([string]$Guest = "x86_64")
    $exe = if ($Guest -eq "aarch64") { "qemu-system-aarch64.exe" } else { "qemu-system-x86_64.exe" }
    if ($env:GW_QEMU -and (Test-Path -LiteralPath $env:GW_QEMU)) {
        return (Resolve-Path -LiteralPath $env:GW_QEMU).Path
    }
    $cmd = Get-Command $exe -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    $candidates = @(
        (Join-Path ${env:ProgramFiles} "qemu\$exe"),
        (Join-Path ${env:ProgramFiles} "QEMU\$exe"),
        (Join-Path ${env:LOCALAPPDATA} "Programs\qemu\$exe")
    )
    if (${env:ProgramFiles(x86)}) {
        $candidates += (Join-Path ${env:ProgramFiles(x86)} "qemu\$exe")
    }
    foreach ($path in $candidates) {
        if ($path -and (Test-Path -LiteralPath $path)) { return $path }
    }
    return $null
}

function Add-GawaiQemuToPath {
    $qemu = Get-GawaiQemu
    if (-not $qemu) { return $null }
    $dir = Split-Path -Parent $qemu
    if (-not (($env:PATH -split ";") -contains $dir)) {
        $env:PATH = "$dir;$env:PATH"
    }
    $env:GW_QEMU = $qemu
    return $qemu
}

function Get-GawaiMediaRoot {
    if ($env:GW_MEDIA_ROOT) { return $env:GW_MEDIA_ROOT }
    return (Join-Path $env:LOCALAPPDATA "Gawai\native\lineage24")
}

function Find-GawaiAdb {
    $cmd = Get-Command adb.exe -ErrorAction SilentlyContinue
    if (-not $cmd) { $cmd = Get-Command adb -ErrorAction SilentlyContinue }
    if ($cmd) { return $cmd.Source }
    $candidates = @(
        (Join-Path $env:LOCALAPPDATA "Android\Sdk\platform-tools\adb.exe"),
        (Join-Path ${env:ProgramFiles} "Android\platform-tools\adb.exe")
    )
    if ($env:ANDROID_HOME) { $candidates += (Join-Path $env:ANDROID_HOME "platform-tools\adb.exe") }
    if ($env:ANDROID_SDK_ROOT) { $candidates += (Join-Path $env:ANDROID_SDK_ROOT "platform-tools\adb.exe") }
    foreach ($path in $candidates) {
        if ($path -and (Test-Path -LiteralPath $path)) { return $path }
    }
    return $null
}
