#!/bin/bash
# Run from the private build directory, passing the UUID of this test only.
set -eu
: "${1:?expected swap UUID required}"
exec 9>resume.lock
flock -n 9 || exit 75
[[ $(cat zram.device) == /dev/zram0 && $1 =~ ^[0-9a-f-]{36}$ ]]
[[ $(awk '/^MemAvailable:/{print $2}' /proc/meminfo) -gt 9000000 ]]
[[ $(sudo -n blkid -s UUID -o value /dev/zram0) == "$1" ]]
sudo -n swapoff /dev/zram0
sudo -n zramctl --reset /dev/zram0
mv zram.device zram.cleaned
if [[ ! -e /sys/block/zram1 ]]; then sudo -n modprobe -r zram; fi
cat /proc/swaps
