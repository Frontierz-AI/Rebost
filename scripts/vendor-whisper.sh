#!/usr/bin/env bash
# Replace src-tauri/whisper/whisper.cpp with a whisper.cpp release: the library
# and ggml's CPU, BLAS and Metal backends.
#
#   scripts/vendor-whisper.sh v1.9.6
set -euo pipefail

tag="${1:?usage: scripts/vendor-whisper.sh <tag>}"
dest="$(cd "$(dirname "$0")/.." && pwd)/src-tauri/whisper/whisper.cpp"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

curl -fsSL "https://github.com/ggml-org/whisper.cpp/archive/refs/tags/$tag.tar.gz" |
  tar -xz -C "$work" --strip-components=1

rm -rf "$dest"
mkdir -p "$dest"
cd "$work"
find ggml/src -mindepth 1 -maxdepth 1 -type d \
  ! -name ggml-cpu ! -name ggml-blas ! -name ggml-metal -exec rm -rf {} +
tar -c LICENSE include/whisper.h \
  src/whisper.cpp src/whisper-arch.h src/whisper-logging.h src/aneforge/whisper-aneforge.h \
  ggml/CMakeLists.txt ggml/cmake ggml/include ggml/src | tar -x -C "$dest"
echo "$tag" >"$dest/VERSION"
