#!/bin/zsh
# Tests the live wallpaper extension without macOS's wallpaper: run.sh [pure] [playback] [framework] [picture]
# How smooth it is can only be told on a Mac that encodes nothing else and has somebody at it: otherwise macOS shows hidden windows slowly.
# Everything goes to a folder of its own in target/live and is deleted afterwards. KEEP=1 leaves the pictures and the log.
set -euo pipefail

live=${0:A:h:h}
out=$live/../target/live/tests-$$
mkdir -p "$out"
out=${out:A}
if [[ -n ${KEEP:-} ]]; then print "in $out"; else trap 'rm -rf "$out"' EXIT; fi

sed 's/dev\.gavg\.freshcoat\.live</dev.gavg.freshcoat.live.tests</; s/VERSION/1/' "$live/Info.plist" > "$out/Info.plist"
sources=(${live}/Sources/*.swift(N))
xcrun swiftc -O -swift-version 5 -target arm64-apple-macos26.0 -module-name FreshcoatLive -parse-as-library \
	-import-objc-header "$live/Bridging.h" ${sources:#*/Entry.swift} "$live"/tests/*.swift \
	-Xlinker -sectcreate -Xlinker __TEXT -Xlinker __info_plist -Xlinker "$out/Info.plist" -o "$out/tests"

FRESHCOAT_LIVE_SCENE=$out/scene.json FRESHCOAT_LIVE_DOCUMENTS=$out/documents FRESHCOAT_LIVE_PATIENCE=3 "$out/tests" "$@"
