#!/bin/bash
# Builds dist/VoiceCraft.app (release), signs it locally.
# Env: VOICECRAFT_FEED_URL (update feed), VOICECRAFT_SIGN_IDENTITY (default "-" = ad hoc),
#      VOICECRAFT_ED_PUBLIC_KEY (Sparkle public key; read from keys/ed_public.txt if present),
#      VOICECRAFT_BUILD (CFBundleVersion, default = version).
set -euo pipefail
cd "$(dirname "$0")/.."
source "$HOME/.cargo/env" 2>/dev/null || true

VERSION=$(grep -m1 '^version = ' Cargo.toml | sed -E 's/version = "(.*)"/\1/')
BUILD="${VOICECRAFT_BUILD:-$VERSION}"
FEED_URL="${VOICECRAFT_FEED_URL:-https://mael-lczz.github.io/voicecraft-releases/appcast.xml}"
# Signing identity: explicit choice, else the local certificate created by
# scripts/create-local-signing-identity.sh (stable signature: macOS keeps permissions across
# builds and updates), else ad hoc.
LOCAL_ID="VoiceCraft Local Signing"
if [ -n "${VOICECRAFT_SIGN_IDENTITY:-}" ]; then
  IDENTITY="$VOICECRAFT_SIGN_IDENTITY"
elif security find-identity -v -p codesigning 2>/dev/null | grep -q "$LOCAL_ID"; then
  IDENTITY="$LOCAL_ID"
else
  IDENTITY="-"
fi
ED_KEY="${VOICECRAFT_ED_PUBLIC_KEY:-$(cat packaging/sparkle_public_key.txt)}"
APP=dist/VoiceCraft.app

echo "Building VoiceCraft $VERSION ($BUILD)…"
# Strip local folder names (they contain the Mac user name) from the paths compiled into the
# binary: the app is published.
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME=~ --remap-path-prefix=$PWD=."
VOICECRAFT_FEED_URL="$FEED_URL" cargo build --release -p voicecraft

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources" "$APP/Contents/Frameworks"
cp target/release/voicecraft "$APP/Contents/MacOS/voicecraft"
sed -e "s|@VERSION@|$VERSION|g" -e "s|@BUILD@|$BUILD|g" -e "s|@FEED_URL@|$FEED_URL|g" \
    -e "s|@ED_PUBLIC_KEY@|$ED_KEY|g" packaging/Info.plist.in > "$APP/Contents/Info.plist"
cp -R packaging/en.lproj packaging/fr.lproj "$APP/Contents/Resources/"
[ -f packaging/AppIcon.icns ] && cp packaging/AppIcon.icns "$APP/Contents/Resources/"
[ -d vendor/sparkle-dist/Sparkle.framework ] || scripts/fetch-sparkle.sh
if [ -d vendor/sparkle-dist/Sparkle.framework ]; then
  ditto vendor/sparkle-dist/Sparkle.framework "$APP/Contents/Frameworks/Sparkle.framework"
fi
cp THIRD_PARTY_NOTICES.md "$APP/Contents/Resources/" 2>/dev/null || true

# Sign inside-out: Sparkle helpers, framework, then the app.
# The hardened runtime (needed for notarization) is only enabled with a Developer ID: with an
# ad hoc or self-signed identity (no Team ID) its library validation would refuse to load
# Sparkle.framework.
SIGN=(codesign --force --timestamp=none --sign "$IDENTITY")
RUNTIME=()
case "$IDENTITY" in "Developer ID"*) RUNTIME=(--options runtime) ;; esac
if [ -d "$APP/Contents/Frameworks/Sparkle.framework" ]; then
  FW="$APP/Contents/Frameworks/Sparkle.framework/Versions/B"
  for x in "$FW/XPCServices/Installer.xpc" "$FW/XPCServices/Downloader.xpc" "$FW/Autoupdate" "$FW/Updater.app"; do
    [ -e "$x" ] && "${SIGN[@]}" ${RUNTIME[@]+"${RUNTIME[@]}"} "$x"
  done
  "${SIGN[@]}" "$APP/Contents/Frameworks/Sparkle.framework"
fi
"${SIGN[@]}" ${RUNTIME[@]+"${RUNTIME[@]}"} --entitlements packaging/VoiceCraft.entitlements "$APP"
codesign --verify --deep --strict "$APP"
echo "OK: $APP (signed with: $IDENTITY)"
