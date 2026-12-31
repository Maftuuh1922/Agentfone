#!/bin/bash
# Prove preview.sh never expands an empty arch array under set -u.
# Run with bash 3.2 when checking stock macOS semantics.
set -eu
root=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
script="$root/native/lineage24/enforcing/devfix/preview.sh"

if grep -F 'arch=()' "$script" >/dev/null; then
  echo "preview.sh still clears arch to an empty array" >&2
  exit 1
fi
if ! grep -F 'arch=(-arch "$host_arch")' "$script" >/dev/null; then
  echo "preview.sh does not keep a native -arch pair" >&2
  exit 1
fi
if ! grep -F 'libdrop-x86_64.a' "$script" >/dev/null || ! grep -F 'libdrop-arm64.a' "$script" >/dev/null; then
  echo "preview.sh does not build both Rust USB archives for a universal link" >&2
  exit 1
fi

# bash 3.2 + set -u rejects "${empty[@]}". A non-empty pair must expand.
arch=(-arch x86_64)
printf '%s\n' "${arch[@]}" >/dev/null
arch=(-arch x86_64 -arch arm64)
printf '%s\n' "${arch[@]}" >/dev/null

if [ "${REQUIRE_BASH32:-}" = 1 ]; then
  if [ "${BASH_VERSINFO[0]}" -ne 3 ] || [ "${BASH_VERSINFO[1]}" -gt 2 ]; then
    echo "need bash 3.2, got ${BASH_VERSION}" >&2
    exit 1
  fi
fi
if [ "${BASH_VERSINFO[0]}" -eq 3 ] && [ "${BASH_VERSINFO[1]}" -le 2 ]; then
  if ( set -eu; empty=(); printf '%s\n' "${empty[@]}" >/dev/null ) 2>/dev/null; then
    echo "this bash 3.2 did not reject an empty array under set -u" >&2
    exit 1
  fi
fi

echo "preview nounset arch expansion OK under bash ${BASH_VERSION}"
