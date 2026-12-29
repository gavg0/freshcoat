#!/usr/bin/env bash
# Builds of your own in the place of the installed Freshcoat, and back. Same app to macOS, same library: Settings lists them under
# "Versions on this Mac", and this does the same for a Freshcoat that is too old to know them.
#   scripts/local.sh build              builds what lies here and puts it on the shelf. The last five stay there.
#   scripts/local.sh try                the same, and then changes places with it
#   scripts/local.sh list               what is there. The one with the * is installed
#   scripts/local.sh use stable         the newest release. GitHub is asked first
#   scripts/local.sh use latest         the newest build, or a part of its name instead of latest
#   scripts/local.sh remove <name>
#   scripts/local.sh copies             copies of the library, one from before each start of a build. The last five stay
#   scripts/local.sh restore "<copy>"   puts one in the library's place. The library that goes becomes a copy
# It needs the certificate of the releases in the keychain: FRESHCOAT_SIGN_ID, or "Freshcoat".
set -euo pipefail
cd "$(dirname "$0")/.."

shelf() {
    cargo build -q -p freshcoat-update --example shelf
    target/debug/examples/shelf "$@"
}

build() {
    [ -z "${FRESHCOAT_ID:-}${FRESHCOAT_NAME:-}" ] || { echo "this is about the official Freshcoat: no FRESHCOAT_ID, no FRESHCOAT_NAME" >&2; exit 1; }
    # bundle.sh throws away what lies there.
    [ ! -e dist/Freshcoat.app ] || { echo "dist/Freshcoat.app is in the way. Move it somewhere else first." >&2; exit 1; }
    NAME="$(git rev-parse --abbrev-ref HEAD) · $(git rev-parse --short HEAD)"
    [ -z "$(git status --porcelain)" ] || NAME="$NAME with changes"
    # macOS would find the wallpaper extension in an app that lies around.
    trap 'rm -rf dist/Freshcoat.app' EXIT
    FRESHCOAT_LOCAL="$NAME" FRESHCOAT_SIGN_ID="${FRESHCOAT_SIGN_ID:-Freshcoat}" scripts/bundle.sh >/dev/null
    shelf put dist/Freshcoat.app
}

case "${1:-}" in
    build) build ;;
    try) build; shelf use latest ;;
    list | copies) shelf "$1" ;;
    use | remove | restore) [ $# = 2 ] || { echo "$1 what?" >&2; exit 2; }; shelf "$1" "$2" ;;
    *) sed -n '2,13p' "$0" >&2; exit 2 ;;
esac
