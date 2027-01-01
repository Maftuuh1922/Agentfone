#!/bin/sh
# Report whether this machine can build or boot Gawai Phone. Never downloads media.
set -eu
root=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
media=${GW_MEDIA_ROOT:-"$HOME/Library/Application Support/Gawai/native/lineage24"}
fail=0

say() { printf '%s\n' "$*"; }
need() {
  if command -v "$1" >/dev/null 2>&1; then
    say "ok  tool $1"
  else
    say "missing tool $1"
    fail=1
  fi
}

say "Agentfone Phone doctor"
say "repo $root"
say "media root $media"

os=$(uname -s)
arch=$(uname -m)
say "host $os $arch"
if [ "$os" != Darwin ]; then
  say "note  booting the guest requires an Intel Mac; this host can still run unit tests"
fi
if [ "$os" = Darwin ] && [ "$arch" != x86_64 ]; then
  say "note  Apple Silicon can build the universal Phone app; Virtualization.framework cannot boot the current x86_64 guest"
fi

need python3
need clang
if command -v rustc >/dev/null 2>&1 || [ -x "$HOME/.cargo/bin/rustc" ]; then
  say "ok  tool rustc"
else
  say "missing tool rustc"
  fail=1
fi

if [ "$os" = Darwin ]; then
  need codesign
  need plutil
  sw=$(sw_vers -productVersion 2>/dev/null || echo unknown)
  say "macOS $sw"
fi

check_file() {
  path=$1
  label=$2
  if [ -f "$path" ]; then
    say "ok  $label"
  else
    say "missing  $label ($path)"
    fail=1
  fi
}

if [ "$os" = Darwin ]; then
  check_file "$media/kernel" "kernel"
  check_file "$media/preview5/phone-init-v1.img" "phone ramdisk"
  check_file "$media/preview5/phone-vz-v3.iso" "phone ISO"
  check_file "$media/preview5/driver.img" "graphics driver disk"
  check_file "$media/preview5/seed.img" "seed userdata"
  avail=$(df -g "$HOME" | awk 'NR==2 {print $4}')
  say "free space on home volume: ${avail:-unknown} GiB"
  if [ -n "${avail:-}" ] && [ "$avail" -lt 12 ]; then
    say "warning  first media prepare wants about 12 GiB free"
  fi
fi

if [ "$fail" -ne 0 ]; then
  say "doctor found blockers. See README.md and docs/MEDIA.md"
  exit 1
fi
say "doctor found no blockers for the checks that apply on this host"
