#!/bin/bash
set -eu
umask 077
cd "$(dirname "$0")"
(cd pack && sha256sum -c SHA256SUMS)
mkdir -m755 hal2
cp pack/egl/*.so pack/libgallium_dri.so hal2/
cp -L lib/libdrm.so hal2/libgwd.so
mv hal2/libgallium_dri.so hal2/libgawai01_dri.so
for i in hal2/*.so; do
    tools/usr/bin/patchelf --remove-rpath "$i"
done
python3 - <<'PY'
from pathlib import Path
for f in Path('hal2').glob('*.so'):
    b=f.read_bytes()
    for old,new in [(b'libdrm.so',b'libgwd.so'),(b'libgallium_dri.so',b'libgawai01_dri.so')]:
        assert len(old)==len(new)
        b=b.replace(old+b'\x00',new+b'\x00')
    f.write_bytes(b)
PY
chmod 644 hal2/*.so
truncate -s 48M hal2.img
mke2fs -q -F -t ext4 -b 4096 -d hal2 hal2.img
for i in / hal2/*.so; do
  path=/${i##*/}
  debugfs -w -R "ea_set $path security.selinux u:object_r:same_process_hal_file:s0" hal2.img
  debugfs -w -R "set_inode_field $path uid 0" hal2.img
  debugfs -w -R "set_inode_field $path gid 0" hal2.img
  debugfs -R "ea_list $path" hal2.img | grep same_process_hal_file
done
e2fsck -fn hal2.img
gzip -nc hal2.img >hal2.gz
sha256sum hal2.img hal2.gz
