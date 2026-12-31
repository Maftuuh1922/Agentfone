# Build a tiny signed APK used only by the Windows headless smoke test.
param(
    [Parameter(Mandatory = $true)][string]$Out
)
$ErrorActionPreference = "Stop"
. (Join-Path $PSScriptRoot "windows-env.ps1")

function Need($name) {
    $cmd = Get-Command $name -ErrorAction SilentlyContinue
    if (-not $cmd) { throw "missing $name" }
    return $cmd.Source
}

$aapt = $null
foreach ($name in @("aapt", "aapt.exe", "aapt2", "aapt2.exe")) {
    $cmd = Get-Command $name -ErrorAction SilentlyContinue
    if ($cmd) { $aapt = $cmd.Source; break }
}
if (-not $aapt) { throw "missing aapt or aapt2" }
$zipalign = Need "zipalign"
$apksigner = Need "apksigner"
$keytool = Need "keytool"

$work = Join-Path ([IO.Path]::GetTempPath()) ("gawai-smoke-apk-" + [guid]::NewGuid().ToString("n"))
New-Item -ItemType Directory -Force -Path $work | Out-Null
try {
    $androidJar = $null
    $candidates = @(
        $(if ($env:ANDROID_HOME) { Join-Path $env:ANDROID_HOME "platforms\android-35\android.jar" }),
        $(if ($env:ANDROID_SDK_ROOT) { Join-Path $env:ANDROID_SDK_ROOT "platforms\android-35\android.jar" }),
        (Join-Path $env:LOCALAPPDATA "Android\Sdk\platforms\android-35\android.jar")
    )
    foreach ($candidate in $candidates) {
        if ($candidate -and (Test-Path -LiteralPath $candidate)) { $androidJar = $candidate; break }
    }
    if (-not $androidJar) {
        $sdk = Join-Path $work "sdk"
        New-Item -ItemType Directory -Force -Path $sdk | Out-Null
        $zipPath = Join-Path $sdk "platform-28.zip"
        Invoke-WebRequest -Uri "https://dl.google.com/android/repository/platform-28_r06.zip" -OutFile $zipPath
        Expand-Archive -LiteralPath $zipPath -DestinationPath $sdk -Force
        $androidJar = Join-Path $sdk "android-9\android.jar"
    }

    @"
<manifest xmlns:android="http://schemas.android.com/apk/res/android"
    package="dev.gawai.smoke" android:versionCode="1" android:versionName="0.1">
  <uses-sdk android:minSdkVersion="28" android:targetSdkVersion="28"/>
  <application android:label="GawaiSmoke" android:hasCode="false"/>
</manifest>
"@ | Set-Content -LiteralPath (Join-Path $work "AndroidManifest.xml") -Encoding ascii

    $unsigned = Join-Path $work "unsigned.apk"
    if ((Split-Path -Leaf $aapt) -like "aapt2*") {
        & $aapt link -I $androidJar --manifest (Join-Path $work "AndroidManifest.xml") -o $unsigned
    } else {
        & $aapt package -M (Join-Path $work "AndroidManifest.xml") -I $androidJar -F $unsigned | Out-Null
    }
    if ($LASTEXITCODE -ne 0) { throw "aapt failed" }
    $aligned = Join-Path $work "aligned.apk"
    & $zipalign -f 4 $unsigned $aligned
    if ($LASTEXITCODE -ne 0) { throw "zipalign failed" }
    $pass = -join ((1..16) | ForEach-Object { "{0:x2}" -f (Get-Random -Maximum 256) })
    $ks = Join-Path $work "smoke.p12"
    & $keytool -genkeypair -alias smoke -keyalg RSA -keysize 2048 -keystore $ks -storepass $pass -validity 2 -dname "CN=GawaiSmoke" | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "keytool failed" }
    & $apksigner sign --ks $ks --ks-pass "pass:$pass" --out $Out $aligned
    if ($LASTEXITCODE -ne 0) { throw "apksigner failed" }
    & $apksigner verify $Out
    if ($LASTEXITCODE -ne 0) { throw "apk verify failed" }
    Write-Host "wrote $Out"
}
finally {
    Remove-Item -LiteralPath $work -Recurse -Force -ErrorAction SilentlyContinue
}
