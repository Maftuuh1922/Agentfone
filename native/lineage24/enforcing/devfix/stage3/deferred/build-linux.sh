#!/bin/bash
# Only in a dedicated, disposable Linux checkout initialized with repo --depth=1.
set -eo pipefail
cd "$(dirname "$0")"
base=$PWD
export PATH="$base:$PATH" USE_CCACHE=0
cd android
test -d .repo/manifests
mkdir -p .repo/local_manifests
python3 - <<'PY'
from pathlib import Path
import xml.etree.ElementTree as ET
r=ET.Element('manifest')
for p in 'device/mainline/generic device/mainline/common external/tinyhal kernel/mainline/configs prebuilts/bootmgr external/drm_hwcomposer-upstream external/minigbm-upstream external/linux-firmware-mainline external/mesa hardware/mainline/common vendor/mainline external/alsa-lib external/alsa-ucm-conf external/libdisplay-info-upstream prebuilts/mesa-build-dep'.split():
 ET.SubElement(r,'project',path=p,name='LineageOS/android_'+p.replace('/','_'),remote='github',revision='refs/heads/lineage-24.0')
f=Path('.repo/local_manifests/gawai.xml'); data=ET.tostring(r)
if f.exists() and f.read_bytes()!=data: raise SystemExit('unexpected manifest')
f.write_bytes(data)
PY
reserve(){ test "$(df -Pk . | awk 'END {print $4}')" -gt 26214400; }
run(){
 reserve || exit 75
 setsid "$@" & child=$!
 while kill -0 "$child" 2>/dev/null; do
   if ! reserve; then kill -TERM -- "-$child"; echo 'disk reserve reached'; exit 75; fi
   sleep 5
 done
 wait "$child"
}
if [ ! -e ../sync.done ]; then
 run repo sync -c -j3 --no-tags --no-clone-bundle --retry-fetches=2 --no-manifest-update --fail-fast vendor/mainline device/mainline/generic build/make build/soong system/core
 test "$(git -C vendor/mainline rev-parse HEAD)" = a3baa61e40ab74294ca0063b81155f259c855e6b
 git -C vendor/mainline apply --check "$base/gpu-only.patch"
 echo 'GPU patch checked; syncing shallow Lineage 24'
 run repo sync -c -j4 --no-tags --no-clone-bundle --retry-fetches=2 --no-manifest-update --quiet
 touch ../sync.done
fi
test "$(git -C vendor/mainline rev-parse HEAD)" = a3baa61e40ab74294ca0063b81155f259c855e6b
if git -C vendor/mainline diff --quiet; then git -C vendor/mainline apply "$base/gpu-only.patch"; fi
git -C vendor/mainline apply --reverse --check "$base/gpu-only.patch"
# Soong only accepts vendor-wide visibility from outside vendor. Build only; no SELinux changes.
python3 - <<'PY'
from pathlib import Path
import subprocess as sp
p=Path('external/zstd/Android.bp')
if sp.check_output(['git','-C',str(p.parent),'rev-parse','HEAD']).strip()!=b'1bfdf8aef6bdec0e817c1f75aeaf382db22de668': raise SystemExit('review zstd revision')
s=sp.check_output(['git','-C',str(p.parent),'show','HEAD:Android.bp'])
a=b'        "//system/core/init:__subpackages__",\n'
if s.count(a)!=1 or b'name: "libzstd",' not in s.split(a)[0]: raise SystemExit('unexpected visibility')
old=s.replace(a,a+b'        "//vendor/mainline/services/generic_init",\n')
t=s.replace(a,a+b'        "//vendor:__subpackages__",\n')
cur=p.read_bytes()
if cur in (s,old): p.write_bytes(t)
elif cur!=t: raise SystemExit('unexpected local zstd changes')
PY
git -C external/zstd diff --check
# Bootstrap clears shell exports with env -i. Limit only host Soong, never guest binaries.
python3 - <<'PY'
from pathlib import Path
import subprocess as sp
p=Path('build/blueprint/bootstrap/bootstrap.go')
if sp.check_output(['git','-C','build/blueprint','rev-parse','HEAD']).strip()!=b'7f2058de8155b05ea3c3f8317d33bfe732cacf8b': raise SystemExit('review blueprint revision')
s=sp.check_output(['git','-C','build/blueprint','show','HEAD:bootstrap/bootstrap.go'])
a=b'env -i $env "$$BUILDER"'
if s.count(a)!=1: raise SystemExit('unexpected builder')
t=s.replace(a,b'env -i $env GOMEMLIMIT=10GiB GOGC=30 GOMAXPROCS=2 "$$BUILDER"')
cur=p.read_bytes()
if cur==s: p.write_bytes(t)
elif cur!=t: raise SystemExit('unexpected blueprint changes')
PY
git -C build/blueprint diff --check
run bash -c 'source build/envsetup.sh && source vendor/lineage/vars/aosp_target_release && lunch lineage_Generic_x86_64 "${aosp_target_release:?}" userdebug && m -j1 generic_init_first_stage'
