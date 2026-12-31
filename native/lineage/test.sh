#!/bin/sh
set -eu
cd "${1:?work dir}"
test -x ./lineage || { printf 'missing runner\n'; exit 1; }
./lineage 0 && exit 1
./lineage 901 && exit 1
./lineage check
