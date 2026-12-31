#!/bin/bash
# Build only reviewed source/resources; never run upstream build scripts.
set -eu
umask 077
work=$(mktemp -d "${TMPDIR%/}/compat.XXXXXXXX")
printf '%s\n' "$work"
cd "$work"
curl -fsSL --proto '=https' --proto-redir '=https' https://codeload.github.com/google-developer-training/android-fundamentals-apps-v2/tar.gz/a3085245961b11d3372602b47f3891f15d3d1008 -o src.tgz
printf '%s  src.tgz\n' f27775be21ad3d230f7735860e713ba0485f93fbb25b94be968f50dd6a384890 | shasum -a 256 -c -
tar -xzf src.tgz --strip-components 1
mkdir harness
cd harness
cat >settings.gradle <<'EOF'
pluginManagement { repositories { google(); mavenCentral(); gradlePluginPortal() } }
dependencyResolutionManagement { repositories { google(); mavenCentral() } }
rootProject.name = 'compat'
include 'RecyclerView','DroidCafe','TwoActivities','DialogForAlert'
EOF
printf 'android.nonFinalResIds=false\n' >gradle.properties
for project in RecyclerView DroidCafe TwoActivities DialogForAlert; do
    mkdir -p "$project/src"
    cp -R "../$project/app/src/main" "$project/src/main"
    pkg=$(printf '%s' "$project" | tr '[:upper:]' '[:lower:]')
    cat >"$project/build.gradle" <<EOF
plugins { id 'com.android.application' version '8.11.1' }
android {
 namespace 'com.example.android.$pkg'
 compileSdk 35
 defaultConfig { minSdk 21; targetSdk 26; versionCode 1; versionName '1.0' }
}
dependencies {
 implementation 'com.android.support:appcompat-v7:27.1.1'
 implementation 'com.android.support.constraint:constraint-layout:1.1.2'
EOF
    case "$project" in
        RecyclerView|DroidCafe) printf "%s\n" " implementation 'com.android.support:design:27.1.1'" >>"$project/build.gradle";;
    esac
    printf '}\n' >>"$project/build.gradle"
done
# Unsigned test builds only. Original target is not suitable for publication.
gradle --no-daemon --max-workers=2 assembleRelease -x lintVitalRelease
shasum -a 256 */build/outputs/apk/release/*.apk
