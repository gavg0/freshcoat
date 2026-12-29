#!/usr/bin/env bash
# Makes the app: dist/Freshcoat.app, signed, and with --dmg the file to give away. The last line it prints is the path.
#   scripts/bundle.sh            release build → dist/Freshcoat.app
#   scripts/bundle.sh --dmg      dist/Freshcoat-<version>.dmg only: a second Freshcoat.app lying around would have macOS find two
#                                of its wallpaper extension
#   scripts/bundle.sh --dmg --zip   also dist/Freshcoat-<version>.zip, the same app as Freshcoat loads it when it updates
#                                itself. scripts/release.sh makes both and signs the second one.
#   scripts/bundle.sh --debug    the debug binary → target/bundle/Freshcoat Debug.app (with --dmg: a .dmg beside it). To try
#                                this script. It has an id of its own, so it can't change this Mac's desktop, and it keeps
#                                its library in target/bundle/support.
# FRESHCOAT_SIGN_ID names a certificate in your keychain, of any kind. Without one the app is signed for this Mac only (ad hoc).
# FRESHCOAT_ID and FRESHCOAT_NAME together make a copy of your own that lives beside the official Freshcoat: see AGENTS.md.
# FRESHCOAT_LOCAL is the name of a build that changes places with the installed Freshcoat: scripts/local.sh sets it.
set -euo pipefail
cd "$(dirname "$0")/.."
SIGNER="${FRESHCOAT_SIGN_ID:--}"
OFFICIAL_ID=dev.gavg.freshcoat
ID="${FRESHCOAT_ID:-$OFFICIAL_ID}" NAME="${FRESHCOAT_NAME:-Freshcoat}" OWN=
DEBUG= DMG= ZIP=
for word in "$@"; do
    case "$word" in
        --debug) DEBUG=1 ;;
        --dmg) DMG=1 ;;
        --zip) ZIP=1 ;;
        *) sed -n '2,13p' "$0" >&2; exit 2 ;;
    esac
done
[ -z "$ZIP" ] || [ -n "$DMG" ] || { echo "--zip comes with --dmg: both hold the same app" >&2; exit 2; }
[ -z "${FRESHCOAT_LOCAL:-}" ] || [ -z "$DMG$DEBUG" ] || { echo "a local build is neither given away nor a debug build" >&2; exit 1; }
[ "$(uname -m)" = arm64 ] || { echo "Freshcoat is built on a Mac with Apple silicon" >&2; exit 1; }

unset FRESHCOAT_ID FRESHCOAT_NAME FRESHCOAT_LIVE_ID
if [ "$ID" != "$OFFICIAL_ID" ] || [ "$NAME" != Freshcoat ]; then
    OWN=1
    [ "$ID" != "$OFFICIAL_ID" ] && [ "$NAME" != Freshcoat ] || { echo "a copy of your own needs both, FRESHCOAT_ID and FRESHCOAT_NAME" >&2; exit 1; }
    [[ "$ID" =~ ^[A-Za-z0-9-]+(\.[A-Za-z0-9-]+)+$ ]] || { echo "FRESHCOAT_ID \"$ID\" isn't an id like org.example.wallpapers" >&2; exit 1; }
    [[ "$NAME" =~ ^[A-Za-z0-9][A-Za-z0-9\ _-]*$ ]] || { echo "FRESHCOAT_NAME takes letters, digits, spaces, - and _" >&2; exit 1; }
    [ -z "$DMG" ] || { echo "the window of the .dmg is drawn for the official Freshcoat, so a copy of your own has none" >&2; exit 1; }
    # The crates read these while they are compiled.
    export FRESHCOAT_ID="$ID" FRESHCOAT_NAME="$NAME" FRESHCOAT_LIVE_ID="$ID.live"
fi

if [ "$SIGNER" = - ]; then
    IDENTITY=-
else
    # No -v: a self-signed certificate is listed as not trusted and signs fine. Several entries can share one name, revoked
    # ones among them, so the identity is picked by its hash.
    IDENTITY="$(security find-identity -p codesigning 2>/dev/null \
        | awk -v name="$SIGNER" 'index($0, "\"" name "\"") && !/REVOKED|EXPIRED/ { print $2; exit }')"
    [ -n "$IDENTITY" ] || { echo "no usable signing identity \"$SIGNER\" in the keychain" >&2; exit 1; }
fi

