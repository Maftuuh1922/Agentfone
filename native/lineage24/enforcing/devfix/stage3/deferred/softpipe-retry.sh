#!/bin/bash
# Disposable Android checkout only. Keep the known-good generic_init output separate.
set -eo pipefail
umask 077
exec 8>resume.lock
flock -w 1200 8 || exit 75
if pgrep -x soong_build >/dev/null || pgrep -x soong_ui >/dev/null; then exit 76; fi
v=android/out-gawai-soft/target/product/Generic_x86_64/vendor/lib64
if test -s "$v/libgallium_dri.so" && test -s "$v/egl/libEGL_mesa.so" && test -s "$v/egl/libGLESv1_CM_mesa.so" && test -s "$v/egl/libGLESv2_mesa.so"; then
    printf 'Already built; no retry needed.\n'; exit 0
fi
cd android
board=device/mainline/generic/Generic_x86_64/BoardConfig.mk
if test "$(git hash-object "$board")" = 10c3f1d1bb76e4367eb7c3889796d357ce30e512; then
    test "$(git hash-object ../board.SaU2B35f)" = 5ad43ba9141874d6587b8e10cfe8ef63965c61d4
    cp ../board.SaU2B35f "$board"
fi
test -z "$(git -C device/mainline/generic status --porcelain)"
test "$(df -Pm . | awk 'NR==2{print $4}')" -gt 45000
backup=$(mktemp ../board.XXXXXXXX)
cp "$board" "$backup"
restore(){ if [ "$(sha256sum "$board")" = "$edited" ]; then cp "$backup" "$board"; else printf 'Board changed, preserved backup %s\n' "$backup"; fi; }
printf '\n# Gawai isolated CPU rasterizer\nBOARD_MESA3D_GALLIUM_DRIVERS := softpipe\nBOARD_MESA3D_VULKAN_DRIVERS :=\n' >> "$board"
edited=$(sha256sum "$board")
trap restore EXIT
export SOONG_INCREMENTAL_ANALYSIS=false
export OUT_DIR=out-gawai-soft GOMEMLIMIT=10GiB GOGC=30 GOMAXPROCS=2 USE_CCACHE=0
source build/envsetup.sh
source vendor/lineage/vars/aosp_target_release
lunch lineage_Generic_x86_64 "${aosp_target_release:?}" userdebug
m -j1 libEGL_mesa libGLESv1_CM_mesa libGLESv2_mesa libgallium_dri
v="$OUT_DIR/target/product/Generic_x86_64/vendor/lib64"
sha256sum "$v"/egl/lib{EGL,GLESv1_CM,GLESv2}_mesa.so "$v"/libgallium_dri.so