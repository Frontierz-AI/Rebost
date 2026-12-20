#!/usr/bin/env bash
# Signed, notarized macOS DMG. Loads gitignored .env.signing so you do not
# type the notary password each time.
#
#   ./scripts/release-macos.sh
#
# First codesign may show a Keychain prompt — choose Always Allow.
# beforeBuildCommand fetches the llama.cpp pin for this Mac.

set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

if [[ ! -f .env.signing ]]; then
  echo "Missing .env.signing (gitignored). See .env.example." >&2
  exit 1
fi

set -a
# shellcheck disable=SC1091
source .env.signing
set +a

: "${APPLE_SIGNING_IDENTITY:?Set APPLE_SIGNING_IDENTITY in .env.signing}"
: "${APPLE_ID:?Set APPLE_ID in .env.signing}"
: "${APPLE_PASSWORD:?Set APPLE_PASSWORD in .env.signing}"
: "${APPLE_TEAM_ID:?Set APPLE_TEAM_ID in .env.signing}"
: "${TAURI_SIGNING_PRIVATE_KEY:?Set TAURI_SIGNING_PRIVATE_KEY in .env.signing (in-app updater)}"

# Matches bundle.macOS.minimumSystemVersion: the UI needs the WebKit of Safari 16.4,
# which macOS 13.3 is the first to ship by default.
export MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-13.3}"

UPDATER_CONFIG="$(mktemp)"
cleanup() { rm -f "$UPDATER_CONFIG"; }
trap cleanup EXIT
printf '%s\n' '{"bundle":{"createUpdaterArtifacts":true}}' > "$UPDATER_CONFIG"

TRIPLE="$(rustc -vV | sed -n 's/^host: //p')"
echo "Staging engine pin for this Mac…"
node scripts/fetch-engine.mjs
echo "Building signed DMG for this Mac…"
pnpm tauri build --bundles app,dmg --config "$UPDATER_CONFIG"
PREFIX="src-tauri/target/release/bundle"

echo
echo "Artifacts:"
ls -lh "${PREFIX}/macos" "${PREFIX}/dmg" 2>/dev/null || ls -lh "${PREFIX}"

shopt -s nullglob
dmgs=("${PREFIX}/dmg"/*.dmg "${PREFIX}/macos"/*.dmg)
if [[ ${#dmgs[@]} -eq 0 ]]; then
  echo "No DMG produced under ${PREFIX}." >&2
  exit 1
fi

for dmg in "${dmgs[@]}"; do
  echo
  echo "stapler ${dmg}"
  if ! xcrun stapler validate "$dmg"; then
    echo "No ticket on the DMG (Tauri notarized the .app). Submitting the disk image…"
    xcrun notarytool submit "$dmg" \
      --apple-id "$APPLE_ID" \
      --password "$APPLE_PASSWORD" \
      --team-id "$APPLE_TEAM_ID" \
      --wait
    xcrun stapler staple "$dmg"
    xcrun stapler validate "$dmg"
  fi
  echo "sha256 $(shasum -a 256 "$dmg" | awk '{print $1}')  $(basename "$dmg")"
done

# Organizations deploy a .pkg through MDM (docs/deployment.md). It needs a
# "Developer ID Installer" certificate, which a signing keychain may not have.
INSTALLER_IDENTITY="$(security find-identity -v | sed -n 's/.*"\(Developer ID Installer: [^"]*\)".*/\1/p' | head -n 1)"
if [[ -n "$INSTALLER_IDENTITY" ]]; then
  pkg="${dmgs[0]%.dmg}.pkg"
  echo
  echo "Building ${pkg}…"
  productbuild --component "${PREFIX}/macos/Rebost.app" /Applications --sign "$INSTALLER_IDENTITY" "$pkg"
  xcrun notarytool submit "$pkg" \
    --apple-id "$APPLE_ID" \
    --password "$APPLE_PASSWORD" \
    --team-id "$APPLE_TEAM_ID" \
    --wait
  xcrun stapler staple "$pkg"
  echo "sha256 $(shasum -a 256 "$pkg" | awk '{print $1}')  $(basename "$pkg")  (attach it too)"
else
  echo
  echo "No Developer ID Installer identity in the keychain; skipping the .pkg for organizations."
fi

echo
node scripts/latest-json.mjs --bundle-dir "${PREFIX}/macos" --triple "$TRIPLE"
echo
echo "Attach the DMG, the renamed darwin .app.tar.gz and .sig from src-tauri/target/updater,"
echo "and release/latest.json to the GitHub Release (merge fragments from every platform first:"
echo "  node scripts/latest-json.mjs --combine)."
