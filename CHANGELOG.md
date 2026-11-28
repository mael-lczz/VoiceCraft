# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [0.3.0] - 2026-11-28

### Added

- Live preview of the words in the pill while dictating (can be turned off).
- Speaker identification in meetings: the other participants become "Person 1", "Person 2"…, renamable.
- Notes and Chat tabs in the floating meeting panel.
- Meeting audio is kept (compressed, on this Mac): listen, export, delete one or all, retention; Settings › My data groups all personal data.
- PDF export of a meeting (summary, transcript or everything).
- Backup and restore of all data in one file.
- Global search (⌘K) across dictations, meetings and chats.
- Recent dictations in the menu bar, copied in one click.
- App folders shortcuts in Settings; install and uninstall speech models.

## [0.2.0] - 2026-11-28

### Added

- Your first name: asked at the start of onboarding, editable in Settings › General; replaces "Me" in meetings and tells the AI who you are.
- Icons in the sidebar and on the main buttons.
- Smart dictation: numbers written as digits, optional tidy-up by the AI with a tone per kind of app (email, messaging, notes, code), Enter after pasting, the Mac's volume lowered while you dictate (never during a meeting).
- A Files page to transcribe an audio or video file (drop zone), meetings titled with their date and time; meetings: ask questions about all your meetings at once, and an offer to record when a call starts.
- Open at login, all-time statistics on Home, history export (JSON, Markdown), and a toolbar on the resting pill (dictate, start a meeting, open VoiceCraft).

## [0.1.0] - 2026-11-27

### Added

- Local dictation with Parakeet Ultra on the Neural Engine (permanent primary engine, first-launch download with progress, resume and SHA-256 verification).
- Push-to-talk shortcut with three modes, paste into the active app with clipboard restore, English voice commands and light clean-up, vocabulary replacements.
- History with search, multi-select delete and delete all.
- Meetings with microphone and system audio, live transcription, mute, stop only from the meeting view, floating panel.
- AI summaries (Ollama, OpenAI-compatible) with customisable prompt, three presets, summary language.
- Merging meetings with a chosen prompt.
- Settings in six tabs.
- English and French interface.
- Light and dark themes.
- Automatic updates with Sparkle (EdDSA signatures, never during a recording).
- Meeting view in four tabs (transcript, summary, my notes, chat), with questions about a meeting answered by the AI and kept with it; summaries rendered as formatted text.
- Discreet meeting pill (a small waveform, timer on hover); clicking it brings back the floating meeting panel.

### Fixed

- Meetings now hear the other participants: the System Audio Recording permission is requested and shown (onboarding, Settings › Permissions, a warning in the floating panel); without it macOS only provided silence.
- System audio is captured at the output device's real sample rate (it was read as 48 kHz on 44.1 kHz speakers, slowing the other participants down).
- With speakers, lines picked up twice (the other participants heard by the microphone) are filtered out.
- About page with third-party licences.