VERSION="$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -1)"
[[ "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "Cargo.toml says \"$VERSION\", not a version like 1.0.0" >&2; exit 1; }
IFS=. read -r MAJOR MINOR PATCH <<< "$VERSION"
BUILD=$((MAJOR * 10000 + MINOR * 100 + PATCH))
export MACOSX_DEPLOYMENT_TARGET=26.0
if [ -n "$DEBUG" ]; then
    # Another deployment target would build every crate again.
    unset MACOSX_DEPLOYMENT_TARGET
    cargo build -p freshcoat >&2
    BINARY=target/debug/freshcoat NAME="$NAME Debug" ID="$ID.debug" OUT=target/bundle
else
    # Panics carry the paths of the sources, and those carry the name of whoever built it.
    # The encoded form is split at 0x1f instead of spaces, which a folder may have in its name.
    REMAP="--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}/registry/src=crates"$'\x1f'"--remap-path-prefix=$PWD=freshcoat"
    CARGO_ENCODED_RUSTFLAGS="$REMAP" cargo build --release -p freshcoat >&2
    BINARY=target/release/freshcoat OUT=dist
fi

HOME_OF_APP="$OUT"
if [ -n "$DMG" ]; then
    mkdir -p "$OUT"
    HOME_OF_APP="$(mktemp -d "$PWD/$OUT/.dmg.XXXXXX")"
    trap 'rm -rf "$HOME_OF_APP"' EXIT
fi
APP="$HOME_OF_APP/$NAME.app"
# A new folder and a new file each time: macOS kills a program whose signed file was written over.
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp -c "$BINARY" "$APP/Contents/MacOS/Freshcoat"
cp crates/app/assets/AppIcon.icns "$APP/Contents/Resources/AppIcon.icns"
cp LICENSE THIRD_PARTY_NOTICES.md "$APP/Contents/Resources/"
cp scripts/Info.plist "$APP/Contents/Info.plist"
printf 'APPL????' > "$APP/Contents/PkgInfo"
plist() { /usr/libexec/PlistBuddy -c "$1" "$APP/Contents/Info.plist"; }
plist "Set :CFBundleShortVersionString $VERSION"
plist "Set :CFBundleVersion $BUILD"
plist "Set :CFBundleIdentifier $ID"
plist "Set :CFBundleName $NAME"
plist "Set :CFBundleDisplayName $NAME"
if [ -n "${FRESHCOAT_LOCAL:-}" ]; then
    plist "Add :FreshcoatLocal string $FRESHCOAT_LOCAL"
    plist "Add :FreshcoatBuilt string $(date -u +%Y-%m-%dT%H:%M:%SZ)"
fi
if [ -n "$DEBUG" ]; then
    plist "Delete :CFBundleDocumentTypes"
    plist "Delete :UTExportedTypeDeclarations"
    plist "Add :LSEnvironment dict"
    plist "Add :LSEnvironment:FRESHCOAT_SUPPORT_DIR string $PWD/$OUT/support"
elif [ -n "$OWN" ]; then
    # It opens .freshcoat files too, but the type belongs to the official one.
    plist "Copy :UTExportedTypeDeclarations :UTImportedTypeDeclarations"
    plist "Delete :UTExportedTypeDeclarations"
    plist "Set :CFBundleDocumentTypes:0:LSHandlerRank Alternate"
fi

# The debug copy can't choose it anyway.
[ -n "$DEBUG" ] || live/build.sh "$APP/Contents/Extensions" "$IDENTITY" >&2

codesign --force --timestamp=none --sign "$IDENTITY" "$APP" >&2
codesign --verify --strict --deep "$APP"
if [ "$IDENTITY" = - ]; then
    echo "signed for this Mac only: to macOS every such build is a new app, so after an update switch \"Open at login\" off and on" >&2
else
    # The login item hangs on this line. It has to name the id and the certificate, not one exact build.
    REQUIRED="$(codesign -d -r- "$APP" 2>&1)"
    case "$REQUIRED" in
        *"identifier \"$ID\""*"certificate leaf"*) ;;
        *) echo "the signature would not be recognised after the next build" >&2; exit 1 ;;
    esac
fi
[ -z "$DMG" ] && { echo "$PWD/$APP"; exit 0; }

IMAGE="$OUT/${NAME// /-}-$VERSION.dmg"
if [ -n "$ZIP" ]; then
    PACKED="${IMAGE%.dmg}.zip"
    rm -f "$PACKED"
    # Without what the Finder and macOS note about files on this Mac.
    ditto -c -k --keepParent --norsrc --noextattr --noacl "$APP" "$PACKED"
fi
scripts/dmg/image.sh "$HOME_OF_APP" "$IMAGE" >&2
echo "$PWD/$IMAGE"
