# Headless Gawai smoke test for Windows.
# Build the host, fetch or reuse the pinned guest image, boot to Home,
# check ADB on localhost, install a sample APK, shut down.
# Exits nonzero on any failure.
$ErrorActionPreference = "Stop"
. (Join-Path $PSScriptRoot "windows-env.ps1")
$Root = Get-GawaiRoot
Set-Location $Root

$timeoutS = if ($env:GW_SMOKE_TIMEOUT) { [int]$env:GW_SMOKE_TIMEOUT } else { 1800 }
$memoryMib = if ($env:GW_MEMORY_MIB) { $env:GW_MEMORY_MIB } else { "2560" }
$cpus = if ($env:GW_CPUS) { $env:GW_CPUS } else { "2" }
$adbPort = if ($env:GW_ADB_PORT) { $env:GW_ADB_PORT } else { "5555" }
$guest = if ($env:GW_GUEST_ARCH) { $env:GW_GUEST_ARCH } else { "x86_64" }
$media = Get-GawaiMediaRoot
$env:GW_MEDIA_ROOT = $media
$env:GW_MEMORY_MIB = "$memoryMib"
$env:GW_CPUS = "$cpus"
$logdir = if ($env:GW_SMOKE_LOGDIR) { $env:GW_SMOKE_LOGDIR } else { Join-Path $Root "run-smoke" }
New-Item -ItemType Directory -Force -Path $logdir | Out-Null
$serial = Join-Path $logdir "serial.log"
$qemuProc = $null
$adb = $null

function Fail($msg) { throw "SMOKE FAIL: $msg" }

function Cleanup {
    if ($script:qemuProc -and -not $script:qemuProc.HasExited) {
        try { $script:qemuProc.Kill() } catch {}
        try { $script:qemuProc.WaitForExit(5000) | Out-Null } catch {}
    }
    if ($script:adb) {
        & $script:adb disconnect "127.0.0.1:$adbPort" 2>$null | Out-Null
    }
}

