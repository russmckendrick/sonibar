#!/usr/bin/env bash
# Builds target/release/Sonibar.app, a menu-bar-only macOS application bundle.
#
# The bundle is ad-hoc signed, which is enough to run it on this Mac. To give
# it to anyone else it needs a Developer ID signature and notarisation.
set -euo pipefail

cd "$(dirname "$0")/.."

profile="${1:-release}"
if [[ "$profile" == "release" ]]; then
    cargo build --release
else
    cargo build
fi

version="$(cargo metadata --no-deps --format-version 1 | sed -n 's/.*"version":"\([^"]*\)".*/\1/p' | head -n 1)"
app="target/$profile/Sonibar.app"

rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp packaging/macos/AppIcon.icns "$app/Contents/Resources/AppIcon.icns"
cp "target/$profile/sonibar" "$app/Contents/MacOS/sonibar"
sed "s/__VERSION__/$version/g" packaging/macos/Info.plist > "$app/Contents/Info.plist"
codesign --force --sign - "$app"

echo "Built $app"
