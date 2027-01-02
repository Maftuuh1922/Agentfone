#!/bin/bash
# Build only a reviewed source snapshot, never execute upstream Gradle scripts.
set -eu
umask 077
work=$(mktemp -d "${TMPDIR%/}/court.XXXXXXXX")
cd "$work"
curl -fLsS --proto '=https' --proto-redir '=https' https://api.github.com/repos/madhank93/CourtCounter/tarball/7369ae768661822f98e0661d204d6522f22a781c -o src.tgz
printf '%s  src.tgz\n' 800829369997d673ad917b32d17e321321d60128a7ea278ada5f79ee34b09091 | shasum -a 256 -c -
tar xzf src.tgz --strip-components 2 madhank93-CourtCounter-7369ae7/app/src
cat >settings.gradle <<'EOF'
pluginManagement { repositories { google(); mavenCentral(); gradlePluginPortal() } }
dependencyResolutionManagement { repositories { google(); mavenCentral() } }
rootProject.name = 'court'
EOF
cat >build.gradle <<'EOF'
plugins { id 'com.android.application' version '8.11.1' }
android {
 namespace 'com.example.android.courtcounter'
 compileSdk 35
 defaultConfig { minSdk 21; targetSdk 27; versionCode 1; versionName '1.0' }
}
dependencies { implementation 'com.android.support:appcompat-v7:27.1.1'; implementation 'com.android.support.constraint:constraint-layout:1.1.2' }
EOF
printf 'android.nonFinalResIds=false\n' >gradle.properties
# Lab only: target 27 is not eligible for Play publication.
gradle --no-daemon --max-workers=2 assembleRelease -x lintVitalRelease
shasum -a 256 "$work"/build/outputs/apk/release/*unsigned.apk
