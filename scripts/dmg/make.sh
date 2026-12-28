#!/usr/bin/env bash
# Draws the window of the installer: picture.jpg behind it, Volume.icns, and DS_Store, which has its size and where the icons stand.
# All three are checked in, so image.sh only copies them. Needs uv for two small Python packages.
#   scripts/dmg/make.sh
set -euo pipefail
cd "$(dirname "$0")/../.."
WORK="$(mktemp -d)"
trap 'hdiutil detach -quiet "$WORK/volume" 2>/dev/null || true; rm -rf "$WORK"' EXIT
cargo build --quiet -p freshcoat-render --example installer
target/debug/examples/installer "$WORK/paint.heic"
swiftc -O scripts/dmg/window.swift -o "$WORK/window"
"$WORK/window" "$WORK/paint.heic" scripts/dmg/picture.jpg

swiftc scripts/dmg/icons.swift -o "$WORK/icons"
iconutil --convert iconset crates/app/assets/AppIcon.icns --output "$WORK/app.iconset"
mkdir "$WORK/volume.iconset"
"$WORK/icons" volume "$WORK/app.iconset" "$WORK/volume.iconset"
iconutil --convert icns "$WORK/volume.iconset" --output scripts/dmg/Volume.icns

# Finder finds the picture by the volume's name and its path there, so any volume called Freshcoat will do to write that down.
mkdir -p "$WORK/root/.picture" "$WORK/volume"
cp scripts/dmg/picture.jpg "$WORK/root/.picture/"
hdiutil create -quiet -volname Freshcoat -srcfolder "$WORK/root" -fs APFS -format UDRW "$WORK/volume.dmg"
hdiutil attach -quiet -nobrowse -noautoopen -mountpoint "$WORK/volume" "$WORK/volume.dmg" 2>/dev/null
uv run --quiet --no-project --with ds_store --with mac_alias python scripts/dmg/window.py "$WORK/volume"
if strings -a "$WORK/volume/.DS_Store" | grep -q "$(basename "$WORK")"; then echo "a path of this Mac is in the layout" >&2; exit 1; fi
cp "$WORK/volume/.DS_Store" scripts/dmg/DS_Store
ls -l scripts/dmg
