#!/usr/bin/env bash
# After fetch-engine stages a macOS llama.cpp tar.gz, sign every Mach-O so
# Apple notarization (which unpacks the archive) will accept the .app.
# No-op without APPLE_SIGNING_IDENTITY or on non-Darwin.

set -euo pipefail

if [[ "$(uname -s)" != Darwin ]]; then
  exit 0
fi
if [[ -z "${APPLE_SIGNING_IDENTITY:-}" ]]; then
  exit 0
fi

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
STAGE="$ROOT/src-tauri/resources/engine"
ENTITLEMENTS="$ROOT/scripts/engine.entitlements.plist"

shopt -s nullglob
archives=("$STAGE"/*.tar.gz)
if [[ ${#archives[@]} -ne 1 ]]; then
  echo "sign-engine-macos: expected one staged .tar.gz in ${STAGE}" >&2
  exit 1
fi
ARCHIVE="${archives[0]}"

is_macho() {
  local magic
  magic="$(xxd -p -l 4 "$1" 2>/dev/null || true)"
  case "$magic" in
    cffaedfe | cefaedfe | feedface | feedfacf | cafebabe | cafed00d) return 0 ;;
    *) return 1 ;;
  esac
}

WORKDIR="$(mktemp -d "${TMPDIR:-/tmp}/rebost-engine-sign.XXXXXX")"
cleanup() { rm -rf "$WORKDIR"; }
trap cleanup EXIT

mkdir -p "$WORKDIR/src"
tar -xzf "$ARCHIVE" -C "$WORKDIR/src"

# Apple's timestamp service sometimes answers with a time several minutes
# off, and codesign then fails with "timestamps differ by N seconds - check
# your system clock" even when the local clock is right. A llama.cpp archive
# has dozens of Mach-O files, so one such answer used to fail the whole build.
# Retry timestamp and network failures with a growing pause; fail fast on
# anything else (a wrong identity or a damaged file will not get better).
CODESIGN_ATTEMPTS="${CODESIGN_ATTEMPTS:-5}"
sign_file() {
  local file="$1" attempt output
  for ((attempt = 1; attempt <= CODESIGN_ATTEMPTS; attempt++)); do
    if output="$(codesign --force --options runtime --timestamp \
      --entitlements "$ENTITLEMENTS" \
      --sign "$APPLE_SIGNING_IDENTITY" \
      "$file" 2>&1)"; then
      return 0
    fi
    if ! grep -qiE 'timestamp|timed out|network|connection' <<<"$output" ||
      ((attempt == CODESIGN_ATTEMPTS)); then
      echo "$output" >&2
      return 1
    fi
    echo "sign-engine-macos: $(basename "$file"): ${output##*: } (attempt ${attempt}/${CODESIGN_ATTEMPTS}, retrying)" >&2
    sleep $((attempt * 5))
  done
}

signed=0
while IFS= read -r -d '' file; do
  if is_macho "$file"; then
    sign_file "$file"
    signed=$((signed + 1))
  fi
done < <(find "$WORKDIR/src" -type f -print0)

if [[ "$signed" -eq 0 ]]; then
  echo "sign-engine-macos: no Mach-O files in ${ARCHIVE}" >&2
  exit 1
fi

export COPYFILE_DISABLE=1
OUT="$WORKDIR/out.tar.gz"
tar -czf "$OUT" -C "$WORKDIR/src" .
mv -f "$OUT" "$ARCHIVE"
echo "signed ${signed} Mach-O files in $(basename "$ARCHIVE")"
