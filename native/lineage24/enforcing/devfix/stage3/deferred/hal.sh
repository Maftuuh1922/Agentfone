#!/bin/bash
set -eu
umask 077
cd "$(dirname "$0")"
(cd pack && sha256sum -c SHA256SUMS)
mkdir -m755 hal
cp pack/egl/*.so pack/libgallium_dri.so hal/
chmod 644 hal/*.so
truncate -s 48M hal.img
mke2fs -q -F -t ext4 -b 4096 -d hal hal.img
for i in / hal/*.so; do
  path=/${i##*/}
  debugfs -w -R "ea_set $path security.selinux u:object_r:same_process_hal_file:s0" hal.img
  debugfs -w -R "set_inode_field $path uid 0" hal.img
  debugfs -w -R "set_inode_field $path gid 0" hal.img
  debugfs -R "ea_list $path" hal.img | grep same_process_hal_file
done
e2fsck -fn hal.img
gzip -nc hal.img >hal.gz
sha256sum hal.img hal.gz
