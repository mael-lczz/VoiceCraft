# Releasing VoiceCraft

Updates are delivered with **Sparkle 2**. Every archive is signed with an EdDSA key; the app refuses any update whose signature does not match the public key in its `Info.plist` (`SUPublicEDKey`).

## One-time setup

1. `scripts/fetch-sparkle.sh` — downloads the pinned Sparkle release (2.10.1, SHA-256 checked) into `vendor/` (not committed).
2. Signing key — already created on the owner's Mac with:
   ```bash
   vendor/sparkle-dist/bin/generate_keys --account com.voicecraft.app
   ```
   - The **private key** lives only in the login Keychain (item "Private key for signing Sparkle updates", account `com.voicecraft.app`). It is never written to the repository; `.gitignore` excludes `*.key`, `keys/` and `sparkle_private*` in case an export is made.
   - The **public key** is in `packaging/sparkle_public_key.txt` and is copied into `Info.plist` by `scripts/build-app.sh`.
3. **Back up the private key** (without it, no future update can be published to installed apps):
   ```bash
   vendor/sparkle-dist/bin/generate_keys --account com.voicecraft.app -x ~/Desktop/voicecraft-sparkle-private.key
   ```
   Store that file in a password manager or on an encrypted offline drive, then delete it from the Desktop. To restore on another Mac: `generate_keys --account com.voicecraft.app -f <file>`.

## Publishing a version

1. Bump `version` in the root `Cargo.toml` (e.g. `0.1.1`) and add a section to `CHANGELOG.md`.
2. Write the release notes in both languages: `release-notes/<version>.en.html` and `release-notes/<version>.fr.html` (short HTML fragments).
3. Run:
   ```bash
   scripts/release.sh
   ```
   It builds `dist/VoiceCraft.app`, signs it, notarizes it when `VOICECRAFT_NOTARY_PROFILE` is set, creates `releases/feed/VoiceCraft-<version>.zip`, copies the release notes and updates `releases/feed/appcast.xml` with `generate_appcast` (EdDSA signature from the Keychain) plus English and French release-notes links.
4. Push the release commit (`git push origin main`), then publish:
   ```bash
   scripts/publish-release.sh
   ```
   Everything goes to the public `mael-lczz/VoiceCraft` repository: a GitHub release `v<version>` with the archive (downloaded by the app and by people), then `appcast.xml` and the release notes on the `gh-pages` branch, served by GitHub Pages at `https://mael-lczz.github.io/VoiceCraft/` (the feed address baked into the app). Needs `gh auth login` once. `releases/pages/` is a local worktree of `gh-pages`, created by the script.

### Settings used by the scripts

| Variable | Default | Meaning |
|---|---|---|
| `VOICECRAFT_FEED_URL` | `https://mael-lczz.github.io/VoiceCraft/appcast.xml` | Feed address baked into the app (`SUFeedURL`). `http://127.0.0.1:8765/appcast.xml` for the local test below. |
| `VOICECRAFT_DOWNLOAD_PREFIX` | `https://github.com/mael-lczz/VoiceCraft/releases/download/v<version>/` | Where the archive is served. `http://127.0.0.1:8765/` for the local test below. |
| `VOICECRAFT_NOTES_PREFIX` | `https://mael-lczz.github.io/VoiceCraft/` | Where the release notes are served. `http://127.0.0.1:8765/` for the local test below. |
| `VOICECRAFT_SIGN_IDENTITY` | `-` (ad hoc) | `Developer ID Application: …` once an Apple Developer account exists. |
| `VOICECRAFT_NOTARY_PROFILE` | — | `xcrun notarytool store-credentials` profile name; enables notarization. |

Signing the feed: `generate_appcast` cannot read the Keychain item created by `generate_keys` without a system prompt, so `release.sh` exports the private key for a few seconds to a private temporary file (`chmod 600`), passes it with `--ed-key-file`, and deletes it (also on error).

**Local signing certificate.** `scripts/create-local-signing-identity.sh` creates a self-signed "VoiceCraft Local Signing" certificate in the login Keychain (macOS asks once for the password to trust it). `build-app.sh` then signs with it automatically, so the signature stays the same from one build or update to the next and macOS keeps the permissions. Without it, builds fall back to ad hoc signing.

Without an Apple Developer account the app is signed locally (certificate above, or ad hoc), without the hardened runtime (with ad hoc signing, the hardened runtime's library validation refuses to load Sparkle.framework; it is enabled automatically with a Developer ID identity): it runs on this Mac; on another Mac, macOS asks for confirmation at first launch (right-click › Open). Note: with ad hoc signing, macOS may ask again for the Accessibility permission after an update, because the signature changes.

## Local update test (0.1.0 → 0.1.1)

For this test, run `release.sh` with `VOICECRAFT_FEED_URL=http://127.0.0.1:8765/appcast.xml VOICECRAFT_DOWNLOAD_PREFIX=http://127.0.0.1:8765/ VOICECRAFT_NOTES_PREFIX=http://127.0.0.1:8765/`, and never run `publish-release.sh` with a test build (it would publish it).

Verified on 2026-11-27: 0.1.0 found, downloaded and installed 0.1.1 by itself (automatic install on, `VOICECRAFT_DEV_UPDATE_CHECK=1` to check at launch); data folder and model untouched. The same test with a tampered 0.1.1 archive: downloaded, refused, the app stayed at 0.1.0.

1. Release 0.1.0 with `scripts/release.sh`, copy `dist/VoiceCraft.app` to `/Applications` and launch it once.
2. Bump to 0.1.1, write its notes, run `scripts/release.sh` again (the feed now lists 0.1.0 and 0.1.1).
3. `scripts/serve-test-feed.sh` (serves `releases/feed/` on `127.0.0.1:8765`, this Mac only).
4. In VoiceCraft 0.1.0: Settings › General › **Check now**. Sparkle shows 0.1.1 with its notes in the system language; install it. User data and the speech model (in `~/Library/Application Support/VoiceCraft/`) are untouched.
5. Bad signature test: tamper with the 0.1.1 archive (`zip` a modified copy under the same name, keep the appcast unchanged) and check again: Sparkle refuses the update.

Updates never install while VoiceCraft records, dictates or transcribes: Sparkle's install request is postponed until the activity ends (see `crates/updater`).

## Data migrations

The database schema version is stored in SQLite (`PRAGMA user_version`) and `settings.json` has a `schema_version`. At startup, before anything else opens them, VoiceCraft copies the old files to `~/Library/Application Support/VoiceCraft/backups/` and runs the migrations in order. A database from a newer version is never touched.
