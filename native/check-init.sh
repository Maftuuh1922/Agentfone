#!/bin/sh
set -eu
cd "$(dirname "$0")"
log=${1:?provide serial log}
grep -E 'init: Loaded kernel module /lib/modules/virtio_pci.ko|init: init first stage started|init: init second stage started' "$log" || { echo "No Android init confirmation"; exit 1; }
