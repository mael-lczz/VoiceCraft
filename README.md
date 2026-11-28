# VoiceCraft

Local dictation and meeting notes for macOS on Apple Silicon. Speech recognition runs on the Mac's Neural Engine with Parakeet Ultra. No telemetry.

## Requirements

- Apple Silicon Mac
- macOS 14.2 or later (system audio capture for meetings needs 14.2)
- About 1 GB free disk space for the speech model (632 MB download)

## Install

Build the app (see [Build](#build)), then move `dist/VoiceCraft.app` to `/Applications` and open it.

The app is signed locally (ad hoc). On another Mac, right-click the app and choose Open the first time.

## First launch

Onboarding:

1. Asks for the required permissions.
2. Downloads Parakeet Ultra (with progress, resume, and SHA-256 check) into `~/Library/Application Support/VoiceCraft/models/`.
3. Lets you try a dictation.

## macOS permissions

| Permission | Used for | How to grant |
| --- | --- | --- |
| Microphone | Record your voice | Prompted by the app. |
| Accessibility | Read the dictation shortcut and paste into the active app | System Settings › Privacy & Security › Accessibility, enable VoiceCraft. |
| System audio recording | Meetings: the other participants | Prompted at the first meeting. Or System Settings › Privacy & Security › Screen & System Audio Recording › System Audio Recording Only. |

With local ad hoc signing, macOS may ask again for Accessibility after you rebuild or update the app.

## Using it

**Dictation.** Hold ⌥ Space (default), speak, then release. The text is pasted into the active app. Modes: hold or tap, hold only, or toggle. Esc cancels.

**Meetings.** Start a meeting from the menu-bar icon or the Meetings tab. Only the Stop button in the meeting view stops a recording.

**Summaries.** Summaries need an AI provider configured in Settings › Meetings: Ollama running locally, or any OpenAI-compatible endpoint. The API key is stored in the Keychain.

## Build

Install Rust with [rustup](https://rustup.rs).

Build the app:

```sh
scripts/build-app.sh
```

On first run this downloads the pinned Sparkle framework via `scripts/fetch-sparkle.sh`, builds the release binary, and assembles and signs `dist/VoiceCraft.app`.

Development:

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all
```

Command-line transcription (16 kHz mono WAV):

```sh
dist/VoiceCraft.app/Contents/MacOS/voicecraft --transcribe-file file.wav
```

## Data

Everything is stored in `~/Library/Application Support/VoiceCraft/`:

- SQLite database with a versioned schema
- `settings.json`
- `models/`
- Backups made before migrations

The network is used only for the model download, the AI provider you configure, and update checks.

## Project documents

- [ARCHITECTURE.md](ARCHITECTURE.md)
- [DECISIONS.md](DECISIONS.md)
- [FEATURES.md](FEATURES.md)
- [RELEASING.md](RELEASING.md)
- [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)
- [CHANGELOG.md](CHANGELOG.md)

## Licence

PolyForm Noncommercial 1.0.0. See [LICENSE](LICENSE). Third-party components keep their own licences; see [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
