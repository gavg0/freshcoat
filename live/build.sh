#!/bin/zsh
# Builds the live wallpaper extension: build.sh <out folder> <signing identity or ->
# Prints the path of the finished FreshcoatLive.appex. Registers nothing and starts nothing.
# FRESHCOAT_ID and FRESHCOAT_NAME give it another id and name, as scripts/bundle.sh does for a copy of your own.
set -euo pipefail

here=${0:A:h}
(( $# == 2 )) || { print -u2 "usage: build.sh <out folder> <signing identity or ->"; exit 64; }
identity=$2
mkdir -p "$1"
out=${1:A}/FreshcoatLive.appex

version=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version *= *"\(.*\)"/\1/p' "$here/../Cargo.toml" | head -1)
[[ -n $version ]] || { print -u2 "no version in Cargo.toml"; exit 1; }

parts=(${(s:.:)version})
build=$((parts[1] * 10000 + parts[2] * 100 + parts[3]))
id=${FRESHCOAT_ID:-dev.gavg.freshcoat} name=${FRESHCOAT_NAME:-Freshcoat}
named() { sed "s/dev\.gavg\.freshcoat/$id/g; s|Application Support/Freshcoat/|Application Support/$name/|g; s/\([\">]\)Freshcoat\([\"<]\)/\1$name\2/g" "$1" }

draft=$(mktemp -d "${1:A}/.live.XXXXXX")
trap 'rm -rf "$draft"' EXIT
contents=$draft/FreshcoatLive.appex/Contents
mkdir -p "$contents/MacOS" "$contents/Resources" "$draft/sources"
for source in "$here"/Sources/*.swift; do named "$source" > "$draft/sources/${source:t}"; done

# An extension built without Xcode has no main of its own: macOS starts it through Foundation's.
xcrun swiftc -O -whole-module-optimization -swift-version 5 -target arm64-apple-macos26.0 -application-extension \
	-module-name FreshcoatLive -parse-as-library -import-objc-header "$here/Bridging.h" "$draft"/sources/*.swift \
	-Xlinker -e -Xlinker _NSExtensionMain -Xlinker -dead_strip -o "$contents/MacOS/FreshcoatLive" 1>&2
strip -x "$contents/MacOS/FreshcoatLive"

named "$here/Info.plist" | sed "s/VERSION/$version/; s/BUILD/$build/" > "$contents/Info.plist"
plutil -lint -s "$contents/Info.plist" 1>&2
cp "$here/NOTICE.md" "$contents/Resources/NOTICE.md"

named "$here/FreshcoatLive.entitlements" > "$draft/entitlements"
codesign --force --sign "$identity" --options runtime --timestamp=none --entitlements "$draft/entitlements" "$draft/FreshcoatLive.appex" 1>&2
codesign --verify --strict "$draft/FreshcoatLive.appex" 1>&2

rm -rf "$out"
mv "$draft/FreshcoatLive.appex" "$out"
print -r -- "$out"
