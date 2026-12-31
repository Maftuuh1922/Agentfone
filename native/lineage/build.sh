#!/bin/sh
set -eu
umask 077
out="${1:?work dir}/lineage"
xcrun clang -fobjc-arc -Wall -framework Virtualization -framework AppKit -framework Foundation main.m -o "$out"
codesign -f -s - --entitlements vm.plist "$out"
codesign --verify "$out"
