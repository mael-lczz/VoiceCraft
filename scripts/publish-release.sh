#!/bin/bash
# Publishes the version prepared by scripts/release.sh, all in the public mael-lczz/VoiceCraft
# repository:
#   1. a GitHub release v<version> with the archive (what the app downloads, and the manual
#      download for people);
#   2. the update feed (appcast.xml) and the release notes on the gh-pages branch, served by
#      GitHub Pages at https://mael-lczz.github.io/VoiceCraft/: the address baked into the app.
# Needs: gh logged in (gh auth login), the release commit pushed to origin/main.
set -euo pipefail
cd "$(dirname "$0")/.."

VERSION=$(grep -m1 '^version = ' Cargo.toml | sed -E 's/version = "(.*)"/\1/')
REPO=mael-lczz/VoiceCraft
FEED=releases/feed
PAGES_DIR=releases/pages
NAME="VoiceCraft-$VERSION"

[ -f "$FEED/$NAME.zip" ] || { echo "Missing $FEED/$NAME.zip: run scripts/release.sh first"; exit 1; }
grep -q "<sparkle:shortVersionString>$VERSION<" "$FEED/appcast.xml" || { echo "appcast.xml does not list $VERSION"; exit 1; }
git fetch -q origin
COMMIT=$(git rev-parse HEAD)
git merge-base --is-ancestor "$COMMIT" origin/main || { echo "Push the release commit first (git push origin main)"; exit 1; }

# 1. GitHub release with the archive.
NOTES=$(mktemp -t voicecraft-notes)
trap 'rm -f "$NOTES"' EXIT
cat "release-notes/$VERSION.en.html" "release-notes/$VERSION.fr.html" > "$NOTES"
gh release create "v$VERSION" "$FEED/$NAME.zip" --repo "$REPO" --target "$COMMIT" \
  --title "VoiceCraft $VERSION" --notes-file "$NOTES"

# 2. Feed and notes on gh-pages (a worktree in releases/pages, ignored by the main branch).
if [ ! -d "$PAGES_DIR" ]; then
  if git ls-remote --exit-code --heads origin gh-pages >/dev/null; then
    git fetch -q origin gh-pages
    git worktree add -q "$PAGES_DIR" -B gh-pages origin/gh-pages
  else
    git worktree add -q --orphan -b gh-pages "$PAGES_DIR"
  fi
fi
git -C "$PAGES_DIR" pull -q --ff-only origin gh-pages 2>/dev/null || true
touch "$PAGES_DIR/.nojekyll"
cp "$FEED/appcast.xml" "$FEED/$NAME.en.html" "$FEED/$NAME.fr.html" "$PAGES_DIR/"
git -C "$PAGES_DIR" add -A
git -C "$PAGES_DIR" commit -q -m "Update feed: VoiceCraft $VERSION"
git -C "$PAGES_DIR" push -q -u origin gh-pages

echo "Published $VERSION: https://github.com/$REPO/releases/tag/v$VERSION"
echo "The feed is live once GitHub Pages has rebuilt (about a minute)."
