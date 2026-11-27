#!/bin/bash
# Builds, signs, archives CraftVoice and updates the Sparkle feed in releases/feed/.
#
# Env (all optional):
#   CRAFTVOICE_FEED_URL         feed address baked into the app (default: local test feed)
#   CRAFTVOICE_DOWNLOAD_PREFIX  where archives and notes will be served (default: local test feed)
#   CRAFTVOICE_SIGN_IDENTITY    "Developer ID Application: …" when available (default: ad hoc)
#   CRAFTVOICE_NOTARY_PROFILE   notarytool keychain profile; notarizes when set
#   CRAFTVOICE_BUILD            CFBundleVersion (default: the marketing version)
set -euo pipefail
cd "$(dirname "$0")/.."

VERSION=$(grep -m1 '^version = ' Cargo.toml | sed -E 's/version = "(.*)"/\1/')
export CRAFTVOICE_FEED_URL="${CRAFTVOICE_FEED_URL:-http://127.0.0.1:8765/appcast.xml}"
PREFIX="${CRAFTVOICE_DOWNLOAD_PREFIX:-http://127.0.0.1:8765/}"
FEED=releases/feed
NAME="CraftVoice-$VERSION"

for lang in en fr; do
  [ -f "release-notes/$VERSION.$lang.html" ] || { echo "Missing release-notes/$VERSION.$lang.html"; exit 1; }
done

# 1. Build the .app (signed ad hoc unless an identity is given).
scripts/build-app.sh

# 2. Notarize when an Apple Developer account is configured.
if [ -n "${CRAFTVOICE_NOTARY_PROFILE:-}" ]; then
  ditto -c -k --keepParent dist/CraftVoice.app "dist/$NAME-notarize.zip"
  xcrun notarytool submit "dist/$NAME-notarize.zip" --keychain-profile "$CRAFTVOICE_NOTARY_PROFILE" --wait
  xcrun stapler staple dist/CraftVoice.app
  rm "dist/$NAME-notarize.zip"
fi

# 3. Archive.
mkdir -p "$FEED"
ditto -c -k --sequesterRsrc --keepParent dist/CraftVoice.app "$FEED/$NAME.zip"
cp "release-notes/$VERSION.en.html" "$FEED/$NAME.en.html"
cp "release-notes/$VERSION.fr.html" "$FEED/$NAME.fr.html"

# 4. Appcast, signed with the EdDSA key stored in the login Keychain. The key is exported
#    for a few seconds to a private temporary file (generate_appcast cannot read the
#    Keychain item created by generate_keys without a prompt), then deleted.
KEY_FILE=$(mktemp -t craftvoice-ed)
trap 'rm -f "$KEY_FILE"' EXIT
rm -f "$KEY_FILE"
vendor/sparkle-dist/bin/generate_keys --account com.craftvoice.app -x "$KEY_FILE" >/dev/null
chmod 600 "$KEY_FILE"
vendor/sparkle-dist/bin/generate_appcast --ed-key-file "$KEY_FILE" \
  --download-url-prefix "$PREFIX" -o "$FEED/appcast.xml" "$FEED"
rm -f "$KEY_FILE"

# 5. Localised release notes (Sparkle picks the link matching the user's language).
python3 -I scripts/localize_appcast.py "$FEED/appcast.xml" "$PREFIX"
echo "Release $VERSION ready in $FEED"
