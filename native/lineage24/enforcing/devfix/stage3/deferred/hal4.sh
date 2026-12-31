#!/bin/bash
set -eu
umask 077
cd "$(dirname "$0")"
f=../android/external/mesa/src/egl/drivers/dri2/platform_android.c
test "$(git hash-object "$f")" = f80484fcd0b37ceab33fe077564ecba3edb4ee6d
cp "$f" platform4.orig
python3 - "$f" <<'PY'
import sys
from pathlib import Path
p=Path(sys.argv[1]); s=p.read_text(); k='   _EGLDevice *dev_list = _eglGlobal.DeviceList;'
assert s.count(k)==1
old='!dri2_setup_device(disp, false)'
assert s.count(old)==1
s=s.replace(old,'!dri2_setup_device(disp, strcmp(dri2_dpy->driver_name, "kms_swrast") == 0)')
p.write_text(s.replace(k,"""   /* Gawai single-card VZ: probe the known DRM node before sysfs enumeration. */
   dri2_dpy->fd_render_gpu = loader_open_device("/dev/dri/card0");
   if (dri2_dpy->fd_render_gpu >= 0) {
      if (droid_probe_device(disp, true))
         return EGL_TRUE;
      close(dri2_dpy->fd_render_gpu);
      dri2_dpy->fd_render_gpu = -1;
   }
"""+k))
PY
edited=$(git hash-object "$f")
trap 'if test "$(git hash-object "$f")" = "$edited"; then cp platform4.orig "$f"; fi' EXIT
python3 cross.py build >compile4.log 2>&1 || { tail -16 compile4.log; exit 1; }
(cd pack && sha256sum -c SHA256SUMS)
mkdir -m755 hal4
cp pack/egl/*.so pack/libgallium_dri.so hal4/
../android/prebuilts/clang/host/linux-x86/clang-r596125/bin/llvm-strip --strip-unneeded -o hal4/libEGL_mesa.so obj/src/egl/libEGL.so
cp -L lib/libdrm.so hal4/libgwd.so
mv hal4/libgallium_dri.so hal4/libgawai01_dri.so
for i in hal4/*.so; do
    tools/usr/bin/patchelf --remove-rpath "$i"
done
python3 - <<'PY'
from pathlib import Path
for f in Path('hal4').glob('*.so'):
    b=f.read_bytes()
    for old,new in [(b'libdrm.so',b'libgwd.so'),(b'libgallium_dri.so',b'libgawai01_dri.so')]:
        assert len(old)==len(new)
        b=b.replace(old+b'\x00',new+b'\x00')
    f.write_bytes(b)
PY
chmod 644 hal4/*.so
truncate -s 48M hal4.img
mke2fs -q -F -t ext4 -b 4096 -d hal4 hal4.img
for i in / hal4/*.so; do
  path=/${i##*/}
  debugfs -w -R "ea_set $path security.selinux u:object_r:same_process_hal_file:s0" hal4.img
  debugfs -w -R "set_inode_field $path uid 0" hal4.img
  debugfs -w -R "set_inode_field $path gid 0" hal4.img
  debugfs -R "ea_list $path" hal4.img | grep same_process_hal_file
done
e2fsck -fn hal4.img
gzip -nc hal4.img >hal4.gz
sha256sum hal4.img hal4.gz
