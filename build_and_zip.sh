#!/usr/bin/env bash
# Builds the release zips. Usage: ./build_and_zip.sh [github|nexus]   The Nexus version has no updates.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")" && pwd)"
cd "$ROOT"

VERSION="${1:-github}"
case "$VERSION" in
github) FEATURES=() ;;
nexus) FEATURES=(--no-default-features) ;;
*) echo "Unknown version $VERSION, use github or nexus" >&2; exit 1 ;;
esac

OUT_DIR="out"
WIN_TARGET="x86_64-pc-windows-gnu"
WIN_DIR="target/$WIN_TARGET/release"
LINUX_DIR="target/release"

cargo zigbuild --target "$WIN_TARGET" --release "${FEATURES[@]}" &
PID_WIN=$!

cargo build --release "${FEATURES[@]}" &
PID_LINUX=$!

wait $PID_WIN
wait $PID_LINUX

mkdir -p "$OUT_DIR"
rm -rf staging
mkdir -p staging

BIN="salty-save-editor"
WIN_BIN="$WIN_DIR/${BIN}.exe"
LINUX_BIN="$LINUX_DIR/${BIN}"
WIN_ZIP="$OUT_DIR/${BIN}-windows-${VERSION}.zip"
LINUX_ZIP="$OUT_DIR/${BIN}-linux-${VERSION}.zip"

strip "$LINUX_BIN"
x86_64-w64-mingw32-strip "$WIN_BIN"

mkdir -p staging/win staging/linux
cp "$WIN_BIN" staging/win/
cp "$LINUX_BIN" staging/linux/

rm -f "$WIN_ZIP" "$LINUX_ZIP"
(cd staging/win && 7z a -tzip -mx=9 -mpass=15 "../../$WIN_ZIP" . >/dev/null)
(cd staging/linux && 7z a -tzip -mx=9 -mpass=15 "../../$LINUX_ZIP" . >/dev/null)
echo "  - $WIN_ZIP"
echo "  - $LINUX_ZIP"

rm -rf staging
