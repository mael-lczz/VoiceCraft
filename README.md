# VoiceCraft

**Speak instead of typing, and keep notes of your meetings, all on your Mac.**

VoiceCraft is a macOS app for Apple Silicon. Hold a key, speak, and your words appear in whatever app you are using. Start a meeting and VoiceCraft writes the transcript as people talk, then summarises it for you.

Speech recognition runs **on your Mac**, on the Neural Engine. Your voice is never sent anywhere. There is no account and no telemetry.

*[Lire en français](README.fr.md)*

---

## What it does

### 🎙️ Dictation, everywhere
- Hold **right ⌥** (the Option key right of the space bar), speak, release: the text is pasted into the active app (mail, notes, chat, code editor…).
- Press it twice quickly to dictate without holding it, once more to stop. The shortcut can be changed in the settings. **Esc** cancels.
- A small floating pill shows that VoiceCraft is listening, with a live preview of your words.
- Light clean-up in English and French: hesitations and words said twice by mistake are removed.
- Numbers are written as digits, English voice commands ("comma", "new line", "scratch that"), and your own vocabulary for names and jargon.
- Optional tidy-up by an AI, with a tone suited to each kind of app (email, messaging, notes, code).

### 🗓️ Meetings
- Records your microphone ("Me") and the Mac's sound ("Them") at the same time, so it works with any video-call app.
- Live transcript with timestamps. Other speakers are told apart ("Person 1", "Person 2"…) and can be renamed.
- Click a line to listen from that moment, correct a line, or transcribe the whole meeting again.
- A summary is written at the end: overview, key points, decisions, actions. You can tune the prompt.
- Ask questions about one meeting, or about all of them, and get answers with quotes.
- Mark an important moment (**⌃⌥M**): it is highlighted and the summary covers it. Pause a meeting, and file your meetings in folders.
- Your own notes next to the transcript. Export to PDF, or copy as Markdown.
- Transcribe audio or video files by dropping them in.

### 🔒 Your data stays yours
- Everything is stored on your Mac, in `~/Library/Application Support/VoiceCraft/`.
- API keys for AI providers are kept in the macOS Keychain.
- Retention settings for history and meeting audio. Delete one item or everything.
- Backup and restore of all your data in one file.
- The network is used only to download the speech model, for the AI provider you choose (if any) and to check for updates.

### ✨ And also
- Searchable history of your dictations, global search with **⌘K**.
- Light and dark themes, and an adjustable interface size (**⌘ +** / **⌘ −**).
- English and French interface.
- Updates signed and checked before they are installed, never during a recording.

## Your meetings in Claude (MCP)

In **Settings › AI and MCP**, let AI apps such as Claude read your meetings (and, if you want, your dictations) to ask them questions, for example “summarize my lectures of the week”. Off by default, read only; a button adds VoiceCraft to the Claude app. What an app reads goes to its provider.

## AI summaries: your choice

Dictation and transcription need no AI service. Summaries, questions and the AI tidy-up use the provider you set in **Settings › AI and MCP**:

- **Ollama**, running locally on your Mac (nothing leaves the computer), or
- **Claude**, **ChatGPT** or **Mistral**, with your own API key, or
- any other service compatible with the OpenAI API (address, model and key).

## Requirements

- A Mac with Apple Silicon (M1 or later)
- macOS 14.2 or later
- About 1 GB of free disk space for the speech model (632 MB download)

## Installing

Download `VoiceCraft-<version>.zip` from the **[latest release](https://github.com/mael-lczz/VoiceCraft/releases/latest)**, open it, and move **VoiceCraft** into your **Applications** folder. Later versions install themselves (Settings › General › Updates).

You can also build the app yourself (see [Building](#building)).

The app is not notarised by Apple. The first time you open it on another Mac, right-click it and choose **Open**.

### First launch

A short guided set-up:

1. Your first name (used in meetings instead of "Me").
2. The macOS permissions VoiceCraft needs.
3. The speech model download (Parakeet Ultra), with progress and resume.
4. A first dictation to try it out.

### macOS permissions

| Permission | What for | How to grant it |
| --- | --- | --- |
| Microphone | Hearing your voice | The app asks for it. |
| Accessibility | The dictation shortcut, and pasting into the active app | System Settings › Privacy & Security › Accessibility, turn on VoiceCraft. |
| System audio recording | Meetings: hearing the other participants | Asked at your first meeting, or System Settings › Privacy & Security › Screen & System Audio Recording › System Audio Recording Only. |

After rebuilding the app, macOS may ask for Accessibility again. Running `scripts/create-local-signing-identity.sh` once avoids this (see [RELEASING.md](RELEASING.md)).

## Building

VoiceCraft is written entirely in Rust.

1. Install Rust with [rustup](https://rustup.rs). The right version is picked automatically from `rust-toolchain.toml`.
2. Build the app:

   ```sh
   scripts/build-app.sh
   ```

   This downloads the pinned Sparkle update framework the first time, builds the release version and assembles a signed `dist/VoiceCraft.app`.

For development:

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all
```

Transcribe a file from the command line (16 kHz mono WAV):

```sh
dist/VoiceCraft.app/Contents/MacOS/voicecraft --transcribe-file file.wav
```

## Project documents

| Document | Contents |
| --- | --- |
| [CHANGELOG.md](CHANGELOG.md) | What changed in each version |
| [FEATURES.md](FEATURES.md) | Full feature list and status (in French) |
| [ARCHITECTURE.md](ARCHITECTURE.md) | How the code is organised |
| [DECISIONS.md](DECISIONS.md) | Design decisions and why they were made |
| [RELEASING.md](RELEASING.md) | How to sign and publish a release |
| [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) | Licences of the components and models used |

## Licence

VoiceCraft is released under the [PolyForm Noncommercial 1.0.0](LICENSE) licence. You may use, study, change and share it for any **non-commercial** purpose. Commercial use is not allowed without permission.

Third-party components and models keep their own licences: see [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

© 2026 mael_lczz
