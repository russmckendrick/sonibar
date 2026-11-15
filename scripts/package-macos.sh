#!/usr/bin/env bash
# Packages a built Sonibar.app into a disk image, and notarises both when
# given the credentials to.
#
#   ./scripts/package-macos.sh <path/to/Sonibar.app> <output.dmg>
#
# Environment:
#   SIGN_IDENTITY       Developer ID Application identity to sign the disk
#                       image with. The app must already be signed with it
#                       (see bundle-macos.sh). Leave unset for an unsigned image.
#   APPLE_API_KEY_PATH  App Store Connect API key (.p8) file,
#   APPLE_API_KEY       its key ID, and
#   APPLE_API_ISSUER    its issuer ID. With all three set, the app and then
#                       the disk image are notarised and stapled.
set -euo pipefail

app="${1:?usage: package-macos.sh <Sonibar.app> <output.dmg>}"
dmg="${2:?usage: package-macos.sh <Sonibar.app> <output.dmg>}"
identity="${SIGN_IDENTITY:-}"

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

notarise() {
    xcrun notarytool submit "$1" \
        --key "$APPLE_API_KEY_PATH" \
        --key-id "$APPLE_API_KEY" \
        --issuer "$APPLE_API_ISSUER" \
        --wait
}

can_notarise=false
if [[ -n "${APPLE_API_KEY_PATH:-}" && -n "${APPLE_API_KEY:-}" && -n "${APPLE_API_ISSUER:-}" ]]; then
    can_notarise=true
fi

# The app is notarised and stapled before it goes into the image, so it
# still passes Gatekeeper offline once it has been dragged out of it.
if $can_notarise; then
    ditto -c -k --keepParent "$app" "$work/Sonibar.zip"
    notarise "$work/Sonibar.zip"
    xcrun stapler staple "$app"
fi

# The image holds the app and a shortcut to Applications to drag it onto.
mkdir "$work/image"
cp -R "$app" "$work/image/"
ln -s /Applications "$work/image/Applications"
rm -f "$dmg"
hdiutil create -volname "Sonibar" -srcfolder "$work/image" -fs HFS+ -format UDZO -ov "$dmg" >/dev/null

if [[ -n "$identity" ]]; then
    codesign --force --timestamp --sign "$identity" "$dmg"
fi
if $can_notarise; then
    notarise "$dmg"
    xcrun stapler staple "$dmg"
fi

echo "Packaged $dmg"
