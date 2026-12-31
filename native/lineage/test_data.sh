#!/bin/sh
set -eu
cd "$1"
GW_LINEAGE_DATA=1 ./lineage check 2>&1 | grep -F '1 data rw'
