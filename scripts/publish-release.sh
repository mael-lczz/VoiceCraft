#!/bin/bash
# Publishes the version prepared by scripts/release.sh:
#   1. pushes releases/feed/ (appcast.xml, archive, release notes) to the public
#      mael-lczz/voicecraft-releases repository, served by GitHub Pages: this is the
#      update feed the app reads;
#   2. creates a GitHub release v<version> there with the archive, for manual downloads.
# Needs: gh logged in (gh auth login), releases/feed/ being a clone of that repository.
set -euo pipefail
cd "$(dirname "$0")/.."

VERSION=$(grep -m1 '^version = ' Cargo.toml | sed -E 's/version = "(.*)"/\1/')
REPO=mael-lczz/voicecraft-releases
FEED=releases/feed
NAME="VoiceCraft-$VERSION"

[ -d "$FEED/.git" ] || { echo "$FEED is not a clone of $REPO (git clone https://github.com/$REPO.git $FEED)"; exit 1; }
[ -f "$FEED/$NAME.zip" ] || { echo "Missing $FEED/$NAME.zip: run scripts/release.sh first"; exit 1; }
grep -q "<sparkle:shortVersionString>$VERSION<" "$FEED/appcast.xml" || { echo "appcast.xml does not list $VERSION"; exit 1; }

git -C "$FEED" add -A
git -C "$FEED" commit -q -m "VoiceCraft $VERSION"
git -C "$FEED" push -q origin main

NOTES=$(mktemp -t voicecraft-notes)
trap 'rm -f "$NOTES"' EXIT
cat "release-notes/$VERSION.en.html" "release-notes/$VERSION.fr.html" > "$NOTES"
gh release create "v$VERSION" "$FEED/$NAME.zip" --repo "$REPO" --title "VoiceCraft $VERSION" --notes-file "$NOTES"

echo "Published $VERSION: https://github.com/$REPO/releases/tag/v$VERSION"
echo "The feed is live once GitHub Pages has rebuilt (about a minute)."
