#!/bin/sh
# Prepare a Developer ID signature and optional notarization.
# Does not invent credentials. Ad-hoc signing is not distribution.
set -eu
app=${1:-"${GW_PREVIEW_DEST:-$HOME/Applications/Agentfone Phone.app}"}
identity=${GW_CODESIGN_IDENTITY:-}
if [ -z "$identity" ] || [ "$identity" = "-" ]; then
  echo "Set GW_CODESIGN_IDENTITY to a Developer ID Application identity." >&2
  exit 2
fi
if [ ! -d "$app" ]; then
  echo "missing app bundle: $app" >&2
  exit 3
fi
codesign -f -s "$identity" --options runtime --timestamp \
  --entitlements "$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)/native/lineage24/vz.plist" \
  "$app"
codesign --verify --strict --verbose=2 "$app"
if [ -z "${GW_NOTARY_PROFILE:-}" ]; then
  echo "Signed with Developer ID. Set GW_NOTARY_PROFILE to submit with notarytool."
  exit 0
fi
ditto -c -k --keepParent "$app" "${TMPDIR:-/tmp}/GawaiPhone.zip"
xcrun notarytool submit "${TMPDIR:-/tmp}/GawaiPhone.zip" --keychain-profile "$GW_NOTARY_PROFILE" --wait
xcrun stapler staple "$app"
echo "Notarized $app"
