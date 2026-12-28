#!/usr/bin/env bash
# Makes the three files of a release in dist/ and checks them. It publishes nothing: scripts/RELEASE.md says what comes next.
#   FRESHCOAT_SIGN_ID="<certificate>" scripts/release.sh <private key file>
#
#   Freshcoat-<version>.dmg          for people
#   Freshcoat-<version>.zip          the same app, for every Freshcoat that updates itself
#   Freshcoat-<version>.zip.minisig  says that the .zip is ours. Without it nobody's Freshcoat takes it.
set -euo pipefail
cd "$(dirname "$0")/.."
stop() { echo "$1" >&2; exit 1; }

[ $# = 1 ] && [ -f "$1" ] || { sed -n '2,7p' "$0" >&2; exit 2; }
SECRET="$1"
[ -n "${FRESHCOAT_SIGN_ID:-}" ] || stop "FRESHCOAT_SIGN_ID has to name the certificate"
[ -z "${FRESHCOAT_ID:-}${FRESHCOAT_NAME:-}" ] || stop "a release is the official Freshcoat: no FRESHCOAT_ID, no FRESHCOAT_NAME"
[ -z "$(git status --porcelain)" ] || stop "there are changes that aren't committed"
constant() { sed -n "s/^const $1: Option<&str> = Some(\"\(.*\)\");\$/\1/p" crates/update/src/source.rs; }
KEY="$(constant KEY)" CERTIFICATE="$(constant CERTIFICATE)"
[ -n "$KEY" ] && [ -n "$CERTIFICATE" ] || stop "crates/update/src/source.rs lacks the public key or the certificate: scripts/RELEASE.md, \"Once\""

IMAGE="$(scripts/bundle.sh --dmg --zip | tail -1)"
PACKED="${IMAGE%.dmg}.zip"
VERSION="${IMAGE##*-}" VERSION="${VERSION%.dmg}"

# What a Freshcoat out there will do with it, before anybody else does.
TRY="$(mktemp -d "$PWD/dist/.try.XXXXXX")"
trap 'rm -rf "$TRY"' EXIT
ditto -x -k "$PACKED" "$TRY"
codesign --verify --strict --deep "$TRY/Freshcoat.app" || stop "the app in the .zip isn't as it was signed"
[ "$("$TRY/Freshcoat.app/Contents/MacOS/Freshcoat" --are-you-well)" = "Freshcoat $VERSION" ] || stop "it doesn't say that it is well"
LEAF="$(codesign -d -r- "$TRY/Freshcoat.app" 2>/dev/null | sed -n 's/.*certificate leaf = H"\([0-9a-f]*\)".*/\1/p')"
[ "$LEAF" = "$CERTIFICATE" ] || stop "signed with the certificate \"$LEAF\", but every Freshcoat out there knows \"$CERTIFICATE\""

cargo build -q -p freshcoat-update --example sign
target/debug/examples/sign file "$SECRET" "$PACKED"
target/debug/examples/sign check "$KEY" "$PACKED" || { rm "$PACKED.minisig"; stop "the key file and the public key in source.rs aren't a pair"; }
echo "ready: $IMAGE, $PACKED and $PACKED.minisig"
