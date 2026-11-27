#!/bin/bash
# Downloads the pinned Sparkle release into vendor/ and checks its SHA-256.
set -euo pipefail
cd "$(dirname "$0")/.."
VERSION=2.10.1
SHA256=1a856d2a9edb8e628de88121d7be04cf0e2167f8641650b78fca00b14244cf27
ARCHIVE="vendor/Sparkle-$VERSION.tar.xz"
mkdir -p vendor
[ -f "$ARCHIVE" ] || curl -sSfL -o "$ARCHIVE" "https://github.com/sparkle-project/Sparkle/releases/download/$VERSION/Sparkle-$VERSION.tar.xz"
echo "$SHA256  $ARCHIVE" | shasum -a 256 -c -
rm -rf vendor/sparkle-dist && mkdir -p vendor/sparkle-dist
tar -xf "$ARCHIVE" -C vendor/sparkle-dist
echo "Sparkle $VERSION ready in vendor/sparkle-dist"
