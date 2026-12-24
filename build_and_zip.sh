#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")" && pwd)"
cd "$ROOT"

OUT_DIR="out"
WIN_TARGET="x86_64-pc-windows-gnu"
WIN_DIR="target/$WIN_TARGET/release"
LINUX_DIR="target/release"

cargo zigbuild --target "$WIN_TARGET" --release &
PID_WIN=$!

cargo build --release &
PID_LINUX=$!

wait $PID_WIN
wait $PID_LINUX

mkdir -p "$OUT_DIR"
rm -rf staging
mkdir -p staging

BIN="salty-save-editor"
WIN_BIN="$WIN_DIR/${BIN}.exe"
LINUX_BIN="$LINUX_DIR/${BIN}"
WIN_ZIP="$OUT_DIR/${BIN}-windows.zip"
LINUX_ZIP="$OUT_DIR/${BIN}-linux.zip"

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
