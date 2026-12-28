#!/usr/bin/env bash
# Draws the app icon and writes crates/app/assets/AppIcon.icns, and the small picture of it for the Dock in the introduction.
#   crates/app/icon/make.sh [folder]    keeps the single sizes there, to look at them
# The icon of the installer's volume is made from it: run scripts/dmg/make.sh afterwards.
set -euo pipefail
cd "$(dirname "$0")/../../.."
WORK="${1:-target/lab/app/icon}"
mkdir -p "$WORK/AppIcon.iconset"
swiftc -O crates/app/icon/paint.swift -o "$WORK/paint"
"$WORK/paint" "$WORK"
swiftc -O crates/app/icon/shape.swift -o "$WORK/shape"
"$WORK/shape" "$WORK" "$WORK/AppIcon.iconset"
iconutil --convert icns "$WORK/AppIcon.iconset" --output crates/app/assets/AppIcon.icns
sips --resampleWidth 192 "$WORK/large.png" --out crates/welcome/assets/icon.png >/dev/null
rm -f "$WORK/paint" "$WORK/shape"
ls -l crates/app/assets/AppIcon.icns crates/welcome/assets/icon.png
