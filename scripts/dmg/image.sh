#!/usr/bin/env bash
# Makes the installer from a folder with Freshcoat.app in it. The folder gets everything else that belongs into the image.
#   scripts/dmg/image.sh <folder> <file.dmg>
set -euo pipefail
FOLDER="$1" IMAGE="$2" HERE="$(cd "$(dirname "$0")" && pwd)"
WORK="$(mktemp -d)"
trap 'hdiutil detach -quiet "$WORK/volume" 2>/dev/null || true; rm -rf "$WORK"' EXIT

mkdir -p "$FOLDER/.picture" "$WORK/volume"
cp "$HERE/picture.jpg" "$FOLDER/.picture/picture.jpg"
cp "$HERE/DS_Store" "$FOLDER/.DS_Store"
cp "$HERE/Volume.icns" "$FOLDER/.VolumeIcon.icns"
ln -s /Applications "$FOLDER/Applications"
swiftc "$HERE/icons.swift" -o "$WORK/icons"
"$WORK/icons" empty "$FOLDER/.picture"
# mktemp makes it for one user only, and the volume takes that over.
chmod 755 "$FOLDER"

# The layout finds its picture by this name, so it stays the same for every version.
hdiutil create -quiet -volname Freshcoat -srcfolder "$FOLDER" -fs APFS -format UDRW "$WORK/volume.dmg"
# The mark that a volume has an icon of its own isn't taken over from a folder.
hdiutil attach -quiet -nobrowse -noautoopen -mountpoint "$WORK/volume" "$WORK/volume.dmg" 2>/dev/null
xattr -wx com.apple.FinderInfo "$(printf '%016d0400%044d' 0 0)" "$WORK/volume"
hdiutil detach -quiet "$WORK/volume"
rm -f "$IMAGE"
hdiutil convert -quiet "$WORK/volume.dmg" -format ULFO -o "$IMAGE"
hdiutil verify -quiet "$IMAGE"
