#!/bin/sh
set -eu
umask 077
cd "$(dirname "$0")"
w="$HOME/Library/Application Support/Gawai/native/lineage24"
test ! -L "$w" && test "$(stat -f %Lp "$w")" = 700 || exit 1
clang -arch x86_64 -Wall -Wextra -Werror -fobjc-arc -framework Cocoa -framework Virtualization main.m -o "$w/trial.new"
codesign -s - --entitlements vz.plist "$w/trial.new"
mv "$w/trial.new" "$w/trial"