try {
    Write-Host "== Gawai Windows headless smoke =="
    Write-Host "media $media"
    Write-Host "timeout ${timeoutS}s  ram ${memoryMib}MiB  cpus $cpus"

    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) { Fail "missing cargo" }
    $qemu = Add-GawaiQemuToPath
    if (-not $qemu) { Fail "missing qemu-system-x86_64.exe" }
    $adb = Find-GawaiAdb
    if (-not $adb) { Fail "missing adb" }
    $script:adb = $adb

    Write-Host "== build =="
    cargo build --release -p gawai-host -p gawai-apk
    if ($LASTEXITCODE -ne 0) { Fail "cargo build failed" }
    $hostExe = Join-Path $Root "target\release\gawai.exe"
    & $hostExe detect --guest $guest | Tee-Object -FilePath (Join-Path $logdir "detect.txt")
    if (Select-String -Path (Join-Path $logdir "detect.txt") -Pattern "accel=tcg" -Quiet) {
        Write-Host "warning: accelerator is TCG"
    }

    Write-Host "== guest image =="
    New-Item -ItemType Directory -Force -Path $media | Out-Null
    if (-not (Test-Path (Join-Path $media "live.iso")) -or -not (Test-Path (Join-Path $media "kernel"))) {
        Invoke-GawaiPython -B native\lineage24\prepare.py --download
    } else {
        Invoke-GawaiPython -B native\lineage24\prepare.py --verify
    }
    if (-not (Test-Path (Join-Path $media "live.iso"))) { Fail "live.iso missing after fetch" }
    if (-not (Test-Path (Join-Path $media "kernel"))) { Fail "kernel missing after fetch" }
    Invoke-GawaiPython -B scripts\make_enforcing_ramdisk.py
    if (-not (Test-Path (Join-Path $media "enforcing-ramdisk.img"))) { Fail "enforcing ramdisk was not built" }

    Write-Host "== sample apk =="
    $apk = Join-Path $logdir "gawai-smoke.apk"
    & (Join-Path $PSScriptRoot "make_smoke_apk.ps1") -Out $apk

    Write-Host "== boot =="
    Set-Content -LiteralPath $serial -Value "" -Encoding ascii
    $env:GW_ISO_BOOT = "0"
    $printed = & $hostExe print-args --guest $guest --adb
    $printed | Set-Content -LiteralPath (Join-Path $logdir "qemu.cmd") -Encoding utf8
    if ($printed.Count -lt 2) { Fail "print-args returned no QEMU command" }
    $bin = $printed[0]
    $qemuArgs = $printed[1..($printed.Count - 1)]
    $quoted = ($qemuArgs | ForEach-Object {
        if ($_ -match '[\s"]') { '"' + ($_ -replace '"', '\"') + '"' } else { $_ }
    }) -join " "
    $stderr = Join-Path $logdir "serial.err"
    $script:qemuProc = Start-Process -FilePath $bin -ArgumentList $quoted -RedirectStandardOutput $serial -RedirectStandardError $stderr -PassThru -NoNewWindow
    Write-Host "qemu pid $($script:qemuProc.Id)"

    $deadline = (Get-Date).AddSeconds($timeoutS)
    $homeOk = $false
    while ((Get-Date) -lt $deadline) {
        if ($script:qemuProc.HasExited) {
            Get-Content -LiteralPath $serial -Tail 40 -ErrorAction SilentlyContinue | Write-Host
            Fail "QEMU exited before Home"
        }
        $text = ""
        if (Test-Path -LiteralPath $serial) { $text += Get-Content -LiteralPath $serial -Raw -ErrorAction SilentlyContinue }
        if (Test-Path -LiteralPath $stderr) { $text += Get-Content -LiteralPath $stderr -Raw -ErrorAction SilentlyContinue }
        if ($text -match "sys.boot_completed=1|boot_completed=1|Boot is finished|Starting phase 1000") {
            $homeOk = $true
            break
        }
        Start-Sleep -Seconds 5
    }
    if (-not $homeOk) {
        Get-Content -LiteralPath $serial -Tail 50 -ErrorAction SilentlyContinue | Write-Host
        Fail "timed out waiting for Home/boot_completed"
    }
    Write-Host "serial reports boot completed"

    Write-Host "== adb =="
    & $adb start-server | Out-Null
    $adbOk = $false
    while ((Get-Date) -lt $deadline) {
        & $adb connect "127.0.0.1:$adbPort" 2>$null | Out-Null
        $state = (& $adb -s "127.0.0.1:$adbPort" get-state 2>$null)
        if ($state -eq "device") {
            $boot = ((& $adb -s "127.0.0.1:$adbPort" shell getprop sys.boot_completed 2>$null) | Out-String).Trim()
            if ($boot -eq "1") { $adbOk = $true; break }
        }
        Start-Sleep -Seconds 5
    }
    if (-not $adbOk) { Fail "ADB did not become ready on 127.0.0.1:$adbPort" }

    $launcher = ((& $adb -s "127.0.0.1:$adbPort" shell cmd package resolve-activity -a android.intent.action.MAIN -c android.intent.category.HOME 2>$null) | Out-String)
    Write-Host "home activity: $launcher"
    $focus = ((& $adb -s "127.0.0.1:$adbPort" shell dumpsys window 2>$null) | Select-String -Pattern "mCurrentFocus|mFocusedApp" | Select-Object -First 5 | Out-String)
    Write-Host $focus
    if ($focus -notmatch "launcher|home|FallbackHome|trebuchet") {
        Write-Host "note: focus line did not name a launcher; boot_completed is the hard gate"
    }

    Write-Host "== install sample apk =="
    & $adb -s "127.0.0.1:$adbPort" install -r $apk
    if ($LASTEXITCODE -ne 0) { Fail "sample APK install failed" }
    $pm = ((& $adb -s "127.0.0.1:$adbPort" shell pm path dev.gawai.smoke 2>$null) | Out-String)
    if ($pm -notmatch "dev.gawai.smoke") { Fail "sample APK is not installed" }

    Write-Host "== shutdown =="
    & $adb -s "127.0.0.1:$adbPort" shell reboot -p 2>$null | Out-Null
    Start-Sleep -Seconds 3
    Cleanup
    $script:qemuProc = $null
    Write-Host "SMOKE PASS"
}
catch {
    Cleanup
    Write-Error $_
    exit 1
}
