#!/usr/bin/env bash
# Builds Sonibar.app, a menu-bar-only macOS application bundle.
#
#   ./scripts/bundle-macos.sh [release|debug]
#
# Environment:
#   TARGET         Rust target triple to build for, such as
#                  aarch64-apple-darwin. Defaults to this machine's.
#   SIGN_IDENTITY  Code-signing identity, such as
#                  "Developer ID Application: Name (TEAMID)". Defaults to an
#                  ad-hoc signature, which is enough to run the app on the Mac
#                  that built it but not to give it to anyone else.
#
# Prints the path of the bundle on its last line.
set -euo pipefail

cd "$(dirname "$0")/.."

profile="${1:-release}"
target="${TARGET:-}"
identity="${SIGN_IDENTITY:--}"

build=(cargo build)
[[ "$profile" == "release" ]] && build+=(--release)
[[ -n "$target" ]] && build+=(--target "$target")
"${build[@]}"

out="target/${target:+$target/}$profile"
version="$(cargo metadata --no-deps --format-version 1 | sed -n 's/.*"version":"\([^"]*\)".*/\1/p' | head -n 1)"
app="$out/Sonibar.app"

rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp packaging/macos/AppIcon.icns "$app/Contents/Resources/AppIcon.icns"
cp "$out/sonibar" "$app/Contents/MacOS/sonibar"
sed "s/__VERSION__/$version/g" packaging/macos/Info.plist > "$app/Contents/Info.plist"

if [[ "$identity" == "-" ]]; then
    codesign --force --sign - "$app"
else
    # Notarisation requires the hardened runtime and a secure timestamp.
    codesign --force --options runtime --timestamp --sign "$identity" "$app"
fi

echo "Built $app"
