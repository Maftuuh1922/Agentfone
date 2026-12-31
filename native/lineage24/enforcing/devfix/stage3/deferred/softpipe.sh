#!/bin/bash
# Disposable Android checkout only. Keep the known-good generic_init output separate.
set -eo pipefail
umask 077
exec 8>resume.lock
flock -n 8
cd android
board=device/mainline/generic/Generic_x86_64/BoardConfig.mk
test -z "$(git -C device/mainline/generic status --porcelain)"
test "$(df -Pm . | awk 'NR==2{print $4}')" -gt 45000
backup=$(mktemp ../board.XXXXXXXX)
cp "$board" "$backup"
restore(){ if [ "$(sha256sum "$board")" = "$edited" ]; then cp "$backup" "$board"; else printf 'Board changed, preserved backup %s\n' "$backup"; fi; }
printf '\n# Gawai isolated CPU rasterizer\nBOARD_MESA3D_GALLIUM_DRIVERS := softpipe\nBOARD_MESA3D_VULKAN_DRIVERS :=\n' >> "$board"
edited=$(sha256sum "$board")
trap restore EXIT
export OUT_DIR=out-gawai-soft GOMEMLIMIT=10GiB GOGC=30 GOMAXPROCS=2 USE_CCACHE=0
source build/envsetup.sh
source vendor/lineage/vars/aosp_target_release
lunch lineage_Generic_x86_64 "${aosp_target_release:?}" userdebug
m -j2 libEGL_mesa libGLESv1_CM_mesa libGLESv2_mesa libgallium_dri
v="$OUT_DIR/target/product/Generic_x86_64/vendor/lib64"
sha256sum "$v"/egl/lib{EGL,GLESv1_CM,GLESv2}_mesa.so "$v"/libgallium_dri.so
